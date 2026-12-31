//! An `orphan:` mark nobody can read holds back its own fragment, and nothing else (#1181).
//!
//! When a large object is deleted or replaced, one `retire:bytes:g:<inode>:<version>` obligation owes
//! its fragments, and the custodian's drain marks every position the object used. A mark already at
//! one of them may be unreadable: it does not decode, or it is over the store's value ceiling and the
//! store refuses to return it. No writer replaces such a mark (ADR-0045 decision 3), so an operator
//! has to clear it or put another in its place. Until then, and whenever that happens once the drain
//! has met the mark:
//!
//! * **(a)** the drain finishes the obligation in a bounded number of passes, and every other
//!   fragment is kept to one millisecond before its grace ends, and gone after it;
//! * **(b)** under `ExpiredPendingPolicy::Reclaim`, an unrelated expired lease's fragments wait while
//!   the obligation is in the ledger, and are reclaimed once it is gone;
//! * **(c)** the damaged mark stays byte for byte, its fragment is kept however long that lasts, and
//!   every GC pass names the mark;
//! * **(d)** once the operator has cleared the mark, or put an old one in its place, the fragment is
//!   kept for a whole grace counted from the drain and then goes, and the store holds exactly the rows
//!   the same calls leave over an object with no such mark.
//!
//! Each holds after a routed delete, a routed overwrite and a multipart Complete replacing the
//! object, for a flat object and a segmented one.
//!
//! The **settlement record** beside the mark, in which the drain records what the position is owed, may
//! be damaged as well. After an overwrite:
//!
//! * damaged before the drain gets there, of a flat object or a segmented one: (a) to (d) hold. The
//!   drain replaces it with its own;
//! * damaged between two steps, at a position a later step reads again, which only a segmented object
//!   has: they hold as long as that step still finds a mark it may not replace, the damaged one or a
//!   `reclaiming` one. It replaces the record again;
//! * the same, but **the operator has repaired the mark before that step**, by clearing it or with an
//!   old one that is not `reclaiming`: (a) and (b) hold, and (d) does not until the operator has
//!   cleared the second damaged row too. The step writes a mark of its own and looks for no record, so
//!   the record stays byte for byte and keeps its own fragment, and no other, while every GC pass
//!   names it. Once it is cleared the fragment goes, and no row is left.
//!
//! No test here covers a record damaged after the last step that reads its position, as any is that is
//! damaged behind the drain of a flat object: that one is not the drain's to replace.
//!
//! The object is written and removed by the production writers (`write::commit_create`,
//! `metadata::unlink`, `metadata::commit_chunk_map_superseding`, multipart Complete), over in-memory
//! redb, which refuses to return a value over the ceiling as every backend does. Every pass is a
//! [`reconcile_step`] with the contexts the deployed loop passes, and the orphan-identity marker that
//! lets a removal route is the production cleanup's own, written over the damaged mark. Only the
//! damaged rows, the uploads' part records and what the operator does are planted.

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
    self as md, encode_orphan_mark, orphan_key, vacated_key, ChunkMap, ChunkRef, EcScheme, InodeId,
    InodeRecord, ObjectMeta, OrphanMark, PendingEntry, SegmentNonce, SegmentRecord,
};
use wyrd_core::multipart::complete::{
    complete_upload, CompleteRequest, NamedParts, PublishRequest,
};
use wyrd_core::multipart::create::{create_session, CreateRequest, CreateRuntime};
use wyrd_core::multipart::{
    decode_part_record, decode_part_summary, part_key, psum_key, retire_key, Budget,
    CompleteOutcome, CreateOutcome, Digest, PartNumber, PartSummary, RetireMode, RetireToken,
    UploadId, WALL_CLOCK_SOURCE,
};
use wyrd_core::placement::Topology;
use wyrd_core::write::{commit_create, intent, plan_write, release, write_fragments};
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
    PlacementChunkStore, Result as StoreResult, ScanPage, WriteBatch,
};

// ─────────────────────────────── the cases ───────────────────────────────

/// The value ceiling, spelled out so that a change to the shipped constant fails here.
const CEILING: usize = 100_000;
const _: () = assert!(CEILING == wyrd_traits::MAX_VALUE_BYTES);

/// Where every rig's clock starts.
const T0: u64 = 10_000_000;
/// The orphan grace every GC pass here honours.
const GRACE: u64 = 60_000;
/// How long a write's `pending:` lease runs from its intent.
const LEASE: u64 = 30_000;
/// The most passes any drain here may take, each one step of at most 233 positions: four for the 900
/// of the flat object, five for the 600 of the segmented one, whose last segment record goes in a step
/// of its own.
const DRAIN_PASSES: usize = 5;
const BUCKET: &str = "photos";
const OBJECT: &str = "photos/removed";
const ROOT: InodeId = 0;
/// The object's inode, and the version every removal here retires.
const INODE: InodeId = 11;
/// The first chunk ids of the object, of what replaces it, and of the unrelated garbage.
const OLD: ChunkId = 11_000;
const NEW: ChunkId = 50_000;
const GARBAGE: ChunkId = 90_000;
/// Bytes per chunk the write path cuts an object into: whole shards under both schemes.
const CHUNK_BYTES: usize = 12;
/// Two data fragments and one parity: three positions a chunk.
const RS21: EcScheme = EcScheme::ReedSolomon { k: 2, m: 1 };
/// Six data fragments and three parity: nine positions a chunk.
const RS63: EcScheme = EcScheme::ReedSolomon { k: 6, m: 3 };

