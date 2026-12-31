//! Issue #1181 — a grace mark nobody can read holds back its own fragment, and nothing else.
//!
//! A large object is deleted or replaced through one `retire:bytes:` obligation, whose drain writes
//! an `orphan:` mark at every position the object held. One of those positions already holds a mark
//! that does not decode, or one past the value ceiling, which the store refuses to return
//! ([`Damage`]). No writer may replace such a mark (ADR-0045 decision 3).
//!
//! Everything goes through the production writers (`metadata::unlink`, `write::commit_overwrite`, a
//! multipart Complete) and [`reconcile_step`], with the contexts the deployed loop passes, over
//! in-memory redb, which refuses to return a value past the ceiling. The orphan-identity marker is
//! the production cleanup's own. The damage, and what an operator later does about it, are the only
//! rows a test writes by itself.
//!
//! * **(a)** The drain finishes the obligation all the same, in as many passes as the object's size
//!   takes and at most three more. Every other fragment is kept to one millisecond before the end
//!   of its grace, and gone after it.
//! * **(b)** Under `ExpiredPendingPolicy::Reclaim` an unrelated expired lease's fragments wait
//!   while the obligation is owed, and are reclaimed by the first pass that finds it gone.
//! * **(c)** The damaged mark stays byte for byte as it was and its fragment is kept, however long
//!   that lasts, and every GC pass names the mark.
//! * **(d)** Once the operator clears the mark, or puts an old one in its place, the fragment is
//!   kept for a whole grace counted from the drain, and is then reclaimed. The store is left with
//!   the rows the same calls leave where no mark was damaged.
//!
//! `a_` and `d_` drive that over every removal, and over every moment the operator may act at: just
//! before the step that reaches the position lands, straight after it, after the drain, long after.
//!
//! **The record of what is owed can be damaged too.** Where it cannot mark a position the drain
//! leaves a settlement record there (`vacated:<server>:<chunk>:<index>`). `e_` drives the drain
//! over a position whose record cannot be read: damaged before the drain, as one an earlier move
//! left may be, or as the step that reaches the position lands, or between that step and a later one
//! that reads the position again. Then (a) to (c) hold as above. The damaged record is never written
//! over, and holds the fragment until the operator clears it, as the mark does. (d) holds from when
//! both are dealt with, in either order.
//!
//! What this does **not** say: that the grace outlives any damage. A record damaged after the last
//! step that reads its position took what it said with it. It still holds the fragment, and the
//! operator has to repair it rather than clear it (`f_`). Where both of a position's records are
//! damaged before the drain could write either, the obligation is held, and named, until one of them
//! is dealt with (`g_`). And where no record stands GC takes a mark at its word, so one whose grace
//! is over, or a `reclaiming` one (`i_`), ends the wait at once: an operator who puts such a mark
//! there and clears the drain's damaged record, both before the step that reads the position again,
//! has left nothing that says a grace is owed.

#![forbid(unsafe_code)]

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Debug;
use std::future::Future;
use std::sync::{Arc, Mutex, Once};

use async_trait::async_trait;
use bytes::Bytes;
use tracing::field::{Field, Visit};
use tracing::instrument::WithSubscriber;
use tracing_subscriber::layer::Context;
use tracing_subscriber::prelude::*;
use wyrd_coordination_mem::MemCoordination;
use wyrd_core::metadata::{
    self as md, encode_orphan_mark, orphan_key, ChunkMap, ChunkRef, EcScheme, InodeId, InodeRecord,
    OrphanMark, PendingEntry, SegmentNonce, SegmentRecord,
};
use wyrd_core::multipart::complete::{
    complete_upload, CompleteRequest, NamedParts, PublishRequest,
};
use wyrd_core::multipart::create::{create_session, CreateRequest, CreateRuntime};
use wyrd_core::multipart::{
    decode_part_record, part_key, psum_key, Budget, CompleteOutcome, CreateOutcome, Digest,
    PartNumber, PartSummary, UploadId, WALL_CLOCK_SOURCE,
};
use wyrd_core::placement::Topology;
use wyrd_core::write::{commit_create, commit_overwrite, intent, plan_write, release, WritePlan};
use wyrd_custodian::gc::W_WRITE_MILLIS;
use wyrd_custodian::orphan_identity::MARKER_KEY;
use wyrd_custodian::{
    reconcile_step, Custodian, ExpiredPendingPolicy, FencedZone, GcContext, ReaperContext,
    ReaperPolicy, Reconciled, ReconstructionContext,
};
use wyrd_metadata_redb::RedbMetadataStore;
use wyrd_testkit::{Clock, ManualClock};
use wyrd_traits::{
    ChunkId, ChunkStore, CommitOutcome, DServerId, FragmentId, Health, MetadataStore,
    PlacementChunkStore, Result as StoreResult, ScanPage, ValueCeilingExceeded, WriteBatch,
};

/// The value ceiling, spelled out so that a change to the shipped constant fails here.
const CEILING: usize = 100_000;
const _: () = assert!(CEILING == wyrd_traits::MAX_VALUE_BYTES);

/// Where every world's clock starts.
const T0: u64 = 10_000_000;
/// The orphan grace every GC pass here honours.
const GRACE: u64 = 60_000;
/// How long a write's `pending:` lease runs from its intent.
const LEASE: u64 = 30_000;
/// The most operations and bytes one batch may carry, and the most marks and settlement records one
/// step of the drain may read, stated here.
const BATCH_OPS: usize = 500;
const BATCH_BYTES: usize = 5_000_000;
const STEP_READS: usize = 233;

const BUCKET: &str = "photos";
const BUCKET_MARKER: &[u8] = br#"{"name":"photos","created_at_millis":1}"#;
const ROOT: InodeId = 0;
/// The object every world removes, and the inode it is under.
const OBJECT: &str = "photos/large";
const INODE: InodeId = 7;
/// Two data fragments and one parity: three positions a chunk, on servers 0, 1 and 2.
const RS21: EcScheme = EcScheme::ReedSolomon { k: 2, m: 1 };
const CHUNK_BYTES: usize = 12;

type Row = (Vec<u8>, Bytes);
type Position = (DServerId, FragmentId);
/// An audit event, its fields by name.
type Event = BTreeMap<String, String>;

fn text(key: &[u8]) -> String {
    String::from_utf8_lossy(key).into_owned()
}

/// A position's two settlement records, spelled out: a persisted format.
fn records((dserver, frag): Position) -> [Vec<u8>; 2] {
    let own = format!("vacated:{dserver}:{}:{}", frag.chunk, frag.index);
    let spare = format!("{own}:spare");
    [own.into_bytes(), spare.into_bytes()]
}

fn mark_of((dserver, frag): Position) -> Vec<u8> {
    orphan_key(dserver, frag)
}

