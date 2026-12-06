//! Issue #1083 — the one-time **orphan-identity cleanup** and the **migration gate** it opens
//! (proposal 0016 decision 4, `0016:1251-1282`; X111, `0016:2650`).
//!
//! GC judges a marked fragment by its mark's own stamp and, for a structured mark, its own event's
//! obligation. That is sound only once every mark names the event that last unreferenced its
//! fragment. Until a cleanup has proved it, and for one grace window after the instant it did, GC
//! holds every marked fragment.
//!
//! Every pass goes through [`reconcile_step`] with the contexts the deployed loop passes
//! (`crates/server/src/custodian.rs`): a reconstruction pass (every other input `None`, its
//! `now_millis` and its context's clock one source), and a GC pass of its own. Each builds its
//! leadership fence and context afresh. The store is `RedbMetadataStore::in_memory()` — with
//! `with_scan_cap(n)` where a leg says so — behind a wrapper that counts the cleanup's reads and
//! can run a production writer at a chosen point of its pass; beside it a placement-aware
//! chunk-store double that records when each fragment was reclaimed. Objects are written,
//! overwritten, unlinked, published and superseded by production functions
//! (`write_new_object`, `commit_overwrite`, `unlink`, `complete_upload`); restores go through
//! `reconcile_after_restore`.
//!
//! The cleanup's records are reached by their key bytes only — `custodian:orphan-identity:marker`
//! (`{"generation":G,"certified_at_millis":T}`), `…:position` and `…:lap` — and its verdicts
//! through the stored ledger and the audit seam (`wyrd.custodian.orphan-identity.audit`): this
//! file uses nothing the change adds, so it compiles against the base, where (G1) and (G2) fail.
//!
//! * **(G)** the gate: no valid marker ⇒ nothing marked reclaimed (G1); the base's live gap, a
//!   stale-marked prior superseded by Complete, flat and segmented (G2); a valid marker opens the
//!   keyed lookup one grace window after it certified (G3).
//! * **(J)** the per-mark rules, one fixture each (J1–J8, J5a, and the iteration-2 cycle). J6
//!   includes a mark whose token is an obligation of the very session staging its position but
//!   whose payload does not owe that record (blocked), and one whose payload does (left).
//! * **(R)** a drop races an unlink, an overwrite and a Complete; the namer moves between the
//!   class reading and the drop's re-read; (R2) a leave never rests on a torn reading, within a
//!   pass and between passes.
//! * **(K)** completion: unreadable records (K1) — among them a gap in a segmented root's segments,
//!   an obligation owing the staged records of a session no record lists, and an unreadable
//!   restore-fence record, under which no marker is valid; an interrupted lap,
//!   a damaged lap record and a pass whose lap moved under it (K2); a steady stream of
//!   unreferences (K3). (K4, bounded diagnostics, and P2, bounded evidence per position, are unit
//!   tests in `crates/custodian/src/orphan_identity.rs`: they need its types.)
//! * **(W)** the walk's stored position (W1): unusable ones restart the lap, and ones the walk could
//!   have ended a window on — a mark key whose mark is gone included — resume it; malformed ledger
//!   keys (W2).
//! * **(P)** paged classes past the backend's scan cap, a reading resumed inside one session's
//!   owned entries and inside a pending generation's segments (P1); the per-pass read bound (P3).
//! * **(T)** a restore invalidates the marker until the cleanup re-walks; a restore landing before
//!   the certification's commit leaves no marker at all.
//!
//! Every bound is stated here as a literal. Seeded Tier-0 DST of the cleanup's drop and
//! certification races is not here: deferred: #660 (the brief's out-of-scope list); this file
//! drives each race deterministically through the store wrapper instead.

#![forbid(unsafe_code)]

use std::collections::{BTreeMap, HashMap};
use std::fmt::Debug;
use std::future::Future;
use std::ops::Deref;
use std::pin::Pin;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use bytes::Bytes;
use tracing::field::{Field, Visit};
use tracing::instrument::WithSubscriber;
use tracing::Dispatch;
use tracing_subscriber::layer::Context;
use tracing_subscriber::prelude::*;
use wyrd_coordination_mem::MemCoordination;
use wyrd_core::metadata::{
    self as md, decode_orphan_mark, encode_orphan_mark, orphan_key, ChunkMap, ChunkRef, EcScheme,
    InodeId, InodeRecord, InodeState, OrphanMark, SegmentGroup,
};
use wyrd_core::multipart::complete::{
    complete_upload, CompleteRequest, NamedParts, PublishRequest,
};
use wyrd_core::multipart::create::{create_session, CreateRequest, CreateRuntime};
use wyrd_core::multipart::{
    self as mp, decode_owned_entry, decode_part_record, decode_part_summary,
    decode_retire_obligation, part_key, psum_key, retire_key, sidx_key, AttemptId, Budget,
    CompleteOutcome, CreateOutcome, Digest, OwnedEntry, PartNumber, PartSummary, RetireMode,
    RetireToken, StagedPlacement, UploadId,
};
use wyrd_core::write::{commit_overwrite, intent, plan_write, release, write_fragments};
use wyrd_custodian::gc::W_WRITE_MILLIS;
use wyrd_custodian::{
    reconcile_after_restore, reconcile_step, Custodian, ExpiredPendingPolicy, FencedZone,
    GcContext, ReconcileError, Reconciled, ReconstructionContext,
};
use wyrd_metadata_redb::RedbMetadataStore;
use wyrd_testkit::{Clock, ManualClock};
use wyrd_traits::{
    ChunkId, ChunkStore, CommitOutcome, DServerId, FragmentId, Health, MetadataStore,
    PlacementChunkStore, Result as StoreResult, WriteBatch,
};

// ─────────────────────────────── stated bounds and fixtures ───────────────────────────────

/// Where every rig's clock starts.
const T0: u64 = 10_000_000;
/// The orphan grace every GC pass here honours.
const GRACE: u64 = 60_000;
/// The stamp of a **stale** mark: a legacy mark stamped long before the clock, as a restored
/// image or an older custodian leaves one.
const STALE: u64 = 1_000;
/// How far the clock moves between two full passes of a leg that drives the loop.
const TICK: u64 = 5_000;
/// The cleanup's completion marker, its stored position and its lap, by key.
const MARKER_KEY: &[u8] = b"custodian:orphan-identity:marker";
const POSITION_KEY: &[u8] = b"custodian:orphan-identity:position";
const LAP_KEY: &[u8] = b"custodian:orphan-identity:lap";
/// The restore-fence generation record (`wyrd_core::multipart::MPUFENCE_KEY`): the cleanup's
/// first read of every pass.
const FENCE_KEY: &[u8] = b"mpufence";
/// The audit targets the cleanup and GC name what they did on.
const CLEANUP_AUDIT: &str = "wyrd.custodian.orphan-identity.audit";
const GC_AUDIT: &str = "wyrd.custodian.gc.audit";
/// The most store reads one pass of the cleanup makes (`READS_PER_PASS`), stated here.
const STATED_READS_PER_PASS: usize = 256;
/// The longest ledger key a stored position may be (`LEDGER_KEY_MAX_LEN`), stated here.
const STATED_LEDGER_KEY_MAX: usize = 10_000;
/// The most events one pass of the cleanup names before it only counts them (`NAMED_PER_PASS`).
const STATED_NAMED_PER_PASS: usize = 16;
const BUCKET: &str = "photos";
const ROOT: InodeId = 0;
const BUCKET_MARKER: &[u8] = br#"{"name":"photos","created_at_millis":1}"#;
const COMMITTED_AT: u64 = 1_500;
/// Bytes per chunk, for an object write and a planted part alike.
const CHUNK_LEN: u64 = 64;
/// Two data fragments and one parity: three positions a chunk, on servers 0, 1, 2.
const RS21: EcScheme = EcScheme::ReedSolomon { k: 2, m: 1 };
/// The lease a write takes, long past any leg's clock.
const LEASE_TTL: u64 = 100 * GRACE;

fn upload(n: u64) -> UploadId {
    UploadId::new(format!("{n:032x}")).unwrap()
}

fn attempt(n: u64) -> AttemptId {
    AttemptId::new(format!("{:032x}", 0xa77e_0000_u64 + n)).unwrap()
}

fn part(n: u32) -> PartNumber {
    PartNumber::new(n).unwrap()
}

fn name(key: &[u8]) -> String {
    let mut out = String::new();
    for &byte in key {
        match byte {
            b'\\' => out.push_str(r"\\"),
            0x20..=0x7e => out.push(byte as char),
            _ => out.push_str(&format!("\\x{byte:02x}")),
        }
    }
    out
}

fn digest_of(n: u32) -> Digest {
    let mut bytes = [0x3c; 32];
    bytes[..4].copy_from_slice(&n.to_be_bytes());
    Digest::from_bytes(bytes)
}

/// `count` RS(2,1) chunks from id `first`, each on servers `0, 1, 2`.
fn chunks_from(first: ChunkId, count: u64) -> Vec<ChunkRef> {
    (0..count)
        .map(|i| ChunkRef {
            id: first + ChunkId::from(i),
            scheme: RS21,
            len: CHUNK_LEN,
            placement: vec![0, 1, 2],
        })
        .collect()
}

type At = (DServerId, FragmentId);

/// Every fragment position `chunks` names, in order.
fn positions(chunks: &[ChunkRef]) -> Vec<At> {
    chunks
        .iter()
        .flat_map(|c| {
            c.fragments()
                .map(|(index, dserver)| (dserver, FragmentId { chunk: c.id, index }))
                .collect::<Vec<_>>()
        })
        .collect()
}

fn key_of(at: At) -> Vec<u8> {
    orphan_key(at.0, at.1)
}

/// A legacy mark stamped `at`, as stored.
fn legacy(at: u64) -> Bytes {
    encode_orphan_mark(&OrphanMark::legacy(at))
}

/// A structured mark of `event` stamped `at`, as stored.
fn structured(at: u64, event: &str) -> Bytes {
    encode_orphan_mark(&OrphanMark::structured(at, event).unwrap())
}

/// A `reclaiming` mark: GC decided this fragment's reclaim and has not finished it.
fn reclaiming(mark: OrphanMark) -> Bytes {
    encode_orphan_mark(&mark.into_reclaiming())
}

/// The `part:` value of a part over `chunks` with `digest`, in the codec's own spelling.
fn part_value(chunks: &[ChunkRef], digest: Digest) -> Bytes {
    let len: u64 = chunks.iter().map(|c| c.len).sum();
    let record = format!(
        "{{\"chunks\":{},\"len\":{len},\"digest\":\"{digest}\",\
         \"committed_at_millis\":{COMMITTED_AT},\"session_epoch\":0}}",
        String::from_utf8(md::encode(&chunks).to_vec()).unwrap()
    );
    let decoded = decode_part_record(record.as_bytes()).expect("a canonical part");
    assert_eq!(md::encode(&decoded), record.as_bytes());
    Bytes::from(record)
}

/// The puts planting part `n` of `id` over `chunks`: its `part:` record and `psum:` summary.
fn plant_part(id: &UploadId, n: u32, chunks: &[ChunkRef]) -> Vec<(Vec<u8>, Bytes)> {
    let digest = digest_of(n);
    let summary = PartSummary {
        chunks: chunks.len() as u32,
        len: chunks.iter().map(|c| c.len).sum(),
        digest,
        committed_at_millis: COMMITTED_AT,
    };
    let psum = md::encode(&summary);
    assert_eq!(decode_part_summary(&psum).unwrap(), summary);
    vec![
        (part_key(id, part(n)), part_value(chunks, digest)),
        (psum_key(id, part(n)), psum),
    ]
}

/// The owned staging entry of `chunk`, staged by part `n` of `id` at `placement`: its key and
/// value, checked to decode.
fn owned(id: &UploadId, n: u32, chunk: ChunkId, placement: Vec<DServerId>) -> (Vec<u8>, Bytes) {
    let staged = StagedPlacement::new(RS21, placement).unwrap();
    let entry = OwnedEntry::new(id.clone(), T0 + 100 * GRACE, staged).to_pending();
    let key = sidx_key(id, part(n), chunk);
    let value = md::encode(&entry);
    decode_owned_entry(&key, &value).expect("an owned entry");
    (key, value)
}

/// A `{chunks}` obligation's key and value for upload `n`'s part 1 — no session record behind it
/// — over `chunks`; the token's event too.
fn chunks_obligation(n: u64, chunks: &[ChunkRef]) -> (Vec<u8>, Bytes, String) {
    let token = RetireToken::Session {
        upload_id: upload(n),
        epoch: 0,
        part: Some((part(1), attempt(n))),
    };
    let key = retire_key(RetireMode::Bytes, &token);
    let value = format!(
        "{{\"chunks\":{}}}",
        String::from_utf8(md::encode(&chunks).to_vec()).unwrap()
    );
    let (_, _, payload) = decode_retire_obligation(&key, value.as_bytes()).expect("valid");
    assert_eq!(md::encode(&payload), value.as_bytes(), "canonical");
    (key, Bytes::from(value), token.to_string())
}

/// The completion marker as stored: its generation and its certification instant, read from the
/// spelling `{"generation":G,"certified_at_millis":T}`.
fn read_marker(value: &[u8]) -> (u64, u64) {
    let text = std::str::from_utf8(value).expect("a marker is text");
    let rest = text
        .strip_prefix("{\"generation\":")
        .unwrap_or_else(|| panic!("a marker: {text}"));
    let (generation, rest) = rest.split_once(",\"certified_at_millis\":").unwrap();
    let at = rest.strip_suffix('}').unwrap();
    (generation.parse().unwrap(), at.parse().unwrap())
}

// ─────────────────────────────── the store wrapper ───────────────────────────────

/// A production writer the wrapper runs at a chosen point of the cleanup's pass.
type Hook = Box<dyn FnOnce() -> Pin<Box<dyn Future<Output = ()> + Send>> + Send>;

fn hook<F, Fut>(f: F) -> Hook
where
    F: FnOnce() -> Fut + Send + 'static,
    Fut: Future<Output = ()> + Send + 'static,
{
    Box::new(move || Box::pin(f()))
}

/// One store read the cleanup made: a keyed read, or a page of a range.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Read {
    Get(Vec<u8>),
    Page {
        prefix: Vec<u8>,
        after: Option<Vec<u8>>,
    },
}

/// What the wrapper saw of the cleanup in the current reconstruction step: its reads — every one
/// from the first, the fence record's, to the step's end, since the cleanup runs last in the step
/// (`retirement::run`) — whether it has read a window of the ledger yet, and its drop attempts.
#[derive(Default)]
struct Tap {
    counting: bool,
    window_read: bool,
    reads: Vec<Read>,
    /// One per drop commit: `true` when the wrapper made it lose.
    drops: Vec<bool>,
}

/// `RedbMetadataStore` behind a wrapper. During a reconstruction step it taps the cleanup's reads,
/// and can: hide the `retire:` ledger from the drain's walk (the drain held off); run a hook just
/// before the cleanup's first scan of a class prefix after its window read, just before its first
/// keyed read of a key under a prefix after that, just before a drop commits, or just before the
/// commit that writes the lap's records — the certification (`true`) or a stored lap (`false`);
/// make drop commits lose; fail the cleanup's `n`-th read.
struct Store {
    inner: Arc<RedbMetadataStore>,
    recon: AtomicBool,
    hold_drain: AtomicBool,
    tap: Mutex<Tap>,
    at_scan: Mutex<Option<(Vec<u8>, Hook)>>,
    at_get: Mutex<Option<(Vec<u8>, Hook)>>,
    before_drop: Mutex<Option<Hook>>,
    before_lap_write: Mutex<Option<(bool, Hook)>>,
    lose_drops: AtomicUsize,
    fail_at: Mutex<Option<usize>>,
}

impl Store {
    fn new(inner: RedbMetadataStore) -> Self {
        Self {
            inner: Arc::new(inner),
            recon: AtomicBool::new(false),
            hold_drain: AtomicBool::new(false),
            tap: Mutex::new(Tap::default()),
            at_scan: Mutex::new(None),
            at_get: Mutex::new(None),
            before_drop: Mutex::new(None),
            before_lap_write: Mutex::new(None),
            lose_drops: AtomicUsize::new(0),
            fail_at: Mutex::new(None),
        }
    }

    fn begin(&self, recon: bool) {
        *self.tap.lock().unwrap() = Tap::default();
        self.recon.store(recon, Ordering::SeqCst);
    }

    fn end(&self) {
        self.recon.store(false, Ordering::SeqCst);
    }

    /// The cleanup's reads in the step that just ran.
    fn reads(&self) -> Vec<Read> {
        self.tap.lock().unwrap().reads.clone()
    }

    /// The cleanup's drop attempts in the step that just ran: how many, and how many lost.
    fn drops(&self) -> (usize, usize) {
        let tap = self.tap.lock().unwrap();
        (tap.drops.len(), tap.drops.iter().filter(|&&l| l).count())
    }