type Position = (DServerId, FragmentId);
type Rows = BTreeMap<Vec<u8>, Bytes>;

/// Why nobody can read a mark, or a settlement record.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Damage {
    /// It is none of the shapes a mark has.
    Undecodable,
    /// The store refuses to return it.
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

/// How the object is stored.
#[derive(Clone, Copy, Debug)]
enum Shape {
    /// `chunks` RS(6,3) chunks in the root's own list, which the obligation repeats.
    Flat { chunks: u64 },
    /// Two parts of a hundred RS(2,1) chunks, in `seg:` records the drain deletes as it goes.
    Segmented,
}

const SHAPES: [Shape; 2] = [Shape::Flat { chunks: 100 }, Shape::Segmented];

/// What ends the object.
#[derive(Clone, Copy, Debug)]
enum Removal {
    Delete,
    Overwrite,
    Complete,
}

/// How many of a segmented object's positions its first segment record holds: Complete puts 158 of
/// its 200 chunks there.
const FIRST_SEGMENT: usize = 3 * 158;

/// Each removal, and which of the object's positions holds the damaged mark: the one whose mark takes
/// the last read of the drain's first step; one in the second segment, past the [`FIRST_SEGMENT`]
/// positions of the first, which the step after the one that meets it reads again; the last, whose
/// step finishes the walk of a flat object.
const REMOVALS: [(Removal, Broken); 3] = [
    (Removal::Delete, Broken::At(232)),
    (Removal::Overwrite, Broken::At(FIRST_SEGMENT + 26)),
    (Removal::Complete, Broken::Last),
];

#[derive(Clone, Copy, Debug)]
enum Broken {
    At(usize),
    Last,
}

/// What the operator does about the damaged mark.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Repair {
    Clear,
    /// A mark of the first shape, long past its grace.
    OldLegacy,
    /// One that names another removal, long past its grace too.
    OldStructured,
    /// GC's own decision to reclaim, taken long ago: GC finishes one with no look at its age.
    OldReclaiming,
}

const REPAIRS: [Repair; 4] = [
    Repair::Clear,
    Repair::OldLegacy,
    Repair::OldStructured,
    Repair::OldReclaiming,
];

impl Repair {
    fn batch(self, mark: Vec<u8>) -> WriteBatch {
        let old = match self {
            Self::Clear => return WriteBatch::new().delete(mark),
            Self::OldLegacy => OrphanMark::legacy(1_000),
            Self::OldStructured => OrphanMark::structured(1_000, "g:77:3").unwrap(),
            Self::OldReclaiming => OrphanMark::legacy(1_000).into_reclaiming(),
        };
        WriteBatch::new().put(mark, encode_orphan_mark(&old))
    }
}

/// When the operator does it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum When {
    /// Straight after the drain's step that met the mark, before its next one.
    InsideTheDrain,
    /// Half a grace after the drain.
    InsideTheGrace,
    /// A hundred graces after the drain.
    LongAfter,
}

const WHENS: [When; 3] = [When::InsideTheDrain, When::InsideTheGrace, When::LongAfter];

/// A settlement record that already stands at the position, or comes to, beside the damaged mark.
#[derive(Clone, Copy, Debug)]
enum Record {
    /// One a custodian older than the record left, stamped long ago, from before the removal.
    Old,
    /// One nobody can read, from before the removal too.
    Damaged(Damage),
    /// The drain's own, damaged straight after the step that wrote it.
    DamagedInTheDrain(Damage),
}

impl Record {
    fn value(self) -> Bytes {
        match self {
            Self::Old => encode_orphan_mark(&OrphanMark::legacy(1_000)),
            Self::Damaged(damage) | Self::DamagedInTheDrain(damage) => damage.value(),
        }
    }
}

fn positions(chunks: &[ChunkRef]) -> Vec<Position> {
    let of = |chunk: &ChunkRef| {
        let id = chunk.id;
        let placed: Vec<_> = chunk.fragments().collect();
        placed
            .into_iter()
            .map(move |(index, dserver)| (dserver, FragmentId { chunk: id, index }))
    };
    chunks.iter().flat_map(of).collect()
}

/// `count` RS(2,1) chunks from id `first`, each on servers `0, 1, 2`.
fn small_chunks(first: ChunkId, count: u64) -> Vec<ChunkRef> {
    let chunk = |i| ChunkRef {
        id: first + ChunkId::from(i),
        scheme: RS21,
        len: 64,
        placement: vec![0, 1, 2],
    };
    (0..count).map(chunk).collect()
}

/// `key` as an event names it.
fn text(key: &[u8]) -> String {
    String::from_utf8(key.to_vec()).unwrap()
}

// ─────────────────────────────── the store ───────────────────────────────

/// In-memory redb, and what happens to the rows at the position inside a drain: `after_owing` lands,
/// once, straight after the first commit that records something as owed at a position it could not
/// mark.
struct Store {
    redb: RedbMetadataStore,
    after_owing: Mutex<Option<WriteBatch>>,
}