fn positions(chunks: &[ChunkRef]) -> Vec<Position> {
    let of = |chunk: &ChunkRef| {
        let id = chunk.id;
        let at = |(index, dserver)| (dserver, FragmentId { chunk: id, index });
        chunk.fragments().map(at).collect::<Vec<_>>()
    };
    chunks.iter().flat_map(of).collect()
}

/// Why nobody can read a value.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Damage {
    /// It does not decode.
    Undecodable,
    /// It is past the value ceiling: the store refuses to return it.
    Refused,
}

const DAMAGES: [Damage; 2] = [Damage::Undecodable, Damage::Refused];

impl Damage {
    fn value(self) -> Bytes {
        match self {
            Self::Undecodable => Bytes::from_static(b"not a mark"),
            Self::Refused => Bytes::from(vec![b'x'; CEILING + 1]),
        }
    }
}

/// What the operator makes of the mark nobody can read.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Repair {
    Clears,
    /// Puts a mark whose grace ran out long ago in its place.
    PutsAnOldOne,
    /// Puts a `reclaiming` one there, as old: GC's own decision, which GC finishes with no look at
    /// its age.
    PutsAReclaimingOne,
}

const REPAIRS: [Repair; 3] = [
    Repair::Clears,
    Repair::PutsAnOldOne,
    Repair::PutsAReclaimingOne,
];

impl Repair {
    fn of(self, position: Position) -> WriteBatch {
        let old = OrphanMark::legacy(1);
        let mark = match self {
            Self::Clears => return WriteBatch::new().delete(mark_of(position)),
            Self::PutsAnOldOne => old,
            Self::PutsAReclaimingOne => old.into_reclaiming(),
        };
        WriteBatch::new().put(mark_of(position), encode_orphan_mark(&mark))
    }
}

// ─────────────────────────────── the store ───────────────────────────────

/// In-memory redb, which refuses to return a value past the ceiling. This wrapper lands the
/// operator's own writes just before, or straight after, the first commit that leaves a mark or a
/// settlement record at one position, and measures every step of the drain.
struct Store {
    redb: RedbMetadataStore,
    /// The keys of that position's mark and records.
    at: Mutex<Vec<Vec<u8>>>,
    before: Mutex<Option<WriteBatch>>,
    after: Mutex<Option<WriteBatch>>,
    /// Marks and settlement records read since the drain's last step.
    reads: Mutex<usize>,
    /// Each step of the drain: the marks and records it read, its operations and its bytes.
    steps: Mutex<Vec<(usize, usize, usize)>>,
}

impl Store {
    async fn land(&self, batch: WriteBatch) {
        let landed = self.redb.commit(batch).await.unwrap();
        assert_eq!(landed, CommitOutcome::Committed);
    }

    /// Land `before` just before the step that reaches `position` does, and `after` straight after.
    fn meanwhile(&self, position: Position, before: Option<WriteBatch>, after: Option<WriteBatch>) {
        let mark = [mark_of(position)];
        *self.at.lock().unwrap() = mark.into_iter().chain(records(position)).collect();
        *self.before.lock().unwrap() = before;
        *self.after.lock().unwrap() = after;
    }

    async fn plant(&self, rows: Vec<Row>) {
        let mut batch = WriteBatch::new();
        batch.puts.extend(rows);
        self.land(batch).await;
    }

    async fn value(&self, key: &[u8]) -> Option<Bytes> {
        self.redb.get(key).await.unwrap()
    }

    /// Whether `key` holds exactly `value`, asked by a commit that requires it and writes nothing:
    /// redb compares a value it would refuse to return.
    async fn holds(&self, key: Vec<u8>, value: Bytes) -> bool {
        let required = WriteBatch::new().require(key, value);
        self.redb.commit(required).await.unwrap() == CommitOutcome::Committed
    }

    /// The step never deletes a segment's record in the commit that leaves what one of the
    /// positions it names is owed: that is a step's of its own, after it.
    async fn assert_marks_before_deletes(&self, step: &WriteBatch) {
        for key in step.deletes.iter().filter(|key| key.starts_with(b"seg:")) {
            let record = self.value(key).await.expect("the segment's record");
            let record: SegmentRecord = md::decode(&record).unwrap();
            let named = positions(record.chunks()).into_iter();
            let named: BTreeSet<_> = named
                .flat_map(|at| [vec![mark_of(at)], records(at).into()].concat())
                .collect();
            let left = step.puts.iter().filter(|(put, _)| named.contains(put));
            assert_eq!(left.count(), 0, "{} goes with its marks", text(key));
        }
    }

    /// Every key under `prefix`, a refused value's too.
    async fn keys(&self, prefix: &[u8]) -> BTreeSet<Vec<u8>> {
        let refused = match self.redb.scan(prefix).await {
            Ok(rows) => return rows.into_iter().map(|(key, _)| key).collect(),
            Err(refused) => refused,
        };
        let refused = refused.downcast::<ValueCeilingExceeded>().unwrap();
        let read = refused.admissible.into_iter().map(|(key, _)| key);
        read.chain(refused.oversized.into_iter().map(|row| row.key))
            .collect()
    }
}

fn weigh(batch: &WriteBatch) -> (usize, usize) {
    let preconditions = batch.preconditions.iter();
    let expected = |value: &Option<Bytes>| value.as_ref().map_or(0, Bytes::len);
    let required: usize = preconditions
        .map(|pin| pin.key.len() + expected(&pin.expected))
        .sum();
    let put: usize = batch.puts.iter().map(|(k, v)| k.len() + v.len()).sum();
    let deleted: usize = batch.deletes.iter().map(Vec::len).sum();
    let ops = batch.preconditions.len() + batch.puts.len() + batch.deletes.len();
    (ops, required + put + deleted)
}

#[async_trait]
impl MetadataStore for Store {
    async fn get(&self, key: &[u8]) -> StoreResult<Option<Bytes>> {
        if key.starts_with(b"orphan:") || key.starts_with(b"vacated:") {
            *self.reads.lock().unwrap() += 1;
        }
        self.redb.get(key).await
    }

    async fn get_many(&self, keys: &[&[u8]]) -> StoreResult<Vec<Option<Bytes>>> {
        wyrd_testkit::test_double_get_many(self, keys).await
    }

    async fn scan(&self, prefix: &[u8]) -> StoreResult<Vec<Row>> {
        self.redb.scan(prefix).await
    }

    async fn scan_page(
        &self,
        prefix: &[u8],
        after: Option<&[u8]>,
        limit: usize,
    ) -> StoreResult<ScanPage> {
        self.redb.scan_page(prefix, after, limit).await
    }

