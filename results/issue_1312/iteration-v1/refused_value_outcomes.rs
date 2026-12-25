//! Issue #1312: a value the store **refuses** as past the value ceiling and a value it returns but
//! nothing **decodes** are the same damage, so a part commit, the staging of a part and a create
//! each give one outcome for both.
//!
//! Every case runs twice over the same rows, among them a value of 100,001 bytes that does not
//! decode either, and states its outcome once:
//!
//! * [`Refusing`], redb behind a wrapper that raises [`ValueCeilingExceeded`] for such a value;
//! * plain in-memory redb, which hands the value over (or, once it holds the ceiling itself,
//!   refuses it).
//!
//! The reads under test follow a batch that did not land, so [`Changing`] scripts one commit's
//! answer and lands the damage at that commit or right after a later read. The other readers of
//! such a value are in `oversized_value_readers.rs`; the bucket delete's cases are beside its code
//! (`crates/server/src/container_delete.rs`).

#![forbid(unsafe_code)]

use std::collections::VecDeque;
use std::future::Future;
use std::sync::Mutex;

use async_trait::async_trait;
use bytes::Bytes;
use pollster::block_on;
use wyrd_core::metadata::{bucket_key, decode, EcScheme, SegmentNonce};
use wyrd_core::multipart::commit::upload_part;
use wyrd_core::multipart::create::{create_session, CreateError, CreateRequest, CreateRuntime};
use wyrd_core::multipart::stage::{
    stage_part, RenewOutcome, StageClock, StageError, StageOutcome, StageRequest, StageRuntime,
    Stop,
};
use wyrd_core::multipart::{
    mpu_key, part_key, sidx_key, slot_key, AttemptId, Budget, CreateOutcome, PartNumber,
    RecordError, Refusal, SlotIndex, UploadId, UploadPartOutcome, MPUCTL_KEY,
};
use wyrd_core::placement::Topology;
use wyrd_metadata_redb::RedbMetadataStore;
use wyrd_traits::{
    BoxError, ChunkId, ChunkStore, CommitOutcome, CommitUnknownResult, FragmentId, Health,
    MetadataStore, OversizedValue, PlacementChunkStore, Result, ScanPage, ValueCeilingExceeded,
    WriteBatch,
};

/// The ceiling, spelled out so that a change to the shipped constant fails here.
const CEILING: usize = 100_000;
const _: () = assert!(CEILING == wyrd_traits::MAX_VALUE_BYTES);

/// One byte past the ceiling, and no record of any namespace.
fn oversized() -> Bytes {
    Bytes::from(vec![b'x'; CEILING + 1])
}

// ─────────────────────────────── the two stores ───────────────────────────────

/// A store one leg of a case runs on. Rows are planted on the redb store itself.
trait Leg: MetadataStore + Sized {
    fn over(redb: RedbMetadataStore) -> Self;
    fn redb(&self) -> &RedbMetadataStore;
}

impl Leg for RedbMetadataStore {
    fn over(redb: RedbMetadataStore) -> Self {
        redb
    }

    fn redb(&self) -> &RedbMetadataStore {
        self
    }
}

/// redb, returning no value past the ceiling: a read that meets one is refused with the typed
/// error, carrying the rows it would have returned beside it.
struct Refusing(RedbMetadataStore);

impl Leg for Refusing {
    fn over(redb: RedbMetadataStore) -> Self {
        Self(redb)
    }

    fn redb(&self) -> &RedbMetadataStore {
        &self.0
    }
}

/// `rows` and their cursor, or the refusal of the read that met them.
fn refuse_oversized(rows: Vec<(Vec<u8>, Bytes)>, next: Option<Vec<u8>>) -> Result<ScanPage> {
    let (oversized, admissible): (Vec<_>, Vec<_>) = rows
        .into_iter()
        .partition(|(_, value)| value.len() > CEILING);
    if oversized.is_empty() {
        return Ok((admissible, next));
    }
    let oversized = oversized.into_iter().map(|(key, value)| OversizedValue {
        key,
        bytes: value.len(),
    });
    Err(Box::new(ValueCeilingExceeded {
        ceiling: CEILING,
        oversized: oversized.collect(),
        admissible,
        next,
    }))
}

#[async_trait]
impl MetadataStore for Refusing {
    async fn get(&self, key: &[u8]) -> Result<Option<Bytes>> {
        let Some(value) = self.0.get(key).await? else {
            return Ok(None);
        };
        let (mut row, _) = refuse_oversized(vec![(key.to_vec(), value)], None)?;
        Ok(row.pop().map(|(_, value)| value))
    }