    /// Tap one read: the fence record's read begins the cleanup's, in a reconstruction step.
    fn tap(&self, read: Read) -> StoreResult<()> {
        if !self.recon.load(Ordering::SeqCst) {
            return Ok(());
        }
        let mut tap = self.tap.lock().unwrap();
        if !tap.counting && read == Read::Get(FENCE_KEY.to_vec()) {
            tap.counting = true;
        }
        if tap.counting {
            tap.reads.push(read);
            if *self.fail_at.lock().unwrap() == Some(tap.reads.len()) {
                return Err("an injected store fault".into());
            }
        }
        Ok(())
    }
}

#[async_trait]
impl MetadataStore for Store {
    async fn get(&self, key: &[u8]) -> StoreResult<Option<Bytes>> {
        self.tap(Read::Get(key.to_vec()))?;
        let run = {
            let tap = self.tap.lock().unwrap();
            let mut armed = self.at_get.lock().unwrap();
            match armed.as_ref() {
                Some((prefix, _)) if tap.window_read && key.starts_with(prefix) => {
                    armed.take().map(|(_, h)| h)
                }
                _ => None,
            }
        };
        if let Some(run) = run {
            run().await;
        }
        self.inner.get(key).await
    }

    async fn scan(&self, prefix: &[u8]) -> StoreResult<Vec<(Vec<u8>, Bytes)>> {
        self.tap(Read::Page {
            prefix: prefix.to_vec(),
            after: None,
        })?;
        self.inner.scan(prefix).await
    }

    async fn scan_page(
        &self,
        prefix: &[u8],
        after: Option<&[u8]>,
        limit: usize,
    ) -> StoreResult<wyrd_traits::ScanPage> {
        if prefix == b"retire:" && self.hold_drain.load(Ordering::SeqCst) {
            return Ok((Vec::new(), None));
        }
        self.tap(Read::Page {
            prefix: prefix.to_vec(),
            after: after.map(<[u8]>::to_vec),
        })?;
        let run = {
            let mut tap = self.tap.lock().unwrap();
            if !tap.counting {
                None
            } else if prefix == b"orphan:" {
                tap.window_read = true;
                None
            } else if tap.window_read {
                let mut armed = self.at_scan.lock().unwrap();
                match armed.as_ref() {
                    Some((class, _)) if prefix.starts_with(class) => armed.take().map(|(_, h)| h),
                    _ => None,
                }
            } else {
                None
            }
        };
        if let Some(run) = run {
            run().await;
        }
        self.inner.scan_page(prefix, after, limit).await
    }

    async fn commit(&self, batch: WriteBatch) -> StoreResult<CommitOutcome> {
        // In a reconstruction step only the cleanup deletes a mark: the drain writes marks, and
        // GC — which deletes them — runs in passes of its own.
        let is_drop = self.recon.load(Ordering::SeqCst)
            && batch.deletes.iter().any(|k| k.starts_with(b"orphan:"));
        let writes = |key: &[u8]| batch.puts.iter().any(|(k, _)| k.as_slice() == key);
        let lap_write = match (writes(MARKER_KEY), writes(LAP_KEY)) {
            (true, _) => Some(true),
            (false, true) => Some(false),
            (false, false) => None,
        };
        if let Some(certify) = lap_write.filter(|_| self.recon.load(Ordering::SeqCst)) {
            let run = {
                let mut armed = self.before_lap_write.lock().unwrap();
                match armed.as_ref() {
                    Some((when, _)) if *when == certify => armed.take().map(|(_, h)| h),
                    _ => None,
                }
            };
            if let Some(run) = run {
                run().await;
            }
        }
        if is_drop {
            let run = self.before_drop.lock().unwrap().take();
            if let Some(run) = run {
                run().await;
            }
            let lose = self
                .lose_drops
                .fetch_update(Ordering::SeqCst, Ordering::SeqCst, |n| n.checked_sub(1))
                .is_ok();
            self.tap.lock().unwrap().drops.push(lose);
            if lose {
                return Ok(CommitOutcome::Conflict);
            }
        }
        self.inner.commit(batch).await
    }
}

// ─────────────────────────────── the D servers ───────────────────────────────

/// In-process D servers addressed by id, recording the clock's reading at every fragment a pass
/// deletes.
#[derive(Clone)]
struct Fleet {
    servers: Arc<Mutex<BTreeMap<DServerId, HashMap<FragmentId, Bytes>>>>,
    clock: ManualClock,
    reclaimed: Arc<Mutex<HashMap<At, u64>>>,
}

impl Fleet {
    fn serving(ids: impl IntoIterator<Item = DServerId>, clock: ManualClock) -> Self {
        let servers = ids.into_iter().map(|id| (id, HashMap::new())).collect();
        Self {
            servers: Arc::new(Mutex::new(servers)),
            clock,
            reclaimed: Arc::default(),
        }
    }

    fn put(&self, dserver: DServerId, frag: FragmentId, bytes: Bytes) {
        let mut servers = self.servers.lock().unwrap();
        servers
            .get_mut(&dserver)
            .expect("a server")
            .insert(frag, bytes);
    }

    fn holds(&self, at: At) -> bool {
        let servers = self.servers.lock().unwrap();
        servers
            .get(&at.0)
            .is_some_and(|held| held.contains_key(&at.1))
    }

    fn store_all(&self, chunks: &[ChunkRef]) {
        for (dserver, frag) in positions(chunks) {
            self.put(dserver, frag, Bytes::from(format!("{frag:?}")));
        }
    }

    fn ids(&self) -> Vec<DServerId> {
        self.servers.lock().unwrap().keys().copied().collect()
    }

    /// When a pass deleted the fragment at `at`, if one did.
    fn reclaimed_at(&self, at: At) -> Option<u64> {
        self.reclaimed.lock().unwrap().get(&at).copied()
    }
}

#[async_trait]
impl ChunkStore for Fleet {
    async fn put_fragment(&self, _: FragmentId, _: Bytes, _: Option<u64>) -> StoreResult<()> {
        Err("Fleet: a write must address a D server".into())
    }

    async fn get_fragment(&self, id: FragmentId) -> StoreResult<Option<Bytes>> {
        let servers = self.servers.lock().unwrap();
        Ok(servers.values().find_map(|held| held.get(&id).cloned()))
    }

    async fn list_fragments(&self) -> StoreResult<Vec<FragmentId>> {
        let servers = self.servers.lock().unwrap();
        Ok(servers.values().flat_map(|h| h.keys().copied()).collect())
    }

    async fn delete_fragment(&self, _: FragmentId) -> StoreResult<()> {
        Err("Fleet: a delete must address a D server".into())
    }

    async fn health(&self) -> StoreResult<Health> {
        Ok(Health::Healthy)
    }
}

#[async_trait]
impl PlacementChunkStore for Fleet {
    async fn get_fragment_at(
        &self,
        dserver: DServerId,
        id: FragmentId,
    ) -> StoreResult<Option<Bytes>> {
        let servers = self.servers.lock().unwrap();
        Ok(servers
            .get(&dserver)
            .and_then(|held| held.get(&id).cloned()))
    }

    async fn put_fragment_at(
        &self,
        dserver: DServerId,
        id: FragmentId,
        fragment: Bytes,
        _deadline_millis: Option<u64>,
    ) -> StoreResult<()> {
        self.put(dserver, id, fragment);
        Ok(())
    }
}

/// One D server of a [`Fleet`], as a pass's fleet lists it.
struct Server {
    id: DServerId,
    fleet: Fleet,
}

#[async_trait]
impl ChunkStore for Server {
    async fn put_fragment(&self, id: FragmentId, bytes: Bytes, _: Option<u64>) -> StoreResult<()> {
        self.fleet.put(self.id, id, bytes);
        Ok(())
    }

    async fn get_fragment(&self, id: FragmentId) -> StoreResult<Option<Bytes>> {
        let servers = self.fleet.servers.lock().unwrap();
        Ok(servers
            .get(&self.id)
            .and_then(|held| held.get(&id).cloned()))
    }

    async fn list_fragments(&self) -> StoreResult<Vec<FragmentId>> {
        let servers = self.fleet.servers.lock().unwrap();
        Ok(servers
            .get(&self.id)
            .map(|h| h.keys().copied().collect())
            .unwrap_or_default())
    }

    async fn delete_fragment(&self, id: FragmentId) -> StoreResult<()> {
        let held = {
            let mut servers = self.fleet.servers.lock().unwrap();
            servers.get_mut(&self.id).and_then(|h| h.remove(&id))
        };
        if held.is_some() {
            let now = self.fleet.clock.now_millis();
            self.fleet
                .reclaimed
                .lock()
                .unwrap()
                .entry((self.id, id))
                .or_insert(now);
        }
        Ok(())
    }

    async fn health(&self) -> StoreResult<Health> {
        Ok(Health::Healthy)
    }
}

// ─────────────────────────────── the audit seam ───────────────────────────────

/// One audit event: its target and its fields as text.
type Event = (String, HashMap<String, String>);

/// The cleanup's and GC's audit events, captured by a subscriber attached to each pass's future.
#[derive(Clone, Default)]
struct Audit(Arc<Mutex<Vec<Event>>>);

impl<S: tracing::Subscriber> tracing_subscriber::Layer<S> for Audit {
    fn on_event(&self, event: &tracing::Event<'_>, _ctx: Context<'_, S>) {
        let target = event.metadata().target();
        if target == CLEANUP_AUDIT || target == GC_AUDIT {
            let mut fields = FieldText(HashMap::new());
            event.record(&mut fields);
            self.0.lock().unwrap().push((target.to_owned(), fields.0));
        }
    }
}

struct FieldText(HashMap<String, String>);

impl Visit for FieldText {
    fn record_str(&mut self, field: &Field, value: &str) {
        self.0.insert(field.name().to_owned(), value.to_owned());
    }

    fn record_u64(&mut self, field: &Field, value: u64) {
        self.0.insert(field.name().to_owned(), value.to_string());
    }

    fn record_bool(&mut self, field: &Field, value: bool) {
        self.0.insert(field.name().to_owned(), value.to_string());
    }

    fn record_debug(&mut self, field: &Field, value: &dyn Debug) {
        self.0.insert(field.name().to_owned(), format!("{value:?}"));
    }
}

impl Audit {
    fn dispatch(&self) -> Dispatch {
        Dispatch::new(tracing_subscriber::registry().with(self.clone()))
    }

    /// Every event captured since the last call, and empties the capture.
    fn take(&self) -> Vec<Event> {
        std::mem::take(&mut *self.0.lock().unwrap())
    }
}

/// The cleanup's events of `action` among `events`.
fn cleanup<'e>(events: &'e [Event], action: &str) -> Vec<&'e HashMap<String, String>> {
    events
        .iter()
        .filter(|(target, fields)| {
            target == CLEANUP_AUDIT && fields.get("action").map(String::as_str) == Some(action)
        })
        .map(|(_, fields)| fields)
        .collect()
}

/// Whether the cleanup named the mark at `at` with `action` among `events`.
fn names_position(events: &[Event], action: &str, at: At) -> bool {
    let position = name(&key_of(at));
    cleanup(events, action)
        .iter()
        .any(|fields| fields.get("position") == Some(&position))
}

/// The record the cleanup named blocking the mark at `at` among `events`.
fn blocked_by(events: &[Event], at: At) -> Option<String> {
    let position = name(&key_of(at));
    cleanup(events, "orphan-identity-blocked")
        .iter()
        .find(|fields| fields.get("position") == Some(&position))
        .and_then(|fields| fields.get("record").cloned())
}

// ─────────────────────────────── the world and the rig ───────────────────────────────

/// What a production writer acts on: the store (unwrapped), the fleet, the one clock, the chunk
/// ids a write mints.
#[derive(Clone)]
struct World {
    meta: Arc<RedbMetadataStore>,
    fleet: Fleet,
    clock: ManualClock,
    next_chunk: Arc<AtomicU64>,
}

/// Create's runtime: one fixed identity, no jitter, no wait.
struct Fixed(Option<(UploadId, md::SegmentNonce)>);

impl CreateRuntime for Fixed {
    fn mint(&mut self) -> (UploadId, md::SegmentNonce) {
        self.0.take().expect("one identity per create")
    }

    fn jitter(&mut self) -> u64 {
        0
    }

    fn wait(&mut self, _millis: u64) -> impl Future<Output = ()> + Send {
        std::future::ready(())
    }
}

/// A profile Create and Complete accept.
fn profile() -> Budget {
    let json = "{\"w_ref\":16,\"max_part_chunks\":1,\"max_parts_per_session\":1,\
                \"max_inflight_parts\":1,\"max_staged_chunks\":1}";
    md::decode(json.as_bytes()).expect("a legal profile")
}

impl World {
    fn now(&self) -> u64 {
        self.clock.now_millis()
    }

    async fn plant(&self, puts: Vec<(Vec<u8>, Bytes)>) {
        for chunk in puts.chunks(400) {
            let mut batch = WriteBatch::new();
            batch.puts.extend(chunk.iter().cloned());
            assert_eq!(
                self.meta.commit(batch).await.unwrap(),
                CommitOutcome::Committed
            );
        }
    }

    async fn remove(&self, keys: Vec<Vec<u8>>) {
        let mut batch = WriteBatch::new();
        batch.deletes.extend(keys);
        assert_eq!(
            self.meta.commit(batch).await.unwrap(),
            CommitOutcome::Committed
        );
    }

    async fn value(&self, key: &[u8]) -> Option<Bytes> {
        self.meta.get(key).await.unwrap()
    }

    async fn under(&self, prefix: &[u8]) -> BTreeMap<Vec<u8>, Bytes> {
        let mut records = BTreeMap::new();
        let mut after: Option<Vec<u8>> = None;
        loop {
            let (page, next) = self
                .meta
                .scan_page(prefix, after.as_deref(), 10_000)
                .await
                .unwrap();
            records.extend(page);
            match next {
                None => return records,
                Some(next) => after = Some(next),
            }
        }
    }

    async fn mark(&self, at: At) -> Option<Bytes> {
        self.value(&key_of(at)).await
    }

    async fn plant_mark(&self, at: At, value: Bytes) {
        self.plant(vec![(key_of(at), value)]).await;
    }

    /// The committed root of `inode`.
    async fn root(&self, inode: InodeId) -> InodeRecord {
        md::decode(&self.value(&md::inode_key(inode)).await.expect("the inode")).unwrap()
    }

    /// The chunks the flat root of `inode` names.
    async fn flat(&self, inode: InodeId) -> Vec<ChunkRef> {
        self.root(inode)
            .await
            .chunk_map
            .as_flat()
            .expect("a flat root")
            .to_vec()
    }

    /// Fresh chunk ids, `count` of them from the first.
    fn mint(&self, count: u64) -> ChunkId {
        ChunkId::from(self.next_chunk.fetch_add(count, Ordering::SeqCst))
    }

    /// Write `object` new, under `inode`: `chunks` RS(2,1) chunks through the production write
    /// (`write::write_new_object`, identity placement on servers 0–2). The chunks it published.
    async fn write(&self, object: &str, inode: InodeId, chunks: u64) -> Vec<ChunkRef> {
        let data = vec![0x61_u8; (chunks * CHUNK_LEN) as usize];
        let clock = self.clock.clone();
        let next = Arc::clone(&self.next_chunk);
        let outcome = wyrd_core::write::write_new_object(
            &*self.meta,
            &self.fleet,
            ROOT,
            object,
            inode,
            &data,
            CHUNK_LEN as usize,
            RS21,
            move || clock.now_millis(),
            LEASE_TTL,
            move || ChunkId::from(next.fetch_add(1, Ordering::SeqCst)),
        )
        .await
        .unwrap();
        assert_eq!(outcome, CommitOutcome::Committed);
        self.flat(inode).await
    }

    /// Overwrite the flat object at `inode` through the production overwrite
    /// (`write::commit_overwrite`, which marks the prior's fragments in its commit) at the clock's
    /// reading. The chunks it published.
    async fn overwrite(&self, inode: InodeId) -> Vec<ChunkRef> {
        let prior = self.root(inode).await;
        let data = vec![0x62_u8; (2 * CHUNK_LEN) as usize];
        let next = Arc::clone(&self.next_chunk);
        let plan = plan_write(&data, CHUNK_LEN as usize, RS21, move || {
            ChunkId::from(next.fetch_add(1, Ordering::SeqCst))
        })
        .unwrap();
        intent(&*self.meta, &plan, self.now() + LEASE_TTL)
            .await
            .unwrap();
        write_fragments(&self.fleet, &plan).await.unwrap();
        let outcome = commit_overwrite(&*self.meta, inode, &prior, &plan, self.now())
            .await
            .unwrap();
        assert_eq!(outcome, CommitOutcome::Committed);
        release(&*self.meta, &plan).await.unwrap();
        self.flat(inode).await
    }

    /// Unlink `object` through the production inline unlink (`metadata::unlink`, which marks the
    /// object's fragments in its commit) at the clock's reading.
    async fn unlink(&self, object: &str) {
        let unlinked = md::unlink(&*self.meta, ROOT, object, self.now())
            .await
            .unwrap()
            .expect("the name is bound");
        assert_eq!(unlinked.outcome, CommitOutcome::Committed);
    }