    async fn commit(&self, batch: WriteBatch) -> StoreResult<CommitOutcome> {
        let steps = |key: &[u8]| key.starts_with(b"retire:bytes:");
        if batch.preconditions.iter().any(|pin| steps(&pin.key)) {
            let read = std::mem::take(&mut *self.reads.lock().unwrap());
            self.assert_marks_before_deletes(&batch).await;
            let (ops, bytes) = weigh(&batch);
            self.steps.lock().unwrap().push((read, ops, bytes));
        }
        let at = self.at.lock().unwrap().clone();
        let reaches = batch.puts.iter().any(|(key, _)| at.contains(key));
        if reaches {
            let before = self.before.lock().unwrap().take();
            self.land(before.unwrap_or_default()).await;
        }
        let answer = self.redb.commit(batch).await?;
        if reaches && answer == CommitOutcome::Committed {
            let after = self.after.lock().unwrap().take();
            self.land(after.unwrap_or_default()).await;
        }
        Ok(answer)
    }
}

// ─────────────────────────────── the D servers ───────────────────────────────

/// In-process D servers: the write path puts each fragment at the server its placement names, and a
/// pass lists and deletes through each server's own view ([`Server`]).
#[derive(Clone, Default)]
struct Fleet(Arc<Mutex<BTreeSet<Position>>>);

impl Fleet {
    fn holds(&self, position: Position) -> bool {
        self.0.lock().unwrap().contains(&position)
    }

    fn store(&self, positions: &[Position]) {
        self.0.lock().unwrap().extend(positions);
    }
}

struct Server(DServerId, Fleet);

#[async_trait]
impl ChunkStore for Server {
    async fn put_fragment(&self, id: FragmentId, _: Bytes, _: Option<u64>) -> StoreResult<()> {
        self.1.store(&[(self.0, id)]);
        Ok(())
    }

    async fn get_fragment(&self, id: FragmentId) -> StoreResult<Option<Bytes>> {
        Ok(self.1.holds((self.0, id)).then(Bytes::new))
    }

    async fn list_fragments(&self) -> StoreResult<Vec<FragmentId>> {
        let held = self.1 .0.lock().unwrap();
        let here = held.iter().filter(|(dserver, _)| *dserver == self.0);
        Ok(here.map(|&(_, frag)| frag).collect())
    }

    async fn delete_fragment(&self, id: FragmentId) -> StoreResult<()> {
        self.1 .0.lock().unwrap().remove(&(self.0, id));
        Ok(())
    }

    async fn health(&self) -> StoreResult<Health> {
        Ok(Health::Healthy)
    }
}

#[async_trait]
impl ChunkStore for Fleet {
    async fn put_fragment(&self, _: FragmentId, _: Bytes, _: Option<u64>) -> StoreResult<()> {
        Err("a write must address a D server".into())
    }

    async fn get_fragment(&self, _: FragmentId) -> StoreResult<Option<Bytes>> {
        Err("a read must address a D server".into())
    }

    async fn list_fragments(&self) -> StoreResult<Vec<FragmentId>> {
        Err("a listing must address a D server".into())
    }

    async fn delete_fragment(&self, _: FragmentId) -> StoreResult<()> {
        Err("a delete must address a D server".into())
    }

    async fn health(&self) -> StoreResult<Health> {
        Ok(Health::Healthy)
    }
}

#[async_trait]
impl PlacementChunkStore for Fleet {
    async fn get_fragment_at(&self, at: DServerId, id: FragmentId) -> StoreResult<Option<Bytes>> {
        Server(at, self.clone()).get_fragment(id).await
    }

    async fn put_fragment_at(
        &self,
        at: DServerId,
        id: FragmentId,
        _: Bytes,
        _: Option<u64>,
    ) -> StoreResult<()> {
        self.store(&[(at, id)]);
        Ok(())
    }
}

// ─────────────────────────────── the audit seam ───────────────────────────────

#[derive(Clone, Default)]
struct Audit(Arc<Mutex<Vec<Event>>>);

struct Fields(Event);

impl Visit for Fields {
    fn record_str(&mut self, field: &Field, value: &str) {
        self.0.insert(field.name().to_owned(), value.to_owned());
    }

    fn record_debug(&mut self, field: &Field, value: &dyn Debug) {
        self.0.insert(field.name().to_owned(), format!("{value:?}"));
    }
}

impl<S: tracing::Subscriber> tracing_subscriber::Layer<S> for Audit {
    fn on_event(&self, event: &tracing::Event<'_>, _: Context<'_, S>) {
        let mut fields = Fields(BTreeMap::new());
        event.record(&mut fields);
        self.0.lock().unwrap().push(fields.0);
    }
}

/// What `call` answers, and every event it emitted.
async fn audited<T>(call: impl Future<Output = T>) -> (T, Vec<Event>) {
    // An enabled default for the whole process, so no callsite is first met with none and disabled
    // for every later test.
    static ENABLED: Once = Once::new();
    ENABLED.call_once(|| {
        let _ = tracing::subscriber::set_global_default(tracing_subscriber::registry());
    });
    let audit = Audit::default();
    let seam = tracing_subscriber::registry().with(audit.clone());
    let answer = call.with_subscriber(seam).await;
    let events = std::mem::take(&mut *audit.0.lock().unwrap());
    (answer, events)
}

/// Whether one of `events` names `key` to the operator.
fn names(events: &[Event], key: &[u8]) -> bool {
    let key = text(key);
    let warns = |event: &&Event| event.contains_key("action") && event.contains_key("fault");
    let mut warned = events.iter().filter(warns);
    warned.any(|event| event.values().any(|value| *value == key))
}

// ─────────────────────────────── the world ───────────────────────────────

/// How the object goes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Removal {
    Deleted,
    Overwritten,
    /// A multipart Complete publishes another in its place.
    Replaced,
}

const REMOVALS: [Removal; 3] = [Removal::Deleted, Removal::Overwritten, Removal::Replaced];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Shape {
    Flat,
    Segmented,
}

const SHAPES: [Shape; 2] = [Shape::Flat, Shape::Segmented];

struct Fixed(Option<(UploadId, SegmentNonce)>);

impl CreateRuntime for Fixed {
    fn mint(&mut self) -> (UploadId, SegmentNonce) {
        self.0.take().expect("one identity per create")
    }

    fn jitter(&mut self) -> u64 {
        0
    }

    fn wait(&mut self, _millis: u64) -> impl Future<Output = ()> + Send {
        std::future::ready(())
    }
}

fn profile() -> Budget {
    let json = "{\"w_ref\":16,\"max_part_chunks\":1,\"max_parts_per_session\":1,\
                \"max_inflight_parts\":1,\"max_staged_chunks\":1}";
    md::decode(json.as_bytes()).expect("a legal profile")
}