impl Store {
    async fn land(&self, batch: WriteBatch) {
        let landed = self.redb.commit(batch).await.unwrap();
        assert_eq!(landed, CommitOutcome::Committed);
    }

    async fn plant(&self, rows: Vec<(Vec<u8>, Bytes)>) {
        let mut batch = WriteBatch::new();
        batch.puts = rows;
        self.land(batch).await;
    }

    async fn stands(&self, key: &[u8]) -> bool {
        self.redb.get(key).await.unwrap().is_some()
    }

    /// Whether `key` holds exactly `value`, found out by a commit that requires it and writes
    /// nothing: the store compares a value it refuses to return.
    async fn holds(&self, key: &[u8], value: &Bytes) -> bool {
        let required = WriteBatch::new().require(key.to_vec(), value.clone());
        self.redb.commit(required).await.unwrap() == CommitOutcome::Committed
    }

    async fn under(&self, prefix: &[u8]) -> Rows {
        self.redb.scan(prefix).await.unwrap().into_iter().collect()
    }
}

#[async_trait]
impl MetadataStore for Store {
    async fn get(&self, key: &[u8]) -> StoreResult<Option<Bytes>> {
        self.redb.get(key).await
    }

    async fn get_many(&self, keys: &[&[u8]]) -> StoreResult<Vec<Option<Bytes>>> {
        wyrd_testkit::test_double_get_many(self, keys).await
    }

    async fn scan(&self, prefix: &[u8]) -> StoreResult<Vec<(Vec<u8>, Bytes)>> {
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
        let owes = batch.puts.iter().any(|(k, _)| k.starts_with(b"vacated:"));
        let answer = self.redb.commit(batch).await?;
        if owes && answer == CommitOutcome::Committed {
            let after = self.after_owing.lock().unwrap().take();
            if let Some(after) = after {
                self.land(after).await;
            }
        }
        Ok(answer)
    }
}

// ─────────────────────────────── the D servers ───────────────────────────────

/// In-process D servers, each holding the fragments put at it.
#[derive(Clone, Default)]
struct Fleet(Arc<Mutex<BTreeSet<Position>>>);

impl Fleet {
    fn store_all(&self, chunks: &[ChunkRef]) {
        self.0.lock().unwrap().extend(positions(chunks));
    }

    /// Those of `positions` whose fragment is there.
    fn left(&self, positions: &[Position]) -> Vec<Position> {
        let held = self.0.lock().unwrap();
        let there = positions.iter().filter(|position| held.contains(position));
        there.copied().collect()
    }
}

#[async_trait]
impl ChunkStore for Fleet {
    async fn put_fragment(&self, _: FragmentId, _: Bytes, _: Option<u64>) -> StoreResult<()> {
        Err("a write must address a D server".into())
    }

    async fn get_fragment(&self, _: FragmentId) -> StoreResult<Option<Bytes>> {
        Err("no pass here reads a fragment".into())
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
    async fn get_fragment_at(&self, _: DServerId, _: FragmentId) -> StoreResult<Option<Bytes>> {
        Err("no pass here reads a fragment".into())
    }

    async fn put_fragment_at(
        &self,
        dserver: DServerId,
        id: FragmentId,
        _: Bytes,
        _: Option<u64>,
    ) -> StoreResult<()> {
        self.0.lock().unwrap().insert((dserver, id));
        Ok(())
    }
}

/// One D server of a [`Fleet`], as a pass lists it.
struct Server(DServerId, Fleet);

#[async_trait]
impl ChunkStore for Server {
    async fn put_fragment(&self, id: FragmentId, _: Bytes, _: Option<u64>) -> StoreResult<()> {
        (self.1).0.lock().unwrap().insert((self.0, id));
        Ok(())
    }

    async fn get_fragment(&self, _: FragmentId) -> StoreResult<Option<Bytes>> {
        Err("no pass here reads a fragment".into())
    }

    async fn list_fragments(&self) -> StoreResult<Vec<FragmentId>> {
        let held = (self.1).0.lock().unwrap();
        let here = held.iter().filter(|(dserver, _)| *dserver == self.0);
        Ok(here.map(|&(_, frag)| frag).collect())
    }

    async fn delete_fragment(&self, id: FragmentId) -> StoreResult<()> {
        (self.1).0.lock().unwrap().remove(&(self.0, id));
        Ok(())
    }

    async fn health(&self) -> StoreResult<Health> {
        Ok(Health::Healthy)
    }
}

// ─────────────────────────────── the audit seam ───────────────────────────────

type Event = BTreeMap<String, String>;

/// Every event a pass emitted, its fields by name.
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

/// The key in `field` of each event under `action`.
fn named(events: &[Event], action: &str, field: &str) -> Vec<String> {
    let of = |event: &&Event| event.get("action").is_some_and(|name| name == action);
    let keys = events.iter().filter(of).map(|event| event[field].clone());
    keys.collect()
}

// ─────────────────────────────── the rig ───────────────────────────────

/// Create's runtime: one fixed identity, no jitter, no wait.
struct Fixed(Option<(UploadId, SegmentNonce)>);

impl CreateRuntime for Fixed {
    fn mint(&mut self) -> (UploadId, SegmentNonce) {
        self.0.take().expect("one identity per create")
    }