    /// A session made by the production Create, numbered `n`, targeting `object`.
    async fn session(&self, n: u64, object: &str) -> UploadId {
        let request = CreateRequest {
            bucket: BUCKET,
            parent: ROOT,
            object,
            content_type: None,
            created_at_millis: 1_000,
            clock_source: "wall",
        };
        let nonce = md::SegmentNonce::new(format!("{:032x}", 0x5e60_0000 + n)).unwrap();
        let created = create_session(
            &*self.meta,
            &profile(),
            &request,
            &mut Fixed(Some((upload(n), nonce))),
        )
        .await
        .unwrap();
        let CreateOutcome::Created { upload_id } = created else {
            panic!("expected Created, got {created:?}");
        };
        upload_id
    }

    /// Plant `parts` of `id` (each a part number and its chunks), their fragments on the fleet.
    async fn plant_parts(&self, id: &UploadId, parts: &[(u32, Vec<ChunkRef>)]) {
        let mut puts = Vec::new();
        for (n, chunks) in parts {
            puts.extend(plant_part(id, *n, chunks));
            self.fleet.store_all(chunks);
        }
        self.plant(puts).await;
    }

    /// The production Complete of `id` at `object`, naming `named`, publishing under `inode` when
    /// the name is free and superseding the root the name is bound to otherwise.
    async fn complete(&self, id: &UploadId, object: &str, named: &[u32], inode: InodeId) {
        let list = NamedParts::new(named.iter().map(|&n| (part(n), digest_of(n))).collect());
        let request = CompleteRequest {
            bucket: BUCKET,
            parent: ROOT,
            object,
            parts: &list.unwrap(),
            fenced_at_millis: 2_000,
            clock_source: "wall",
        };
        let publish = PublishRequest {
            fresh_inode: inode,
            completed_at_millis: 3_000,
        };
        let outcome = complete_upload(&*self.meta, id, &request, &publish).await;
        assert!(
            matches!(outcome, Ok(CompleteOutcome::Published(_))),
            "{outcome:?}"
        );
    }

    /// Session `n` creates, stages `parts` and Completes them at `object` under `inode` (or over
    /// the root the name is bound to).
    async fn publish(&self, n: u64, object: &str, parts: &[(u32, Vec<ChunkRef>)], inode: InodeId) {
        let id = self.session(n, object).await;
        self.plant_parts(&id, parts).await;
        let named: Vec<u32> = parts.iter().map(|(number, _)| *number).collect();
        self.complete(&id, object, &named, inode).await;
    }

    /// Session `n` supersedes the root at `object` with one fresh one-chunk part through the
    /// production Complete. The `retire:bytes:g:` obligation the flip installed for the prior.
    async fn supersede(&self, n: u64, object: &str, inode: InodeId) -> Vec<u8> {
        let before = self.under(b"retire:bytes:g:").await;
        let fresh = chunks_from(self.mint(1), 1);
        self.publish(n, object, &[(1, fresh)], inode).await;
        let after = self.under(b"retire:bytes:g:").await;
        let mut installed: Vec<_> = after.keys().filter(|k| !before.contains_key(*k)).collect();
        assert_eq!(installed.len(), 1, "the superseded generation's obligation");
        installed.pop().unwrap().clone()
    }

    fn servers(&self) -> Vec<Server> {
        self.fleet
            .ids()
            .into_iter()
            .map(|id| Server {
                id,
                fleet: self.fleet.clone(),
            })
            .collect()
    }

    /// The production post-restore pass (`reconcile_after_restore`) over the store itself, at the
    /// clock's reading — as an operator's restore run lands, outside the wrapper.
    async fn restore_outside(&self) {
        let servers = self.servers();
        let fleet: Vec<(DServerId, &dyn ChunkStore)> = servers
            .iter()
            .map(|s| (s.id, s as &dyn ChunkStore))
            .collect();
        let ctx = GcContext {
            meta: &*self.meta,
            fleet: &fleet,
            grace_window_millis: GRACE,
            expired_pending: ExpiredPendingPolicy::Defer,
        };
        reconcile_after_restore(&ctx, self.now())
            .await
            .expect("the post-restore pass");
    }

    /// One reconstruction pass over the store itself, as another custodian's runs — a deposed
    /// leader's pass still in flight — outside the wrapper.
    async fn pass_outside(&self) -> Reconciled {
        let (zone, custodian) = elect().await;
        let servers = self.servers();
        let fleet: Vec<(DServerId, &dyn ChunkStore)> = servers
            .iter()
            .map(|s| (s.id, s as &dyn ChunkStore))
            .collect();
        let topology = wyrd_core::placement::Topology::default();
        let ctx = ReconstructionContext {
            meta: &*self.meta,
            fleet: &fleet,
            topology: &topology,
            unreachable: &[],
            clock: &self.clock,
            staged_write_window_millis: W_WRITE_MILLIS,
            operator_fleet_size: fleet.len(),
            tombstone: wyrd_custodian::Tombstone::Retain,
        };
        reconcile_step(
            &zone,
            &custodian,
            None,
            None,
            Some(&ctx),
            None,
            None,
            self.now(),
        )
        .await
        .expect("the other custodian's pass")
    }

    /// A segmented object published by session `n`'s production Complete under `inode`: two parts
    /// of a hundred RS(2,1) chunks each. Its chunks, and the root's segment group.
    async fn segmented(
        &self,
        n: u64,
        object: &str,
        inode: InodeId,
    ) -> (Vec<ChunkRef>, SegmentGroup) {
        let first = self.mint(200);
        let parts = vec![
            (1, chunks_from(first, 100)),
            (2, chunks_from(first + 100, 100)),
        ];
        self.publish(n, object, &parts, inode).await;
        let root = self.root(inode).await;
        let ChunkMap::Segmented(map) = &root.chunk_map else {
            panic!("a segmented root");
        };
        let chunks = parts.into_iter().flat_map(|(_, c)| c).collect();
        (chunks, map.group().clone())
    }
}

/// One store, one fleet of three D servers, one clock — the deployed loop's one time source — and
/// the audit seam.
struct Rig {
    world: World,
    store: Store,
    audit: Audit,
}

impl Deref for Rig {
    type Target = World;

    fn deref(&self) -> &World {
        &self.world
    }
}

impl Rig {
    async fn new() -> Self {
        Self::over(RedbMetadataStore::in_memory().unwrap()).await
    }

    /// A rig whose backend's page cap is `cap` (`with_scan_cap`).
    async fn capped(cap: usize) -> Self {
        Self::over(RedbMetadataStore::in_memory().unwrap().with_scan_cap(cap)).await
    }

    async fn over(inner: RedbMetadataStore) -> Self {
        let store = Store::new(inner);
        let clock = ManualClock::new(T0);
        let world = World {
            meta: Arc::clone(&store.inner),
            fleet: Fleet::serving(0..3, clock.clone()),
            clock,
            next_chunk: Arc::new(AtomicU64::new(1_000_000)),
        };
        let rig = Self {
            world,
            store,
            audit: Audit::default(),
        };
        rig.plant(vec![(
            md::bucket_key(BUCKET),
            Bytes::from_static(BUCKET_MARKER),
        )])
        .await;
        rig
    }

    /// One reconstruction pass as the deployed loop runs it (`custodian.rs`, the reconstruction
    /// context): the drain and the cleanup ride its retirement leg.
    async fn step(&self) -> Result<Reconciled, ReconcileError> {
        let (zone, custodian) = elect().await;
        let servers = self.servers();
        let fleet: Vec<(DServerId, &dyn ChunkStore)> = servers
            .iter()
            .map(|s| (s.id, s as &dyn ChunkStore))
            .collect();
        let topology = wyrd_core::placement::Topology::default();
        let ctx = ReconstructionContext {
            meta: &self.store,
            fleet: &fleet,
            topology: &topology,
            unreachable: &[],
            clock: &self.clock,
            staged_write_window_millis: W_WRITE_MILLIS,
            operator_fleet_size: fleet.len(),
            tombstone: wyrd_custodian::Tombstone::Retain,
        };
        let now = self.now();
        self.store.begin(true);
        let outcome = reconcile_step(&zone, &custodian, None, None, Some(&ctx), None, None, now)
            .with_subscriber(self.audit.dispatch())
            .await;
        self.store.end();
        outcome
    }

    /// A reconstruction pass that must not fail.
    async fn pass(&self) -> Reconciled {
        self.step().await.expect("the pass never fails")
    }

    fn gc_context<'a>(&'a self, fleet: &'a [(DServerId, &'a dyn ChunkStore)]) -> GcContext<'a> {
        GcContext {
            meta: &self.store,
            fleet,
            grace_window_millis: GRACE,
            expired_pending: ExpiredPendingPolicy::Defer,
        }
    }

    /// One GC pass over the whole fleet at the clock's reading (`custodian.rs`, the GC context):
    /// no reconstruction context, so no drain and no cleanup.
    async fn gc(&self) -> Reconciled {
        let (zone, custodian) = elect().await;
        let servers = self.servers();
        let fleet: Vec<(DServerId, &dyn ChunkStore)> = servers
            .iter()
            .map(|s| (s.id, s as &dyn ChunkStore))
            .collect();
        let ctx = self.gc_context(&fleet);
        let now = self.now();
        self.store.begin(false);
        reconcile_step(&zone, &custodian, Some(&ctx), None, None, None, None, now)
            .with_subscriber(self.audit.dispatch())
            .await
            .expect("the GC pass never fails")
    }

    /// GC passes **before the drain**: GC only, `n` of them, at the clock's reading.
    async fn gc_only(&self, n: usize) {
        for _ in 0..n {
            self.gc().await;
        }
    }

    /// The production post-restore pass (`reconcile_after_restore`) at the clock's reading.
    async fn restore(&self) {
        let servers = self.servers();
        let fleet: Vec<(DServerId, &dyn ChunkStore)> = servers
            .iter()
            .map(|s| (s.id, s as &dyn ChunkStore))
            .collect();
        let ctx = self.gc_context(&fleet);
        reconcile_after_restore(&ctx, self.now())
            .await
            .expect("the post-restore pass");
    }

    /// The stored marker's generation and certification instant, if one is stored.
    async fn marker(&self) -> Option<(u64, u64)> {
        self.value(MARKER_KEY).await.map(|v| read_marker(&v))
    }

    /// Reconstruction passes until a marker is stored, at most `max`, the clock moving `tick`
    /// before each. The passes it took, and every event they named.
    async fn until_marker(&self, max: usize, tick: u64) -> (usize, Vec<Event>) {
        let mut events = Vec::new();
        for pass in 1..=max {
            self.clock.advance(tick);
            self.pass().await;
            events.extend(self.audit.take());
            if self.marker().await.is_some() {
                return (pass, events);
            }
        }
        panic!("no marker within {max} passes: {events:?}");
    }

    /// `n` reconstruction passes, none of which writes a marker; every event they named.
    async fn no_marker(&self, n: usize) -> Vec<Event> {
        let mut events = Vec::new();
        for _ in 0..n {
            self.pass().await;
            events.extend(self.audit.take());
            assert_eq!(self.marker().await, None, "no marker: {events:?}");
        }
        events
    }

    fn assert_kept(&self, all: &[At]) {
        for &at in all {
            assert!(self.fleet.holds(at), "{at:?} was reclaimed");
        }
    }

    fn assert_gone(&self, all: &[At]) {
        for &at in all {
            assert!(!self.fleet.holds(at), "{at:?} survived");
        }
    }
}

async fn elect() -> (FencedZone, Custodian) {
    let coord = MemCoordination::new();
    let custodian = Custodian::elect(&coord, "zone-orphan-identity")
        .await
        .expect("leader election over the in-memory coordination seam");
    let mut zone = FencedZone::new();
    zone.install(custodian.leadership());
    (zone, custodian)
}

/// Fragments with marks and no record: `count` RS(2,1) chunks' fragments on the fleet, the first
/// position of each marked `value(i)`. The marked positions.
async fn unnamed_marks(rig: &Rig, count: u64, value: impl Fn(u64) -> Bytes) -> Vec<At> {
    let chunks = chunks_from(rig.mint(count), count);
    rig.fleet.store_all(&chunks);
    let mut marked = Vec::new();
    let mut puts = Vec::new();
    for (i, chunk) in chunks.iter().enumerate() {
        let at = positions(std::slice::from_ref(chunk))[0];
        puts.push((key_of(at), value(i as u64)));
        marked.push(at);
    }
    rig.plant(puts).await;
    marked
}

/// The event the obligation at `key` marks with: its retirement token.
fn event_of(key: &[u8]) -> String {
    name(key)
        .strip_prefix("retire:bytes:")
        .expect("a bytes obligation")
        .to_owned()
}

/// Full passes — a reconstruction pass, then a GC pass, the clock [`TICK`] on before each — until
/// every fragment of `prior` is gone and the obligation at `key` with it, at most `max` of them.
///
/// Before every GC pass it reads the mark at each position of `prior`, and keeps the stamp of the
/// latest one that names the obligation's event: the drain's mark. Each fragment of `prior` must be
/// reclaimed only once such a mark is stored, at least [`GRACE`] after that mark's stamp, and at
/// least [`GRACE`] after the marker's certification. The passes it took.
async fn drive_to_reclaim(rig: &Rig, prior: &[At], key: &[u8], max: usize) -> usize {
    let event = event_of(key);
    let mut drained: HashMap<At, u64> = HashMap::new();
    for pass in 1..=max {
        rig.clock.advance(TICK);
        rig.pass().await;
        for &at in prior {
            if let Some(stored) = rig.mark(at).await {
                let mark = decode_orphan_mark(&stored).expect("a mark of one of the three shapes");
                if mark.event() == Some(event.as_str()) {
                    drained.insert(at, mark.orphaned_at_millis());
                }
            }
        }
        rig.gc().await;
        let certified = rig.marker().await.map(|(_, at)| at);
        for &at in prior {
            let Some(reclaimed) = rig.fleet.reclaimed_at(at) else {
                continue;
            };
            let stamp = drained
                .get(&at)
                .unwrap_or_else(|| panic!("{at:?} reclaimed at {reclaimed} with no drain mark"));
            assert!(
                reclaimed >= stamp + GRACE,
                "{at:?} reclaimed at {reclaimed}, inside the grace of the drain's mark at {stamp}"
            );
            let certified = certified.expect("reclaimed with no marker");
            assert!(
                reclaimed >= certified + GRACE,
                "{at:?} reclaimed at {reclaimed}, inside the grace after the marker at {certified}"
            );
        }
        let gone = prior.iter().all(|&at| !rig.fleet.holds(at));
        if gone && rig.value(key).await.is_none() {
            return pass;
        }
    }
    panic!("the prior was not reclaimed within {max} full passes");
}

// ─────────────────────────────── (G) the gate ───────────────────────────────