/// One store, one fleet and one clock, holding one large object, its removal still to come.
struct World {
    store: Store,
    fleet: Fleet,
    clock: ManualClock,
    /// Every position the object holds, in the order the drain reaches them.
    owed: Vec<Position>,
    /// Where its second segment's positions begin, for a segmented one.
    second_segment: usize,
    /// What the object's replacement holds, once it has one.
    kept: Vec<Position>,
    /// The damaged rows the operator has not dealt with yet, as they were damaged. Every GC pass
    /// has to name each of them and leave it byte for byte.
    damaged: Mutex<BTreeMap<Vec<u8>, Bytes>>,
}

impl World {
    async fn holding(shape: Shape) -> Self {
        let store = Store {
            redb: RedbMetadataStore::in_memory().unwrap(),
            at: Mutex::default(),
            before: Mutex::new(None),
            after: Mutex::new(None),
            reads: Mutex::new(0),
            steps: Mutex::new(Vec::new()),
        };
        let bucket = (md::bucket_key(BUCKET), Bytes::from_static(BUCKET_MARKER));
        store.plant(vec![bucket]).await;
        let mut world = Self {
            store,
            fleet: Fleet::default(),
            clock: ManualClock::new(T0),
            owed: Vec::new(),
            second_segment: 0,
            kept: Vec::new(),
            damaged: Mutex::default(),
        };
        match shape {
            // 170 chunks: 510 marks, more than one batch holds.
            Shape::Flat => {
                let plan = world.plan(1_000, 170).await;
                let (redb, now) = (&world.store.redb, world.now());
                let landed = commit_create(redb, None, ROOT, OBJECT, INODE, &plan, now).await;
                assert_eq!(landed.unwrap(), CommitOutcome::Committed);
                release(redb, &plan).await.unwrap();
                world.owed = positions(&plan.chunk_refs());
            }
            Shape::Segmented => {
                let parts = [(1, 10_000, 130), (2, 20_000, 130)];
                world.publish(1, &parts).await;
                let ChunkMap::Segmented(map) = world.inode().await.chunk_map else {
                    panic!("a segmented root");
                };
                let group = md::seg_range_prefix(map.group());
                let rows = world.store.redb.scan(&group).await.unwrap();
                assert_eq!(rows.len(), 2, "segments");
                for (index, (_, record)) in rows.iter().enumerate() {
                    let record: SegmentRecord = md::decode(record).unwrap();
                    if index == 1 {
                        world.second_segment = world.owed.len();
                    }
                    world.owed.extend(positions(record.chunks()));
                }
            }
        }
        world.assert_kept(&world.owed);
        world
    }

    fn now(&self) -> u64 {
        self.clock.now_millis()
    }

    /// `count` chunks of a new object from id `first`, leased and written as the write path does
    /// it.
    async fn plan(&self, first: ChunkId, count: usize) -> WritePlan {
        let data = vec![7; count * CHUNK_BYTES];
        let mut next = first;
        let mut plan = plan_write(&data, CHUNK_BYTES, RS21, || {
            next += 1;
            next - 1
        })
        .unwrap();
        plan.object_meta.modified = Some(self.now());
        let expiry = self.now() + LEASE;
        intent(&self.store.redb, &plan, expiry).await.unwrap();
        let written = wyrd_core::write::write_fragments(&self.fleet, &plan).await;
        written.unwrap();
        plan
    }

    /// Upload `n` of the object, of `parts`: each a part number, its first chunk's id and how many
    /// chunks it has. Published by a production Complete.
    async fn publish(&self, n: u64, parts: &[(u32, ChunkId, u64)]) -> Vec<Position> {
        let request = CreateRequest {
            bucket: BUCKET,
            parent: ROOT,
            object: OBJECT,
            content_type: None,
            created_at_millis: 1_000,
            clock_source: WALL_CLOCK_SOURCE,
        };
        let id = UploadId::new(format!("{n:032x}")).unwrap();
        let nonce = SegmentNonce::new(format!("{:032x}", 0x5e60_0000 + n)).unwrap();
        let mut runtime = Fixed(Some((id.clone(), nonce)));
        let created = create_session(&self.store.redb, &profile(), &request, &mut runtime).await;
        assert!(matches!(created, Ok(CreateOutcome::Created { .. })));

        let digest = Digest::from_bytes([0x5d; 32]);
        let number = |n| PartNumber::new(n).unwrap();
        let (mut rows, mut written) = (Vec::new(), Vec::new());
        for &(n, first, count) in parts {
            let chunk = |i| ChunkRef {
                id: first + ChunkId::from(i),
                scheme: RS21,
                len: 64,
                placement: vec![0, 1, 2],
            };
            let chunks: Vec<ChunkRef> = (0..count).map(chunk).collect();
            let record = format!(
                "{{\"chunks\":{},\"len\":{},\"digest\":\"{digest}\",\
                 \"committed_at_millis\":1500,\"session_epoch\":0}}",
                text(&md::encode(&chunks)),
                count * 64
            );
            decode_part_record(record.as_bytes()).expect("a canonical part");
            let summary = PartSummary {
                chunks: count as u32,
                len: count * 64,
                digest,
                committed_at_millis: 1_500,
            };
            rows.push((part_key(&id, number(n)), Bytes::from(record)));
            rows.push((psum_key(&id, number(n)), md::encode(&summary)));
            written.extend(positions(&chunks));
        }
        self.fleet.store(&written);
        self.store.plant(rows).await;

        let named = NamedParts::new(parts.iter().map(|p| (number(p.0), digest)).collect());
        let request = CompleteRequest {
            bucket: BUCKET,
            parent: ROOT,
            object: OBJECT,
            parts: &named.unwrap(),
            fenced_at_millis: 2_000,
            clock_source: WALL_CLOCK_SOURCE,
        };
        let publish = PublishRequest { fresh_inode: INODE };
        let outcome = complete_upload(&self.store, &id, &request, &publish, || 3_000).await;
        assert!(
            matches!(outcome, Ok(CompleteOutcome::Published(_))),
            "{outcome:?}"
        );
        written
    }

    async fn inode(&self) -> InodeRecord {
        let stored = self.store.value(&md::inode_key(INODE)).await;
        md::decode(&stored.expect("the object")).unwrap()
    }

    /// One fenced reconstruction pass as the deployed loop runs it, with the reaper: the drain, and
    /// after it the orphan-identity cleanup.
    async fn pass(&self) -> Reconciled {
        let (zone, custodian) = elect().await;
        let servers = [0, 1, 2].map(|id| Server(id, self.fleet.clone()));
        let fleet = [0, 1, 2].map(|id| (id as DServerId, &servers[id] as &dyn ChunkStore));
        let topology = Topology::default();
        let mut policy = ReaperPolicy::default();
        policy.profile = profile();
        let ctx = ReconstructionContext {
            meta: &self.store,
            fleet: &fleet,
            topology: &topology,
            unreachable: &[],
            clock: &self.clock,
            staged_write_window_millis: W_WRITE_MILLIS,
            operator_fleet_size: fleet.len(),
            tombstone: policy.tombstone(),
        };
        let reaper = ReaperContext {
            meta: &self.store,
            clock: &self.clock,
            clock_source: WALL_CLOCK_SOURCE,
            policy: &policy,
        };
        let now = self.now();
        let (ctx, reaper) = (Some(&ctx), Some(&reaper));
        reconcile_step(&zone, &custodian, None, None, ctx, None, reaper, now)
            .await
            .expect("the pass never fails")
    }