    async fn scan(&self, prefix: &[u8]) -> Result<Vec<(Vec<u8>, Bytes)>> {
        refuse_oversized(self.0.scan(prefix).await?, None).map(|(rows, _)| rows)
    }

    async fn scan_page(
        &self,
        prefix: &[u8],
        after: Option<&[u8]>,
        limit: usize,
    ) -> Result<ScanPage> {
        let (rows, next) = self.0.scan_page(prefix, after, limit).await?;
        refuse_oversized(rows, next)
    }

    async fn commit(&self, batch: WriteBatch) -> Result<CommitOutcome> {
        self.0.commit(batch).await
    }
}

/// When a change lands: at the scripted commit, or right after the answer to the next `get` of a
/// key once every change before it has landed.
enum When {
    Now,
    AfterGetOf(Vec<u8>),
}

/// A leg on which one commit, the first that puts `key`, is answered with `answer` while
/// `changes`, made from its batch, land instead of it.
struct Changing<'a, S> {
    leg: &'a S,
    script: Mutex<Option<Script>>,
    later: Mutex<VecDeque<(Vec<u8>, WriteBatch)>>,
}

struct Script {
    key: Vec<u8>,
    answer: Result<CommitOutcome>,
    changes: fn(WriteBatch) -> Vec<(When, WriteBatch)>,
}

impl<'a, S: Leg> Changing<'a, S> {
    fn at_commit(
        leg: &'a S,
        key: Vec<u8>,
        answer: Result<CommitOutcome>,
        changes: fn(WriteBatch) -> Vec<(When, WriteBatch)>,
    ) -> Self {
        Self {
            leg,
            script: Mutex::new(Some(Script {
                key,
                answer,
                changes,
            })),
            later: Mutex::default(),
        }
    }

    /// Everything scripted happened, so the call went through the window the case is about.
    fn assert_spent(&self) {
        assert!(self.script.lock().unwrap().is_none());
        assert!(self.later.lock().unwrap().is_empty());
    }
}

#[async_trait]
impl<S: Leg> MetadataStore for Changing<'_, S> {
    async fn get(&self, key: &[u8]) -> Result<Option<Bytes>> {
        let answer = self.leg.get(key).await;
        let mut later = self.later.lock().unwrap();
        if later.front().is_some_and(|(after, _)| after == key) {
            let (_, change) = later.pop_front().unwrap();
            land(self.leg, change);
        }
        answer
    }

    async fn scan(&self, prefix: &[u8]) -> Result<Vec<(Vec<u8>, Bytes)>> {
        self.leg.scan(prefix).await
    }

    async fn scan_page(
        &self,
        prefix: &[u8],
        after: Option<&[u8]>,
        limit: usize,
    ) -> Result<ScanPage> {
        self.leg.scan_page(prefix, after, limit).await
    }

    async fn commit(&self, batch: WriteBatch) -> Result<CommitOutcome> {
        let script = self
            .script
            .lock()
            .unwrap()
            .take_if(|script| batch.puts.iter().any(|(key, _)| *key == script.key));
        let Some(script) = script else {
            return self.leg.commit(batch).await;
        };
        for (when, change) in (script.changes)(batch) {
            match when {
                When::Now => land(self.leg, change),
                When::AfterGetOf(key) => self.later.lock().unwrap().push_back((key, change)),
            }
        }
        script.answer
    }
}

/// A commit's unknown outcome: the batch may still land.
fn unknown() -> Result<CommitOutcome> {
    Err(Box::new(CommitUnknownResult {
        backend: "scripted",
        code: None,
        detail: "scripted unknown outcome".into(),
        may_still_commit: true,
    }))
}

fn land(leg: &impl Leg, batch: WriteBatch) {
    assert_eq!(
        block_on(leg.redb().commit(batch)).unwrap(),
        CommitOutcome::Committed
    );
}

/// A store holding exactly `rows`.
fn holding<S: Leg>(rows: impl IntoIterator<Item = (Vec<u8>, Bytes)>) -> S {
    let leg = S::over(RedbMetadataStore::in_memory().unwrap());
    let batch = rows
        .into_iter()
        .fold(WriteBatch::new(), |batch, (key, value)| {
            batch.put(key, value)
        });
    land(&leg, batch);
    leg
}