    fn jitter(&mut self) -> u64 {
        0
    }

    fn wait(&mut self, _: u64) -> impl Future<Output = ()> + Send {
        std::future::ready(())
    }
}

/// The profile every Create here installs, which the reaper is sized for.
fn profile() -> Budget {
    let json = "{\"w_ref\":16,\"max_part_chunks\":1,\"max_parts_per_session\":1,\
                \"max_inflight_parts\":1,\"max_staged_chunks\":1}";
    md::decode(json.as_bytes()).expect("a legal profile")
}

fn digest_of(n: u32) -> Digest {
    let mut bytes = [0x5d; 32];
    bytes[..4].copy_from_slice(&n.to_be_bytes());
    Digest::from_bytes(bytes)
}

async fn elect() -> (FencedZone, Custodian) {
    let coord = MemCoordination::new();
    let custodian = Custodian::elect(&coord, "zone-unreadable-mark")
        .await
        .expect("leader election over the in-memory coordination seam");
    let mut zone = FencedZone::new();
    zone.install(custodian.leadership());
    (zone, custodian)
}

/// One store, one fleet and one clock, the deployed loop's one time source.
struct Rig {
    store: Store,
    fleet: Fleet,
    clock: ManualClock,
}

impl Rig {
    async fn new() -> Self {
        let rig = Self {
            store: Store {
                redb: RedbMetadataStore::in_memory().unwrap(),
                after_owing: Mutex::new(None),
            },
            fleet: Fleet::default(),
            clock: ManualClock::new(T0),
        };
        let bucket = Bytes::from_static(br#"{"name":"photos","created_at_millis":1}"#);
        rig.store
            .plant(vec![(md::bucket_key(BUCKET), bucket)])
            .await;
        rig
    }

    fn now(&self) -> u64 {
        self.clock.now_millis()
    }

    /// Move the clock on to `millis`.
    fn at(&self, millis: u64) {
        self.clock.advance(millis - self.now());
    }

    fn servers(&self) -> Vec<Server> {
        (0..9).map(|id| Server(id, self.fleet.clone())).collect()
    }

    /// One fenced reconstruction pass as the deployed loop runs it, the reaper with it.
    async fn pass(&self) {
        let (zone, custodian) = elect().await;
        let servers = self.servers();
        let fleet: Vec<_> = servers
            .iter()
            .map(|s| (s.0, s as &dyn ChunkStore))
            .collect();
        let mut policy = ReaperPolicy::default();
        policy.profile = profile();
        let ctx = ReconstructionContext {
            meta: &self.store,
            fleet: &fleet,
            topology: &Topology::default(),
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
        let (repair, now) = (Some(&ctx), self.now());
        let step = reconcile_step(
            &zone,
            &custodian,
            None,
            None,
            repair,
            None,
            Some(&reaper),
            now,
        );
        step.await.expect("the pass never fails");
    }

    /// One fenced GC pass over the whole fleet, reclaiming what expired leases left too, and every
    /// event it emitted.
    async fn gc(&self) -> (Reconciled, Vec<Event>) {
        // An enabled default for the whole process, so no callsite is first met with none and
        // disabled for every later test.
        static ENABLED: Once = Once::new();
        ENABLED.call_once(|| {
            let _ = tracing::subscriber::set_global_default(tracing_subscriber::registry());
        });
        let (zone, custodian) = elect().await;
        let servers = self.servers();
        let fleet: Vec<_> = servers
            .iter()
            .map(|s| (s.0, s as &dyn ChunkStore))
            .collect();
        let ctx = GcContext {
            meta: &self.store,
            fleet: &fleet,
            grace_window_millis: GRACE,
            expired_pending: ExpiredPendingPolicy::Reclaim,
        };
        let (gc, now) = (Some(&ctx), self.now());
        let audit = Audit::default();
        let seam = tracing_subscriber::registry().with(audit.clone());
        let answer = reconcile_step(&zone, &custodian, gc, None, None, None, None, now)
            .with_subscriber(seam)
            .await
            .expect("the pass never fails");
        let events = std::mem::take(&mut *audit.0.lock().unwrap());
        (answer, events)
    }

    /// Passes until the production orphan-identity cleanup has certified the ledger.
    async fn certify(&self) {
        for _ in 0..4 {
            self.pass().await;
            if self.store.stands(MARKER_KEY).await {
                return;
            }
        }
        panic!("the cleanup certifies within four passes");
    }

    /// The object, written by the production write path, its leases released.
    async fn write_flat(&self, count: u64) -> Vec<ChunkRef> {
        let data = vec![0x5a; count as usize * CHUNK_BYTES];
        let mut next = OLD;
        let mut plan = plan_write(&data, CHUNK_BYTES, RS63, || {
            next += 1;
            next - 1
        })
        .unwrap();
        let now = self.now();
        plan.object_meta.modified = Some(now);
        let redb = &self.store.redb;
        intent(redb, &plan, now + LEASE).await.unwrap();
        write_fragments(&self.fleet, &plan).await.unwrap();
        let landed = commit_create(redb, None, ROOT, OBJECT, INODE, &plan, now).await;
        assert_eq!(landed.unwrap(), CommitOutcome::Committed);
        release(redb, &plan).await.unwrap();
        plan.chunk_refs()
    }

    /// Upload `n` of the object, one part for each of `parts`, published by a production Complete.
    async fn publish(&self, n: u64, parts: &[Vec<ChunkRef>]) {
        let request = CreateRequest {
            bucket: BUCKET,
            parent: ROOT,
            object: OBJECT,
            content_type: None,
            created_at_millis: self.now(),
            clock_source: WALL_CLOCK_SOURCE,
        };
        let id = UploadId::new(format!("{n:032x}")).unwrap();
        let nonce = SegmentNonce::new(format!("{:032x}", 0x5e60_0000 + n)).unwrap();
        let mut runtime = Fixed(Some((id.clone(), nonce)));
        let created = create_session(&self.store, &profile(), &request, &mut runtime).await;
        assert!(matches!(created, Ok(CreateOutcome::Created { .. })));

        let mut named = Vec::new();
        for (n, chunks) in (1..).zip(parts) {
            self.fleet.store_all(chunks);
            let (number, digest) = (PartNumber::new(n).unwrap(), digest_of(n));
            named.push((number, digest));
            self.plant_part(&id, number, digest, chunks).await;
        }
        let list = NamedParts::new(named).unwrap();
        let request = CompleteRequest {
            bucket: BUCKET,
            parent: ROOT,
            object: OBJECT,
            parts: &list,
            fenced_at_millis: self.now(),
            clock_source: WALL_CLOCK_SOURCE,
        };
        let publish = PublishRequest { fresh_inode: INODE };
        let now = || self.now();
        let outcome = complete_upload(&self.store, &id, &request, &publish, now).await;
        assert!(
            matches!(outcome, Ok(CompleteOutcome::Published(_))),
            "{outcome:?}"
        );
    }

    /// Part `n` of `id` over `chunks`: its `part:` record and `psum:` summary, in the codecs' own
    /// spelling.
    async fn plant_part(&self, id: &UploadId, n: PartNumber, digest: Digest, chunks: &[ChunkRef]) {
        let len: u64 = chunks.iter().map(|c| c.len).sum();
        let (at, list) = (self.now(), md::encode(&chunks));
        let record = format!(
            "{{\"chunks\":{},\"len\":{len},\"digest\":\"{digest}\",\
             \"committed_at_millis\":{at},\"session_epoch\":0}}",
            text(&list)
        );
        let decoded = decode_part_record(record.as_bytes()).expect("a canonical part");
        assert_eq!(md::encode(&decoded), record.as_bytes());
        let summary = PartSummary {
            chunks: chunks.len() as u32,
            len,
            digest,
            committed_at_millis: at,
        };
        let psum = md::encode(&summary);
        assert_eq!(decode_part_summary(&psum).unwrap(), summary);
        let rows = vec![(part_key(id, n), record.into()), (psum_key(id, n), psum)];
        self.store.plant(rows).await;
    }

    async fn root(&self) -> InodeRecord {
        let stored = self.store.redb.get(&md::inode_key(INODE)).await.unwrap();
        md::decode(&stored.expect("the object")).unwrap()
    }

    /// End the object by the production path of `removal`.
    async fn remove(&self, removal: Removal) {
        match removal {
            Removal::Delete => {
                let unlinked = md::unlink(&self.store, None, ROOT, OBJECT, self.now()).await;
                let unlinked = unlinked.unwrap().expect("bound");
                assert_eq!(unlinked.outcome, CommitOutcome::Committed);
            }
            Removal::Overwrite => {
                let (prior, chunks) = (self.root().await, small_chunks(NEW, 1));
                self.fleet.store_all(&chunks);
                let size = chunks.iter().map(|c| c.len).sum();
                let now = self.now();
                let meta = ObjectMeta {
                    modified: Some(now),
                    ..ObjectMeta::default()
                };
                let landed = md::commit_chunk_map_superseding(
                    &self.store,
                    INODE,
                    &prior,
                    chunks,
                    size,
                    now,
                    &meta,
                );
                assert_eq!(landed.await.unwrap(), CommitOutcome::Committed);
            }
            Removal::Complete => self.publish(2, &[small_chunks(NEW, 1)]).await,
        }
    }

    /// A write that never committed: a chunk nothing names, whose lease runs out in [`LEASE`].
    async fn abandon_a_write(&self) -> Vec<Position> {
        let entry = PendingEntry {
            lease_expiry_millis: self.now() + LEASE,
            owner: None,
            staged: None,
        };
        let landed = md::put_pending(&self.store, GARBAGE, &entry).await.unwrap();
        assert_eq!(landed, CommitOutcome::Committed);
        let chunks = small_chunks(GARBAGE, 1);
        self.fleet.store_all(&chunks);
        positions(&chunks)
    }
}

/// An object whose removal has just installed its obligation, and nothing drained yet.
struct Removed {
    rig: Rig,
    /// The obligation's key.
    obligation: Vec<u8>,
    /// The object's positions, and which of them is under the damaged mark, if one is.
    owed: Vec<Position>,
    broken: Position,
    damaged: Option<Bytes>,
    record: Option<Record>,
    /// The fragments of the unrelated write, whose lease has run out.
    garbage: Vec<Position>,
    /// Which case this is, for a failure.
    at: String,
}

impl Removed {
    /// By `removal`, of an object stored as `shape`, the mark at one position damaged as `damage` says
    /// and `record` beside it.
    async fn by(
        removal: (Removal, Broken),
        shape: Shape,
        damage: Option<Damage>,
        record: Option<Record>,
    ) -> Self {
        let (removal, broken) = removal;
        let rig = Rig::new().await;
        let owed = match shape {
            Shape::Flat { chunks } => positions(&rig.write_flat(chunks).await),
            Shape::Segmented => {
                let parts = [small_chunks(OLD, 100), small_chunks(OLD + 100, 100)];
                rig.publish(1, &parts).await;
                positions(&parts.concat())
            }
        };
        let root = rig.root().await;
        let segmented = matches!(root.chunk_map, ChunkMap::Segmented(_));
        assert_eq!(segmented, matches!(shape, Shape::Segmented));
        if segmented {
            let segments = rig.store.under(b"seg:").await;
            let first: SegmentRecord = md::decode(segments.values().next().unwrap()).unwrap();
            assert_eq!(positions(&first.into_chunks()), owed[..FIRST_SEGMENT]);
        }
        let broken = match broken {
            Broken::At(index) => owed[index],
            Broken::Last => *owed.last().unwrap(),
        };
        let damaged = damage.map(Damage::value);
        let mark = orphan_key(broken.0, broken.1);
        if let Some(damaged) = &damaged {
            rig.store.plant(vec![(mark, damaged.clone())]).await;
        }
        if let Some(standing @ (Record::Old | Record::Damaged(_))) = record {
            let key = vacated_key(broken.0, broken.1);
            rig.store.plant(vec![(key, standing.value())]).await;
        }
        // The cleanup certifies over the damaged mark, and from one grace after that GC reclaims.
        rig.certify().await;
        rig.clock.advance(GRACE);
        let garbage = rig.abandon_a_write().await;
        rig.clock.advance(LEASE + 1);
        rig.remove(removal).await;

        let version = root.version;
        let token = RetireToken::Generation {
            inode: INODE,
            version,
        };
        let obligation = retire_key(RetireMode::Bytes, &token);
        let at = format!("{removal:?} {shape:?} {damage:?} {record:?}");
        assert!(
            rig.store.stands(&obligation).await,
            "{at}: the removal routed"
        );
        Self {
            rig,
            obligation,
            owed,
            broken,
            damaged,
            record,
            garbage,
            at,
        }
    }

    fn mark(&self) -> Vec<u8> {
        orphan_key(self.broken.0, self.broken.1)
    }

    fn others(&self) -> Vec<Position> {
        let other = self
            .owed
            .iter()
            .filter(|&&position| position != self.broken);
        other.copied().collect()
    }

    /// One GC pass. (c): while the damaged mark stands it is as it was, its fragment is there, and
    /// the pass names it twice over: as it walks the ledger, and by what the drain recorded as owed
    /// there, once `drained`, wherever that walk has got to.
    async fn gc(&self, damaged: bool, drained: bool) {
        let (_, events) = self.rig.gc().await;
        if let (Some(value), true) = (&self.damaged, damaged) {
            let (key, at) = (self.mark(), &self.at);
            assert!(self.rig.store.holds(&key, value).await, "{at}: the mark");
            assert_eq!(self.rig.fleet.left(&[self.broken]), [self.broken], "{at}");
            let walked = named(&events, "unreadable-orphan-mark", "mark");
            assert_eq!(walked, [text(&key)], "{at}");
            let owed = named(&events, "unreadable-vacated-mark", "mark");
            assert!(!drained || owed == [text(&key)], "{at}: {owed:?}");
        }
    }

    /// (a), (b): the drain finishes within [`DRAIN_PASSES`] at the clock's reading, a GC pass after
    /// each: nothing the object left is reclaimed, and the unrelated garbage is once the obligation
    /// is gone, and not before. `repaired` says whether the operator acts inside the drain.
    async fn drain(&self, repaired: bool) {
        let (rig, at) = (&self.rig, &self.at);
        let mut taken = 0;
        loop {
            let owed = rig.store.stands(&self.obligation).await;
            self.gc(!repaired, !owed).await;
            assert_eq!(rig.fleet.left(&self.owed), self.owed, "{at}: its grace");
            let garbage = rig.fleet.left(&self.garbage);
            if !owed {
                assert!(garbage.is_empty(), "{at}: the garbage goes");
                assert!(rig.store.under(b"pending:").await.is_empty(), "{at}");
                return;
            }
            assert_eq!(garbage, self.garbage, "{at}: the garbage waits");
            assert!(taken < DRAIN_PASSES, "{at}: the drain never finishes");
            rig.pass().await;
            taken += 1;
        }
    }

    /// [`Self::drain`], `after` landing straight after the step that meets the damaged mark.
    async fn drained_with(&self, after: Option<WriteBatch>, repaired: bool) {
        *self.rig.store.after_owing.lock().unwrap() = after;
        self.drain(repaired).await;
        let pending = self.rig.store.after_owing.lock().unwrap().take();
        assert!(pending.is_none(), "{}: it landed inside the drain", self.at);
    }

    /// A pass of each kind, over a mark the operator has changed if `repaired`, `count` times.
    async fn rounds(&self, count: usize, repaired: bool) {
        for _ in 0..count {
            self.rig.pass().await;
            self.gc(!repaired, true).await;
        }
    }

    /// The object drained at `drained`, and the operator's `repair` made as `when` says: every
    /// fragment is kept for a whole grace from the drain and then goes, but that the one under the
    /// damaged mark stays until it is repaired. Answers what the store is left with.
    async fn collected(self, when: When, repair: Repair) -> Rows {
        let (rig, at) = (&self.rig, format!("{} {when:?} {repair:?}", self.at));
        let drained = rig.now();
        let batch = self.damaged.as_ref().map(|_| repair.batch(self.mark()));
        let mut repaired = when == When::InsideTheDrain;
        let mut after = batch.clone().filter(|_| repaired);
        if let Some(record @ Record::DamagedInTheDrain(_)) = self.record {
            let key = vacated_key(self.broken.0, self.broken.1);
            after = Some(after.unwrap_or_default().put(key, record.value()));
        }
        self.drained_with(after, repaired).await;
        if when == When::InsideTheGrace {
            rig.at(drained + GRACE / 2);
            self.rounds(1, false).await;
            rig.store.land(batch.clone().unwrap_or_default()).await;
            repaired = true;
        }

        rig.at(drained + GRACE - 1);
        self.rounds(2, repaired).await;
        assert_eq!(rig.fleet.left(&self.owed), self.owed, "{at}: a whole grace");
        rig.at(drained + GRACE);
        self.rounds(3, repaired).await;
        let left = rig.fleet.left(&self.others());
        assert!(left.is_empty(), "{at}: {} of the others left", left.len());

        if when == When::LongAfter {
            for graces in [2, 10, 100] {
                rig.at(drained + graces * GRACE);
                self.rounds(2, false).await;
            }
            rig.store.land(batch.unwrap_or_default()).await;
            // The first GC pass after it settles what the position is owed, and says so, once.
            let (_, events) = rig.gc().await;
            let action = |event: &Event| event.get("action").cloned().unwrap_or_default();
            let settled = events.iter().map(action);
            let settled = settled.filter(|a| a == "settle-vacated-mark").count();
            assert_eq!(settled, usize::from(self.damaged.is_some()), "{at}");
            self.rounds(2, true).await;
        }
        self.emptied(&at).await
    }

    /// The object drained, and straight after the step that wrote the settlement record beside the
    /// damaged mark, that record damaged as well and the mark repaired by `repair`, one a step may
    /// replace. The record then holds back its own fragment and nothing else, for as long as it
    /// stands; every GC pass names it; and once the operator clears it the fragment goes. Answers what
    /// the store is left with.
    async fn collected_once_the_record_is_cleared(self, repair: Repair) -> Rows {
        let (rig, at) = (&self.rig, format!("{} {repair:?}", self.at));
        let drained = rig.now();
        let key = vacated_key(self.broken.0, self.broken.1);
        let record = self.record.expect("a record to damage").value();
        let after = repair.batch(self.mark()).put(key.clone(), record.clone());
        self.drained_with(Some(after), true).await;

        rig.at(drained + GRACE - 1);
        self.rounds(2, true).await;
        assert_eq!(rig.fleet.left(&self.owed), self.owed, "{at}: a whole grace");
        rig.at(drained + GRACE);
        self.rounds(2, true).await;
        for graces in [1, 2, 10, 100] {
            rig.at(drained + graces * GRACE);
            rig.pass().await;
            let (_, events) = rig.gc().await;
            let left = rig.fleet.left(&self.owed);
            assert_eq!(left, [self.broken], "{at}: its own fragment, and no other");
            let stands = rig.store.holds(&key, &record).await;
            assert!(stands, "{at}: the record, byte for byte");
            let owed = named(&events, "unreadable-vacated-record", "record");
            assert_eq!(owed, [text(&key)], "{at}: GC names it");
        }
        rig.store.land(WriteBatch::new().delete(key)).await;
        self.rounds(2, true).await;
        self.emptied(&at).await
    }

    /// Every fragment gone, and no row left over: what the store holds.
    async fn emptied(&self, at: &str) -> Rows {
        let left = self.rig.fleet.left(&self.owed);
        assert!(left.is_empty(), "{at}: it goes too");
        for left in [&b"retire:"[..], b"orphan:", b"vacated:", b"pending:"] {
            let rows = self.rig.store.under(left).await;
            assert!(rows.is_empty(), "{at}: {:?}", rows.keys().next());
        }
        self.rig.store.under(b"").await
    }
}

/// Every removal of an object stored as `shape` whose mark at one position is damaged as `damage`
/// says, the operator acting `when`: each repair leaves the rows no damaged mark at all would have.
async fn every_removal(shape: Shape, damage: Damage, when: When) {
    for removal in REMOVALS {
        let readable = Removed::by(removal, shape, None, None).await;
        let readable = readable.collected(when, Repair::Clear).await;
        for repair in REPAIRS {
            let removed = Removed::by(removal, shape, Some(damage), None).await;
            let left = removed.collected(when, repair).await;
            let at = format!("{removal:?} {shape:?} {damage:?} {when:?} {repair:?}");
            assert_eq!(left, readable, "{at}: the rows left");
        }
    }
}

// ─────────────────────────────── the legs ───────────────────────────────

/// (a), (b), (c), and (d) once the mark has stood for a hundred graces: a flat object.
#[tokio::test]
async fn a_flat_object_goes_but_for_the_fragment_under_the_mark() {
    for damage in DAMAGES {
        every_removal(SHAPES[0], damage, When::LongAfter).await;
    }
}

/// The same over a segmented object, whose segment records the drain deletes only once every position
/// in them is answered for.
#[tokio::test]
async fn a_segmented_object_goes_but_for_the_fragment_under_the_mark() {
    for damage in DAMAGES {
        every_removal(SHAPES[1], damage, When::LongAfter).await;
    }
}

/// (d): the mark is cleared, or replaced by an old one, half a grace after the drain. The old one ends
/// nothing: the fragment keeps the rest of its grace, and goes with the others.
#[tokio::test]
async fn d_a_repair_inside_the_grace_ends_no_grace() {
    for shape in SHAPES {
        for damage in DAMAGES {
            every_removal(shape, damage, When::InsideTheGrace).await;
        }
    }
}

/// (d): the same between two steps of the drain. A step of a segmented object's drain then meets a mark
/// it can read at a position an earlier step has already answered for. One put back `reclaiming` does
/// not stop it either.
#[tokio::test]
async fn d_a_repair_inside_the_drain_ends_no_grace() {
    for shape in SHAPES {
        for damage in DAMAGES {
            every_removal(shape, damage, When::InsideTheDrain).await;
        }
    }
}

/// The object overwritten, its mark damaged at the position the drain reads again in the segmented
/// one's second segment, and `record` beside it, for each time the operator acts and each repair
/// `covers` names: what is left is what no damage at all would leave.
async fn an_overwrite_beside(record: Record, shape: Shape, covers: impl Fn(When, Repair) -> bool) {
    let removal = REMOVALS[1];
    for when in WHENS {
        let readable = Removed::by(removal, shape, None, None).await;
        let readable = readable.collected(when, Repair::Clear).await;
        for repair in REPAIRS.into_iter().filter(|&repair| covers(when, repair)) {
            for damage in DAMAGES {
                let removed = Removed::by(removal, shape, Some(damage), Some(record)).await;
                let at = format!("{} {when:?} {repair:?}", removed.at);
                assert_eq!(removed.collected(when, repair).await, readable, "{at}");
            }
        }
    }
}

/// Whether the operator has by then left a mark a step may replace, before the drain reads the
/// position again.
fn replaceable_inside_the_drain(when: When, repair: Repair) -> bool {
    when == When::InsideTheDrain && repair != Repair::OldReclaiming
}

/// A settlement record stands at the position before the drain gets there: an older custodian's, whose
/// stamp would end the removal's grace before it began, or one nobody can read, which states none. The
/// drain waits for neither, and its own takes their place, so once the mark alone is repaired, however
/// that is done and whenever after the drain has met it, the fragment goes: nobody has to clear a
/// second row, and no fragment is left that nothing names.
#[tokio::test]
async fn a_settlement_record_already_there_holds_back_nothing_either() {
    let damaged = DAMAGES.map(Record::Damaged);
    for record in [Record::Old].into_iter().chain(damaged) {
        for shape in SHAPES {
            an_overwrite_beside(record, shape, |_, _| true).await;
        }
    }
}

/// The drain's own record is damaged before the step that reads its segment again. That step writes
/// another, whether the mark is as it was or the operator has put a `reclaiming` one in its place
/// meanwhile: GC finishes no reclaim beside a record it cannot read, so a drain that waited for GC
/// there would wait for good. The other repairs made by then are the next leg's.
#[tokio::test]
async fn a_record_damaged_inside_the_drain_holds_back_nothing_either() {
    let covers = |when, repair| !replaceable_inside_the_drain(when, repair);
    for record in DAMAGES.map(Record::DamagedInTheDrain) {
        an_overwrite_beside(record, Shape::Segmented, covers).await;
    }
}

/// The same, but the operator has repaired the mark by then, so that the step may replace it. It writes
/// its own there and leaves the record, which is now the one damaged row at the position: that holds
/// back its own fragment, and nothing else, until the operator clears it too.
#[tokio::test]
async fn a_damaged_record_beside_a_repaired_mark_holds_back_its_own_fragment_only() {
    let removal = REMOVALS[1];
    let when = When::InsideTheDrain;
    let readable = Removed::by(removal, Shape::Segmented, None, None).await;
    let readable = readable.collected(when, Repair::Clear).await;
    for record in DAMAGES.map(Record::DamagedInTheDrain) {
        let repairs = REPAIRS.into_iter();
        for repair in repairs.filter(|&repair| replaceable_inside_the_drain(when, repair)) {
            for damage in DAMAGES {
                let removed =
                    Removed::by(removal, Shape::Segmented, Some(damage), Some(record)).await;
                let at = format!("{} {repair:?}", removed.at);
                let left = removed.collected_once_the_record_is_cleared(repair).await;
                assert_eq!(left, readable, "{at}");
            }
        }
    }
}