    /// Passes until no obligation is left: a pass takes one step of each, so at most as many as the
    /// steps an object of this size takes, and `more`. While it is owed, a GC pass after each keeps
    /// `waiting`.
    async fn drain_within(&self, more: usize, waiting: &[Position]) {
        self.store.steps.lock().unwrap().clear();
        *self.store.reads.lock().unwrap() = 0;
        let mut left = self.owed.len().div_ceil(STEP_READS) + more;
        while self.obligations().await > 0 {
            assert!(left > 0, "the obligation is still owed");
            left -= 1;
            assert_ne!(self.pass().await, Reconciled::Blocked, "it is held");
            if self.obligations().await > 0 {
                self.gc().await;
                self.assert_kept(waiting);
                *self.store.reads.lock().unwrap() = 0;
            }
        }
        for meanwhile in [&self.store.before, &self.store.after] {
            let landed = meanwhile.lock().unwrap().is_none();
            assert!(landed, "no step of the drain reached the position");
        }
        for &(reads, ops, bytes) in self.store.steps.lock().unwrap().iter() {
            let step = format!("a step of {reads} reads, {ops} operations and {bytes} bytes");
            assert!(reads <= STEP_READS, "{step}");
            assert!(ops <= BATCH_OPS && bytes <= BATCH_BYTES, "{step}");
        }
    }

    /// The drain as it goes past one damaged position: with at most three passes more than the
    /// object's marks alone take.
    async fn drain(&self, waiting: &[Position]) {
        self.drain_within(3, waiting).await;
    }

    /// `key` holds `damage` from now on, and nobody can read it.
    async fn damage(&self, key: Vec<u8>, damage: Damage) {
        self.store.plant(vec![(key.clone(), damage.value())]).await;
        self.damaged.lock().unwrap().insert(key, damage.value());
    }

    /// The operator lands `batch`, and with it deals with every damaged row the batch writes.
    async fn operator(&self, batch: WriteBatch) {
        self.dealt_with(&batch);
        self.store.land(batch).await;
    }

    fn dealt_with(&self, batch: &WriteBatch) {
        let mut damaged = self.damaged.lock().unwrap();
        for key in batch.deletes.iter().chain(batch.puts.iter().map(|p| &p.0)) {
            damaged.remove(key);
        }
    }

    /// One fenced GC pass over the whole fleet. It names every damaged row, and changes none.
    async fn gc(&self) -> Reconciled {
        let (zone, custodian) = elect().await;
        let servers = [0, 1, 2].map(|id| Server(id, self.fleet.clone()));
        let fleet = [0, 1, 2].map(|id| (id as DServerId, &servers[id] as &dyn ChunkStore));
        let ctx = GcContext {
            meta: &self.store,
            fleet: &fleet,
            grace_window_millis: GRACE,
            expired_pending: ExpiredPendingPolicy::Reclaim,
        };
        let (ctx, now) = (Some(&ctx), self.now());
        let pass = reconcile_step(&zone, &custodian, ctx, None, None, None, None, now);
        let (answer, events) = audited(pass).await;
        let damaged = self.damaged.lock().unwrap().clone();
        for (key, value) in damaged {
            assert!(names(&events, &key), "{} is not named", text(&key));
            let name = text(&key);
            assert!(
                self.store.holds(key, value).await,
                "{name} was written over"
            );
        }
        answer.expect("the GC pass never fails")
    }

    /// GC passes until one changes nothing, at `millis`.
    async fn gc_at(&self, millis: u64) {
        self.clock.advance(millis - self.now());
        for _ in 0..6 {
            if self.gc().await != Reconciled::Changed {
                return;
            }
        }
        panic!("six passes at one instant all changed something");
    }

    /// Passes until the production cleanup has certified the ledger, and then one grace window,
    /// after which GC reclaims marked fragments at all.
    async fn certify(&self) {
        for _ in 0..4 {
            self.pass().await;
        }
        let marker = self.store.value(MARKER_KEY).await;
        assert!(marker.is_some(), "the cleanup certifies");
        self.clock.advance(GRACE + 1);
    }

    /// The object goes, through one obligation and with no mark of its own.
    async fn remove(&mut self, removal: Removal) {
        let marked = self.store.keys(b"orphan:").await;
        match removal {
            Removal::Deleted => {
                let unlinked = md::unlink(&self.store, None, ROOT, OBJECT, self.now()).await;
                let unlinked = unlinked.unwrap().expect("bound");
                assert_eq!(unlinked.outcome, CommitOutcome::Committed);
            }
            Removal::Overwritten => {
                let (prior, plan) = (self.inode().await, self.plan(500, 2).await);
                let now = self.now();
                let landed = commit_overwrite(&self.store, None, INODE, &prior, &plan, now).await;
                assert_eq!(landed.unwrap(), CommitOutcome::Committed);
                release(&self.store.redb, &plan).await.unwrap();
                self.kept = positions(&plan.chunk_refs());
            }
            Removal::Replaced => self.kept = self.publish(2, &[(1, 500, 2)]).await,
        }
        assert_eq!(self.obligations().await, 1, "it routes");
        assert_eq!(
            self.store.keys(b"orphan:").await,
            marked,
            "it marks nothing"
        );
    }

    async fn obligations(&self) -> usize {
        self.store.keys(b"retire:bytes:").await.len()
    }

    /// A chunk nothing references and no mark names, whose lease (a write that never committed)
    /// has expired.
    async fn expired_lease(&self, chunk: ChunkId) -> Vec<Position> {
        let entry = PendingEntry {
            lease_expiry_millis: self.now() - 1,
            owner: None,
            staged: None,
        };
        let landed = md::put_pending(&self.store.redb, chunk, &entry).await;
        assert_eq!(landed.unwrap(), CommitOutcome::Committed);
        let frag = |index: u16| (DServerId::from(index), FragmentId { chunk, index });
        let written = vec![frag(0), frag(1), frag(2)];
        self.fleet.store(&written);
        written
    }

    #[track_caller]
    fn assert_kept(&self, positions: &[Position]) {
        let lost = positions.iter().filter(|p| !self.fleet.holds(**p));
        assert_eq!(lost.collect::<Vec<_>>(), Vec::<&Position>::new(), "gone");
    }

    #[track_caller]
    fn assert_gone(&self, positions: &[Position]) {
        let left = positions.iter().filter(|p| self.fleet.holds(**p));
        assert_eq!(left.collect::<Vec<_>>(), Vec::<&Position>::new(), "kept");
    }