/// Each case as two tests, one per store.
macro_rules! on_both_stores {
    ($($case:ident)*) => {$(
        mod $case {
            #[test]
            fn on_a_store_that_refuses_the_value() {
                let leg: super::Refusing = super::holding([(b"k".to_vec(), super::oversized())]);
                let read = super::block_on(super::MetadataStore::get(&leg, b"k"));
                assert!(read.unwrap_err().is::<super::ValueCeilingExceeded>());
                super::cases::$case::<super::Refusing>();
            }

            #[test]
            fn on_plain_redb() {
                super::cases::$case::<super::RedbMetadataStore>();
            }
        }
    )*};
}

on_both_stores! {
    a_part_commit_passes_over_a_session_oversized_only_at_the_first_read
    an_oversized_slot_under_a_deleted_session_is_the_sessions_answer
    an_oversized_slot_under_an_unchanged_session_is_a_lost_slot
    an_entry_oversized_after_its_batch_landed_is_a_lost_entry
    an_entry_oversized_after_the_session_moved_is_the_sessions_answer
    a_create_without_a_bucket_is_refused_past_an_oversized_ledger
    a_create_stops_on_an_oversized_ledger_and_writes_nothing
}

// ─────────────────────────────── fixtures ───────────────────────────────

const BUCKET: &str = "photos";
const T0: u64 = 1_000_000;

/// Mints one identity, always the same; waits for nothing.
struct Minting;

impl CreateRuntime for Minting {
    fn mint(&mut self) -> (UploadId, SegmentNonce) {
        (upload(), SegmentNonce::new("5a".repeat(16)).unwrap())
    }

    fn jitter(&mut self) -> u64 {
        0
    }

    fn wait(&mut self, _millis: u64) -> impl Future<Output = ()> + Send {
        std::future::ready(())
    }
}

/// Create a session in [`BUCKET`].
fn create(store: &impl MetadataStore) -> std::result::Result<CreateOutcome, CreateError> {
    let profile: Budget = decode(
        br#"{"w_ref":16,"max_part_chunks":1,"max_parts_per_session":1,"max_inflight_parts":1,"max_staged_chunks":1}"#,
    )
    .unwrap();
    let request = CreateRequest {
        bucket: BUCKET,
        parent: 0,
        object: "photos/object",
        content_type: None,
        created_at_millis: T0,
        clock_source: "wall",
    };
    block_on(create_session(store, &profile, &request, &mut Minting))
}

/// The record of [`BUCKET`].
fn bucket() -> (Vec<u8>, Bytes) {
    let record = br#"{"name":"photos","created_at_millis":1}"#;
    (bucket_key(BUCKET), Bytes::from_static(record))
}

/// A store with [`BUCKET`] in it and one upload into it, [`upload`].
fn uploading<S: Leg>() -> S {
    let leg: S = holding([bucket()]);
    let created = create(&leg).unwrap();
    assert!(
        matches!(&created, CreateOutcome::Created { upload_id } if *upload_id == upload()),
        "{created:?}"
    );
    leg
}

fn upload() -> UploadId {
    UploadId::new("01".repeat(16)).unwrap()
}

fn part_number() -> PartNumber {
    PartNumber::new(1).unwrap()
}

/// The upload's session.
fn session() -> Vec<u8> {
    mpu_key(&upload())
}

/// The slot of the one attempt a case makes.
fn slot() -> Vec<u8> {
    slot_key(&upload(), SlotIndex::new(0).unwrap())
}

/// The owned entry of the attempt's one chunk.
fn entry() -> Vec<u8> {
    sidx_key(&upload(), part_number(), 1)
}

/// The part it uploads.
fn part() -> Vec<u8> {
    part_key(&upload(), part_number())
}

/// A clock that stands still, a timer that never fires, and chunks 1, 2 and so on.
struct Staging(ChunkId);

impl StageClock for Staging {
    fn now_millis(&self) -> u64 {
        T0
    }
}

impl StageRuntime for Staging {
    fn next_chunk_id(&mut self) -> ChunkId {
        self.0 += 1;
        self.0
    }

    fn wait(&self, _millis: u64) -> impl Future<Output = ()> + Send {
        std::future::pending()
    }
}

/// D servers that accept every fragment.
struct Fleet;

#[async_trait]
impl ChunkStore for Fleet {
    async fn put_fragment(&self, _: FragmentId, _: Bytes, _: Option<u64>) -> Result<()> {
        Err("a staged write must address a D server".into())
    }

    async fn get_fragment(&self, _: FragmentId) -> Result<Option<Bytes>> {
        Ok(None)
    }