/// **(G1)** With no valid marker GC reclaims no marked fragment, whatever the mark's age or shape.
/// Six fragments no record names carry a stale legacy mark, legacy marks past and inside their
/// grace, a structured mark whose obligation is gone, and two `reclaiming` marks. With no marker,
/// then with stored values that are not a valid marker — a non-canonical number, a spelling with a
/// space, another restore-fence generation, bytes that are no marker — GC passes far past every
/// stamp keep every fragment and every mark byte-identical, and name the closed gate on their
/// audit seam.
#[tokio::test]
async fn g1_with_no_valid_marker_gc_reclaims_no_marked_fragment() {
    let rig = Rig::new().await;
    let shapes = [
        legacy(STALE),
        legacy(T0 - 2 * GRACE),
        legacy(T0),
        structured(STALE, "g:77:1"),
        reclaiming(OrphanMark::legacy(STALE)),
        reclaiming(OrphanMark::structured(STALE, "g:78:1").unwrap()),
    ];
    let marked = unnamed_marks(&rig, shapes.len() as u64, |i| shapes[i as usize].clone()).await;
    let ledger = rig.under(b"orphan:").await;
    rig.clock.advance(10 * GRACE);

    let invalid: [Option<&str>; 5] = [
        None,
        Some(r#"{"generation":0,"certified_at_millis":01}"#),
        Some(r#"{"generation": 0,"certified_at_millis":0}"#),
        Some(r#"{"generation":1,"certified_at_millis":0}"#),
        Some("certified"),
    ];
    for value in invalid {
        if let Some(value) = value {
            rig.plant(vec![(MARKER_KEY.to_vec(), Bytes::from(value))])
                .await;
        }
        rig.gc_only(2).await;
        rig.assert_kept(&marked);
        assert_eq!(
            rig.under(b"orphan:").await,
            ledger,
            "{value:?}: marks byte-identical"
        );
        let events = rig.audit.take();
        let closed: Vec<_> = events
            .iter()
            .filter(|(target, fields)| {
                target == GC_AUDIT
                    && fields.get("action").map(String::as_str)
                        == Some("orphan-identity-gate-closed")
            })
            .collect();
        assert_eq!(
            closed.len(),
            2,
            "{value:?}: the closed gate, named every pass"
        );
        assert!(closed
            .iter()
            .all(|(_, f)| f.get("reason").map(String::as_str) == Some("no-valid-marker")));
    }
}

/// **(G2, flat)** The base's live gap. A committed flat object written by the production write,
/// one of whose fragments carries a stale mark, is superseded by the production Complete, which
/// installs one `retire:bytes:g:` obligation and marks nothing. GC passes before the drain, the
/// clock far past the stale stamp's grace, reclaim **none** of the prior's fragments (on the base
/// they reclaim the stale-marked one). Then full passes: the cleanup writes its marker, the drain
/// marks every fragment of the prior, and GC reclaims each only once the drain's mark is stored and
/// a grace window past both that mark's stamp and the marker's instant. All are gone within twenty
/// full passes.
#[tokio::test]
async fn g2_a_stale_marked_flat_prior_superseded_by_complete_is_never_reclaimed_early() {
    let rig = Rig::new().await;
    let object = "photos/g2-flat";
    let prior = positions(&rig.write(object, 50, 2).await);
    rig.plant_mark(prior[0], legacy(STALE)).await;
    let key = rig.supersede(1, object, 50).await;

    rig.gc_only(3).await;
    rig.assert_kept(&prior);

    let passes = drive_to_reclaim(&rig, &prior, &key, 20).await;
    assert!(passes <= 20);
    rig.assert_gone(&prior);
    assert!(rig.marker().await.is_some());
}

/// **(G2, segmented)** The same for a segmented prior: two parts of a hundred chunks published by
/// the production Complete as a segmented root, its parts' records retired as the records drain
/// retires them (their exact deletes), one fragment stale-marked, then superseded by a second
/// Complete. GC passes before the drain reclaim none of its six hundred fragments; full passes
/// reclaim each only past the grace of the drain's mark and of the marker, all within forty.
#[tokio::test]
async fn g2_a_stale_marked_segmented_prior_superseded_by_complete_is_never_reclaimed_early() {
    let rig = Rig::new().await;
    let object = "photos/g2-segmented";
    let (chunks, _) = rig.segmented(1, object, 60).await;
    retire_part_records(&rig, &upload(1), &[1, 2]).await;
    let prior = positions(&chunks);
    rig.plant_mark(prior[0], legacy(STALE)).await;
    let key = rig.supersede(2, object, 60).await;

    rig.gc_only(3).await;
    rig.assert_kept(&prior);

    drive_to_reclaim(&rig, &prior, &key, 40).await;
    rig.assert_gone(&prior);
}

/// The records drain's exact deletes for the published parts `parts` of `id`: their `part:` and
/// `psum:` keys (`retirement.rs`, the records step).
async fn retire_part_records(rig: &Rig, id: &UploadId, parts: &[u32]) {
    let mut keys = Vec::new();
    for &n in parts {
        keys.push(part_key(id, part(n)));
        keys.push(psum_key(id, part(n)));
    }
    rig.remove(keys).await;
}

/// **(G3)** With a valid marker, and the clock one grace window past the instant it certified,
/// GC's keyed lookup works as on the base. An object unlinked at `T0` (legacy marks) and a
/// `{chunks}` obligation whose first position carries its own event's mark; the drain held off.
/// The cleanup certifies at `C = T0 + GRACE`, leaving both. A GC pass at `C + GRACE - 1` holds
/// everything, though every unlink mark is past its own grace, and names the gate closed
/// `within-certification-grace`; a pass at `C + GRACE` reclaims the unlinked object and keeps the
/// draining retirement's fragment (`draining-retirement`); once the drain runs, its marks' grace
/// governs.
#[tokio::test]
async fn g3_a_valid_marker_opens_the_keyed_lookup_one_grace_window_after_it_certified() {
    let rig = Rig::new().await;
    rig.store.hold_drain.store(true, Ordering::SeqCst);
    let unlinked = positions(&rig.write("photos/g3", 70, 1).await);
    rig.unlink("photos/g3").await;
    let owed_chunks = chunks_from(rig.mint(1), 1);
    rig.fleet.store_all(&owed_chunks);
    let owed = positions(&owed_chunks);
    let (key, value, event) = chunks_obligation(3, &owed_chunks);
    rig.plant(vec![
        (key.clone(), value),
        (key_of(owed[0]), structured(T0, &event)),
    ])
    .await;

    let (passes, events) = rig.until_marker(3, GRACE).await;
    assert_eq!(passes, 1, "one pass over three marks");
    let (generation, certified) = rig.marker().await.unwrap();
    assert_eq!((generation, certified), (0, T0 + GRACE));
    assert!(cleanup(&events, "orphan-identity-dropped").is_empty());
    assert!(cleanup(&events, "orphan-identity-blocked").is_empty());
    let certifications = cleanup(&events, "orphan-identity-certified");
    assert_eq!(certifications.len(), 1, "{certifications:?}");
    assert_eq!(certifications[0]["landed"], "true");
    assert_eq!(
        certifications[0]["certified_at_millis"],
        certified.to_string()
    );

    rig.clock.set(certified + GRACE - 1);
    rig.gc_only(2).await;
    rig.assert_kept(&unlinked);
    rig.assert_kept(&owed);
    let events = rig.audit.take();
    assert!(events.iter().any(|(target, f)| target == GC_AUDIT
        && f.get("reason").map(String::as_str) == Some("within-certification-grace")));

    rig.clock.set(certified + GRACE);
    rig.gc_only(2).await;
    rig.assert_gone(&unlinked);
    rig.assert_kept(&owed);

    rig.store.hold_drain.store(false, Ordering::SeqCst);
    rig.pass().await;
    assert_eq!(rig.value(&key).await, None, "drained");
    let drained_at = rig.now();
    rig.gc_only(2).await;
    rig.assert_kept(&owed[1..]);
    rig.clock.set(drained_at + GRACE);
    rig.gc_only(2).await;
    rig.assert_gone(&owed);
}

// ─────────────────────────────── (J) the per-mark rules ───────────────────────────────

/// The record the cleanup named dropping the mark at `at` among `events`.
fn dropped_by(events: &[Event], at: At) -> Option<String> {
    let position = name(&key_of(at));
    cleanup(events, "orphan-identity-dropped")
        .iter()
        .find(|fields| fields.get("position") == Some(&position))
        .and_then(|fields| fields.get("record").cloned())
}

/// A committed root planted by the production create (`metadata::create`) whose one RS(2,1) chunk
/// is placed on two servers, not three: a placement no walk can trust. Its fragments are on
/// servers 0 and 1. The positions a trusted placement would have.
async fn untrusted_root(rig: &Rig, object: &str, inode: InodeId) -> Vec<At> {
    let id = rig.mint(1);
    let record = InodeRecord {
        size: CHUNK_LEN,
        chunk_map: vec![ChunkRef {
            id,
            scheme: RS21,
            len: CHUNK_LEN,
            placement: vec![0, 1],
        }]
        .into(),
        state: InodeState::Committed,
        version: 1,
        ..Default::default()
    };
    let outcome = md::create(&*rig.meta, ROOT, object, inode, &record)
        .await
        .unwrap();
    assert_eq!(outcome, CommitOutcome::Committed);
    let at = positions(&chunks_from(id, 1));
    for &(dserver, frag) in &at[..2] {
        rig.fleet
            .put(dserver, frag, Bytes::from_static(b"fragment"));
    }
    at
}

/// **(J1, flat)** A stale mark on a fragment of a committed flat object, named by nothing else, is
/// **dropped**, naming the inode, and the lap certifies. GC keeps the fragment; the object's next
/// unreference (an unlink) marks it afresh, and GC reclaims it only past that mark's grace.
#[tokio::test]
async fn j1_a_committed_flat_reference_drops_the_stale_mark() {
    let rig = Rig::new().await;
    let all = positions(&rig.write("photos/j1", 80, 1).await);
    rig.plant_mark(all[0], legacy(STALE)).await;

    let (passes, events) = rig.until_marker(2, 0).await;
    assert_eq!(passes, 1);
    assert_eq!(rig.mark(all[0]).await, None, "dropped");
    assert_eq!(dropped_by(&events, all[0]), Some("inode:80".to_owned()));

    rig.clock.advance(2 * GRACE);
    rig.gc_only(2).await;
    rig.assert_kept(&all);
    rig.unlink("photos/j1").await;
    rig.clock.advance(GRACE - 1);
    rig.gc_only(2).await;
    rig.assert_kept(&all);
    rig.clock.advance(1);
    rig.gc_only(2).await;
    rig.assert_gone(&all);
}

/// The pages of `prefix` itself (not a range under it) among `reads`.
fn pages_of(reads: &[Read], prefix: &[u8]) -> usize {
    reads
        .iter()
        .filter(|r| matches!(r, Read::Page { prefix: p, .. } if p.as_slice() == prefix))
        .count()
}

/// **(J1, segmented)** The same on a segmented object published by the production Complete: once
/// its parts' records are retired by the records drain, the root names the position through its
/// `seg:` record alone, and the stale mark is dropped naming the inode; GC keeps every fragment. A
/// flat root after it on the same `inode:` page names a second stale mark, dropped in the same lap:
/// the segmented root's walk interrupts the page, and the rest of the page is read on from where it
/// stopped — the class's one page read once, never again after the walk.
#[tokio::test]
async fn j1_a_committed_segmented_reference_drops_the_stale_mark() {
    let rig = Rig::new().await;
    let (chunks, _) = rig.segmented(1, "photos/j1-seg", 81).await;
    let all = positions(&chunks);
    rig.plant_mark(all[0], legacy(STALE)).await;
    let after = positions(&rig.write("photos/j1-after", 82, 1).await);
    rig.plant_mark(after[0], legacy(STALE)).await;

    let (_, events) = rig.until_marker(6, TICK).await;
    assert!(
        rig.under(&mp::part_range(&upload(1))).await.is_empty(),
        "the records drained"
    );
    assert_eq!(rig.mark(all[0]).await, None, "dropped");
    assert_eq!(dropped_by(&events, all[0]), Some("inode:81".to_owned()));
    assert_eq!(rig.mark(after[0]).await, None, "dropped");
    assert_eq!(dropped_by(&events, after[0]), Some("inode:82".to_owned()));
    assert_eq!(
        pages_of(&rig.store.reads(), b"inode:"),
        1,
        "the certifying pass read the committed class's one page once"
    );
    rig.clock.advance(2 * GRACE);
    rig.gc_only(2).await;
    rig.assert_kept(&all);
}

/// **(J2)** A pending `retire:bytes:` obligation names the position through a trusted placement:
/// a flat and a segmented generation superseded by the production Complete, the drain held off.
/// The stale mark is dropped naming the obligation, and the lap certifies. Then the drain marks
/// the position, and GC reclaims nothing before those marks' grace. A `{chunks}` obligation after
/// the generation on the same `retire:bytes:` page names a second stale mark, dropped in the same
/// lap: a segmented generation's walk interrupts the page and the rest is read on from memory, the
/// class's one page read once.
#[tokio::test]
async fn j2_a_pending_obligation_drops_the_stale_mark_and_the_drain_marks_afresh() {
    for segmented in [false, true] {
        let rig = Rig::new().await;
        let object = "photos/j2";
        let prior = if segmented {
            let (chunks, _) = rig.segmented(1, object, 90).await;
            retire_part_records(&rig, &upload(1), &[1, 2]).await;
            positions(&chunks)
        } else {
            positions(&rig.write(object, 90, 2).await)
        };
        rig.plant_mark(prior[0], legacy(STALE)).await;
        rig.store.hold_drain.store(true, Ordering::SeqCst);
        let key = rig.supersede(2, object, 90).await;
        let later_chunks = chunks_from(rig.mint(1), 1);
        rig.fleet.store_all(&later_chunks);
        let later = positions(&later_chunks)[0];
        let (later_key, later_value, _) = chunks_obligation(40, &later_chunks);
        assert!(later_key > key, "after the generation, on the same page");
        rig.plant(vec![
            (later_key.clone(), later_value),
            (key_of(later), legacy(STALE)),
        ])
        .await;

        let (_, events) = rig.until_marker(3, TICK).await;
        assert_eq!(
            rig.mark(prior[0]).await,
            None,
            "segmented {segmented}: dropped"
        );
        assert_eq!(
            dropped_by(&events, prior[0]),
            Some(name(&key)),
            "segmented {segmented}"
        );
        assert_eq!(rig.mark(later).await, None, "segmented {segmented}");
        assert_eq!(
            dropped_by(&events, later),
            Some(name(&later_key)),
            "segmented {segmented}"
        );
        assert_eq!(
            pages_of(&rig.store.reads(), b"retire:bytes:"),
            1,
            "segmented {segmented}: the pending class's one page read once"
        );

        rig.store.hold_drain.store(false, Ordering::SeqCst);
        drive_to_reclaim(&rig, &prior, &key, 30).await;
    }
}

/// **(J3)** Staged namers, one state at a time, on one part of one session.
/// - **(J3a)** Only the staged class names the position — the part is committed, unpublished: the
///   mark is left byte-identical and every lap reports **blocked**, naming the `part:` record.
/// - **(J3b)** The production Complete publishes the part; its `part:`/`psum:` records await the
///   records drain (held off). The committed map and the staged class both name the position:
///   staged outranks, so **blocked**, naming the part record, never a drop.
/// - **(J3c)** The records drain retires the part's records; the published inode alone names the
///   position, so the stale mark is **dropped** naming it, and the lap writes the marker.
///
/// GC passes between the steps, the clock far past the stale stamp, reclaim nothing: the fragment
/// is named all along.
#[tokio::test]
async fn j3_a_staged_namer_blocks_until_the_records_drain_retires_it() {
    let rig = Rig::new().await;
    let object = "photos/j3";
    let id = rig.session(1, object).await;
    let chunks = chunks_from(rig.mint(1), 1);
    rig.plant_parts(&id, &[(1, chunks.clone())]).await;
    let all = positions(&chunks);
    let stale = legacy(STALE);
    rig.plant_mark(all[0], stale.clone()).await;
    let record = name(&part_key(&id, part(1)));

    let events = rig.no_marker(2).await;
    assert_eq!(blocked_by(&events, all[0]), Some(record.clone()), "J3a");
    assert_eq!(
        rig.mark(all[0]).await,
        Some(stale.clone()),
        "J3a: left byte-identical"
    );
    rig.clock.advance(2 * GRACE);
    rig.gc_only(2).await;
    rig.assert_kept(&all);

    rig.store.hold_drain.store(true, Ordering::SeqCst);
    rig.complete(&id, object, &[1], 100).await;
    assert!(
        rig.value(&part_key(&id, part(1))).await.is_some(),
        "awaiting the records drain"
    );
    let events = rig.no_marker(2).await;
    assert_eq!(
        blocked_by(&events, all[0]),
        Some(record),
        "J3b: staged outranks committed"
    );
    assert_eq!(dropped_by(&events, all[0]), None, "J3b: never a drop");
    assert_eq!(
        rig.mark(all[0]).await,
        Some(stale),
        "J3b: left byte-identical"
    );
    rig.clock.advance(2 * GRACE);
    rig.gc_only(2).await;
    rig.assert_kept(&all);

    rig.store.hold_drain.store(false, Ordering::SeqCst);
    let (_, events) = rig.until_marker(4, TICK).await;
    assert_eq!(
        rig.value(&part_key(&id, part(1))).await,
        None,
        "J3c: retired"
    );
    assert_eq!(rig.mark(all[0]).await, None, "J3c: dropped");
    assert_eq!(
        dropped_by(&events, all[0]),
        Some("inode:100".to_owned()),
        "J3c"
    );
    rig.clock.advance(2 * GRACE);
    rig.gc_only(2).await;
    rig.assert_kept(&all);
}

/// **(J3a, `sidx:`)** Only an owned staging entry names the position: blocked, naming the entry,
/// the mark byte-identical, no marker; GC keeps the fragment.
#[tokio::test]
async fn j3a_an_owned_entry_alone_blocks_the_stale_mark() {
    let rig = Rig::new().await;
    let id = rig.session(1, "photos/j3-sidx").await;
    let chunk = rig.mint(1);
    let (entry, value) = owned(&id, 1, chunk, vec![0, 1, 2]);
    let chunks = chunks_from(chunk, 1);
    rig.fleet.store_all(&chunks);
    let all = positions(&chunks);
    rig.plant(vec![
        (entry.clone(), value),
        (key_of(all[0]), legacy(STALE)),
    ])
    .await;

    let events = rig.no_marker(2).await;
    assert_eq!(blocked_by(&events, all[0]), Some(name(&entry)));
    assert_eq!(rig.mark(all[0]).await, Some(legacy(STALE)));
    rig.clock.advance(2 * GRACE);
    rig.gc_only(2).await;
    rig.assert_kept(&all);
}

/// **(J4)** A placement the walk cannot trust names the chunk whole: a committed root whose chunk
/// is placed on two servers for three fragments, and an owned entry whose value does not decode
/// under a key that parses. Each blocks, naming that record — never a drop — and no marker is
/// written.
#[tokio::test]
async fn j4_an_untrusted_placement_blocks_and_never_drops() {
    let rig = Rig::new().await;
    let at = untrusted_root(&rig, "photos/j4", 110).await;
    rig.plant_mark(at[0], legacy(STALE)).await;
    let events = rig.no_marker(2).await;
    assert_eq!(blocked_by(&events, at[0]), Some("inode:110".to_owned()));
    assert_eq!(rig.mark(at[0]).await, Some(legacy(STALE)));

    let rig = Rig::new().await;
    let id = rig.session(1, "photos/j4-sidx").await;
    let chunk = rig.mint(1);
    let entry = sidx_key(&id, part(1), chunk);
    let chunks = chunks_from(chunk, 1);
    rig.fleet.store_all(&chunks);
    let all = positions(&chunks);
    // A committed root names the chunk through a trusted placement too: the whole-chunk namer
    // still blocks.
    let committed = InodeRecord {
        size: CHUNK_LEN,
        chunk_map: chunks.clone().into(),
        state: InodeState::Committed,
        version: 1,
        ..Default::default()
    };
    md::create(&*rig.meta, ROOT, "photos/j4-both", 111, &committed)
        .await
        .unwrap();
    rig.plant(vec![
        (entry.clone(), Bytes::from_static(b"not an entry")),
        (key_of(all[0]), legacy(STALE)),
    ])
    .await;
    let events = rig.no_marker(2).await;
    assert_eq!(blocked_by(&events, all[0]), Some(name(&entry)));
    assert_eq!(rig.mark(all[0]).await, Some(legacy(STALE)), "never dropped");
}

/// **(J5)** A `reclaiming` mark under a committed reference, a staged one, or a whole-chunk namer
/// is **blocked**, named for a human, and no marker is written while it stands; GC keeps the
/// fragment.
#[tokio::test]
async fn j5_a_reclaiming_mark_under_a_reference_blocks() {
    let mark = reclaiming(OrphanMark::legacy(STALE));
    for case in ["committed", "staged", "untrusted"] {
        let rig = Rig::new().await;
        let (at, record) = match case {
            "committed" => {
                let all = positions(&rig.write("photos/j5", 120, 1).await);
                (all, "inode:120".to_owned())
            }
            "staged" => {
                let id = rig.session(1, "photos/j5").await;
                let chunks = chunks_from(rig.mint(1), 1);
                rig.plant_parts(&id, &[(1, chunks.clone())]).await;
                (positions(&chunks), name(&part_key(&id, part(1))))
            }
            _ => (
                untrusted_root(&rig, "photos/j5", 121).await,
                "inode:121".to_owned(),
            ),
        };
        rig.plant_mark(at[0], mark.clone()).await;
        let events = rig.no_marker(2).await;
        assert_eq!(blocked_by(&events, at[0]), Some(record), "{case}");
        let reason = cleanup(&events, "orphan-identity-blocked")[0]
            .get("reason")
            .cloned();
        assert_eq!(
            reason.as_deref(),
            Some("reclaiming-under-a-reference"),
            "{case}"
        );
        assert_eq!(rig.mark(at[0]).await, Some(mark.clone()), "{case}: left");
        rig.clock.advance(2 * GRACE);
        rig.gc_only(2).await;
        assert!(rig.fleet.holds(at[0]), "{case}: kept");
    }
}

/// **(J5)** A `reclaiming` mark under a pending obligation only (the drain held off), and one
/// under nothing, are left and do not block: the lap certifies at `C`. GC passes with the clock
/// before `C + GRACE` leave both; a pass at `C + GRACE` finishes both, fragment and mark; then the
/// drain completes and the obligation goes.
#[tokio::test]
async fn j5_a_reclaiming_mark_under_an_obligation_or_nothing_is_left_and_finished_after_the_grace()
{
    let rig = Rig::new().await;
    rig.store.hold_drain.store(true, Ordering::SeqCst);
    let owed = chunks_from(rig.mint(1), 1);
    rig.fleet.store_all(&owed);
    let pending = positions(&owed)[0];
    let (key, value, _) = chunks_obligation(1, &owed);
    rig.plant(vec![(key.clone(), value)]).await;
    let mark = reclaiming(OrphanMark::structured(STALE, "g:9:1").unwrap());
    rig.plant_mark(pending, mark.clone()).await;
    let nothing = unnamed_marks(&rig, 1, |_| reclaiming(OrphanMark::legacy(STALE))).await[0];

    let (_, events) = rig.until_marker(2, TICK).await;
    assert!(cleanup(&events, "orphan-identity-blocked").is_empty());
    let (_, certified) = rig.marker().await.unwrap();
    assert_eq!(rig.mark(pending).await, Some(mark));

    rig.clock.set(certified + GRACE - 1);
    rig.gc_only(2).await;
    assert!(
        rig.fleet.holds(pending) && rig.fleet.holds(nothing),
        "held inside the grace"
    );
    rig.clock.set(certified + GRACE);
    rig.gc_only(2).await;
    for at in [pending, nothing] {
        assert_eq!(rig.fleet.reclaimed_at(at), Some(certified + GRACE));
        assert_eq!(rig.mark(at).await, None);
    }
    rig.store.hold_drain.store(false, Ordering::SeqCst);
    rig.pass().await;
    rig.pass().await;
    assert_eq!(rig.value(&key).await, None, "the drain completed");
}

/// **(J5a)** Committed, then superseded, before the cleanup finishes. A committed object — flat,
/// then segmented — has a `reclaiming` mark on one of its fragments, planted as a restored image
/// leaves one; a lap blocks naming the inode. The production Complete supersedes it at `S`,
/// leaving the mark alone, so the generation obligation alone names it. Full passes run: the
/// marker is written at `C > S`; every GC pass with the clock before `C + GRACE` leaves the
/// fragment, one at `C + GRACE` or later finishes it, and the drain then completes. The fragment
/// is never reclaimed before `S + GRACE`.
#[tokio::test]
async fn j5a_a_reclaiming_mark_superseded_mid_cleanup_waits_a_grace_past_the_marker() {
    for segmented in [false, true] {
        let rig = Rig::new().await;
        let object = "photos/j5a";
        let prior = if segmented {
            let (chunks, _) = rig.segmented(1, object, 130).await;
            retire_part_records(&rig, &upload(1), &[1, 2]).await;
            positions(&chunks)
        } else {
            positions(&rig.write(object, 130, 1).await)
        };
        let held = prior[0];
        let mark = reclaiming(OrphanMark::legacy(STALE));
        rig.plant_mark(held, mark.clone()).await;
        let events = rig.no_marker(1).await;
        assert_eq!(
            blocked_by(&events, held),
            Some("inode:130".to_owned()),
            "{segmented}"
        );

        rig.clock.advance(TICK);
        let superseded = rig.now();
        let key = rig.supersede(2, object, 130).await;
        assert_eq!(
            rig.mark(held).await,
            Some(mark),
            "Complete leaves the mark alone"
        );

        let mut certified = None;
        for pass in 1.. {
            assert!(pass <= 40, "segmented {segmented}: no convergence");
            rig.clock.advance(TICK);
            rig.pass().await;
            if certified.is_none() {
                certified = rig.marker().await.map(|(_, at)| at);
            }
            rig.gc().await;
            match (rig.fleet.reclaimed_at(held), certified) {
                (Some(at), Some(c)) => {
                    assert!(c > superseded, "the marker certified after the supersede");
                    assert!(at >= c + GRACE, "finished at {at}, before {c} + grace");
                    assert!(
                        at >= superseded + GRACE,
                        "finished inside the supersede's grace"
                    );
                }
                (Some(at), None) => panic!("finished at {at} with no marker"),
                (None, Some(c)) => assert!(rig.now() < c + GRACE, "left at or past C + grace"),
                (None, None) => {}
            }
            let gone = prior.iter().all(|&at| !rig.fleet.holds(at));
            if gone && rig.value(&key).await.is_none() {
                break;
            }
        }
    }
}

/// **(J5, the iteration-2 cycle)** A production Complete's generation obligation; a `reclaiming`
/// mark of legacy origin on one of its fragments; the production post-restore pass; then
/// alternating passes, the clock half a grace window on before each. The marker is written, GC
/// finishes the reclaim one grace window past it, the drain completes and the obligation goes —
/// all within eight passes.
#[tokio::test]
async fn j5_the_iteration_two_cycle_converges_within_stated_passes() {
    const STATED_PASSES: usize = 8;
    let rig = Rig::new().await;
    let object = "photos/iteration-2";
    let prior = positions(&rig.write(object, 140, 1).await);
    let key = rig.supersede(1, object, 140).await;
    rig.plant_mark(prior[0], reclaiming(OrphanMark::legacy(STALE)))
        .await;
    rig.restore().await;

    let mut passes = 0;
    loop {
        passes += 1;
        assert!(
            passes <= STATED_PASSES,
            "no convergence within {STATED_PASSES} passes"
        );
        rig.clock.advance(GRACE / 2);
        rig.pass().await;
        rig.gc().await;
        let gone = prior.iter().all(|&at| !rig.fleet.holds(at));
        if gone && rig.value(&key).await.is_none() && rig.marker().await.is_some() {
            break;
        }
    }
}

/// **(J6)** A structured mark whose own obligation is present, the drain held off. Named by that
/// obligation alone, it is left byte-identical and does not block: the lap certifies.
#[tokio::test]
async fn j6_a_drain_mark_under_its_own_obligation_is_left() {
    let rig = Rig::new().await;
    rig.store.hold_drain.store(true, Ordering::SeqCst);
    let owed = chunks_from(rig.mint(1), 1);
    rig.fleet.store_all(&owed);
    let at = positions(&owed)[0];
    let (key, value, event) = chunks_obligation(1, &owed);
    let mark = structured(STALE, &event);
    rig.plant(vec![(key, value), (key_of(at), mark.clone())])
        .await;

    let (_, events) = rig.until_marker(2, 0).await;
    assert!(cleanup(&events, "orphan-identity-blocked").is_empty());
    assert_eq!(rig.mark(at).await, Some(mark));
}

/// **(J6)** The same mark is **blocked** when, besides its own obligation, the committed class,
/// the staged class, or another obligation names the position — three fixtures. Each is then run
/// through a production Complete supersede of what names it, and GC passes before the drain, the
/// clock far past every stamp, reclaim nothing.
#[tokio::test]
async fn j6_a_drain_mark_also_named_elsewhere_blocks() {
    for case in ["committed", "staged", "another obligation"] {
        let rig = Rig::new().await;
        rig.store.hold_drain.store(true, Ordering::SeqCst);
        let object = "photos/j6";
        let (chunks, record) = match case {
            "committed" => (rig.write(object, 150, 1).await, "inode:150".to_owned()),
            "staged" => {
                let id = rig.session(1, object).await;
                let chunks = chunks_from(rig.mint(1), 1);
                rig.plant_parts(&id, &[(1, chunks.clone())]).await;
                (chunks, name(&part_key(&id, part(1))))
            }
            _ => {
                let chunks = rig.write(object, 150, 1).await;
                let key = rig.supersede(1, object, 150).await;
                (chunks, name(&key))
            }
        };
        let at = positions(&chunks);
        let (key, value, event) = chunks_obligation(9, &chunks);
        let mark = structured(STALE, &event);
        rig.plant(vec![(key, value), (key_of(at[0]), mark.clone())])
            .await;

        let events = rig.no_marker(2).await;
        assert_eq!(blocked_by(&events, at[0]), Some(record), "{case}");
        let reason = cleanup(&events, "orphan-identity-blocked")[0]
            .get("reason")
            .cloned();
        assert_eq!(
            reason.as_deref(),
            Some("drain-mark-also-named-elsewhere"),
            "{case}"
        );
        assert_eq!(
            rig.mark(at[0]).await,
            Some(mark),
            "{case}: left byte-identical"
        );

        match case {
            "committed" => {
                rig.supersede(2, object, 150).await;
            }
            "staged" => {
                rig.complete(&upload(1), object, &[1], 151).await;
                rig.supersede(2, object, 151).await;
            }
            _ => {}
        }
        rig.clock.advance(10 * GRACE);
        rig.gc_only(3).await;
        rig.assert_kept(&at);
    }
}

/// **(J6, same upload, another payload)** A stale structured mark whose token is a per-part
/// `{chunks}` obligation of the very session that stages the position — an obligation owing other
/// chunks, never the part record naming this one. The same upload is not the same payload: that
/// record is a staged namer, so every lap **blocks** naming it and writes no marker, though the
/// token's obligation is present. The drain then discharges that obligation, marking its own
/// chunks: the mark is a stale one under a staged namer, still blocked. The production Complete
/// publishes the part and the records drain retires its records: the committed root alone names
/// the position, so the mark is dropped and the marker written. A second Complete supersedes the
/// object; GC passes before the drain, far past every stamp, reclaim nothing, and full passes
/// reclaim the fragments only past the grace of the drain's marks and of the marker.
#[tokio::test]
async fn j6_a_drain_mark_over_a_staged_record_its_payload_does_not_owe_blocks() {
    let rig = Rig::new().await;
    rig.store.hold_drain.store(true, Ordering::SeqCst);
    let object = "photos/j6-same-upload";
    let id = rig.session(1, object).await;
    let chunks = chunks_from(rig.mint(1), 1);
    rig.plant_parts(&id, &[(1, chunks.clone())]).await;
    let prior = positions(&chunks);
    let unrelated = chunks_from(rig.mint(1), 1);
    rig.fleet.store_all(&unrelated);
    let (key, value, event) = chunks_obligation(1, &unrelated);
    assert!(
        event.starts_with(&format!("s:{id}:")),
        "the staging session's own token"
    );
    let mark = structured(STALE, &event);
    rig.plant(vec![(key.clone(), value), (key_of(prior[0]), mark.clone())])
        .await;
    let record = name(&part_key(&id, part(1)));

    let events = rig.no_marker(2).await;
    assert_eq!(blocked_by(&events, prior[0]), Some(record.clone()));
    let reasons: Vec<_> = cleanup(&events, "orphan-identity-blocked")
        .iter()
        .map(|f| f["reason"].clone())
        .collect();
    assert!(
        reasons
            .iter()
            .all(|r| r == "drain-mark-also-named-elsewhere"),
        "{reasons:?}"
    );
    assert_eq!(rig.mark(prior[0]).await, Some(mark.clone()), "left");
    rig.clock.advance(2 * GRACE);
    rig.gc_only(2).await;
    rig.assert_kept(&prior);

    rig.store.hold_drain.store(false, Ordering::SeqCst);
    let events = rig.no_marker(2).await;
    assert_eq!(
        rig.value(&key).await,
        None,
        "the unrelated obligation drained"
    );
    assert_eq!(
        blocked_by(&events, prior[0]),
        Some(record),
        "staged outranks"
    );
    assert_eq!(rig.mark(prior[0]).await, Some(mark), "still the stale mark");

    rig.complete(&id, object, &[1], 200).await;
    let (_, events) = rig.until_marker(6, TICK).await;
    assert_eq!(rig.value(&part_key(&id, part(1))).await, None, "retired");
    assert_eq!(rig.mark(prior[0]).await, None, "dropped");
    assert_eq!(dropped_by(&events, prior[0]), Some("inode:200".to_owned()));

    let key = rig.supersede(2, object, 200).await;
    rig.clock.advance(10 * GRACE);
    rig.gc_only(3).await;
    rig.assert_kept(&prior);
    drive_to_reclaim(&rig, &prior, &key, 30).await;
}

/// **(J6, a record its own payload owes)** The one staged record that is not "besides": the root
/// flip's `{parts}` obligation owes part 1, left unnamed by the production Complete, and its drain
/// marks part 1's positions with its own token before it deletes the part record. That mark over
/// that record — the drain mid-way, held there — is left byte-identical and blocks nothing: the
/// lap certifies.
#[tokio::test]
async fn j6_a_drain_mark_over_a_part_its_own_obligation_owes_is_left() {
    let rig = Rig::new().await;
    rig.store.hold_drain.store(true, Ordering::SeqCst);
    let object = "photos/j6-owed";
    let id = rig.session(1, object).await;
    let unnamed = chunks_from(rig.mint(1), 1);
    let named = chunks_from(rig.mint(1), 1);
    rig.plant_parts(&id, &[(1, unnamed.clone()), (2, named)])
        .await;
    rig.complete(&id, object, &[2], 205).await;
    let owed: Vec<Vec<u8>> = rig
        .under(&mp::retire_session_range(RetireMode::Bytes, &id))
        .await
        .into_keys()
        .collect();
    assert_eq!(owed.len(), 1, "the flip owes the unnamed part: {owed:?}");
    assert!(rig.value(&part_key(&id, part(1))).await.is_some());
    let at = positions(&unnamed)[0];
    let mark = structured(T0, &event_of(&owed[0]));
    rig.plant_mark(at, mark.clone()).await;

    let (_, events) = rig.until_marker(2, 0).await;
    assert!(
        cleanup(&events, "orphan-identity-blocked").is_empty(),
        "{events:?}"
    );
    assert_eq!(rig.mark(at).await, Some(mark), "left byte-identical");
}

/// **(J7)** A mark that decodes as none of the three shapes is left, named, and never acted on —
/// on a committed object's fragment and on a fragment no record names. The lap certifies; GC,
/// past every grace, keeps both fragments and both values byte-identical.
#[tokio::test]
async fn j7_an_undecodable_mark_is_left_and_never_acted_on() {
    let rig = Rig::new().await;
    let named = positions(&rig.write("photos/j7", 160, 1).await)[0];
    let garbage = Bytes::from_static(b"not a mark");
    rig.plant_mark(named, garbage.clone()).await;
    let unnamed = unnamed_marks(&rig, 1, |_| Bytes::from_static(b"not a mark")).await[0];

    let (_, events) = rig.until_marker(2, 0).await;
    for at in [named, unnamed] {
        assert!(
            names_position(&events, "orphan-identity-left", at),
            "{at:?} named as left"
        );
    }
    assert!(
        cleanup(&events, "orphan-identity-unnamed").is_empty(),
        "every event named, none summed"
    );
    rig.clock.advance(3 * GRACE);
    rig.gc_only(3).await;
    for at in [named, unnamed] {
        assert!(rig.fleet.holds(at));
        assert_eq!(rig.mark(at).await, Some(garbage.clone()));
    }
}

/// **(J8)** A stale mark no record names is left — GC's ordinary input: the lap certifies at `C`;
/// GC at `C + GRACE - 1` keeps the fragment, and at `C + GRACE` reclaims it.
#[tokio::test]
async fn j8_an_unnamed_mark_is_left_for_gc() {
    let rig = Rig::new().await;
    let at = unnamed_marks(&rig, 1, |_| legacy(STALE)).await[0];
    let (_, events) = rig.until_marker(2, 0).await;
    assert!(cleanup(&events, "orphan-identity-dropped").is_empty());
    assert!(cleanup(&events, "orphan-identity-blocked").is_empty());
    assert_eq!(rig.mark(at).await, Some(legacy(STALE)));
    let (_, certified) = rig.marker().await.unwrap();
    rig.clock.set(certified + GRACE - 1);
    rig.gc_only(2).await;
    assert!(rig.fleet.holds(at));
    rig.clock.set(certified + GRACE);
    rig.gc_only(2).await;
    assert_eq!(rig.fleet.reclaimed_at(at), Some(certified + GRACE));
}

// ─────────────────────────────── (R) races ───────────────────────────────

/// Full passes until every fragment of `prior` is gone, at most `max`; each must be reclaimed no
/// earlier than `floor`.
async fn reclaim_no_earlier_than(rig: &Rig, prior: &[At], floor: u64, max: usize) {
    for _ in 0..max {
        rig.clock.advance(TICK);
        rig.pass().await;
        rig.gc().await;
        for &at in prior {
            if let Some(reclaimed) = rig.fleet.reclaimed_at(at) {
                assert!(
                    reclaimed >= floor,
                    "{at:?} reclaimed at {reclaimed}, before {floor}"
                );
            }
        }
        if prior.iter().all(|&at| !rig.fleet.holds(at)) {
            return;
        }
    }
    panic!("not reclaimed within {max} full passes");
}

/// **(R)** Each drop requires the bytes it judged by. A committed object's fragment carries a stale
/// mark; the wrapper pauses the cleanup between its reading and its drop commit and runs, with the
/// gate closed, a production unreference of the object, then lets the drop commit.
/// - An inline **unlink**, then an **overwrite**: each rewrites the mark in its own commit. The
///   drop fails, the unreference's mark survives, the lap is not held by it, and the fragments go
///   only past that mark's grace.
/// - A production **Complete** superseding the object: it replaces the root and marks nothing.
///   The drop fails on the root it required, the mark still holds the bytes judged, so the drop is
///   **unsettled**, named, and that lap writes no marker; a later lap drops it under the
///   generation obligation, and the drain's marks govern the reclaim.
#[tokio::test]
async fn r_a_drop_racing_an_unreference_loses_and_the_unreference_governs() {
    for writer in ["unlink", "overwrite", "complete"] {
        let rig = Rig::new().await;
        let object = "photos/r";
        let prior = positions(&rig.write(object, 170, 1).await);
        rig.plant_mark(prior[0], legacy(STALE)).await;
        rig.clock.advance(TICK);
        let raced_at = rig.now();
        let world = rig.world.clone();
        let racer = match writer {
            "unlink" => hook(move || async move { world.unlink("photos/r").await }),
            "overwrite" => hook(move || async move {
                world.overwrite(170).await;
            }),
            _ => hook(move || async move {
                world.supersede(1, "photos/r", 170).await;
            }),
        };
        *rig.store.before_drop.lock().unwrap() = Some(racer);

        rig.pass().await;
        let events = rig.audit.take();
        assert!(
            rig.store.before_drop.lock().unwrap().is_none(),
            "{writer}: the drop raced"
        );
        assert_eq!(rig.store.drops(), (1, 0), "{writer}: one drop, sent");
        assert_eq!(
            dropped_by(&events, prior[0]),
            None,
            "{writer}: the drop lost"
        );
        if writer == "complete" {
            assert_eq!(
                rig.mark(prior[0]).await,
                Some(legacy(STALE)),
                "the bytes judged"
            );
            assert!(names_position(
                &events,
                "orphan-identity-drop-unsettled",
                prior[0]
            ));
            assert_eq!(rig.marker().await, None, "no marker on that lap");
            let key = rig
                .under(b"retire:bytes:g:")
                .await
                .into_keys()
                .next()
                .unwrap();
            drive_to_reclaim(&rig, &prior, &key, 30).await;
        } else {
            assert_eq!(
                rig.mark(prior[0]).await,
                Some(legacy(raced_at)),
                "{writer}'s mark"
            );
            assert!(
                rig.marker().await.is_some(),
                "{writer}: the lap settled and certified"
            );
            reclaim_no_earlier_than(&rig, &prior, raced_at + GRACE, 30).await;
        }
    }
}

/// **(R, the namer moving before the drop reads it again)** A drop reads its namer again and
/// requires it still to name the position. A committed object's fragment carries a stale mark; at
/// the cleanup's keyed read of the root — the drop's re-read, after every class was read — the
/// production Complete supersedes the object, which replaces the root and marks nothing. The root
/// read again no longer names the position: no drop is sent, the mark keeps the bytes judged, the
/// drop is **unsettled**, named, and that lap writes no marker. The generation obligation then
/// governs: GC reclaims nothing before the grace of the drain's marks and of the marker.
#[tokio::test]
async fn r_a_namer_moving_before_the_drop_reads_it_again_unsettles_the_drop() {
    let rig = Rig::new().await;
    let object = "photos/r-moved";
    let prior = positions(&rig.write(object, 175, 1).await);
    rig.plant_mark(prior[0], legacy(STALE)).await;
    let world = rig.world.clone();
    *rig.store.at_get.lock().unwrap() = Some((
        md::inode_key(175),
        hook(move || async move {
            world.supersede(1, "photos/r-moved", 175).await;
        }),
    ));

    rig.pass().await;
    let events = rig.audit.take();
    assert!(
        rig.store.at_get.lock().unwrap().is_none(),
        "the Complete ran before the re-read"
    );
    assert_eq!(rig.store.drops(), (0, 0), "no drop sent");
    assert_eq!(
        rig.mark(prior[0]).await,
        Some(legacy(STALE)),
        "the bytes judged"
    );
    assert!(
        names_position(&events, "orphan-identity-drop-unsettled", prior[0]),
        "{events:?}"
    );
    assert_eq!(rig.marker().await, None, "no marker on that lap");

    let key = rig
        .under(b"retire:bytes:g:")
        .await
        .into_keys()
        .next()
        .unwrap();
    drive_to_reclaim(&rig, &prior, &key, 30).await;
}

/// The (R2) fixture: a stale mark on a fragment of session 1's committed, unpublished part 1 at
/// `photos/r2`. The marked position, and the writer that publishes the part through the
/// production Complete and then retires its records as the records drain does (their exact
/// deletes).
async fn r2_fixture(rig: &Rig) -> (At, Hook) {
    let object = "photos/r2";
    let id = rig.session(1, object).await;
    let chunks = chunks_from(rig.mint(1), 1);
    rig.plant_parts(&id, &[(1, chunks.clone())]).await;
    let at = positions(&chunks)[0];
    rig.plant_mark(at, legacy(STALE)).await;
    let world = rig.world.clone();
    let publish = hook(move || async move {
        world.complete(&id, object, &[1], 180).await;
        world
            .remove(vec![part_key(&id, part(1)), psum_key(&id, part(1))])
            .await;
    });
    (at, publish)
}

/// After an (R2) run: the stale mark ended **dropped** (seen as committed) or the lap reported
/// **blocked** (seen as staged) — `expect` names which — and passes until the marker never write
/// it while the mark stands. Then, when `gc`, a production Complete supersedes the object and GC
/// passes before the drain, past every stamp's grace, reclaim nothing.
async fn r2_settle(rig: &Rig, at: At, events: &[Event], expect: &str, run: &str, gc: bool) {
    match expect {
        "dropped" => assert_eq!(
            dropped_by(events, at),
            Some("inode:180".to_owned()),
            "{run}"
        ),
        _ => {
            let record = name(&part_key(&upload(1), part(1)));
            assert_eq!(blocked_by(events, at), Some(record), "{run}");
            assert_eq!(dropped_by(events, at), None, "{run}");
        }
    }
    for _ in 0..6 {
        if let Some((_, certified)) = rig.marker().await {
            assert_eq!(
                rig.mark(at).await,
                None,
                "{run}: a marker over the stale mark"
            );
            if gc {
                rig.supersede(2, "photos/r2", 180).await;
                rig.clock.set(certified + 10 * GRACE);
                rig.gc_only(3).await;
                assert!(rig.fleet.holds(at), "{run}: reclaimed before the drain");
            }
            return;
        }
        rig.pass().await;
    }
    panic!("{run}: no marker");
}

/// **(R2)** A leave verdict never rests on a torn reading, within a pass. Once the cleanup has
/// read the window's marks, the wrapper runs — at its first scan of each reference class's key
/// prefix in turn, one run per prefix (`mpu:`, `sidx:`, `part:`, `inode:`, `retire:bytes:`) — the
/// production Complete publishing the part and the records drain's deletes of its `part:`/`psum:`
/// keys, then lets the scan proceed. Before the staged class has read the part, the stale mark
/// ends **dropped**; after, the lap reports **blocked**. The marker is never written with the mark
/// in place; then a Complete supersede and GC passes before the drain reclaim nothing.
#[tokio::test]
async fn r2_a_reference_moving_during_a_pass_never_yields_a_marker_over_a_stale_mark() {
    for (class, expect) in [
        (&b"mpu:"[..], "dropped"),
        (b"sidx:", "dropped"),
        (b"part:", "dropped"),
        (b"inode:", "blocked"),
        (b"retire:bytes:", "blocked"),
    ] {
        let run = name(class);
        let rig = Rig::new().await;
        let (at, publish) = r2_fixture(&rig).await;
        *rig.store.at_scan.lock().unwrap() = Some((class.to_vec(), publish));
        rig.pass().await;
        assert!(
            rig.store.at_scan.lock().unwrap().is_none(),
            "{run}: the writer ran"
        );
        let events = rig.audit.take();
        r2_settle(&rig, at, &events, expect, &run, true).await;
    }
}

/// The class a read of the cleanup's belongs to, in its order, or the window or a judgment.
fn phase_of(read: &Read) -> &'static str {
    match read {
        Read::Page { prefix, .. } if prefix.as_slice() == b"orphan:" => "window",
        Read::Page { prefix, .. } if prefix.starts_with(b"mpu:") => "staged",
        Read::Page { prefix, .. } if prefix.starts_with(b"sidx:") => "staged",
        Read::Page { prefix, .. } if prefix.starts_with(b"part:") => "staged",
        Read::Page { prefix, .. } if prefix.as_slice() == b"inode:" => "committed",
        Read::Page { prefix, .. } if prefix.as_slice() == b"retire:bytes:" => "pending",
        Read::Page { .. } => "segments",
        Read::Get(key) if key.starts_with(b"orphan:") => "judge",
        Read::Get(_) => "keyed",
    }
}

/// The fixed reads every pass of the cleanup begins with — the fence, the marker, the lap, the
/// position — when the position is the head or a canonical mark key.
const FIXED: usize = 4;

/// One capped (R2) run's rig: the backend's page cap is one record, the drain held off, the fixture
/// planted, and `fillers` records that size the pass boundary: malformed ledger keys ahead of the
/// fixture's mark, each a window of its own that judges nothing (before the staged class); parts
/// of a second, open session (between staged and committed); roots (between committed and
/// pending); `{chunks}` obligations (between pending and the judgments).
async fn r2_capped(boundary: usize, fillers: u64) -> (Rig, At, Hook) {
    let rig = Rig::capped(1).await;
    rig.store.hold_drain.store(true, Ordering::SeqCst);
    let (at, publish) = r2_fixture(&rig).await;
    match boundary {
        0 => {
            // `orphan:0:0…` sorts before the fixture's `orphan:0:1…`.
            let malformed = (0..fillers)
                .map(|n| (format!("orphan:0:0m{n:04}").into_bytes(), legacy(STALE)))
                .collect();
            rig.plant(malformed).await;
        }
        1 => {
            let id = rig.session(2, "photos/r2-filler").await;
            let parts: Vec<(u32, Vec<ChunkRef>)> = (1..=fillers as u32)
                .map(|n| (n, chunks_from(rig.mint(1), 1)))
                .collect();
            rig.plant_parts(&id, &parts).await;
        }
        2 => {
            let mut puts = Vec::new();
            for n in 0..fillers {
                let record = InodeRecord {
                    size: CHUNK_LEN,
                    chunk_map: chunks_from(rig.mint(1), 1).into(),
                    state: InodeState::Committed,
                    version: 1,
                    ..Default::default()
                };
                puts.push((md::inode_key(10_000 + n), md::encode(&record)));
            }
            rig.plant(puts).await;
        }
        _ => {
            let mut puts = Vec::new();
            for n in 0..fillers {
                let (key, value, _) = chunks_obligation(1_000 + n, &chunks_from(rig.mint(1), 1));
                puts.push((key, value));
            }
            rig.plant(puts).await;
        }
    }
    (rig, at, publish)
}

/// The reads of the pass's budget that come before the boundary's first read: the fixture's
/// window for boundary 0 (the read before its staged class), the committed class for 1, the
/// pending class for 2, a judgment for 3.
fn reads_before(reads: &[Read], boundary: usize) -> usize {
    let budget = &reads[FIXED..];
    let first = match boundary {
        0 => budget
            .iter()
            .position(|r| phase_of(r) == "staged")
            .map(|i| i - 1),
        1 => budget.iter().position(|r| phase_of(r) == "committed"),
        2 => budget.iter().position(|r| phase_of(r) == "pending"),
        _ => budget.iter().position(|r| phase_of(r) == "judge"),
    };
    first.expect("the boundary's first read")
}

/// **(R2, between passes)** The same race with the backend's page cap at one record, so each
/// class's reading spans as many passes as it has records: fillers size the first pass so its
/// budget runs out exactly at a class boundary of the fixture's window — before the staged class
/// (behind windows of malformed ledger keys, which judge nothing), between staged and committed, between committed and pending,
/// and between pending and the judgments — each checked from the reads the next pass begins
/// with. Between those two passes the production Complete publishes the part and its records are
/// retired. The resumed reading keeps the order: before the staged class, the mark ends
/// **dropped**; at every later boundary, **blocked**; no marker is written over it.
#[tokio::test]
async fn r2_between_passes_the_resumed_reading_keeps_source_before_destination() {
    const BUDGET: usize = STATED_READS_PER_PASS - FIXED - 1;
    for (boundary, expect, starts) in [
        (0, "dropped", "staged"),
        (1, "blocked", "committed"),
        (2, "blocked", "pending"),
        (3, "blocked", "judge"),
    ] {
        // A probe with one filler counts the reads before the boundary; each filler is one read.
        let (probe, _, _) = r2_capped(boundary, 1).await;
        probe.pass().await;
        let before = reads_before(&probe.store.reads(), boundary);
        let target = if boundary == 0 { BUDGET - 1 } else { BUDGET };
        let fillers = 1 + (target - before) as u64;

        let (rig, at, publish) = r2_capped(boundary, fillers).await;
        rig.pass().await;
        let first = rig.audit.take();
        assert_eq!(rig.marker().await, None);
        let position = rig.value(POSITION_KEY).await.unwrap();
        publish().await;
        rig.pass().await;
        let reads = rig.store.reads();
        // A position that is not a canonical mark key costs one more fixed read: is it still in
        // the ledger.
        let fixed = match &reads[FIXED] {
            Read::Get(key) if !position.is_empty() && key.as_slice() == position.as_ref() => {
                FIXED + 1
            }
            _ => FIXED,
        };
        let resumed = &reads[fixed];
        assert_eq!(
            phase_of(resumed),
            starts,
            "boundary {boundary}: {resumed:?}"
        );
        if let Read::Page { after, .. } = resumed {
            assert_eq!(
                *after, None,
                "boundary {boundary}: the class begins in the next pass"
            );
        }
        let mut events = first;
        events.extend(rig.audit.take());
        let run = format!("boundary {boundary}");
        r2_settle(&rig, at, &events, expect, &run, false).await;
    }
}

// ─────────────────────────────── (K) completion ───────────────────────────────

/// **(K1)** A lap meets one record it cannot read — an inode, a `seg:` record of a committed
/// segmented root, a `part:` record, an `sidx:` entry, a `retire:bytes:` obligation, one fixture
/// each, beside one stale mark no record names. Every lap reaches the end and writes **no**
/// marker; the pass answers `Blocked`, the record named on the audit seam. After repair a later
/// lap completes.
#[tokio::test]
async fn k1_an_unreadable_record_keeps_the_marker_unwritten_until_repaired() {
    for case in ["inode", "seg", "part", "sidx", "obligation"] {
        let rig = Rig::new().await;
        unnamed_marks(&rig, 1, |_| legacy(STALE)).await;
        let (record, repaired): (Vec<u8>, Option<Bytes>) = match case {
            "inode" => (md::inode_key(777), None),
            "seg" => {
                let (_, group) = rig.segmented(1, "photos/k1", 190).await;
                retire_part_records(&rig, &upload(1), &[1, 2]).await;
                let (key, value) = rig
                    .under(&md::seg_range_prefix(&group))
                    .await
                    .into_iter()
                    .next()
                    .unwrap();
                (key, Some(value))
            }
            "part" => {
                let id = rig.session(2, "photos/k1").await;
                (part_key(&id, part(1)), None)
            }
            "sidx" => {
                let id = rig.session(3, "photos/k1").await;
                let mut key = mp::sidx_range(&id);
                key.extend_from_slice(b"not-a-chunk");
                (key, None)
            }
            _ => (b"retire:bytes:g:5:1".to_vec(), None),
        };
        rig.plant(vec![(record.clone(), Bytes::from_static(b"not a record"))])
            .await;

        for _ in 0..2 {
            assert_eq!(rig.pass().await, Reconciled::Blocked, "{case}");
        }
        let events = rig.audit.take();
        assert_eq!(rig.marker().await, None, "{case}");
        let unreadable = cleanup(&events, "orphan-identity-unreadable-record");
        assert!(
            unreadable
                .iter()
                .any(|f| f.get("record") == Some(&name(&record))),
            "{case}: {unreadable:?}"
        );
        let ended = cleanup(&events, "orphan-identity-lap-ended");
        assert!(
            !ended.is_empty() && ended.iter().all(|f| f["certified"] == "false"),
            "{case}"
        );

        match repaired {
            Some(value) => rig.plant(vec![(record, value)]).await,
            None => rig.remove(vec![record]).await,
        }
        rig.until_marker(3, 0).await;
    }
}

/// **(K1, a gap in a committed segmented root's segments)** A segmented root names its segments
/// `0..count`; with its first `seg:` record gone, the range holds the rest, every one readable.
/// That is a root the lap could not read whole: it answers `Blocked`, names the first segment out
/// of place, and writes no marker; once the segment is back, a later lap completes.
#[tokio::test]
async fn k1_a_gap_in_a_segmented_roots_segments_keeps_the_marker_unwritten() {
    let rig = Rig::new().await;
    unnamed_marks(&rig, 1, |_| legacy(STALE)).await;
    let (_, group) = rig.segmented(1, "photos/k1-gap", 195).await;
    retire_part_records(&rig, &upload(1), &[1, 2]).await;
    let segments = rig.under(&md::seg_range_prefix(&group)).await;
    assert!(segments.len() >= 2, "a root of {} segments", segments.len());
    let mut keys = segments.keys();
    let first = keys.next().unwrap().clone();
    let second = keys.next().unwrap().clone();
    let value = segments[&first].clone();
    rig.remove(vec![first.clone()]).await;

    for _ in 0..2 {
        assert_eq!(rig.pass().await, Reconciled::Blocked);
    }
    let events = rig.audit.take();
    assert_eq!(rig.marker().await, None);
    let unreadable = cleanup(&events, "orphan-identity-unreadable-record");
    assert!(
        unreadable
            .iter()
            .any(|f| f.get("record") == Some(&name(&second))),
        "{unreadable:?}"
    );

    rig.plant(vec![(first, value)]).await;
    rig.until_marker(3, 0).await;
}

/// **(K1, an obligation owing an unlisted session's staged records)** A session-scoped obligation
/// names positions only through its session's staged records, which the staged class finds
/// through the session's listing. One owing only the residue (`{session}`), and one owing only
/// parts (`{parts}`), each with no session record listing what they owe: the lap cannot read what
/// they name, so it answers `Blocked`, names the obligation, and writes no marker; once the
/// obligation is gone, a later lap completes.
#[tokio::test]
async fn k1_an_obligation_owing_an_unlisted_sessions_records_keeps_the_marker_unwritten() {
    for payload in [r#"{"session":true}"#, r#"{"parts":[[1,1]]}"#] {
        let rig = Rig::new().await;
        rig.store.hold_drain.store(true, Ordering::SeqCst);
        unnamed_marks(&rig, 1, |_| legacy(STALE)).await;
        let key = retire_key(
            RetireMode::Bytes,
            &RetireToken::Session {
                upload_id: upload(5),
                epoch: 1,
                part: None,
            },
        );
        let (_, _, decoded) =
            decode_retire_obligation(&key, payload.as_bytes()).expect("a payload a writer spells");
        assert_eq!(md::encode(&decoded), payload.as_bytes(), "canonical");
        rig.plant(vec![(key.clone(), Bytes::from(payload))]).await;
        assert_eq!(rig.value(&mp::mpu_key(&upload(5))).await, None, "unlisted");

        for _ in 0..2 {
            assert_eq!(rig.pass().await, Reconciled::Blocked, "{payload}");
        }
        let events = rig.audit.take();
        assert_eq!(rig.marker().await, None, "{payload}");
        assert!(
            cleanup(&events, "orphan-identity-unreadable-record")
                .iter()
                .any(|f| f.get("record") == Some(&name(&key))),
            "{payload}: {events:?}"
        );

        rig.remove(vec![key]).await;
        rig.until_marker(3, 0).await;
    }
}

/// **(K1, an unreadable fence record)** No marker is valid against a restore-fence generation
/// nobody can read. A marker is certified over an unlinked object; the fence record is then
/// overwritten with bytes that do not decode and the clock moves past every grace. GC holds every
/// marked fragment and names the gate closed `fence-generation-unreadable`; the cleanup's pass
/// answers `Blocked`, names the fault, and writes nothing. Once the record is repaired the marker
/// is valid again and GC reclaims.
#[tokio::test]
async fn k1_an_unreadable_fence_record_holds_every_marked_fragment_until_repaired() {
    let rig = Rig::new().await;
    let unlinked = positions(&rig.write("photos/k1-fence", 197, 1).await);
    rig.unlink("photos/k1-fence").await;
    rig.until_marker(2, 0).await;
    let marker = rig.value(MARKER_KEY).await.unwrap();
    rig.plant(vec![(
        FENCE_KEY.to_vec(),
        Bytes::from_static(b"not a generation"),
    )])
    .await;
    rig.clock.advance(3 * GRACE);

    rig.gc_only(2).await;
    rig.assert_kept(&unlinked);
    let events = rig.audit.take();
    assert!(
        events.iter().any(|(target, f)| target == GC_AUDIT
            && f.get("reason").map(String::as_str) == Some("fence-generation-unreadable")),
        "{events:?}"
    );

    assert_eq!(rig.pass().await, Reconciled::Blocked);
    let events = rig.audit.take();
    assert_eq!(
        cleanup(&events, "orphan-identity-fence-unreadable").len(),
        1,
        "{events:?}"
    );
    assert_eq!(rig.value(MARKER_KEY).await, Some(marker), "untouched");
    assert_eq!(rig.value(LAP_KEY).await, None, "no lap begun");

    rig.remove(vec![FENCE_KEY.to_vec()]).await;
    rig.gc_only(2).await;
    rig.assert_gone(&unlinked);
}

/// **(K2)** A lap interrupted mid-way writes no marker. Four hundred stale marks no record names
/// span more than one pass: the first stores the lap and its position and no marker; a store
/// fault at the second pass's hundredth read fails that pass, which writes nothing; the passes
/// after resume where the lap was stored and the last of them writes the marker.
#[tokio::test]
async fn k2_an_interrupted_lap_writes_no_marker() {
    let rig = Rig::new().await;
    unnamed_marks(&rig, 400, |_| legacy(STALE)).await;
    rig.pass().await;
    assert_eq!(rig.marker().await, None);
    let lap = rig.value(LAP_KEY).await.expect("a lap under way");
    let position = rig.value(POSITION_KEY).await.expect("its position");

    *rig.store.fail_at.lock().unwrap() = Some(100);
    assert!(rig.step().await.is_err(), "the fault fails the pass");
    *rig.store.fail_at.lock().unwrap() = None;
    assert_eq!(rig.marker().await, None);
    assert_eq!(
        rig.value(LAP_KEY).await,
        Some(lap),
        "nothing of the lap written"
    );
    assert_eq!(rig.value(POSITION_KEY).await, Some(position));

    let (passes, _) = rig.until_marker(4, 0).await;
    assert!(passes >= 1);
    assert_eq!(
        rig.value(LAP_KEY).await,
        None,
        "deleted with the certification"
    );
    assert_eq!(rig.value(POSITION_KEY).await, None);
}

/// A lap record spelled byte for byte as the cleanup's codec spells one (`Lap::encode` in
/// `crates/custodian/src/orphan_identity.rs`): restore-fence generation 0, untainted, one window
/// holding `marks` — each with no evidence gathered — through the last of them and reaching the
/// ledger's end, its reading at `phase` (the codec's spelling of a phase). Built from its bytes, so
/// this file compiles against the base.
fn lap_record(marks: &[(Vec<u8>, Bytes)], phase: &[u8]) -> Bytes {
    let mut out = b"oil\x01".to_vec();
    out.extend_from_slice(&0_u64.to_be_bytes());
    out.push(0); // untainted
    out.push(1); // a window under way
    let through = &marks.last().expect("a mark").0;
    out.push(1);
    out.extend_from_slice(&(through.len() as u32).to_be_bytes());
    out.extend_from_slice(through);
    out.push(1); // the window reaches the ledger's end
    out.extend_from_slice(&(marks.len() as u32).to_be_bytes());
    for (key, mark) in marks {
        for bytes in [key.as_slice(), mark.as_ref()] {
            out.extend_from_slice(&(bytes.len() as u32).to_be_bytes());
            out.extend_from_slice(bytes);
        }
        // No staged, whole-chunk or own staged namer, no committed namer, no own flag, no other.
        out.extend_from_slice(&[0; 6]);
    }
    out.extend_from_slice(phase);
    Bytes::from(out)
}

/// **(K2, a damaged lap record)** A stored lap is resumed only when it is a window a pass could
/// have stored; any other restarts the lap from the head, named, through the production resume
/// path. A committed object's fragment carries a stale mark, and the lap record holds a window of
/// that one mark. Stored as a pass stores it, the lap resumes (no restart) and the mark is dropped
/// under its root. Damaged — a judgment cursor at the window's end or past it, which would certify
/// a mark never judged; an owned-entry range under no session, or under a session key that does
/// not parse — the pass neither fails nor panics, names the restart, and judges the mark afresh:
/// no marker is ever written over it. A Complete supersede and GC passes before the drain then
/// reclaim nothing.
#[tokio::test]
async fn k2_a_damaged_lap_record_restarts_the_lap_and_never_certifies_past_its_marks() {
    let judge = |next: u32| [&[3_u8][..], &next.to_be_bytes()].concat();
    let mut unparsable = vec![0_u8, 1];
    unparsable.extend_from_slice(&(b"mpu:zz".len() as u32).to_be_bytes());
    unparsable.extend_from_slice(b"mpu:zz");
    unparsable.extend_from_slice(&[0, 0]);
    let cases: [(&str, Vec<u8>, bool); 5] = [
        ("the window as a pass stores it", vec![0, 0, 2], false),
        ("a judgment cursor at the window's end", judge(1), true),
        ("a judgment cursor past it", judge(2), true),
        (
            "an owned-entry range under no session",
            vec![0, 0, 0, 0],
            true,
        ),
        (
            "a range under a session key that does not parse",
            unparsable,
            true,
        ),
    ];
    for (case, phase, damaged) in cases {
        let rig = Rig::new().await;
        let object = "photos/k2-damaged";
        let prior = positions(&rig.write(object, 250, 1).await);
        rig.plant_mark(prior[0], legacy(STALE)).await;
        let window = [(key_of(prior[0]), legacy(STALE))];
        rig.plant(vec![
            (LAP_KEY.to_vec(), lap_record(&window, &phase)),
            (POSITION_KEY.to_vec(), Bytes::new()),
        ])
        .await;

        let outcome = rig.step().await;
        assert!(outcome.is_ok(), "{case}: the pass failed: {outcome:?}");
        let events = rig.audit.take();
        let restarted = cleanup(&events, "orphan-identity-restarted")
            .iter()
            .any(|f| f["reason"] == "unreadable-lap-record");
        assert_eq!(restarted, damaged, "{case}: {events:?}");
        for _ in 0..3 {
            if rig.marker().await.is_some() {
                break;
            }
            rig.pass().await;
        }
        assert!(rig.marker().await.is_some(), "{case}: the lap completed");
        assert_eq!(
            rig.mark(prior[0]).await,
            None,
            "{case}: judged and dropped before the marker"
        );
        rig.supersede(1, object, 250).await;
        rig.clock.advance(10 * GRACE);
        rig.gc_only(3).await;
        rig.assert_kept(&prior);
    }
}

/// **(K2, a pass whose lap moved under it)** A lap's records are written only over the records
/// the pass began from. Eight hundred unnamed stale marks span several passes; as one pass is
/// about to store its lap, another custodian's passes — a deposed leader's still in flight — run
/// the lap to its end and certify. The first pass's write loses and writes **nothing**: the marker
/// stands, and no lap or position is left behind it.
#[tokio::test]
async fn k2_a_pass_whose_lap_moved_under_it_writes_nothing() {
    let rig = Rig::new().await;
    unnamed_marks(&rig, 800, |_| legacy(STALE)).await;
    rig.pass().await;
    assert!(rig.value(LAP_KEY).await.is_some(), "a lap under way");
    let world = rig.world.clone();
    *rig.store.before_lap_write.lock().unwrap() = Some((
        false,
        hook(move || async move {
            for _ in 0..8 {
                world.pass_outside().await;
                if world.value(MARKER_KEY).await.is_some() {
                    return;
                }
            }
            panic!("the other custodian's passes never certified");
        }),
    ));

    rig.pass().await;
    assert!(
        rig.store.before_lap_write.lock().unwrap().is_none(),
        "the other custodian's passes ran before the lap's write"
    );
    assert!(rig.value(MARKER_KEY).await.is_some(), "their marker");
    assert_eq!(rig.value(LAP_KEY).await, None, "no lap behind the marker");
    assert_eq!(rig.value(POSITION_KEY).await, None, "no position either");
}

/// **(K3)** With a steady stream of inline unreferences under way — before every pass one object
/// overwritten and another unlinked, the gate closed — the marker is still written within four
/// passes. Thirty committed objects start with every fragment stale-marked.
#[tokio::test]
async fn k3_a_steady_stream_of_unreferences_does_not_starve_the_marker() {
    const STATED_PASSES: usize = 4;
    let rig = Rig::new().await;
    let mut puts = Vec::new();
    for i in 0..30 {
        let chunks = rig.write(&format!("photos/k3-{i:02}"), 300 + i, 1).await;
        for at in positions(&chunks) {
            puts.push((key_of(at), legacy(STALE)));
        }
    }
    rig.plant(puts).await;
    for pass in 0..STATED_PASSES as u64 {
        rig.clock.advance(TICK);
        rig.overwrite(300 + pass).await;
        rig.unlink(&format!("photos/k3-{:02}", 29 - pass)).await;
        rig.pass().await;
        if rig.marker().await.is_some() {
            return;
        }
    }
    panic!("no marker within {STATED_PASSES} passes under a steady stream of unreferences");
}

// ─────────────────────────────── (W) the walk's position ───────────────────────────────

/// **(W1)** A stored position that is not a key the walk could have ended a window on restarts the
/// lap — named — and never lets it write the marker. Page cap one record; three hundred malformed
/// ledger keys ahead of a stale mark on a committed object's fragment, so the first pass ends with
/// the walk between windows, its position a malformed key still in the ledger. That position is
/// then overwritten with `{"after":"ff"}`, `orphan:~`, `orphan:\xff`, a truncated key, one
/// longer than any backend accepts and a key the store holds outside the ledger: the next pass
/// names the position unusable (once, with its length), restarts from the head and writes no
/// marker. Passes after it judge the stale mark (dropped) before any marker; then a Complete
/// supersede and GC passes before the drain reclaim nothing.
#[tokio::test]
async fn w1_an_unusable_position_restarts_the_lap_and_never_writes_the_marker() {
    let mut over_long = b"orphan:".to_vec();
    over_long.resize(STATED_LEDGER_KEY_MAX + 1, b'z');
    let cases: [Vec<u8>; 6] = [
        br#"{"after":"ff"}"#.to_vec(),
        b"orphan:~".to_vec(),
        b"orphan:\xff".to_vec(),
        b"orphan:1:m02".to_vec(),
        over_long,
        // A key the store holds, outside the ledger: the lap record's own.
        LAP_KEY.to_vec(),
    ];
    for bad in cases {
        let run = name(&bad[..bad.len().min(24)]);
        let rig = Rig::capped(1).await;
        let object = "photos/w1";
        let prior = positions(&rig.write(object, 230, 1).await);
        let stale = *prior.iter().find(|at| at.0 == 2).unwrap();
        rig.plant_mark(stale, legacy(STALE)).await;
        let malformed = (0..300)
            .map(|n| (format!("orphan:1:m{n:04}").into_bytes(), legacy(STALE)))
            .collect();
        rig.plant(malformed).await;

        rig.pass().await;
        assert_eq!(rig.marker().await, None, "{run}");
        let resumable = rig.value(POSITION_KEY).await.unwrap();
        assert!(
            resumable.starts_with(b"orphan:1:m"),
            "{run}: between windows"
        );
        rig.plant(vec![(POSITION_KEY.to_vec(), Bytes::from(bad.clone()))])
            .await;

        rig.pass().await;
        let events = rig.audit.take();
        let restarted = cleanup(&events, "orphan-identity-restarted");
        assert!(
            restarted.iter().any(|f| f["reason"] == "unusable-position"),
            "{run}: {restarted:?}"
        );
        let unusable = cleanup(&events, "orphan-identity-unusable-position");
        assert_eq!(unusable.len(), 1, "{run}: named once");
        assert_eq!(unusable[0]["len"], bad.len().to_string(), "{run}");
        assert_eq!(rig.marker().await, None, "{run}: no marker");
        assert_eq!(
            rig.mark(stale).await,
            Some(legacy(STALE)),
            "{run}: not judged yet"
        );

        rig.until_marker(6, 0).await;
        // Dropped under its root — not necessarily named: the pass's names went to the malformed
        // keys it left first.
        assert_eq!(
            rig.mark(stale).await,
            None,
            "{run}: judged before the marker"
        );
        rig.supersede(1, object, 230).await;
        rig.clock.advance(10 * GRACE);
        rig.gc_only(3).await;
        rig.assert_kept(&prior);
    }
}

/// **(W1, a position the walk may go on from)** A stored position need not hold a mark any more.
/// With a lap stored between windows, the position is overwritten with a canonical mark key whose
/// mark is gone (GC reclaimed it, or a drop took it), then with a key no writer spells that the
/// ledger still holds, at the longest length a backend accepts. Each is where the walk goes on
/// from: the next pass restarts nothing and names no position unusable.
#[tokio::test]
async fn w1_a_position_the_walk_could_have_ended_a_window_on_resumes_the_lap() {
    // The lap a pass stores between windows (`oil\x01`, fence generation 0, untainted, no window).
    let between_windows = [&b"oil\x01"[..], &[0; 8], &[0, 0]].concat();
    let gone = key_of((
        1,
        FragmentId {
            chunk: 0x5_0000,
            index: 0,
        },
    ));
    let mut longest = b"orphan:1:m".to_vec();
    longest.resize(STATED_LEDGER_KEY_MAX, b'z');
    for (what, position, in_ledger) in [
        ("a canonical mark key whose mark is gone", gone, false),
        ("a malformed key of the longest length", longest, true),
    ] {
        let rig = Rig::new().await;
        unnamed_marks(&rig, 2, |_| legacy(STALE)).await;
        let mut puts = vec![
            (LAP_KEY.to_vec(), Bytes::from(between_windows.clone())),
            (POSITION_KEY.to_vec(), Bytes::from(position.clone())),
        ];
        if in_ledger {
            puts.push((position.clone(), legacy(STALE)));
        }
        rig.plant(puts).await;

        rig.pass().await;
        let events = rig.audit.take();
        assert!(
            cleanup(&events, "orphan-identity-restarted").is_empty(),
            "{what}: {events:?}"
        );
        assert!(
            cleanup(&events, "orphan-identity-unusable-position").is_empty(),
            "{what}"
        );
    }
}

/// **(W2)** Six hundred malformed ledger keys sharing a hundred-byte prefix, page cap one record —
/// more than two passes' windows of them — ahead of a stale mark no record names. Every pass moves
/// the stored position strictly past where the last one left it, never reading the same window
/// for ever, each names the keys it left (bounded, the rest counted), and the lap ends with the
/// marker within four passes.
#[tokio::test]
async fn w2_malformed_ledger_keys_are_walked_past() {
    const STATED_PASSES: usize = 4;
    let rig = Rig::capped(1).await;
    let shared = format!("orphan:1:{}", "x".repeat(100));
    let malformed = (0..600)
        .map(|n| (format!("{shared}{n:04}").into_bytes(), legacy(STALE)))
        .collect();
    rig.plant(malformed).await;
    let stale = unnamed_marks(&rig, 1, |_| legacy(STALE)).await[0];
    assert!(
        key_of(stale) < shared.clone().into_bytes(),
        "the unnamed mark is on server 0"
    );

    let mut last: Option<Bytes> = None;
    for pass in 1..=STATED_PASSES {
        rig.pass().await;
        let events = rig.audit.take();
        if rig.marker().await.is_some() {
            return;
        }
        let left = cleanup(&events, "orphan-identity-left");
        assert!(!left.is_empty(), "pass {pass}: the malformed keys named");
        let summed = cleanup(&events, "orphan-identity-unnamed");
        assert_eq!(summed.len(), 1, "pass {pass}: the rest summed once");
        assert_eq!(
            summed[0]["named"],
            STATED_NAMED_PER_PASS.to_string(),
            "pass {pass}: the stated bound"
        );
        assert_ne!(summed[0]["unnamed"], "0", "pass {pass}");
        let position = rig.value(POSITION_KEY).await.expect("a position");
        if let Some(last) = &last {
            assert!(position > *last, "pass {pass}: the position did not move");
        }
        last = Some(position);
    }
    panic!("no marker within {STATED_PASSES} passes");
}

// ─────────────────────────────── (P) bounded reads ───────────────────────────────

/// **(P1)** The lap completes on a store whose `inode:` count, staged-record count and
/// `retire:bytes:` count each exceed the backend's page cap (four records): six committed objects
/// and six `{chunks}` obligations each with a stale mark on one position (the drain held off), and
/// an open session with six parts. Each class is read in more than one page; every stale mark is
/// dropped, naming its root or its obligation; the marker is written.
#[tokio::test]
async fn p1_the_lap_completes_past_the_backends_page_cap() {
    const CAP: usize = 4;
    let rig = Rig::capped(CAP).await;
    rig.store.hold_drain.store(true, Ordering::SeqCst);
    let mut named = Vec::new();
    for i in 0..6 {
        let at = positions(&rig.write(&format!("photos/p1-{i}"), 400 + i, 1).await)[0];
        rig.plant_mark(at, legacy(STALE)).await;
        named.push((at, format!("inode:{}", 400 + i)));
    }
    for n in 0..6 {
        let chunks = chunks_from(rig.mint(1), 1);
        rig.fleet.store_all(&chunks);
        let at = positions(&chunks)[0];
        let (key, value, _) = chunks_obligation(50 + n, &chunks);
        rig.plant(vec![(key.clone(), value), (key_of(at), legacy(STALE))])
            .await;
        named.push((at, name(&key)));
    }
    let id = rig.session(1, "photos/p1-staged").await;
    let parts: Vec<(u32, Vec<ChunkRef>)> =
        (1..=6).map(|n| (n, chunks_from(rig.mint(1), 1))).collect();
    rig.plant_parts(&id, &parts).await;

    let mut events = Vec::new();
    let mut pages: HashMap<&str, usize> = HashMap::new();
    for _ in 0..4 {
        rig.pass().await;
        events.extend(rig.audit.take());
        for read in rig.store.reads() {
            *pages.entry(phase_of(&read)).or_default() += 1;
        }
        if rig.marker().await.is_some() {
            break;
        }
    }
    assert!(rig.marker().await.is_some(), "the lap completed");
    for (at, record) in named {
        assert_eq!(rig.mark(at).await, None, "{record}: dropped");
        assert_eq!(dropped_by(&events, at), Some(record));
    }
    for class in ["staged", "committed", "pending"] {
        assert!(pages[class] > 2, "{class}: read in pages, {pages:?}");
    }
}

/// **(P1, a reading that ends inside one session's owned entries)** Page cap one record; an open
/// session staging three hundred owned entries — more than one pass's reads — beside a stale mark
/// no record names. The first pass's budget runs out inside that session's `sidx:` range and the
/// lap stores where; the next pass's first budgeted read resumes the range after the entry it
/// stopped at — no restart — and the lap completes, leaving the mark for GC.
#[tokio::test]
async fn p1_a_reading_that_ends_inside_an_owned_entry_range_resumes_there() {
    let rig = Rig::capped(1).await;
    let id = rig.session(1, "photos/p1-sidx").await;
    let first = rig.mint(300);
    let entries = (0..300_u64)
        .map(|i| owned(&id, 1, first + ChunkId::from(i), vec![0, 1, 2]))
        .collect();
    rig.plant(entries).await;
    let at = unnamed_marks(&rig, 1, |_| legacy(STALE)).await[0];

    rig.pass().await;
    assert_eq!(rig.marker().await, None, "one pass cannot read the range");
    rig.pass().await;
    let reads = rig.store.reads();
    let events = rig.audit.take();
    assert!(
        cleanup(&events, "orphan-identity-restarted").is_empty(),
        "{events:?}"
    );
    let sidx = mp::sidx_range(&id);
    match &reads[FIXED] {
        Read::Page {
            prefix,
            after: Some(after),
        } if *prefix == sidx && after.starts_with(&sidx) => {}
        other => panic!("the second pass began at {other:?}"),
    }
    rig.until_marker(3, 0).await;
    assert_eq!(rig.mark(at).await, Some(legacy(STALE)), "left for GC");
}

/// **(P1, a reading that ends inside a pending generation's segments)** Page cap one record; a
/// segmented object superseded by the production Complete, its generation obligation pending (the
/// drain held off), and a stale mark no record names behind windows of malformed ledger keys that
/// size the first pass, from a probe pass, so its budget runs out after the first page of that
/// generation's `seg:` range. The next pass's first budgeted read resumes the range after that
/// segment — no restart — and the lap completes.
#[tokio::test]
async fn p1_a_reading_that_ends_inside_a_pending_generations_segments_resumes_there() {
    const BUDGET: usize = STATED_READS_PER_PASS - FIXED - 1;
    async fn fixture(fillers: u64) -> (Rig, Vec<u8>) {
        let rig = Rig::capped(1).await;
        rig.store.hold_drain.store(true, Ordering::SeqCst);
        let object = "photos/p1-seg";
        let (_, group) = rig.segmented(1, object, 260).await;
        retire_part_records(&rig, &upload(1), &[1, 2]).await;
        rig.supersede(2, object, 260).await;
        let malformed = (0..fillers)
            .map(|n| (format!("orphan:0:0m{n:04}").into_bytes(), legacy(STALE)))
            .collect();
        rig.plant(malformed).await;
        unnamed_marks(&rig, 1, |_| legacy(STALE)).await;
        (rig, md::seg_range_prefix(&group))
    }
    let first_segment = |reads: &[Read], prefix: &[u8]| {
        let budget = &reads[FIXED..];
        let pending = budget
            .iter()
            .position(|r| phase_of(r) == "pending")
            .expect("the pending class");
        pending
            + budget[pending..]
                .iter()
                .position(|r| matches!(r, Read::Page { prefix: p, .. } if p == prefix))
                .expect("the generation's segments")
    };

    let (probe, prefix) = fixture(1).await;
    probe.pass().await;
    let at = first_segment(&probe.store.reads(), &prefix);
    let fillers = 1 + (BUDGET - 1 - at) as u64;

    let (rig, prefix) = fixture(fillers).await;
    rig.pass().await;
    assert_eq!(rig.marker().await, None);
    let position = rig.value(POSITION_KEY).await.unwrap();
    rig.pass().await;
    let reads = rig.store.reads();
    let events = rig.audit.take();
    assert!(
        cleanup(&events, "orphan-identity-restarted").is_empty(),
        "{events:?}"
    );
    let fixed = match &reads[FIXED] {
        Read::Get(key) if !position.is_empty() && key.as_slice() == position.as_ref() => FIXED + 1,
        _ => FIXED,
    };
    match &reads[fixed] {
        Read::Page {
            prefix: p,
            after: Some(after),
        } if *p == prefix && after.starts_with(&prefix) => {}
        other => panic!("the second pass began at {other:?}"),
    }
    rig.until_marker(3, 0).await;
}

/// **(P3)** The pass's store reads, counted through the wrapper, never exceed the stated bound —
/// including a pass whose budget runs out with drops losing their commits. A hundred and twenty
/// stale marks on forty committed objects, every drop made to lose (the mark still the bytes
/// judged, so each is unsettled and re-read): every pass reads at most the bound, and the first
/// is within one judgment of it with at least two lost drops.
#[tokio::test]
async fn p3_a_pass_reads_no_more_than_the_stated_bound() {
    let rig = Rig::new().await;
    let mut puts = Vec::new();
    for i in 0..40 {
        for at in positions(&rig.write(&format!("photos/p3-{i:02}"), 500 + i, 1).await) {
            puts.push((key_of(at), legacy(STALE)));
        }
    }
    rig.plant(puts).await;
    rig.store.lose_drops.store(usize::MAX, Ordering::SeqCst);
    for pass in 0..3 {
        rig.pass().await;
        let reads = rig.store.reads().len();
        let (drops, lost) = rig.store.drops();
        assert!(reads <= STATED_READS_PER_PASS, "pass {pass}: {reads} reads");
        if pass == 0 {
            assert!(
                reads > STATED_READS_PER_PASS - 5,
                "pass 0 ends at the bound: {reads}"
            );
            assert!(
                lost >= 2 && lost == drops,
                "pass 0: {lost} of {drops} drops lost"
            );
        }
        assert_eq!(rig.marker().await, None);
    }
}

// ─────────────────────────────── (T) restore ───────────────────────────────

/// **(T, a restore racing the certification)** The marker's write requires the restore-fence
/// record as the certifying pass read it. A production post-restore pass lands between that
/// pass's reads and its certification: the certification loses and writes **nothing** — no
/// marker, not even one of the generation the restore ended, and no lap records — and the next
/// passes walk the ledger again under the new generation and certify for it.
#[tokio::test]
async fn t_a_restore_between_the_reads_and_the_certification_leaves_no_marker() {
    let rig = Rig::new().await;
    unnamed_marks(&rig, 1, |_| legacy(STALE)).await;
    let world = rig.world.clone();
    *rig.store.before_lap_write.lock().unwrap() = Some((
        true,
        hook(move || async move { world.restore_outside().await }),
    ));

    rig.pass().await;
    assert!(
        rig.store.before_lap_write.lock().unwrap().is_none(),
        "the restore ran before the certification"
    );
    let events = rig.audit.take();
    let certifications = cleanup(&events, "orphan-identity-certified");
    assert_eq!(certifications.len(), 1, "{certifications:?}");
    assert_eq!(certifications[0]["landed"], "false", "named as lost");
    assert!(rig.value(FENCE_KEY).await.is_some(), "a generation opened");
    assert_eq!(rig.value(MARKER_KEY).await, None, "the loser wrote nothing");
    assert_eq!(rig.value(LAP_KEY).await, None);
    assert_eq!(rig.value(POSITION_KEY).await, None);

    rig.until_marker(3, 0).await;
    assert_eq!(
        rig.marker().await.map(|(generation, _)| generation),
        Some(1)
    );
}

/// **(T)** A marker is written; stale marks are planted the way a restored image carries them and
/// the production post-restore pass runs. The marker now reads as **not** valid: GC, past every
/// grace, holds every marked fragment. The cleanup walks again and writes a marker valid for the
/// new fence generation; GC holds until one grace window past it, then reclaims.
#[tokio::test]
async fn t_a_restore_invalidates_the_marker_until_the_cleanup_walks_again() {
    let rig = Rig::new().await;
    let unlinked = positions(&rig.write("photos/t", 600, 1).await);
    rig.unlink("photos/t").await;
    rig.until_marker(2, 0).await;
    let before = rig.value(MARKER_KEY).await.unwrap();
    assert_eq!(read_marker(&before), (0, T0));

    let stale = unnamed_marks(&rig, 2, |_| legacy(STALE)).await;
    rig.clock.advance(2 * GRACE);
    rig.restore().await;
    assert_eq!(
        rig.value(MARKER_KEY).await,
        Some(before),
        "the image's marker"
    );
    rig.gc_only(2).await;
    rig.assert_kept(&unlinked);
    rig.assert_kept(&stale);
    let events = rig.audit.take();
    assert!(events.iter().any(|(target, f)| target == GC_AUDIT
        && f.get("reason").map(String::as_str) == Some("no-valid-marker")));

    let mut certified = None;
    for _ in 0..3 {
        rig.pass().await;
        if let Some((generation, at)) = rig.marker().await.filter(|&(g, _)| g != 0) {
            assert_eq!(generation, 1, "the generation the post-restore pass opened");
            certified = Some(at);
            break;
        }
    }
    let certified = certified.expect("a marker for the new generation");
    rig.clock.set(certified + GRACE - 1);
    rig.gc_only(2).await;
    rig.assert_kept(&unlinked);
    rig.assert_kept(&stale);
    rig.clock.set(certified + GRACE);
    rig.gc_only(2).await;
    rig.assert_gone(&unlinked);
    rig.assert_gone(&stale);
}