    /// Every position the object held but `position`.
    fn others(&self, position: Position) -> Vec<Position> {
        let others = self.owed.iter().filter(|other| **other != position);
        others.copied().collect()
    }

    /// The key of every row the store holds, but for the two positions the walks keep for
    /// themselves between passes.
    async fn rows(&self) -> BTreeSet<String> {
        let walks = ["gc:orphan-cursor", "custodian:retire-cursor"];
        let keys = self.store.keys(b"").await.into_iter();
        let keys = keys.map(|key| text(&key));
        keys.filter(|key| !walks.contains(&key.as_str())).collect()
    }
}

async fn elect() -> (FencedZone, Custodian) {
    let coord = MemCoordination::new();
    let custodian = Custodian::elect(&coord, "zone-unreadable-mark").await;
    let custodian = custodian.expect("leader election over the in-memory coordination seam");
    let mut zone = FencedZone::new();
    zone.install(custodian.leadership());
    (zone, custodian)
}

/// The rows the same calls leave where nothing was damaged.
async fn undamaged(removal: Removal, shape: Shape) -> BTreeSet<String> {
    let mut world = World::holding(shape).await;
    world.certify().await;
    world.remove(removal).await;
    world.drain(&[]).await;
    world.gc_at(world.now() + GRACE).await;
    world.assert_gone(&world.owed);
    world.assert_kept(&world.kept);
    world.rows().await
}

// ─────────────────────────────── (a) to (d) ───────────────────────────────

/// When the operator deals with a damaged row.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum When {
    /// Before the drain reads the position at all.
    BeforeTheDrain,
    /// The drain has read the position, and its step that leaves the record there has not landed.
    AsTheStepLands,
    /// Straight after that step. The drain goes on, and reads the position again if a later step
    /// does.
    StraightAfterTheStep,
    /// The obligation is gone, and the fragment is inside its grace.
    AfterTheDrain,
    /// The grace is long over.
    LongAfter,
}

/// The position every case damages. In a flat object: the one that takes the last read a step may
/// spend, with none left for the settlement records there. In a segmented one: the first of the
/// second segment, which the step that finishes marking the first segment marks too, and the next
/// step reads again before it may delete that segment's record.
fn struck(world: &World, shape: Shape) -> Position {
    match shape {
        Shape::Flat => world.owed[STEP_READS - 1],
        Shape::Segmented => world.owed[world.second_segment],
    }
}

/// (a) to (d) for one removal over one damaged mark, which the operator makes `repair` of at
/// `when`.
async fn one_damaged_mark(
    (removal, shape, damage): (Removal, Shape, Damage),
    (repair, when): (Repair, When),
    rows: &BTreeSet<String>,
) {
    let mut world = World::holding(shape).await;
    let position = struck(&world, shape);
    let others = world.others(position);
    world.damage(mark_of(position), damage).await;
    world.certify().await;
    let expired = world.expired_lease(90).await;
    world.remove(removal).await;

    // (b): owed, so the unrelated garbage waits.
    world.gc().await;
    world.assert_kept(&world.owed);
    world.assert_kept(&expired);

    // (a): drained, in a bounded number of passes, and (b) waits for as long.
    let repaired = repair.of(position);
    let before = (when == When::AsTheStepLands).then(|| repaired.clone());
    let after = (when == When::StraightAfterTheStep).then(|| repaired.clone());
    if before.is_some() || after.is_some() {
        world.dealt_with(&repaired);
    }
    world.store.meanwhile(position, before, after);
    let drained_at = world.now();
    world.drain(&expired).await;

    // (b): gone, so it goes. Nothing the object held does.
    world.gc().await;
    world.assert_gone(&expired);
    world.assert_kept(&world.owed);

    if when == When::AfterTheDrain {
        world.operator(repaired.clone()).await;
    }
    world.gc_at(drained_at + GRACE - 1).await;
    world.assert_kept(&world.owed);
    world.gc_at(drained_at + GRACE).await;
    world.assert_gone(&others);

    if when == When::LongAfter {
        // (c): each pass names the mark and leaves it (`World::gc`), for as long as it stands.
        for _ in 0..3 {
            world.gc_at(world.now() + 10 * GRACE).await;
            world.pass().await;
            world.assert_kept(&[position]);
        }
        world.operator(repaired).await;
        world.gc_at(world.now()).await;
    }

    // (d): its whole grace over, it goes, and leaves nothing.
    world.assert_gone(&[position]);
    world.assert_kept(&world.kept);
    assert_eq!(world.rows().await, *rows);
}

/// (a) to (d), for a routed delete, a routed overwrite and a Complete replacing the object, flat
/// and segmented, over a mark that does not decode and one the store refuses to return. The
/// operator deals with it long after.
#[tokio::test]
async fn a_an_unreadable_mark_holds_only_its_own_fragment() {
    for removal in REMOVALS {
        for shape in SHAPES {
            let rows = undamaged(removal, shape).await;
            for damage in DAMAGES {
                for repair in [Repair::Clears, Repair::PutsAnOldOne] {
                    println!("{removal:?} {shape:?} {damage:?} {repair:?}");
                    let object = (removal, shape, damage);
                    one_damaged_mark(object, (repair, When::LongAfter), &rows).await;
                }
            }
        }
    }
}

/// (d), whatever the operator makes of the mark and whenever.
#[tokio::test]
async fn d_the_fragment_gets_its_whole_grace_whenever_the_mark_is_dealt_with() {
    let whens = [
        When::AsTheStepLands,
        When::StraightAfterTheStep,
        When::AfterTheDrain,
        When::LongAfter,
    ];
    for shape in SHAPES {
        let rows = undamaged(Removal::Deleted, shape).await;
        for damage in DAMAGES {
            for repair in REPAIRS {
                for when in whens {
                    println!("{shape:?} {damage:?} {repair:?} {when:?}");
                    let object = (Removal::Deleted, shape, damage);
                    one_damaged_mark(object, (repair, when), &rows).await;
                }
            }
        }
    }
}

// ─────────────────────────────── (e) to (g) ───────────────────────────────

/// When the position's settlement record is damaged.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum RecordStruck {
    /// Before the drain: one that an earlier move left there.
    BeforeTheDrain,
    /// As the drain's step lands, which has read the position with no record there.
    AsItsStepLands,
    /// Straight after the step of the drain that wrote it.
    BetweenItsSteps,
}