    async fn list_fragments(&self) -> Result<Vec<FragmentId>> {
        Ok(Vec::new())
    }

    async fn delete_fragment(&self, _: FragmentId) -> Result<()> {
        Ok(())
    }

    async fn health(&self) -> Result<Health> {
        Ok(Health::Healthy)
    }
}

#[async_trait]
impl PlacementChunkStore for Fleet {
    async fn put_fragment_at(&self, _: u64, _: FragmentId, _: Bytes, _: Option<u64>) -> Result<()> {
        Ok(())
    }
}

/// `run` over the request for the one attempt a case makes, at a part of one chunk.
fn attempting<T>(run: impl FnOnce(&StageRequest<'_>) -> T) -> T {
    let mut topology = Topology::default();
    topology.register(0, "d0".to_owned());
    run(&StageRequest {
        upload_id: &upload(),
        part_number: part_number(),
        attempt_id: &AttemptId::new("02".repeat(16)).unwrap(),
        max_inflight_parts: 1,
        lease_ttl_millis: 10_000,
        chunk_size: 64,
        scheme: EcScheme::None,
        topology: &topology,
        write_window_millis: 3_000,
        max_part_chunks: 1,
        body_idle_millis: 1_000_000,
    })
}

fn body() -> impl futures_util::Stream<Item = Result<Bytes>> + Unpin {
    futures_util::stream::iter([Ok::<_, BoxError>(Bytes::from_static(b"part one"))])
}

fn stage(store: &impl MetadataStore) -> std::result::Result<StageOutcome, Box<StageError>> {
    attempting(|request| {
        let mut runtime = Staging(0);
        block_on(stage_part(store, &Fleet, &mut runtime, request, body())).map_err(Box::new)
    })
}

/// How staging ended, short of a staged part.
#[derive(Debug)]
enum Ended {
    Refused(Refusal),
    /// With nothing in doubt.
    Stopped(Stop),
}

fn stopped(err: StageError) -> Ended {
    match err {
        StageError::Stopped { cause, .. } => Ended::Stopped(cause),
        StageError::InDoubt(doubt) => panic!("nothing should be in doubt: {doubt:?}"),
    }
}

/// Stage the part, whose intent's outcome is unknown while `changes` land instead of it.
fn after_an_unknown_intent<S: Leg>(changes: fn(WriteBatch) -> Vec<(When, WriteBatch)>) -> Ended {
    let leg: S = uploading();
    let store = Changing::at_commit(&leg, entry(), unknown(), changes);
    let answer = stage(&store);
    store.assert_spent();
    match answer {
        Ok(StageOutcome::Refused(refusal)) => Ended::Refused(refusal),
        Ok(staged) => panic!("the intent did not land: {staged:?}"),
        Err(err) => stopped(*err),
    }
}

/// Stage the part, then renew its leases; the renewal's outcome is unknown while `changes` land
/// instead of it.
fn after_an_unknown_renewal<S: Leg>(changes: fn(WriteBatch) -> Vec<(When, WriteBatch)>) -> Ended {
    let leg: S = uploading();
    let StageOutcome::Staged(mut staged) = stage(&leg).unwrap() else {
        panic!("the part stages on an undamaged store");
    };
    let store = Changing::at_commit(&leg, slot(), unknown(), changes);
    let answer = block_on(staged.renew(&store, &Staging(0), 1_000));
    store.assert_spent();
    match answer {
        Ok(RenewOutcome::Refused(refusal)) => Ended::Refused(refusal),
        Ok(covered) => panic!("the renewal did not land: {covered:?}"),
        Err(err) => stopped(err),
    }
}

// ─────────────────────────────── the cases ───────────────────────────────

mod cases {
    use super::*;

    /// (a) The commit lost, and the session is oversized only at the first read that follows. That
    /// read decides nothing, so the part commits once the later reads explain no conflict.
    pub fn a_part_commit_passes_over_a_session_oversized_only_at_the_first_read<S: Leg>() {
        let leg: S = uploading();
        let store = Changing::at_commit(&leg, part(), Ok(CommitOutcome::Conflict), |lost| {
            // The bytes the commit required, which repair the session.
            let open = lost.preconditions.iter().find_map(|required| {
                (required.key == session()).then(|| required.expected.clone().unwrap())
            });
            vec![
                (When::Now, WriteBatch::new().put(session(), oversized())),
                (
                    When::AfterGetOf(session()),
                    WriteBatch::new().put(session(), open.expect("the session is required")),
                ),
            ]
        });
        let outcome = attempting(|request| {
            let mut runtime = Staging(0);
            block_on(upload_part(&store, &Fleet, &mut runtime, request, body())).map_err(Box::new)
        });
        store.assert_spent();
        assert!(
            matches!(outcome, Ok(UploadPartOutcome::Committed { .. })),
            "{outcome:?}"
        );
    }

    /// (b) The batch did not land: the slot is not what it put, and none can land now that the
    /// session it required is gone. So the session's answer stands, and nothing is in doubt.
    pub fn an_oversized_slot_under_a_deleted_session_is_the_sessions_answer<S: Leg>() {
        for after in [after_an_unknown_intent::<S>, after_an_unknown_renewal::<S>] {
            let ended = after(|_| {
                let change = WriteBatch::new().put(slot(), oversized()).delete(session());
                vec![(When::Now, change)]
            });
            assert!(
                matches!(ended, Ended::Refused(Refusal::NoSuchUpload)),
                "{ended:?}"
            );
        }
    }

    /// (b) With the session unchanged the attempt has lost its slot, and that alone settles the
    /// batch: it required the slot's bytes.
    pub fn an_oversized_slot_under_an_unchanged_session_is_a_lost_slot<S: Leg>() {
        for after in [after_an_unknown_intent::<S>, after_an_unknown_renewal::<S>] {
            let ended = after(|_| vec![(When::Now, WriteBatch::new().put(slot(), oversized()))]);
            assert!(
                matches!(&ended, Ended::Stopped(Stop::SlotLost { key }) if key.as_bytes() == slot()),
                "{ended:?}"
            );
        }
    }

    /// (c) The intent lands after the first read of its entry, so the slot shows it, and the entry
    /// is oversized when it is read again.
    pub fn an_entry_oversized_after_its_batch_landed_is_a_lost_entry<S: Leg>() {
        let ended = after_an_unknown_intent::<S>(|intent| {
            vec![
                (When::AfterGetOf(entry()), intent),
                (
                    When::AfterGetOf(slot()),
                    WriteBatch::new().put(entry(), oversized()),
                ),
            ]
        });
        assert!(
            matches!(&ended, Ended::Stopped(Stop::EntryLost { key }) if key.as_bytes() == entry()),
            "{ended:?}"
        );
    }

    /// (c) The intent did not land and the session is gone. The entry, read once more after that,
    /// is oversized: not what the intent put, so the session's answer stands.
    pub fn an_entry_oversized_after_the_session_moved_is_the_sessions_answer<S: Leg>() {
        let ended = after_an_unknown_intent::<S>(|_| {
            vec![
                (When::Now, WriteBatch::new().delete(session())),
                (
                    When::AfterGetOf(slot()),
                    WriteBatch::new().put(entry(), oversized()),
                ),
            ]
        });
        assert!(
            matches!(ended, Ended::Refused(Refusal::NoSuchUpload)),
            "{ended:?}"
        );
    }

    /// The create left the oversized ledger as it was, and no session beside it.
    fn assert_nothing_written(leg: &impl Leg) {
        for prefix in [&b"mpu:"[..], b"seggrp:"] {
            assert_eq!(block_on(leg.redb().scan(prefix)).unwrap(), []);
        }
        land(leg, WriteBatch::new().require(MPUCTL_KEY, oversized()));
    }

    /// (d) The bucket is judged before the ledger, so a create without one says so.
    pub fn a_create_without_a_bucket_is_refused_past_an_oversized_ledger<S: Leg>() {
        let leg: S = holding([(MPUCTL_KEY.to_vec(), oversized())]);
        let outcome = create(&leg);
        assert!(
            matches!(outcome, Ok(CreateOutcome::Refused(Refusal::NoSuchBucket))),
            "{outcome:?}"
        );
        assert_nothing_written(&leg);
    }

    /// (d) With the bucket there, the create stops on the ledger as on any torn one.
    pub fn a_create_stops_on_an_oversized_ledger_and_writes_nothing<S: Leg>() {
        let leg: S = holding([bucket(), (MPUCTL_KEY.to_vec(), oversized())]);
        let outcome = create(&leg);
        assert!(
            matches!(
                outcome,
                Err(CreateError::Ledger(RecordError::MalformedRecordValue {
                    namespace: "mpuctl",
                    ..
                }))
            ),
            "{outcome:?}"
        );
        assert_nothing_written(&leg);
    }
}