/// (a) to (d) over a damaged mark and a damaged settlement record, at a position two steps read.
/// The operator deals with the mark at `mark_at` and with the record at `record_at`.
async fn a_damaged_record_too(
    (mark, record, struck_at): (Damage, Damage, RecordStruck),
    (repair, mark_at, record_at): (Repair, When, When),
    rows: &BTreeSet<String>,
) {
    let mut world = World::holding(Shape::Segmented).await;
    let position = struck(&world, Shape::Segmented);
    let others = world.others(position);
    let [own, _] = records(position);
    world.damage(mark_of(position), mark).await;
    world.certify().await;
    let expired = world.expired_lease(90).await;
    world.remove(Removal::Deleted).await;

    let repaired = repair.of(position);
    let cleared = WriteBatch::new().delete(own.clone());
    let (mut before, mut after) = (None, WriteBatch::new());
    match struck_at {
        RecordStruck::BeforeTheDrain => world.damage(own.clone(), record).await,
        RecordStruck::AsItsStepLands => {
            before = Some(WriteBatch::new().put(own.clone(), record.value()));
        }
        RecordStruck::BetweenItsSteps => {
            after = after.put(own.clone(), record.value());
        }
    }
    match mark_at {
        When::BeforeTheDrain => world.operator(repaired.clone()).await,
        When::StraightAfterTheStep => {
            after.puts.extend(repaired.puts.clone());
            after.deletes.extend(repaired.deletes.clone());
            world.dealt_with(&repaired);
        }
        _ => {}
    }
    let struck_and_cleared = record_at == When::StraightAfterTheStep;
    if struck_and_cleared {
        after.puts.retain(|(key, _)| *key != own);
        after = after.delete(own.clone());
        world.dealt_with(&cleared);
    }
    world.store.meanwhile(position, before, Some(after));
    let drained_at = world.now();
    world.drain(&expired).await;
    if !struck_and_cleared {
        world.damaged.lock().unwrap().insert(own, record.value());
    }

    world.gc().await;
    world.assert_gone(&expired);
    world.assert_kept(&world.owed);

    // The two are dealt with a pass apart: the mark first here, and the record first below.
    if mark_at == When::AfterTheDrain {
        world.operator(repaired.clone()).await;
        world.gc().await;
    }
    if record_at == When::AfterTheDrain {
        world.operator(cleared.clone()).await;
    }
    world.gc_at(drained_at + GRACE - 1).await;
    world.assert_kept(&world.owed);
    world.gc_at(drained_at + GRACE).await;
    world.assert_gone(&others);

    if [mark_at, record_at].contains(&When::LongAfter) {
        world.gc_at(world.now() + 10 * GRACE).await;
        world.pass().await;
        world.assert_kept(&[position]);
        if record_at == When::LongAfter {
            world.operator(cleared).await;
            world.gc_at(world.now()).await;
        }
        if mark_at == When::LongAfter {
            world.assert_kept(&[position]);
            world.operator(repaired).await;
            world.gc_at(world.now()).await;
        }
    }

    world.assert_gone(&[position]);
    assert_eq!(world.rows().await, *rows);
}

/// Every damage of the record by when it is struck, every repair of the mark, and each moment the
/// two are dealt with at, in every combination but the one the module doc sets apart. A mark dealt
/// with `BeforeTheDrain` is only for a record that is damaged by then: the drain meets it beside a
/// mark it can read, or none, or a `reclaiming` one that GC cannot finish over it. A record dealt
/// with `StraightAfterTheStep` is gone by the step that reads the position again.
#[tokio::test]
async fn e_a_damaged_settlement_record_costs_no_grace_and_holds_no_obligation() {
    use RecordStruck::BetweenItsSteps;
    use When::{AfterTheDrain, BeforeTheDrain, LongAfter, StraightAfterTheStep};
    let rows = undamaged(Removal::Deleted, Shape::Segmented).await;
    let marks_at = [
        BeforeTheDrain,
        StraightAfterTheStep,
        AfterTheDrain,
        LongAfter,
    ];
    for struck_at in [
        RecordStruck::BeforeTheDrain,
        RecordStruck::AsItsStepLands,
        BetweenItsSteps,
    ] {
        for (mark, record) in [
            (Damage::Undecodable, Damage::Refused),
            (Damage::Refused, Damage::Undecodable),
        ] {
            for repair in REPAIRS {
                for mark_at in marks_at {
                    if struck_at != RecordStruck::BeforeTheDrain && mark_at == BeforeTheDrain {
                        continue;
                    }
                    for record_at in [StraightAfterTheStep, AfterTheDrain, LongAfter] {
                        // What leaves nothing that says a grace is owed (module doc).
                        let both_at_once = [mark_at, record_at] == [StraightAfterTheStep; 2];
                        if struck_at == BetweenItsSteps && both_at_once && repair != Repair::Clears
                        {
                            continue;
                        }
                        println!("{struck_at:?} {record:?} {repair:?} {mark_at:?} {record_at:?}");
                        let damage = (mark, record, struck_at);
                        a_damaged_record_too(damage, (repair, mark_at, record_at), &rows).await;
                    }
                }
            }
        }
    }
}

/// GC keeps the fragment for either of the position's records, though a mark whose grace is over
/// stands there and another removal is still owed, so that no pass settles anything. With the
/// damaged one of the two cleared, only the other is left to say so.
#[tokio::test]
async fn e_either_record_holds_the_fragment_while_none_is_settled() {
    for damage in DAMAGES {
        let mut world = World::holding(Shape::Flat).await;
        let position = struck(&world, Shape::Flat);
        let [own, _] = records(position);
        world.damage(mark_of(position), damage).await;
        world.certify().await;
        world.remove(Removal::Deleted).await;
        world.damage(own.clone(), damage).await;
        let drained_at = world.now();
        world.drain(&[]).await;

        // An obligation no pass here drains: GC goes by its presence.
        let other = b"retire:bytes:g:99:1".to_vec();
        let owed = Bytes::from_static(b"what it owes");
        world.store.plant(vec![(other.clone(), owed)]).await;
        let mark = Repair::PutsAnOldOne.of(position);
        world.operator(mark.delete(own)).await;
        world.gc_at(drained_at + GRACE - 1).await;
        world.assert_kept(&[position]);

        world.store.land(WriteBatch::new().delete(other)).await;
        world.gc_at(drained_at + GRACE - 1).await;
        world.assert_kept(&[position]);
        world.gc_at(drained_at + GRACE).await;
        world.assert_gone(&[position]);
    }
}

/// The limit the module doc states: a record damaged after the drain is done with its position. It
/// holds the fragment and is named, whatever becomes of the mark. Repaired, by a mark stamped as
/// the operator does it, it gives the fragment its grace from then, and nothing is left.
#[tokio::test]
async fn f_a_record_damaged_after_the_drain_is_repaired_not_cleared() {
    let rows = undamaged(Removal::Deleted, Shape::Flat).await;
    for damage in DAMAGES {
        for repair in REPAIRS {
            println!("{damage:?} {repair:?}");
            let mut world = World::holding(Shape::Flat).await;
            let position = struck(&world, Shape::Flat);
            let [own, _] = records(position);
            world.damage(mark_of(position), damage).await;
            world.certify().await;
            world.remove(Removal::Deleted).await;
            world.drain(&[]).await;
            world.damage(own.clone(), damage).await;
            world.operator(repair.of(position)).await;
            world.gc_at(world.now() + 10 * GRACE).await;
            world.assert_kept(&[position]);

            let at = world.now();
            let mark = encode_orphan_mark(&OrphanMark::legacy(at));
            world.operator(WriteBatch::new().put(own, mark)).await;
            world.gc_at(at + GRACE - 1).await;
            world.assert_kept(&[position]);
            world.gc_at(at + GRACE).await;
            world.assert_gone(&world.owed);
            assert_eq!(world.rows().await, rows);
        }
    }
}

/// Both of a position's records are damaged before the drain, and no writer replaces the mark,
/// which nobody can read or is `reclaiming`. Nothing but the obligation can say what the fragment
/// is owed: it is held, and named with the position and why, and nothing damaged is written over.
/// Whichever of the three the operator deals with, the next pass drains the obligation, and the
/// rest is as in (e).
#[tokio::test]
async fn g_the_obligation_is_held_only_when_nothing_can_state_the_grace() {
    let rows = undamaged(Removal::Deleted, Shape::Segmented).await;
    for reclaiming in [false, true] {
        for first in 0..3 {
            println!("reclaiming {reclaiming}, row {first} first");
            let mut world = World::holding(Shape::Segmented).await;
            let position = struck(&world, Shape::Segmented);
            let [own, spare] = records(position);
            world.damage(mark_of(position), Damage::Undecodable).await;
            world.certify().await;
            let expired = world.expired_lease(90).await;
            world.remove(Removal::Deleted).await;
            world.damage(own.clone(), Damage::Undecodable).await;
            world.damage(spare.clone(), Damage::Refused).await;
            if reclaiming {
                let mark = Repair::PutsAReclaimingOne.of(position);
                world.operator(mark).await;
            }

            // The steps before the one that reaches the position.
            for _ in 0..4 {
                world.pass().await;
            }
            for _ in 0..3 {
                let (answer, events) = audited(world.pass()).await;
                assert_eq!(answer, Reconciled::Blocked);
                let held = |event: &&Event| event.contains_key("hold");
                let holds: Vec<_> = events.iter().filter(held).collect();
                assert_eq!(holds.len(), 1, "{holds:?}");
                assert_eq!(holds[0]["hold"], "unreadable-settlement-record");
                assert_eq!(holds[0]["position"], text(&mark_of(position)));
                assert_eq!(holds[0]["record"], text(&own));
                assert!(holds[0]["detail"].contains(&text(&spare)), "{holds:?}");
                world.clock.advance(GRACE);
                world.gc().await;
                world.assert_kept(&world.owed);
                world.assert_kept(&expired);
            }

            let mut dealt =
                [mark_of(position), own, spare].map(|key| WriteBatch::new().delete(key));
            dealt.rotate_left(first);
            let [first, second, third] = dealt;
            world.operator(first).await;
            let drained_at = world.now();
            world.drain(&expired).await;
            world.gc().await;
            world.assert_gone(&expired);
            world.operator(second).await;
            world.gc().await;
            world.operator(third).await;
            world.gc_at(drained_at + GRACE - 1).await;
            world.assert_kept(&world.owed[world.second_segment..]);
            world.gc_at(drained_at + GRACE).await;
            world.assert_gone(&world.owed);
            assert_eq!(world.rows().await, rows);
        }
    }
}

// ─────────────────────────────── the bounds, and the wait that ends ───────────────────────────────

/// Every position of the object is under a mark nobody can read, as large as a value may be or past
/// that. Each costs the drain three reads where a mark it can write costs one, so it takes that
/// many times the passes and no more, and every step of it is within the reads, the operations and
/// the bytes a step may spend ([`World::drain_within`]). Nothing is reclaimed, and all of it is
/// once the operator has cleared the marks.
#[tokio::test]
async fn h_a_drain_past_nothing_but_unreadable_marks_is_bounded() {
    for shape in SHAPES {
        let rows = undamaged(Removal::Deleted, shape).await;
        let mut world = World::holding(shape).await;
        let marks: Vec<Vec<u8>> = world.owed.iter().copied().map(mark_of).collect();
        for (index, mark) in marks.iter().enumerate() {
            let value = Bytes::from(vec![b'x'; CEILING + index % 2]);
            world.store.plant(vec![(mark.clone(), value)]).await;
        }
        world.certify().await;
        world.remove(Removal::Deleted).await;
        let drained_at = world.now();
        let alone = world.owed.len().div_ceil(STEP_READS);
        world.drain_within(2 * alone, &[]).await;
        world.gc_at(drained_at + 10 * GRACE).await;
        world.assert_kept(&world.owed);

        for marks in marks.chunks(BATCH_OPS) {
            let clear = |batch: WriteBatch, mark: &Vec<u8>| batch.delete(mark.clone());
            let cleared = marks.iter().fold(WriteBatch::new(), clear);
            world.store.land(cleared).await;
        }
        world.gc_at(world.now()).await;
        world.assert_gone(&world.owed);
        assert_eq!(world.rows().await, rows, "{shape:?}");
    }
}

/// A `reclaiming` mark beside a record that can be read, one an earlier move left, or beside none.
/// GC finishes that reclaim by itself, with a record only once its grace is over, so the drain
/// waits, held by nothing. It ends as soon as GC has.
#[tokio::test]
async fn i_a_reclaiming_mark_gc_can_finish_is_waited_for() {
    let rows = undamaged(Removal::Deleted, Shape::Flat).await;
    for recorded in [false, true] {
        let mut world = World::holding(Shape::Flat).await;
        let position = struck(&world, Shape::Flat);
        world.certify().await;
        world.remove(Removal::Deleted).await;
        let mark = Repair::PutsAReclaimingOne.of(position);
        let moved_at = world.now();
        world.store.land(mark).await;
        if recorded {
            let [own, _] = records(position);
            let mark = encode_orphan_mark(&OrphanMark::legacy(moved_at));
            world.store.plant(vec![(own, mark)]).await;
        }

        for _ in 0..2 {
            assert_ne!(world.pass().await, Reconciled::Blocked, "nothing is held");
            assert_eq!(world.obligations().await, 1, "it waits");
        }
        if recorded {
            world.gc_at(moved_at + GRACE - 1).await;
            world.assert_kept(&world.owed);
            world.gc_at(moved_at + GRACE).await;
        } else {
            world.gc_at(moved_at).await;
        }
        world.assert_gone(&[position]);
        world.drain(&[]).await;
        world.gc_at(world.now() + GRACE).await;
        world.assert_gone(&world.owed);
        assert_eq!(world.rows().await, rows, "recorded {recorded}");
    }
}
