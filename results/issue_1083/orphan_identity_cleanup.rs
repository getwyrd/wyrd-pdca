//! Issue #1083 — GC stops trusting an `orphan:` mark to name the event that last unreferenced its
//! fragment until a one-time **orphan-identity cleanup** has proved that every mark does, and
//! recorded that proof durably (proposal 0016 decision 4, its keyed protection and migration gate,
//! `0016:1228-1282`; X111, `0016:2650`).
//!
//! Every pass goes through `reconcile_step` with the contexts the deployed loop passes
//! (`crates/server/src/custodian.rs`, `reaper_pass` and the GC pass, both through
//! `reconcile_pass`): a **step** is the reconstruction context with the reaper's (cleanup, reaper,
//! drain), a **GC pass** the GC context alone, one clock behind both. Objects are written,
//! overwritten, unlinked, published and superseded by the production functions — the write path's
//! metadata phases and fan-out, `metadata::unlink`, `commit_overwrite`, `create_session` and
//! `complete_upload` — and restores go through `reconcile_after_restore`, over a real metadata
//! backend (`RedbMetadataStore::in_memory()`) behind a wrapper that can interleave another writer
//! with the cleanup's reads and commits, and a placement-aware chunk-store double.
//!
//! **This file compiles against the base's public API.** It names no type this change adds: the
//! cleanup's records are reached by their key bytes ([`MARKER_KEY`], [`LAP_KEY`]) and its verdicts
//! through the audit seam ([`CLEANUP_AUDIT`]). The legs that need the cleanup's own types, or a
//! window smaller than GC's 65,536 marks, are inline unit tests (`src/orphan_identity/tests.rs`):
//! the record codecs and lap restarts (W1), K2, K3, K4, P2 and W2's window-ending key.
//!
//! * **(G)** the gate: no valid marker, no marked reclaim (G1); the base's live gap, a Complete over
//!   a flat and a segmented object carrying a stale mark (G2); a valid marker one grace old leaves
//!   GC's keyed lookup as it was (G3).
//! * **(D)** dispatch: a reaper refusal does not stop the cleanup (D1); the no-fleet step runs none
//!   (D2); a cleanup fault costs the step nothing else (D3).
//! * **(J)** the per-mark rules, J1–J8, J3a–c, J5a, J6a.
//! * **(R)** races: a drop never lands over a namer that moved (R1, R3); a leave never rests on a
//!   torn reading (R2).
//! * **(K)** unreadable records block the marker until repaired (K1).
//! * **(P)** the lap completes past the scan cap (P1); one reading per class per pass (P3).
//! * **(T)** restore invalidates the marker (T1), and lands between a certifying pass's reads and
//!   its commit without a marker for the old generation (T2).
//! * **(W)** a lap record the walk could not have written, and malformed ledger keys, through steps.

#![forbid(unsafe_code)]

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fmt::Debug;
use std::future::Future;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use bytes::Bytes;
use futures_util::future::BoxFuture;
use tracing::field::{Field, Visit};
use tracing::instrument::WithSubscriber;
use tracing::Dispatch;
use tracing_subscriber::layer::Context;
use tracing_subscriber::prelude::*;
use wyrd_coordination_mem::MemCoordination;
use wyrd_core::metadata::{
    self as md, decode_orphan_mark, encode_orphan_mark, orphan_key, seg_key, ChunkMap, ChunkRef,
    EcScheme, InodeId, InodeRecord, InodeState, OrphanMark, SegmentGroup, SegmentNonce,
    SegmentRecord,
};
use wyrd_core::multipart::complete::{
    complete_upload, CompleteRequest, NamedParts, PublishRequest,
};
use wyrd_core::multipart::create::{create_session, CreateRequest, CreateRuntime};
use wyrd_core::multipart::{
    decode_fence_generation, decode_part_record, decode_part_summary, decode_retire_obligation,
    part_key, psum_key, retire_key, sidx_key, AttemptId, Budget, CompleteOutcome, CreateOutcome,
    Digest, OwnedEntry, PartNumber, PartSummary, RetireMode, RetireToken, StagedPlacement,
    UploadId,
};
use wyrd_core::placement::Topology;
use wyrd_core::write::{
    commit_create, commit_overwrite, intent, plan_write, release, write_fragments,
};
use wyrd_custodian::gc::W_WRITE_MILLIS;
use wyrd_custodian::{
    reconcile_after_restore, reconcile_step, Custodian, ExpiredPendingPolicy, FencedZone,
    GcContext, ReaperContext, ReaperPolicy, ReconcileError, Reconciled, ReconstructionContext,
};
use wyrd_metadata_redb::RedbMetadataStore;
use wyrd_testkit::{Clock, ManualClock};
use wyrd_traits::{
    ChunkId, ChunkStore, CommitOutcome, DServerId, FragmentId, Health, MetadataStore,
    PlacementChunkStore, Result as StoreResult, ScanPage, WriteBatch,
};

// ─────────────────────────────── fixtures ───────────────────────────────

/// The cleanup's completion marker, by its key bytes.
const MARKER_KEY: &[u8] = b"custodian:orphan-identity-marker";
/// The cleanup's lap record, by its key bytes.
const LAP_KEY: &[u8] = b"custodian:orphan-identity-lap";
/// The restore fence's record (`MPUFENCE_KEY`).
const FENCE_KEY: &[u8] = b"mpufence";
/// The audit target the cleanup names its blocks and drops on.
const CLEANUP_AUDIT: &str = "wyrd.custodian.orphan_identity.audit";
/// GC's audit target, where a held fragment's skip reason is named.
const GC_AUDIT: &str = "wyrd.custodian.gc.audit";
/// The skip reason GC names a fragment the closed gate holds under.
const UNPROVEN: &str = "orphan-identity-unproven";

/// Where every rig's clock starts.
const T0: u64 = 10_000_000;
/// The orphan grace every GC pass here honours.
const GRACE: u64 = 60_000;
/// A stale mark's stamp: long before the clock, as a restored image or an older custodian leaves
/// it.
const STALE: u64 = 1_000;
const BUCKET: &str = "photos";
const ROOT: InodeId = 0;
const BUCKET_RECORD: &[u8] = br#"{"name":"photos","created_at_millis":1}"#;
const COMMITTED_AT: u64 = 1_500;
const CHUNK_LEN: u64 = 64;
/// Two data fragments and one parity: three positions a chunk, on servers `0, 1, 2`.
const RS21: EcScheme = EcScheme::ReedSolomon { k: 2, m: 1 };

type Position = (DServerId, FragmentId);

fn upload(n: u64) -> UploadId {
    UploadId::new(format!("{n:032x}")).unwrap()
}

fn attempt(n: u64) -> AttemptId {
    AttemptId::new(format!("{:032x}", 0xa77e_0000_u64 + n)).unwrap()
}

fn part(n: u32) -> PartNumber {
    PartNumber::new(n).unwrap()
}

/// A record's name as the audit spells it: printable ASCII as is, `\` doubled, any other byte
/// `\xNN` (`gc.rs`, `object_name`).
fn name(key: &[u8]) -> String {
    let mut name = String::new();
    for &byte in key {
        match byte {
            b'\\' => name.push_str(r"\\"),
            0x20..=0x7e => name.push(byte as char),
            _ => name.push_str(&format!("\\x{byte:02x}")),
        }
    }
    name
}

fn digest_of(n: u32) -> Digest {
    let mut bytes = [0x3c; 32];
    bytes[..4].copy_from_slice(&n.to_be_bytes());
    Digest::from_bytes(bytes)
}

fn chunk(id: ChunkId, placement: Vec<DServerId>) -> ChunkRef {
    ChunkRef {
        id,
        scheme: RS21,
        len: CHUNK_LEN,
        placement,
    }
}

/// `count` RS(2,1) chunks from id `first`, each on servers `0, 1, 2`.
fn chunks_from(first: ChunkId, count: u64) -> Vec<ChunkRef> {
    (0..count)
        .map(|i| chunk(first + ChunkId::from(i), vec![0, 1, 2]))
        .collect()
}

/// Every fragment position `chunks` names, in order.
fn positions(chunks: &[ChunkRef]) -> Vec<Position> {
    chunks
        .iter()
        .flat_map(|c| {
            c.fragments()
                .map(|(index, dserver)| (dserver, FragmentId { chunk: c.id, index }))
                .collect::<Vec<_>>()
        })
        .collect()
}

fn mark_key((dserver, frag): Position) -> Vec<u8> {
    orphan_key(dserver, frag)
}

fn legacy(at: u64) -> Bytes {
    encode_orphan_mark(&OrphanMark::legacy(at))
}

fn structured(at: u64, event: &str) -> Bytes {
    encode_orphan_mark(&OrphanMark::structured(at, event).unwrap())
}

fn reclaiming(at: u64) -> Bytes {
    encode_orphan_mark(&OrphanMark::legacy(at).into_reclaiming())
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

/// A per-part `{chunks}` obligation's key for upload `n`, and its token's event.
fn chunks_obligation(n: u64, chunks: &[ChunkRef]) -> (Vec<u8>, Bytes, String) {
    let token = RetireToken::Session {
        upload_id: upload(n),
        epoch: 0,
        part: Some((part(1), attempt(n))),
    };
    let key = retire_key(RetireMode::Bytes, &token);
    let value = format!("{{\"chunks\":{}}}", name(&md::encode(&chunks)));
    let (_, _, payload) = decode_retire_obligation(&key, value.as_bytes()).expect("valid");
    assert_eq!(md::encode(&payload), value.as_bytes(), "canonical");
    (key, Bytes::from(value), token.to_string())
}

/// A profile admitting eight sessions; Complete and the part commit read no other cap of it.
fn profile() -> Budget {
    let json = "{\"w_ref\":16,\"max_part_chunks\":1,\"max_parts_per_session\":1,\
                \"max_inflight_parts\":1,\"max_staged_chunks\":1}";
    md::decode(json.as_bytes()).expect("a legal profile")
}

/// Create's runtime: one fixed identity, no jitter, no wait.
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

/// A production Complete of `id` at `object`, naming `named`, publishing under `inode` when the
/// name is free and superseding the object there when it is not.
async fn complete_on(
    meta: &RedbMetadataStore,
    id: &UploadId,
    object: &str,
    named: &[u32],
    inode: InodeId,
) {
    let list = NamedParts::new(named.iter().map(|&n| (part(n), digest_of(n))).collect()).unwrap();
    let request = CompleteRequest {
        bucket: BUCKET,
        parent: ROOT,
        object,
        parts: &list,
        fenced_at_millis: 2_000,
        clock_source: "wall",
    };
    let publish = PublishRequest {
        fresh_inode: inode,
        completed_at_millis: 3_000,
    };
    let outcome = complete_upload(meta, id, &request, &publish).await;
    assert!(
        matches!(outcome, Ok(CompleteOutcome::Published(_))),
        "{outcome:?}"
    );
}

// ─────────────────────────────── the store ───────────────────────────────

/// Another writer's work, run on the inner store at a chosen instant of the cleanup's pass.
type Action = Box<dyn FnOnce() -> BoxFuture<'static, ()> + Send>;

/// When an armed [`Action`] runs: before the cleanup's `nth` page (from 1) of a range under
/// `prefix`, before its first drop's commit, or before its marker commit.
#[derive(Clone, Debug, PartialEq, Eq)]
enum When {
    Page { prefix: Vec<u8>, nth: usize },
    Drop,
    Certify,
}

/// What one counted cleanup pass read: every key a read handed out, in order, and the keyed reads
/// that found nothing.
#[derive(Default, Debug)]
struct Counted {
    handed: Vec<Vec<u8>>,
    misses: usize,
}

/// `RedbMetadataStore` behind a wrapper that tells the cleanup's reads from the other legs' — the
/// cleanup is a step's last leg, and its first read of a record of its own is the lap record —
/// and can run another writer at an instant of the cleanup's pass, fault one keyed read, and count
/// the cleanup's reads.
struct Store {
    inner: Arc<RedbMetadataStore>,
    armed: Mutex<Option<(When, Action)>>,
    fired: AtomicBool,
    /// Set at the step's read of the lap record: every read after it is the cleanup's.
    in_cleanup: AtomicBool,
    pages: Mutex<HashMap<Vec<u8>, usize>>,
    /// Fail the next keyed read of this key, once.
    faulting: Mutex<Option<Vec<u8>>>,
    /// Count the cleanup's reads from its read of the marker on, when armed.
    counting: Mutex<Option<Counted>>,
    count_next: AtomicBool,
}

impl Store {
    fn over(inner: RedbMetadataStore) -> Self {
        Self {
            inner: Arc::new(inner),
            armed: Mutex::new(None),
            fired: AtomicBool::new(false),
            in_cleanup: AtomicBool::new(false),
            pages: Mutex::new(HashMap::new()),
            faulting: Mutex::new(None),
            counting: Mutex::new(None),
            count_next: AtomicBool::new(false),
        }
    }

    /// A new step: nothing of the cleanup read yet.
    fn begin_step(&self) {
        self.in_cleanup.store(false, Ordering::SeqCst);
        self.pages.lock().unwrap().clear();
    }

    fn arm(&self, when: When, action: Action) {
        self.fired.store(false, Ordering::SeqCst);
        *self.armed.lock().unwrap() = Some((when, action));
    }

    fn fired(&self) -> bool {
        self.fired.load(Ordering::SeqCst)
    }

    async fn fire(&self, now: &When) {
        let action = {
            let mut armed = self.armed.lock().unwrap();
            match armed.take() {
                Some((when, action)) if when == *now => Some(action),
                other => {
                    *armed = other;
                    None
                }
            }
        };
        if let Some(action) = action {
            action().await;
            self.fired.store(true, Ordering::SeqCst);
        }
    }

    fn hand_out(&self, key: &[u8]) {
        if let Some(counted) = self.counting.lock().unwrap().as_mut() {
            counted.handed.push(key.to_vec());
        }
    }

    /// Fixture writes, straight to the inner store.
    async fn plant(&self, puts: Vec<(Vec<u8>, Bytes)>) {
        for chunk in puts.chunks(400) {
            let mut batch = WriteBatch::new();
            batch.puts.extend(chunk.iter().cloned());
            assert_eq!(
                self.inner.commit(batch).await.unwrap(),
                CommitOutcome::Committed
            );
        }
    }

    async fn remove(&self, keys: Vec<Vec<u8>>) {
        let mut batch = WriteBatch::new();
        batch.deletes.extend(keys);
        assert_eq!(
            self.inner.commit(batch).await.unwrap(),
            CommitOutcome::Committed
        );
    }

    async fn value(&self, key: &[u8]) -> Option<Bytes> {
        self.inner.get(key).await.unwrap()
    }

    async fn under(&self, prefix: &[u8]) -> BTreeMap<Vec<u8>, Bytes> {
        under_on(&self.inner, prefix).await
    }
}

/// Every record of `meta` under `prefix`, straight from the backend.
async fn under_on(meta: &RedbMetadataStore, prefix: &[u8]) -> BTreeMap<Vec<u8>, Bytes> {
    let mut records = BTreeMap::new();
    let mut after: Option<Vec<u8>> = None;
    loop {
        let (page, next) = meta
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

/// The records drain's exact deletes on `meta` for session `id`'s published parts: its `part:` and
/// `psum:` records (`retirement.rs`, `parts_step`) and the records obligation that owed them.
async fn retire_records_on(meta: &RedbMetadataStore, id: &UploadId) {
    let mut batch = WriteBatch::new();
    for prefix in [
        format!("part:{id}:"),
        format!("psum:{id}:"),
        format!("retire:records:s:{id}:"),
    ] {
        batch
            .deletes
            .extend(under_on(meta, prefix.as_bytes()).await.into_keys());
    }
    assert_eq!(meta.commit(batch).await.unwrap(), CommitOutcome::Committed);
}

#[async_trait]
impl MetadataStore for Store {
    async fn get(&self, key: &[u8]) -> StoreResult<Option<Bytes>> {
        if key == MARKER_KEY && self.count_next.swap(false, Ordering::SeqCst) {
            *self.counting.lock().unwrap() = Some(Counted::default());
        }
        if key == LAP_KEY {
            self.in_cleanup.store(true, Ordering::SeqCst);
        }
        let faulting = {
            let mut faulting = self.faulting.lock().unwrap();
            match faulting.as_deref() == Some(key) {
                true => faulting.take(),
                false => None,
            }
        };
        if faulting.is_some() {
            return Err("injected: the read of the cleanup's own record failed".into());
        }
        let value = self.inner.get(key).await?;
        match &value {
            Some(_) => self.hand_out(key),
            None => {
                if let Some(counted) = self.counting.lock().unwrap().as_mut() {
                    counted.misses += 1;
                }
            }
        }
        Ok(value)
    }

    async fn scan(&self, prefix: &[u8]) -> StoreResult<Vec<(Vec<u8>, Bytes)>> {
        let rows = self.inner.scan(prefix).await?;
        for (key, _) in &rows {
            self.hand_out(key);
        }
        Ok(rows)
    }

    async fn scan_page(
        &self,
        prefix: &[u8],
        after: Option<&[u8]>,
        limit: usize,
    ) -> StoreResult<ScanPage> {
        if self.in_cleanup.load(Ordering::SeqCst) {
            let armed = self
                .armed
                .lock()
                .unwrap()
                .as_ref()
                .map(|(when, _)| when.clone());
            if let Some(When::Page {
                prefix: watched,
                nth,
            }) = armed
            {
                if prefix.starts_with(&watched) {
                    let seen = {
                        let mut pages = self.pages.lock().unwrap();
                        let seen = pages.entry(watched.clone()).or_default();
                        *seen += 1;
                        *seen
                    };
                    if seen == nth {
                        self.fire(&When::Page {
                            prefix: watched,
                            nth,
                        })
                        .await;
                    }
                }
            }
        }
        let (rows, next) = self.inner.scan_page(prefix, after, limit).await?;
        for (key, _) in &rows {
            self.hand_out(key);
        }
        Ok((rows, next))
    }

    async fn commit(&self, batch: WriteBatch) -> StoreResult<CommitOutcome> {
        let cleanup_drop = batch.preconditions.iter().any(|p| p.key == LAP_KEY)
            && batch.deletes.iter().any(|key| key.starts_with(b"orphan:"));
        if cleanup_drop {
            self.fire(&When::Drop).await;
        }
        if batch.puts.iter().any(|(key, _)| key == MARKER_KEY) {
            self.fire(&When::Certify).await;
        }
        self.inner.commit(batch).await
    }
}

// ─────────────────────────────── the D servers ───────────────────────────────

/// In-process D servers addressed by id; each server's own view ([`Server`]) is what GC and
/// reconstruction list and delete through.
#[derive(Clone, Default)]
struct Fleet(Arc<Mutex<BTreeMap<DServerId, HashMap<FragmentId, Bytes>>>>);

impl Fleet {
    fn serving(ids: impl IntoIterator<Item = DServerId>) -> Self {
        let servers = ids.into_iter().map(|id| (id, HashMap::new())).collect();
        Self(Arc::new(Mutex::new(servers)))
    }

    fn put(&self, dserver: DServerId, frag: FragmentId, bytes: Bytes) {
        let mut servers = self.0.lock().unwrap();
        servers
            .get_mut(&dserver)
            .expect("a server")
            .insert(frag, bytes);
    }

    fn holds(&self, (dserver, frag): Position) -> bool {
        let servers = self.0.lock().unwrap();
        servers
            .get(&dserver)
            .is_some_and(|held| held.contains_key(&frag))
    }

    fn take(&self, dserver: DServerId, frag: FragmentId) -> Option<Bytes> {
        let mut servers = self.0.lock().unwrap();
        servers
            .get_mut(&dserver)
            .and_then(|held| held.remove(&frag))
    }

    fn store_all(&self, chunks: &[ChunkRef]) {
        for (dserver, frag) in positions(chunks) {
            self.put(dserver, frag, Bytes::from(format!("{frag:?}")));
        }
    }

    fn ids(&self) -> Vec<DServerId> {
        self.0.lock().unwrap().keys().copied().collect()
    }

    fn servers(&self) -> Vec<Server> {
        self.ids()
            .into_iter()
            .map(|id| Server {
                id,
                fleet: self.clone(),
            })
            .collect()
    }
}

#[async_trait]
impl ChunkStore for Fleet {
    async fn put_fragment(&self, _: FragmentId, _: Bytes, _: Option<u64>) -> StoreResult<()> {
        Err("Fleet: a write must address a D server".into())
    }

    async fn get_fragment(&self, id: FragmentId) -> StoreResult<Option<Bytes>> {
        let servers = self.0.lock().unwrap();
        Ok(servers.values().find_map(|held| held.get(&id).cloned()))
    }

    async fn list_fragments(&self) -> StoreResult<Vec<FragmentId>> {
        let servers = self.0.lock().unwrap();
        Ok(servers
            .values()
            .flat_map(|held| held.keys().copied())
            .collect())
    }

    async fn delete_fragment(&self, id: FragmentId) -> StoreResult<()> {
        for held in self.0.lock().unwrap().values_mut() {
            held.remove(&id);
        }
        Ok(())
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
        let servers = self.0.lock().unwrap();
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
        let servers = self.fleet.0.lock().unwrap();
        Ok(servers
            .get(&self.id)
            .and_then(|held| held.get(&id).cloned()))
    }

    async fn list_fragments(&self) -> StoreResult<Vec<FragmentId>> {
        let servers = self.fleet.0.lock().unwrap();
        let held = servers.get(&self.id);
        Ok(held
            .map(|h| h.keys().copied().collect())
            .unwrap_or_default())
    }

    async fn delete_fragment(&self, id: FragmentId) -> StoreResult<()> {
        self.fleet.take(self.id, id);
        Ok(())
    }

    async fn health(&self) -> StoreResult<Health> {
        Ok(Health::Healthy)
    }
}

// ─────────────────────────────── the audit seam ───────────────────────────────

/// The cleanup's audit events and GC's skip reasons, captured by a subscriber attached to each
/// pass's future.
#[derive(Clone, Default)]
struct Audit {
    cleanup: Arc<Mutex<Vec<HashMap<String, String>>>>,
    skips: Arc<Mutex<Vec<String>>>,
}

impl<S: tracing::Subscriber> tracing_subscriber::Layer<S> for Audit {
    fn on_event(&self, event: &tracing::Event<'_>, _ctx: Context<'_, S>) {
        let mut fields = FieldText(HashMap::new());
        event.record(&mut fields);
        match event.metadata().target() {
            CLEANUP_AUDIT => self.cleanup.lock().unwrap().push(fields.0),
            GC_AUDIT if fields.0.get("action").map(String::as_str) == Some("skip") => {
                if let Some(reason) = fields.0.get("reason") {
                    self.skips.lock().unwrap().push(reason.clone());
                }
            }
            _ => {}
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

    /// The cleanup's events since the last call, and empties the capture.
    fn take(&self) -> Vec<HashMap<String, String>> {
        std::mem::take(&mut *self.cleanup.lock().unwrap())
    }

    /// GC's skip reasons since the last call, and empties the capture.
    fn take_skips(&self) -> Vec<String> {
        std::mem::take(&mut *self.skips.lock().unwrap())
    }
}

/// The cleanup's events whose action is `action`, naming `record`.
fn named<'e>(
    events: &'e [HashMap<String, String>],
    action: &str,
    record: &[u8],
) -> Vec<&'e HashMap<String, String>> {
    let record = name(record);
    events
        .iter()
        .filter(|event| {
            event.get("action").map(String::as_str) == Some(action)
                && event.get("record") == Some(&record)
        })
        .collect()
}

/// Whether any of `events` is the cleanup's block or unreadable record naming `record`.
fn blocked_on(events: &[HashMap<String, String>], record: &[u8]) -> bool {
    let record = name(record);
    events.iter().any(|event| {
        event.get("record") == Some(&record)
            && event
                .get("action")
                .is_some_and(|action| action != "drop-mark" && action != "malformed-orphan-key")
    })
}

/// Whether any of `events` is the cleanup dropping the mark at `position`.
fn dropped((dserver, frag): Position, events: &[HashMap<String, String>]) -> bool {
    events.iter().any(|event| {
        event.get("action").map(String::as_str) == Some("drop-mark")
            && event.get("dserver") == Some(&dserver.to_string())
            && event.get("chunk") == Some(&wyrd_traits::chunk_hex(frag.chunk))
            && event.get("index") == Some(&frag.index.to_string())
    })
}

// ─────────────────────────────── the rig ───────────────────────────────

/// One store, one fleet, one clock — the deployed loop's one time source — and the audit seam.
struct Rig {
    store: Store,
    fleet: Fleet,
    clock: ManualClock,
    audit: Audit,
    /// Whether the reaper's profile is other than the stored one: every step's reaper then
    /// refuses, and the retirement leg — the drain — does not run (`reconciliation.rs`, `reap`).
    refusing: AtomicBool,
}

impl Rig {
    async fn new() -> Self {
        Self::over(RedbMetadataStore::in_memory().unwrap()).await
    }

    /// A rig whose backend pages hold at most `cap` rows.
    async fn capped(cap: usize) -> Self {
        Self::over(RedbMetadataStore::in_memory().unwrap().with_scan_cap(cap)).await
    }

    async fn over(backend: RedbMetadataStore) -> Self {
        let rig = Self {
            store: Store::over(backend),
            fleet: Fleet::serving(0..3),
            clock: ManualClock::new(T0),
            audit: Audit::default(),
            refusing: AtomicBool::new(false),
        };
        rig.store
            .plant(vec![(
                md::bucket_key(BUCKET),
                Bytes::from_static(BUCKET_RECORD),
            )])
            .await;
        rig
    }

    fn now(&self) -> u64 {
        self.clock.now_millis()
    }

    /// Hold the drain off: the reaper refuses every step from here on. Its refusal is a profile
    /// other than the stored one, and none is stored before a first Create, so a caller makes a
    /// session before its step.
    fn hold_drain(&self, held: bool) {
        self.refusing.store(held, Ordering::SeqCst);
    }

    /// One step as the deployed loop runs it (`reaper_pass` with the reconstruction context): a
    /// fresh leadership term and contexts, `now_millis` and the contexts' clock one source.
    async fn step(&self) -> Result<Reconciled, ReconcileError> {
        self.store.begin_step();
        let (zone, custodian) = elect().await;
        let servers = self.fleet.servers();
        let fleet: Vec<(DServerId, &dyn ChunkStore)> = servers
            .iter()
            .map(|s| (s.id, s as &dyn ChunkStore))
            .collect();
        let topology = Topology::default();
        let mut policy = ReaperPolicy::default();
        if !self.refusing.load(Ordering::SeqCst) {
            policy.profile = profile();
        }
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
            clock_source: "wall",
            policy: &policy,
        };
        let now = self.now();
        reconcile_step(
            &zone,
            &custodian,
            None,
            None,
            Some(&ctx),
            None,
            Some(&reaper),
            now,
        )
        .with_subscriber(self.audit.dispatch())
        .await
    }

    /// One GC pass over the whole fleet at the clock's reading.
    async fn gc(&self) -> Reconciled {
        self.store.begin_step();
        let (zone, custodian) = elect().await;
        let servers = self.fleet.servers();
        let fleet: Vec<(DServerId, &dyn ChunkStore)> = servers
            .iter()
            .map(|s| (s.id, s as &dyn ChunkStore))
            .collect();
        let ctx = GcContext {
            meta: &self.store,
            fleet: &fleet,
            grace_window_millis: GRACE,
            expired_pending: ExpiredPendingPolicy::Defer,
        };
        let now = self.now();
        reconcile_step(&zone, &custodian, Some(&ctx), None, None, None, None, now)
            .with_subscriber(self.audit.dispatch())
            .await
            .expect("the GC pass never fails")
    }

    /// GC-only passes "before the drain": the clock past every stale stamp's grace, and twice.
    async fn gc_before_the_drain(&self) {
        for _ in 0..2 {
            self.gc().await;
        }
    }

    /// The stored marker as `(fence, certified_at)`, read through its key and spelling.
    async fn marker(&self) -> Option<(String, u64)> {
        let stored = self.store.value(MARKER_KEY).await?;
        let text = String::from_utf8(stored.to_vec()).expect("an ASCII marker");
        let (fence, certified) = text
            .strip_prefix("fence=")
            .and_then(|rest| rest.split_once(" certified_at="))
            .unwrap_or_else(|| panic!("a marker spelled as the gate reads it: {text:?}"));
        Some((
            fence.to_owned(),
            certified.parse().expect("a decimal instant"),
        ))
    }

    /// Steps until the marker is written, at most `max`; the number taken.
    async fn certify(&self, max: usize) -> usize {
        for steps in 1..=max {
            self.step().await.expect("the step never fails");
            if self.marker().await.is_some() {
                return steps;
            }
        }
        panic!("no marker within {max} steps: {:?}", self.audit.take())
    }

    /// Write a flat RS(2,1) object `object` under `inode` through the write path, its fragments on
    /// the fleet: `count` chunks from id `first`.
    async fn object(
        &self,
        object: &str,
        inode: InodeId,
        first: ChunkId,
        count: u64,
    ) -> Vec<ChunkRef> {
        let mut next = first;
        let data = vec![7_u8; 4 * count as usize];
        let plan = plan_write(&data, 4, RS21, || {
            let id = next;
            next += 1;
            id
        })
        .unwrap();
        intent(&*self.store.inner, &plan, self.now() + GRACE)
            .await
            .unwrap();
        write_fragments(&self.fleet, &plan).await.unwrap();
        let landed = commit_create(&*self.store.inner, ROOT, object, inode, &plan, self.now())
            .await
            .unwrap();
        assert_eq!(landed, CommitOutcome::Committed, "{object}");
        release(&*self.store.inner, &plan).await.unwrap();
        plan.chunk_refs()
    }

    /// The production inline unlink of `object`, its fragments marked at `at`.
    async fn unlink(&self, object: &str, at: u64) {
        let unlinked = md::unlink(&*self.store.inner, ROOT, object, at)
            .await
            .unwrap()
            .expect("the object existed");
        assert_eq!(unlinked.outcome, CommitOutcome::Committed);
    }

    /// A session made by Create, numbered `n`, targeting `object`.
    async fn session(&self, n: u64, object: &str) -> UploadId {
        let request = CreateRequest {
            bucket: BUCKET,
            parent: ROOT,
            object,
            content_type: None,
            created_at_millis: 1_000,
            clock_source: "wall",
        };
        let nonce = SegmentNonce::new(format!("{:032x}", 0x5e60_0000 + n)).unwrap();
        let created = create_session(
            &*self.store.inner,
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

    /// Plant `parts` of `id`, their fragments on the fleet.
    async fn plant_parts(&self, id: &UploadId, parts: &[(u32, Vec<ChunkRef>)]) {
        let mut puts = Vec::new();
        for (n, chunks) in parts {
            puts.extend(plant_part(id, *n, chunks));
            self.fleet.store_all(chunks);
        }
        self.store.plant(puts).await;
    }

    async fn complete(&self, id: &UploadId, object: &str, named: &[u32], inode: InodeId) {
        complete_on(&self.store.inner, id, object, named, inode).await;
    }

    /// The records drain's exact deletes for session `id`'s published parts: its `part:` and
    /// `psum:` records (`retirement.rs`, `parts_step`) and the records obligation that owed them.
    async fn retire_records(&self, id: &UploadId) {
        retire_records_on(&self.store.inner, id).await;
    }

    /// Session `n`'s Complete over two parts of 100 chunks each from `first`: a **segmented** root
    /// at `object`, its records drain done by its exact deletes. The chunks, and the root's group.
    async fn publish_segmented(
        &self,
        n: u64,
        object: &str,
        inode: InodeId,
        first: ChunkId,
    ) -> (Vec<ChunkRef>, SegmentGroup) {
        let id = self.session(n, object).await;
        let parts = vec![
            (1, chunks_from(first, 100)),
            (2, chunks_from(first + 100, 100)),
        ];
        self.plant_parts(&id, &parts).await;
        self.complete(&id, object, &[1, 2], inode).await;
        self.retire_records(&id).await;
        let root = self.root(inode).await;
        let ChunkMap::Segmented(map) = &root.chunk_map else {
            panic!("a segmented root");
        };
        let chunks = parts.into_iter().flat_map(|(_, chunks)| chunks).collect();
        (chunks, map.group().clone())
    }

    /// Supersede the object at `object` with session `n`'s one-chunk part, by the production
    /// Complete: the generation obligation's key.
    async fn supersede(&self, n: u64, object: &str, inode: InodeId, id: ChunkId) -> Vec<u8> {
        let before = self.store.under(b"retire:bytes:g:").await;
        let session = self.session(n, object).await;
        self.plant_parts(&session, &[(1, chunks_from(id, 1))]).await;
        self.complete(&session, object, &[1], inode).await;
        let after = self.store.under(b"retire:bytes:g:").await;
        let installed: Vec<_> = after
            .keys()
            .filter(|key| !before.contains_key(*key))
            .collect();
        assert_eq!(installed.len(), 1, "the superseded generation's obligation");
        installed[0].clone()
    }

    async fn root(&self, inode: InodeId) -> InodeRecord {
        md::decode(&self.store.value(&md::inode_key(inode)).await.unwrap()).unwrap()
    }

    async fn mark(&self, position: Position) -> Option<Bytes> {
        self.store.value(&mark_key(position)).await
    }

    async fn plant_mark(&self, position: Position, value: Bytes) {
        self.store.plant(vec![(mark_key(position), value)]).await;
    }

    fn assert_kept(&self, positions: &[Position]) {
        for &position in positions {
            assert!(self.fleet.holds(position), "{position:?} was reclaimed");
        }
    }

    fn assert_gone(&self, positions: &[Position]) {
        for &position in positions {
            assert!(!self.fleet.holds(position), "{position:?} survived");
        }
    }

    /// Full passes — a step, then a GC pass — the clock advancing `advance` after each, until every
    /// position of `watched` is gone, at most `max` of them. No watched fragment is ever gone
    /// before the grace of the last mark seen on it, nor before `floor`, nor without a marker one
    /// grace old. The passes taken.
    async fn full_passes_until_gone(
        &self,
        watched: &[Position],
        advance: u64,
        max: usize,
        floor: u64,
    ) -> usize {
        let mut stamps: HashMap<Position, u64> = HashMap::new();
        for passes in 1..=max {
            self.step().await.expect("the step never fails");
            for &position in watched {
                if let Some(stored) = self.mark(position).await {
                    if let Ok(mark) = decode_orphan_mark(&stored) {
                        stamps.insert(position, mark.orphaned_at_millis());
                    }
                }
            }
            let held: Vec<Position> = watched
                .iter()
                .copied()
                .filter(|&p| self.fleet.holds(p))
                .collect();
            self.gc().await;
            let now = self.now();
            for position in held.iter().copied().filter(|&p| !self.fleet.holds(p)) {
                let stamp = stamps
                    .get(&position)
                    .unwrap_or_else(|| panic!("{position:?} reclaimed with no mark ever seen"));
                assert!(
                    now >= stamp + GRACE,
                    "{position:?} reclaimed at {now}, marked {stamp}"
                );
                assert!(
                    now >= floor,
                    "{position:?} reclaimed at {now}, before {floor}"
                );
                let (_, certified) = self.marker().await.expect("reclaimed only under a marker");
                assert!(
                    now >= certified + GRACE,
                    "{position:?} reclaimed at {now}, certified {certified}"
                );
            }
            if watched.iter().all(|&p| !self.fleet.holds(p)) {
                return passes;
            }
            self.clock.advance(advance);
        }
        panic!("{watched:?} not all gone within {max} full passes")
    }
}

/// The production overwrite of `inode` on `meta` with one chunk `id`, written to `fleet`.
async fn overwrite_on(
    meta: &RedbMetadataStore,
    fleet: &Fleet,
    inode: InodeId,
    id: ChunkId,
    at: u64,
) {
    let prior: InodeRecord =
        md::decode(&meta.get(&md::inode_key(inode)).await.unwrap().unwrap()).unwrap();
    let plan = plan_write(b"abcd", 4, RS21, || id).unwrap();
    intent(meta, &plan, at + GRACE).await.unwrap();
    write_fragments(fleet, &plan).await.unwrap();
    let landed = commit_overwrite(meta, inode, &prior, &plan, at)
        .await
        .unwrap();
    assert_eq!(landed, CommitOutcome::Committed);
    release(meta, &plan).await.unwrap();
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

/// The production post-restore pass over `meta` and `fleet`, at `now`.
async fn restore_on(meta: &RedbMetadataStore, fleet: &Fleet, now: u64) {
    let servers = fleet.servers();
    let listed: Vec<(DServerId, &dyn ChunkStore)> = servers
        .iter()
        .map(|s| (s.id, s as &dyn ChunkStore))
        .collect();
    let ctx = GcContext {
        meta,
        fleet: &listed,
        grace_window_millis: GRACE,
        expired_pending: ExpiredPendingPolicy::Defer,
    };
    reconcile_after_restore(&ctx, now)
        .await
        .expect("the post-restore pass runs");
}

// ─────────────────────────────── (G) the gate ───────────────────────────────

/// **(G1)** With no valid marker, GC reclaims no marked fragment, whatever the mark's age or shape:
/// a stale legacy mark, a structured mark whose obligation is gone, a `reclaiming` mark and a
/// production unlink's mark past its grace all hold their fragments, each skipped as unproven.
#[tokio::test]
async fn g1_with_no_valid_marker_gc_reclaims_no_marked_fragment() {
    let rig = Rig::new().await;
    let stale = chunks_from(1_000, 1);
    rig.fleet.store_all(&stale);
    let at = positions(&stale);
    rig.plant_mark(at[0], legacy(STALE)).await;
    rig.plant_mark(at[1], structured(STALE, "g:99:1")).await;
    rig.plant_mark(at[2], reclaiming(STALE)).await;
    let unlinked = rig.object("photos/g1", 11, 1_100, 1).await;
    rig.unlink("photos/g1", T0).await;
    rig.clock.advance(GRACE);

    for _ in 0..2 {
        let answered = rig.gc().await;
        rig.assert_kept(&at);
        rig.assert_kept(&positions(&unlinked));
        assert_eq!(
            answered,
            Reconciled::Partial,
            "held marks are due, not converged"
        );
    }
    let skips = rig.audit.take_skips();
    assert_eq!(
        skips.iter().filter(|reason| *reason == UNPROVEN).count(),
        2 * 6,
        "every marked fragment held as unproven, every pass: {skips:?}"
    );
    assert_eq!(rig.marker().await, None, "GC writes no marker");
}

/// (G2) Session `n`'s supersede of a committed object at `object`, one of whose fragments carries a
/// stale mark: GC-only passes before the drain reclaim none of the prior's fragments; full passes
/// then write the marker and drain the obligation, and GC reclaims each prior fragment only after
/// the grace its drain mark starts — all gone at the end — while the new generation stays.
async fn g2_supersede_over_a_stale_mark(
    rig: &Rig,
    prior: &[Position],
    object: &str,
    inode: InodeId,
    n: u64,
) {
    rig.plant_mark(prior[0], legacy(STALE)).await;
    let key = rig
        .supersede(n, object, inode, 9_000_000 + ChunkId::from(n))
        .await;
    let superseded_at = rig.now();
    rig.gc_before_the_drain().await;
    rig.assert_kept(prior);
    assert!(
        rig.store.value(&key).await.is_some(),
        "the drain has not run"
    );

    let passes = rig
        .full_passes_until_gone(prior, GRACE / 2, 12, superseded_at + GRACE)
        .await;
    assert!(passes <= 6, "{passes} full passes");
    assert!(rig.marker().await.is_some(), "the cleanup wrote the marker");
    assert!(rig.store.value(&key).await.is_none(), "the drain completed");
    rig.assert_kept(&positions(&chunks_from(9_000_000 + ChunkId::from(n), 1)));
}

/// **(G2)** The base's live gap, flat: a committed flat object, one of whose fragments carries a
/// stale mark, superseded by the production Complete.
#[tokio::test]
async fn g2_a_complete_over_a_flat_object_with_a_stale_mark_reclaims_only_after_its_drain() {
    let rig = Rig::new().await;
    let prior = rig.object("photos/g2", 20, 2_000, 2).await;
    g2_supersede_over_a_stale_mark(&rig, &positions(&prior), "photos/g2", 20, 1).await;
}

/// **(G2)** The same over a segmented prior published by the production Complete.
#[tokio::test]
async fn g2_a_complete_over_a_segmented_object_with_a_stale_mark_reclaims_only_after_its_drain() {
    let rig = Rig::new().await;
    let (prior, _) = rig.publish_segmented(1, "photos/g2s", 30, 3_000).await;
    g2_supersede_over_a_stale_mark(&rig, &positions(&prior), "photos/g2s", 30, 2).await;
}

/// **(G3)** With a valid marker present and the clock one grace window past its certification,
/// GC's keyed lookup works as on the base: a production unlink's marks are reclaimed past their
/// grace, and a structured mark whose obligation is still present holds as `draining-retirement`.
#[tokio::test]
async fn g3_a_valid_marker_one_grace_old_leaves_the_keyed_lookup_as_it_was() {
    let rig = Rig::new().await;
    assert_eq!(
        rig.certify(2).await,
        1,
        "an empty ledger certifies in one step"
    );
    let (fence, certified) = rig.marker().await.unwrap();
    assert_eq!((fence.as_str(), certified), ("none", T0));

    let unlinked = positions(&rig.object("photos/g3", 40, 4_000, 1).await);
    rig.unlink("photos/g3", rig.now()).await;
    let owed = chunks_from(4_100, 1);
    rig.fleet.store_all(&owed);
    let (key, value, event) = chunks_obligation(5, &owed);
    rig.store.plant(vec![(key, value)]).await;
    for &position in &positions(&owed) {
        rig.plant_mark(position, structured(STALE, &event)).await;
    }

    rig.clock.advance(GRACE - 1);
    rig.gc().await;
    rig.assert_kept(&unlinked);
    rig.audit.take_skips();
    rig.clock.advance(1);
    assert_eq!(rig.gc().await, Reconciled::Changed);
    rig.assert_gone(&unlinked);
    rig.assert_kept(&positions(&owed));
    let skips = rig.audit.take_skips();
    assert!(!skips.iter().any(|reason| reason == UNPROVEN), "{skips:?}");
    assert_eq!(
        skips
            .iter()
            .filter(|reason| *reason == "draining-retirement")
            .count(),
        3
    );
}

// ─────────────────────────────── (D) dispatch ───────────────────────────────

/// **(D1)** A reaper refusal does not stop the cleanup. The stored `mpuctl` ledger names the rig's
/// profile and the reaper is sized for the shipped one, so every step's reaper refuses and the
/// retirement leg does not run — and full passes still drop a stale mark and write the marker.
/// Then a production unlink marks an object's fragments, and GC reclaims them once both their
/// grace and the marker's have passed.
#[tokio::test]
async fn d1_a_reaper_refusal_does_not_stop_the_cleanup() {
    let rig = Rig::new().await;
    rig.session(1, "photos/d1-session").await;
    rig.hold_drain(true);
    let object = positions(&rig.object("photos/d1", 50, 5_000, 1).await);
    rig.plant_mark(object[0], legacy(STALE)).await;

    assert_eq!(
        rig.step().await.unwrap(),
        Reconciled::Blocked,
        "the reaper refuses"
    );
    let events = rig.audit.take();
    assert!(
        dropped(object[0], &events),
        "the lap judged the ledger: {events:?}"
    );
    assert_eq!(rig.mark(object[0]).await, None);
    let (fence, certified) = rig
        .marker()
        .await
        .expect("the refusal did not stop the cleanup");
    assert_eq!((fence.as_str(), certified), ("none", T0));

    let unlinked_at = rig.now();
    rig.unlink("photos/d1", unlinked_at).await;
    rig.gc().await;
    rig.assert_kept(&object);
    rig.clock.advance(GRACE - 1);
    rig.gc().await;
    rig.assert_kept(&object);
    rig.clock.advance(1);
    rig.gc().await;
    rig.assert_gone(&object);
}

/// **(D2)** The no-fleet step — the reaper with no reconstruction context, the arm the operator
/// one-shot and the no-fleet loop run — writes no record of the cleanup and runs none of it, and
/// answers exactly what it answers with no ledger to clean.
#[tokio::test]
async fn d2_the_no_fleet_step_runs_no_cleanup() {
    let rig = Rig::new().await;
    rig.session(1, "photos/d2-session").await;
    let baseline = no_fleet_step(&rig).await;
    rig.fleet.store_all(&chunks_from(6_000, 1));
    rig.plant_mark(positions(&chunks_from(6_000, 1))[0], legacy(STALE))
        .await;
    rig.audit.take();

    for _ in 0..2 {
        assert_eq!(
            no_fleet_step(&rig).await,
            baseline,
            "answers as without a ledger to clean"
        );
    }
    assert_eq!(rig.marker().await, None);
    assert_eq!(rig.store.value(LAP_KEY).await, None);
    assert!(rig.audit.take().is_empty(), "no cleanup pass ran");
}

async fn no_fleet_step(rig: &Rig) -> Reconciled {
    let (zone, custodian) = elect().await;
    let mut policy = ReaperPolicy::default();
    policy.profile = profile();
    let reaper = ReaperContext {
        meta: &rig.store,
        clock: &rig.clock,
        clock_source: "wall",
        policy: &policy,
    };
    let now = rig.now();
    reconcile_step(
        &zone,
        &custodian,
        None,
        None,
        None,
        None,
        Some(&reaper),
        now,
    )
    .with_subscriber(rig.audit.dispatch())
    .await
    .expect("the no-fleet step runs")
}

/// **(D3)** A store fault on the cleanup's own record read costs the step nothing else: the step's
/// reaper and drain still do their work — here the drain marks a superseded generation — and the
/// step returns the fault. The next step's cleanup resumes from what was last stored.
#[tokio::test]
async fn d3_a_cleanup_fault_costs_the_step_nothing_else() {
    let rig = Rig::new().await;
    let prior = positions(&rig.object("photos/d3", 60, 6_100, 1).await);
    let key = rig.supersede(1, "photos/d3", 60, 6_200).await;
    let event = name(&key["retire:bytes:".len()..]);
    *rig.store.faulting.lock().unwrap() = Some(LAP_KEY.to_vec());

    let fault = rig
        .step()
        .await
        .expect_err("the cleanup's fault is the step's error");
    assert!(fault.to_string().contains("injected"), "{fault}");
    for &position in &prior {
        let mark = rig
            .mark(position)
            .await
            .expect("the drain marked the prior");
        let mark = decode_orphan_mark(&mark).unwrap();
        assert_eq!(mark.event(), Some(event.as_str()), "{position:?}");
    }
    assert_eq!(rig.marker().await, None);
    assert_eq!(rig.store.value(LAP_KEY).await, None);

    rig.step().await.expect("the next step runs");
    assert!(
        rig.marker().await.is_some(),
        "the next step's cleanup certified"
    );
}

// ─────────────────────────────── (J) the per-mark rules ───────────────────────────────

/// **(J1)** A committed reference with a trusted placement: the stale mark is dropped, on a flat
/// and on a segmented committed object; the lap certifies; GC never reclaims either fragment.
#[tokio::test]
async fn j1_a_committed_reference_drops_the_stale_mark() {
    let rig = Rig::new().await;
    let flat = positions(&rig.object("photos/j1", 70, 7_000, 1).await);
    let (segmented, _) = rig.publish_segmented(1, "photos/j1s", 71, 7_100).await;
    let segmented = positions(&segmented);
    rig.plant_mark(flat[0], legacy(STALE)).await;
    rig.plant_mark(segmented[5], legacy(STALE)).await;

    rig.step().await.unwrap();
    let events = rig.audit.take();
    for position in [flat[0], segmented[5]] {
        assert!(dropped(position, &events), "{position:?}: {events:?}");
        assert_eq!(rig.mark(position).await, None);
    }
    assert!(rig.marker().await.is_some());
    rig.clock.advance(3 * GRACE);
    rig.gc().await;
    rig.assert_kept(&flat);
    rig.assert_kept(&segmented);
}

/// (J2) A stale mark on a fragment of the prior at `object`, which a production Complete then
/// supersedes with the drain held off: the pending generation obligation names it through a
/// trusted placement, so the cleanup drops it and certifies. Then the drain marks the position,
/// and GC reclaims nothing before those marks' grace.
async fn j2_drop_under_a_pending_generation(
    rig: &Rig,
    prior: &[Position],
    object: &str,
    inode: InodeId,
) {
    rig.plant_mark(prior[0], legacy(STALE)).await;
    rig.hold_drain(true);
    let key = rig.supersede(2, object, inode, 8_900).await;

    rig.step().await.unwrap();
    let events = rig.audit.take();
    assert!(dropped(prior[0], &events), "{events:?}");
    assert_eq!(rig.mark(prior[0]).await, None);
    assert!(rig.marker().await.is_some());
    assert!(rig.store.value(&key).await.is_some(), "the drain held off");

    rig.hold_drain(false);
    let floor = rig.now() + GRACE;
    rig.full_passes_until_gone(prior, GRACE / 2, 12, floor)
        .await;
    assert!(rig.store.value(&key).await.is_none(), "the drain completed");
}

/// **(J2)** A flat generation from the production Complete.
#[tokio::test]
async fn j2_a_pending_flat_generation_drops_the_stale_mark() {
    let rig = Rig::new().await;
    let prior = positions(&rig.object("photos/j2", 80, 8_000, 2).await);
    j2_drop_under_a_pending_generation(&rig, &prior, "photos/j2", 80).await;
}

/// **(J2)** A segmented generation from the production Complete.
#[tokio::test]
async fn j2_a_pending_segmented_generation_drops_the_stale_mark() {
    let rig = Rig::new().await;
    let (prior, _) = rig.publish_segmented(1, "photos/j2s", 81, 8_100).await;
    j2_drop_under_a_pending_generation(&rig, &positions(&prior), "photos/j2s", 81).await;
}

/// **(J3a)** Only the staged class names the position — an owned `sidx:` entry, or an unpublished
/// part's `part:` record: the mark is left and the lap reports blocked, naming the record; no
/// marker, and GC keeps the fragments.
#[tokio::test]
async fn j3a_a_staged_namer_blocks_and_is_named() {
    let rig = Rig::new().await;
    let id = rig.session(1, "photos/j3a").await;
    let in_part = chunks_from(9_000, 1);
    rig.plant_parts(&id, &[(1, in_part.clone())]).await;
    let residue = chunks_from(9_100, 1);
    rig.fleet.store_all(&residue);
    let placement = StagedPlacement::new(RS21, vec![0, 1, 2]).unwrap();
    let entry = OwnedEntry::new(id.clone(), T0 + 10 * GRACE, placement).to_pending();
    let sidx = sidx_key(&id, part(2), 9_100);
    rig.store
        .plant(vec![(sidx.clone(), md::encode(&entry))])
        .await;
    let marked = [positions(&in_part)[0], positions(&residue)[1]];
    for position in marked {
        rig.plant_mark(position, legacy(STALE)).await;
    }

    assert_eq!(rig.step().await.unwrap(), Reconciled::Blocked);
    let events = rig.audit.take();
    assert!(blocked_on(&events, &part_key(&id, part(1))), "{events:?}");
    assert!(blocked_on(&events, &sidx), "{events:?}");
    for position in marked {
        assert_eq!(rig.mark(position).await, Some(legacy(STALE)), "left");
    }
    assert_eq!(rig.marker().await, None);
    rig.gc_before_the_drain().await;
    rig.assert_kept(&marked);
}

/// **(J3b, J3c)** The part is published by the production Complete and its `part:`/`psum:` records
/// await the records drain: the committed map and the staged class both name the position, and
/// staged outranks — blocked, naming the part record, never a drop. Once the records drain retires
/// those records, the published inode alone names the position through a trusted placement, so
/// the stale mark is dropped and the lap writes the marker. GC never reclaims the fragment.
#[tokio::test]
async fn j3b_j3c_a_published_part_blocks_until_its_records_drain() {
    let rig = Rig::new().await;
    let id = rig.session(1, "photos/j3").await;
    let chunks = chunks_from(9_200, 1);
    rig.plant_parts(&id, &[(1, chunks.clone())]).await;
    rig.complete(&id, "photos/j3", &[1], 92).await;
    let at = positions(&chunks);
    rig.plant_mark(at[0], legacy(STALE)).await;

    rig.hold_drain(true);
    rig.step().await.unwrap();
    let events = rig.audit.take();
    assert!(blocked_on(&events, &part_key(&id, part(1))), "{events:?}");
    assert!(!dropped(at[0], &events));
    assert_eq!(rig.mark(at[0]).await, Some(legacy(STALE)));
    assert_eq!(rig.marker().await, None);
    rig.gc_before_the_drain().await;
    rig.assert_kept(&at);

    rig.hold_drain(false);
    rig.certify(3).await;
    assert_eq!(
        rig.store.value(&part_key(&id, part(1))).await,
        None,
        "the records drained"
    );
    let events = rig.audit.take();
    assert!(dropped(at[0], &events), "{events:?}");
    rig.clock.advance(3 * GRACE);
    rig.gc().await;
    rig.assert_kept(&at);
}

/// **(J4)** A placement the walk cannot trust names the chunk whole — a committed map with a
/// wrong-length placement, or an undecodable `sidx:` entry — and blocks, even where a trusted
/// committed placement also names the position: never a drop.
#[tokio::test]
async fn j4_a_whole_chunk_namer_blocks_never_drops() {
    let rig = Rig::new().await;
    let trusted = rig.object("photos/j4", 100, 10_000, 2).await;
    let at = positions(&trusted);
    let damaged = InodeRecord {
        size: CHUNK_LEN,
        version: 1,
        state: InodeState::Committed,
        chunk_map: vec![chunk(10_000, vec![0, 1])].into(),
        ..Default::default()
    };
    rig.store
        .plant(vec![(md::inode_key(101), md::encode(&damaged))])
        .await;
    let id = rig.session(1, "photos/j4-session").await;
    let undecodable = sidx_key(&id, part(1), 10_001);
    rig.store
        .plant(vec![(
            undecodable.clone(),
            Bytes::from_static(b"not an owned entry"),
        )])
        .await;
    rig.plant_mark(at[0], legacy(STALE)).await;
    rig.plant_mark(at[4], legacy(STALE)).await;

    assert_eq!(rig.step().await.unwrap(), Reconciled::Blocked);
    let events = rig.audit.take();
    assert!(blocked_on(&events, &md::inode_key(101)), "{events:?}");
    assert!(blocked_on(&events, &undecodable), "{events:?}");
    for position in [at[0], at[4]] {
        assert!(!dropped(position, &events));
        assert_eq!(rig.mark(position).await, Some(legacy(STALE)));
    }
    assert_eq!(rig.marker().await, None);
}

/// **(J5)** A `reclaiming` mark under a committed reference, a staged one, or a whole-chunk namer
/// is blocked and named for a human; the marker is not written while it stands, and GC — however
/// far past grace — finishes none of them.
#[tokio::test]
async fn j5_a_reclaiming_mark_under_a_live_reference_blocks() {
    let rig = Rig::new().await;
    let committed = positions(&rig.object("photos/j5c", 110, 11_000, 1).await);
    let id = rig.session(1, "photos/j5s").await;
    let staged = chunks_from(11_100, 1);
    rig.plant_parts(&id, &[(1, staged.clone())]).await;
    let staged = positions(&staged);
    let whole = chunks_from(11_200, 1);
    rig.fleet.store_all(&whole);
    let damaged = InodeRecord {
        size: CHUNK_LEN,
        version: 1,
        state: InodeState::Committed,
        chunk_map: vec![chunk(11_200, vec![0])].into(),
        ..Default::default()
    };
    rig.store
        .plant(vec![(md::inode_key(112), md::encode(&damaged))])
        .await;
    let whole = positions(&whole);
    let marked = [committed[0], staged[1], whole[2]];
    for position in marked {
        rig.plant_mark(position, reclaiming(STALE)).await;
    }

    for _ in 0..2 {
        assert_eq!(rig.step().await.unwrap(), Reconciled::Blocked);
    }
    let events = rig.audit.take();
    for record in [
        md::inode_key(110),
        part_key(&id, part(1)),
        md::inode_key(112),
    ] {
        assert!(
            blocked_on(&events, &record),
            "{}: {events:?}",
            name(&record)
        );
    }
    assert_eq!(rig.marker().await, None);
    rig.clock.advance(3 * GRACE);
    rig.gc_before_the_drain().await;
    rig.assert_kept(&marked);
    for position in marked {
        assert_eq!(rig.mark(position).await, Some(reclaiming(STALE)));
    }
}

/// **(J5)** A `reclaiming` mark under pending obligations only, or under nothing, is left and does
/// not block: the lap certifies at `C`, and GC finishes both marks once the gate opens — never with
/// the clock before `C + grace`.
#[tokio::test]
async fn j5_a_reclaiming_mark_under_pending_obligations_or_nothing_is_left() {
    let rig = Rig::new().await;
    rig.session(1, "photos/j5p-session").await;
    rig.hold_drain(true);
    let owed = chunks_from(11_300, 1);
    rig.fleet.store_all(&owed);
    let (key, value, _) = chunks_obligation(3, &owed);
    rig.store.plant(vec![(key.clone(), value)]).await;
    let nothing = chunks_from(11_400, 1);
    rig.fleet.store_all(&nothing);
    let marked = [positions(&owed)[0], positions(&nothing)[0]];
    for position in marked {
        rig.plant_mark(position, reclaiming(STALE)).await;
    }

    rig.step().await.unwrap();
    let events = rig.audit.take();
    assert!(
        !events
            .iter()
            .any(|e| e.get("action").map(String::as_str) == Some("reclaiming-mark-named")),
        "{events:?}"
    );
    let (_, certified) = rig.marker().await.expect("not blocked");
    for position in marked {
        assert_eq!(rig.mark(position).await, Some(reclaiming(STALE)), "left");
    }
    rig.clock.set(certified + GRACE - 1);
    rig.gc().await;
    rig.assert_kept(&marked);
    rig.clock.set(certified + GRACE);
    rig.gc().await;
    rig.assert_gone(&marked);
}

/// (J5a) A committed object at `object` carries a `reclaiming` mark on one of its fragments, as a
/// restored image leaves one: a lap blocks, naming it. A production Complete then supersedes the
/// object; the mark is named only by the generation obligation. Full passes write the marker at
/// `C`, after the supersede; every GC pass before `C + grace` leaves the fragment, one at or after
/// it finishes it, and the drain then completes. The fragment is never reclaimed before the
/// supersede's own grace.
async fn j5a_reclaiming_then_superseded(
    rig: &Rig,
    prior: &[Position],
    object: &str,
    inode: InodeId,
) {
    rig.plant_mark(prior[0], reclaiming(STALE)).await;
    assert_eq!(rig.step().await.unwrap(), Reconciled::Blocked);
    let events = rig.audit.take();
    assert!(blocked_on(&events, &md::inode_key(inode)), "{events:?}");
    assert_eq!(rig.marker().await, None);

    rig.clock.advance(GRACE / 4);
    let superseded_at = rig.now();
    let key = rig.supersede(3, object, inode, 12_900).await;
    let mut certified = None;
    for _ in 0..12 {
        rig.step().await.unwrap();
        if certified.is_none() {
            certified = rig.marker().await.map(|(_, at)| at);
        }
        let held = rig.fleet.holds(prior[0]);
        rig.gc().await;
        if held && !rig.fleet.holds(prior[0]) {
            let c = certified.expect("finished only under a marker");
            assert!(
                c >= superseded_at,
                "certified at {c}, before the supersede at {superseded_at}"
            );
            assert!(
                rig.now() >= c + GRACE,
                "finished at {}, certified {c}",
                rig.now()
            );
            assert!(rig.now() >= superseded_at + GRACE);
        }
        if rig.store.value(&key).await.is_none() && prior.iter().all(|&p| !rig.fleet.holds(p)) {
            return;
        }
        rig.clock.advance(GRACE / 4);
    }
    panic!("the drain did not complete: {:?}", rig.audit.take());
}

/// **(J5a)** A flat object.
#[tokio::test]
async fn j5a_a_reclaiming_mark_committed_then_superseded_flat() {
    let rig = Rig::new().await;
    let prior = positions(&rig.object("photos/j5a", 120, 12_000, 1).await);
    j5a_reclaiming_then_superseded(&rig, &prior, "photos/j5a", 120).await;
}

/// **(J5a)** A segmented object.
#[tokio::test]
async fn j5a_a_reclaiming_mark_committed_then_superseded_segmented() {
    let rig = Rig::new().await;
    let (prior, _) = rig.publish_segmented(1, "photos/j5as", 121, 12_100).await;
    j5a_reclaiming_then_superseded(&rig, &positions(&prior), "photos/j5as", 121).await;
}

/// **(J5)** The iteration-2 cycle (#1014) completes within six alternating passes, counting the
/// clock's advance past the marker's grace: a production Complete's generation obligation; a
/// `reclaiming`, legacy-origin mark on one of its fragments; the production post-restore pass;
/// then alternating steps and GC passes until GC has finished the reclaim, the drain has
/// completed, and the obligation is gone.
#[tokio::test]
async fn j5_the_iteration_2_cycle_completes_in_bounded_passes() {
    let rig = Rig::new().await;
    let prior = positions(&rig.object("photos/cycle", 130, 13_000, 1).await);
    let key = rig.supersede(4, "photos/cycle", 130, 13_900).await;
    rig.plant_mark(prior[0], reclaiming(STALE)).await;
    restore_on(&rig.store.inner, &rig.fleet, rig.now()).await;

    for passes in 1..=6 {
        rig.step().await.unwrap();
        rig.gc().await;
        if rig.store.value(&key).await.is_none() && prior.iter().all(|&p| !rig.fleet.holds(p)) {
            let (fence, _) = rig.marker().await.expect("certified");
            assert_eq!(fence, "1", "under the generation the restore opened");
            assert!(passes >= 3, "the gate's grace: {passes}");
            return;
        }
        rig.clock.advance(GRACE / 2);
    }
    panic!(
        "the cycle did not complete in six passes: {:?}",
        rig.audit.take()
    );
}

/// **(J6)** A structured mark whose own obligation is present is left byte-identical and does not
/// block on its own obligation's position: the lap certifies.
#[tokio::test]
async fn j6_a_structured_mark_under_its_own_obligation_is_left() {
    let rig = Rig::new().await;
    rig.session(1, "photos/j6-session").await;
    rig.hold_drain(true);
    let owed = chunks_from(14_000, 1);
    rig.fleet.store_all(&owed);
    let (key, value, event) = chunks_obligation(6, &owed);
    rig.store.plant(vec![(key, value)]).await;
    let at = positions(&owed);
    for &position in &at {
        rig.plant_mark(position, structured(STALE, &event)).await;
    }
    rig.step().await.unwrap();
    assert!(rig.marker().await.is_some(), "{:?}", rig.audit.take());
    for &position in &at {
        assert_eq!(rig.mark(position).await, Some(structured(STALE, &event)));
    }
}

/// **(J6)** A structured mark whose own obligation is present is **blocked** when the committed
/// class names the position too, then — once a production Complete supersedes that object — when
/// another obligation (the generation's) names it; GC before the drain reclaims nothing.
#[tokio::test]
async fn j6_own_obligation_and_the_committed_class_then_another_obligation_block() {
    let rig = Rig::new().await;
    rig.session(1, "photos/j6c-session").await;
    rig.hold_drain(true);
    let object = rig.object("photos/j6c", 140, 14_100, 1).await;
    let (own, own_value, event) = chunks_obligation(7, &object);
    rig.store.plant(vec![(own.clone(), own_value)]).await;
    let at = positions(&object);
    rig.plant_mark(at[0], structured(STALE, &event)).await;

    rig.step().await.unwrap();
    let events = rig.audit.take();
    assert!(
        blocked_on(&events, &md::inode_key(140)),
        "the committed class: {events:?}"
    );
    assert_eq!(rig.marker().await, None);

    let generation = rig.supersede(8, "photos/j6c", 140, 14_900).await;
    rig.step().await.unwrap();
    let events = rig.audit.take();
    assert!(
        blocked_on(&events, &generation),
        "another obligation: {events:?}"
    );
    assert!(!blocked_on(&events, &own), "never its own");
    assert_eq!(rig.marker().await, None);
    rig.gc_before_the_drain().await;
    rig.assert_kept(&at);
    assert_eq!(rig.mark(at[0]).await, Some(structured(STALE, &event)));
}

/// **(J6)** A structured mark whose own obligation is present is **blocked** when the staged class
/// names the position: an unpublished part of another upload. The part is then published by the
/// production Complete and superseded by another; GC before the drain reclaims nothing.
#[tokio::test]
async fn j6_own_obligation_and_the_staged_class_block() {
    let rig = Rig::new().await;
    rig.hold_drain(true);
    let id = rig.session(1, "photos/j6s").await;
    let chunks = chunks_from(14_200, 1);
    rig.plant_parts(&id, &[(1, chunks.clone())]).await;
    let (own, own_value, event) = chunks_obligation(9, &chunks);
    rig.store.plant(vec![(own, own_value)]).await;
    let at = positions(&chunks);
    rig.plant_mark(at[0], structured(STALE, &event)).await;

    rig.step().await.unwrap();
    let events = rig.audit.take();
    assert!(blocked_on(&events, &part_key(&id, part(1))), "{events:?}");
    assert_eq!(rig.marker().await, None);

    rig.complete(&id, "photos/j6s", &[1], 142).await;
    rig.supersede(10, "photos/j6s", 142, 14_950).await;
    rig.gc_before_the_drain().await;
    rig.assert_kept(&at);
}

/// **(J6a)** The own-obligation exemption is exact. A session-scoped `{parts: {1}}` obligation's own
/// mark sits on a position part 1's record and part 2's record — the same upload's — both name.
/// Part 1 is owed and exempt; part 2 is not, and blocks: the lap writes no marker, the mark on a
/// position only part 1 names is not what blocks it, and GC before the drain reclaims nothing.
#[tokio::test]
async fn j6a_the_own_obligation_exemption_is_exact() {
    let rig = Rig::new().await;
    rig.hold_drain(true);
    let id = rig.session(1, "photos/j6a").await;
    let shared = chunks_from(14_300, 1);
    let only_one = chunks_from(14_400, 1);
    let first: Vec<ChunkRef> = shared.iter().chain(&only_one).cloned().collect();
    rig.plant_parts(&id, &[(1, first), (2, shared.clone())])
        .await;
    let token = RetireToken::Session {
        upload_id: id.clone(),
        epoch: 0,
        part: None,
    };
    let key = retire_key(RetireMode::Bytes, &token);
    let value = "{\"parts\":[[1,1]]}";
    decode_retire_obligation(&key, value.as_bytes()).expect("a valid obligation");
    rig.store
        .plant(vec![(key, Bytes::from_static(value.as_bytes()))])
        .await;
    let event = token.to_string();
    let blocked_at = positions(&shared)[0];
    let exempt_at = positions(&only_one)[0];
    rig.plant_mark(blocked_at, structured(STALE, &event)).await;
    rig.plant_mark(exempt_at, structured(STALE, &event)).await;

    rig.step().await.unwrap();
    let events = rig.audit.take();
    assert!(blocked_on(&events, &part_key(&id, part(2))), "{events:?}");
    let names_mark = |position: Position| {
        let key = name(&mark_key(position));
        events
            .iter()
            .any(|event| event.get("detail").is_some_and(|d| d.contains(&key)))
    };
    assert!(
        names_mark(blocked_at),
        "the shared position is the one named: {events:?}"
    );
    let exempt_key = name(&mark_key(exempt_at));
    assert!(
        !events
            .iter()
            .any(|event| event.get("detail").is_some_and(|d| d.contains(&exempt_key))),
        "the owed part's position does not block: {events:?}"
    );
    assert_eq!(rig.marker().await, None);
    rig.gc_before_the_drain().await;
    rig.assert_kept(&[blocked_at, exempt_at]);
}

/// **(J7)** An undecodable mark is left and never acted on: the lap certifies past it, and GC never
/// touches it or its fragment.
#[tokio::test]
async fn j7_an_undecodable_mark_is_left() {
    let rig = Rig::new().await;
    let chunks = chunks_from(15_000, 1);
    rig.fleet.store_all(&chunks);
    let at = positions(&chunks)[0];
    rig.plant_mark(at, Bytes::from_static(b"not a mark")).await;
    rig.certify(2).await;
    rig.clock.advance(3 * GRACE);
    rig.gc().await;
    rig.assert_kept(&[at]);
    assert_eq!(rig.mark(at).await, Some(Bytes::from_static(b"not a mark")));
}

/// **(J8)** An unnamed mark is left: GC's ordinary input, reclaimed once the gate opens one grace
/// after certification.
#[tokio::test]
async fn j8_an_unnamed_mark_is_left_for_gc() {
    let rig = Rig::new().await;
    let chunks = chunks_from(15_100, 1);
    rig.fleet.store_all(&chunks);
    let at = positions(&chunks)[0];
    rig.plant_mark(at, legacy(STALE)).await;
    rig.step().await.unwrap();
    let (_, certified) = rig.marker().await.expect("not blocked");
    assert_eq!(rig.mark(at).await, Some(legacy(STALE)));
    rig.clock.set(certified + GRACE - 1);
    rig.gc().await;
    rig.assert_kept(&[at]);
    rig.clock.set(certified + GRACE);
    rig.gc().await;
    rig.assert_gone(&[at]);
}

// ─────────────────────────────── (R) races ───────────────────────────────

/// (R1, R3) A committed object at `photos/r1`, one of whose fragments carries a stale mark the
/// cleanup judges a drop by. `moved` runs between the cleanup's reading and its drop's commit;
/// the drop must not land over it.
async fn r1_rig() -> (Rig, Vec<Position>) {
    let rig = Rig::new().await;
    let at = positions(&rig.object("photos/r1", 160, 16_000, 1).await);
    rig.plant_mark(at[0], legacy(STALE)).await;
    (rig, at)
}

/// **(R1)** A production inline unlink of the object lands between the cleanup's reading and its
/// drop's commit: the drop fails, the unlink's mark survives, and the fragments go only after its
/// grace.
#[tokio::test]
async fn r1_an_unlink_before_the_drop_commits_wins() {
    let (rig, at) = r1_rig().await;
    let unlinked_at = rig.now();
    let meta = rig.store.inner.clone();
    rig.store.arm(
        When::Drop,
        Box::new(move || {
            Box::pin(async move {
                let unlinked = md::unlink(&*meta, ROOT, "photos/r1", unlinked_at)
                    .await
                    .unwrap()
                    .expect("the object existed");
                assert_eq!(unlinked.outcome, CommitOutcome::Committed);
            })
        }),
    );

    rig.step().await.unwrap();
    assert!(rig.store.fired(), "the unlink ran before the drop's commit");
    r1_the_mover_won(&rig, &at, unlinked_at).await;
}

/// **(R1, R3)** A production overwrite replaces the inode the drop judged by, naming other chunks,
/// between the cleanup's reading and its drop's commit: the drop fails, the overwrite's mark
/// survives, and the fragment is reclaimed only after that mark's grace.
#[tokio::test]
async fn r1_r3_an_overwrite_before_the_drop_commits_wins() {
    let (rig, at) = r1_rig().await;
    let overwritten_at = rig.now();
    let meta = rig.store.inner.clone();
    let fleet = rig.fleet.clone();
    rig.store.arm(
        When::Drop,
        Box::new(move || {
            Box::pin(async move { overwrite_on(&meta, &fleet, 160, 16_900, overwritten_at).await })
        }),
    );

    rig.step().await.unwrap();
    assert!(
        rig.store.fired(),
        "the overwrite ran before the drop's commit"
    );
    r1_the_mover_won(&rig, &at, overwritten_at).await;
}

/// The mover's mark stands on every prior position, the cleanup dropped none, and full passes
/// reclaim the prior no sooner than that mark's grace.
async fn r1_the_mover_won(rig: &Rig, at: &[Position], moved_at: u64) {
    let events = rig.audit.take();
    assert!(!dropped(at[0], &events), "{events:?}");
    for &position in at {
        let stored = rig.mark(position).await.expect("the mover's mark");
        let mark = decode_orphan_mark(&stored).unwrap();
        assert_eq!(mark.orphaned_at_millis(), moved_at, "{position:?}");
    }
    let pass = events
        .iter()
        .find(|event| event.get("action").map(String::as_str) == Some("pass"))
        .expect("the pass's own event");
    assert_eq!(pass.get("moot").map(String::as_str), Some("1"), "{pass:?}");
    rig.full_passes_until_gone(at, GRACE / 4, 12, moved_at + GRACE)
        .await;
}

/// **(R1)** A production Complete supersedes the object between the cleanup's reading and its
/// drop's commit: the drop fails, and the mark — which the Complete did not touch — is unsettled,
/// so the lap blocks and writes no marker. The next lap judges the generation obligation's namer
/// and certifies; the prior is reclaimed only after the drain's marks' grace.
#[tokio::test]
async fn r1_a_complete_before_the_drop_commits_wins() {
    let (rig, at) = r1_rig().await;
    let id = rig.session(1, "photos/r1").await;
    rig.plant_parts(&id, &[(1, chunks_from(16_950, 1))]).await;
    rig.hold_drain(true);
    let meta = rig.store.inner.clone();
    let session = id.clone();
    rig.store.arm(
        When::Drop,
        Box::new(move || {
            Box::pin(async move { complete_on(&meta, &session, "photos/r1", &[1], 160).await })
        }),
    );

    assert_eq!(rig.step().await.unwrap(), Reconciled::Blocked);
    assert!(
        rig.store.fired(),
        "the Complete ran before the drop's commit"
    );
    let superseded_at = rig.now();
    let events = rig.audit.take();
    assert!(!dropped(at[0], &events), "{events:?}");
    assert!(
        blocked_on(&events, &mark_key(at[0])),
        "unsettled: {events:?}"
    );
    assert_eq!(rig.mark(at[0]).await, Some(legacy(STALE)));
    assert_eq!(rig.marker().await, None);
    rig.gc_before_the_drain().await;
    rig.assert_kept(&at);

    rig.retire_records(&id).await;
    rig.step().await.unwrap();
    let events = rig.audit.take();
    assert!(
        dropped(at[0], &events),
        "under the generation obligation: {events:?}"
    );
    assert!(rig.marker().await.is_some());
    rig.hold_drain(false);
    rig.full_passes_until_gone(&at, GRACE / 4, 12, superseded_at + GRACE)
        .await;
}

/// (R2) One run: a stale legacy mark on a fragment of an unpublished part of session 1; before
/// the cleanup's `nth` page under `prefix`, the production Complete publishes the part and the
/// records drain's exact deletes retire its `part:`/`psum:` records. The mark ends dropped (seen
/// as committed) or the lap blocks (seen as staged) — never a marker with the mark in place. Then a
/// production Complete supersedes the object, and GC before the drain reclaims nothing — on the
/// uncapped backend only: GC reads `inode:` with one whole-prefix scan, which fails past the scan
/// cap on this base (`gc.rs`, `referenced_fragments`). Whether the mark was dropped.
async fn r2_run(prefix: &[u8], nth: usize, cap: Option<usize>) -> bool {
    let rig = match cap {
        Some(cap) => Rig::capped(cap).await,
        None => Rig::new().await,
    };
    let id = rig.session(1, "photos/r2").await;
    let marked = chunks_from(17_000, 1);
    rig.plant_parts(&id, &[(1, marked.clone())]).await;
    let other = rig.session(2, "photos/r2-other").await;
    rig.plant_parts(
        &other,
        &[
            (1, chunks_from(17_100, 1)),
            (2, chunks_from(17_101, 1)),
            (3, chunks_from(17_102, 1)),
        ],
    )
    .await;
    rig.session(3, "photos/r2-third").await;
    for (i, object) in ["photos/r2-a", "photos/r2-b", "photos/r2-c"]
        .into_iter()
        .enumerate()
    {
        rig.object(object, 171 + i as InodeId, 17_200 + 10 * i as ChunkId, 1)
            .await;
    }
    for n in 20..23 {
        let chunks = chunks_from(17_300 + ChunkId::from(n), 1);
        rig.fleet.store_all(&chunks);
        let (key, value, _) = chunks_obligation(n, &chunks);
        rig.store.plant(vec![(key, value)]).await;
    }
    rig.hold_drain(true);
    let at = positions(&marked)[0];
    rig.plant_mark(at, legacy(STALE)).await;
    let meta = rig.store.inner.clone();
    let session = id.clone();
    rig.store.arm(
        When::Page {
            prefix: prefix.to_vec(),
            nth,
        },
        Box::new(move || {
            Box::pin(async move {
                complete_on(&meta, &session, "photos/r2", &[1], 170).await;
                retire_records_on(&meta, &session).await;
            })
        }),
    );

    let outcome = rig.step().await.unwrap();
    let label = format!("{} page {nth}, cap {cap:?}", name(prefix));
    assert!(rig.store.fired(), "{label}: the interleaving ran");
    let events = rig.audit.take();
    let was_dropped = dropped(at, &events);
    let mark = rig.mark(at).await;
    if was_dropped {
        assert_eq!(mark, None, "{label}");
    } else {
        assert_eq!(
            outcome,
            Reconciled::Blocked,
            "{label}: seen as staged: {events:?}"
        );
        assert!(
            blocked_on(&events, &part_key(&id, part(1))),
            "{label}: {events:?}"
        );
        assert_eq!(mark, Some(legacy(STALE)), "{label}");
    }
    assert!(
        rig.marker().await.is_none() || mark.is_none(),
        "{label}: a marker with the mark in place: {events:?}"
    );

    if cap.is_none() {
        rig.clock.advance(GRACE);
        rig.supersede(9, "photos/r2", 170, 17_900).await;
        rig.gc_before_the_drain().await;
        rig.assert_kept(&positions(&marked));
    }
    was_dropped
}

/// **(R2)** A leave verdict never rests on a torn reading: the publish lands at the first page read
/// of each class's prefix in turn — the session listing, the `sidx:` and `part:` ranges, `inode:`,
/// `retire:bytes:` — and every run ends dropped or blocked. Both endings occur.
#[tokio::test]
async fn r2_a_publish_during_the_reading_is_seen_by_one_class_or_the_next() {
    let mut endings = BTreeSet::new();
    for prefix in [
        &b"mpu:"[..],
        b"sidx:",
        b"part:",
        b"inode:",
        b"retire:bytes:",
    ] {
        endings.insert(r2_run(prefix, 1, None).await);
    }
    assert_eq!(endings.len(), 2, "both a drop and a block occurred");
}

/// **(R2)** The same at a page boundary **inside** each class, the backend's pages two rows long.
#[tokio::test]
async fn r2_a_publish_at_a_page_boundary_inside_a_class() {
    for prefix in [
        &b"mpu:"[..],
        b"sidx:",
        b"part:",
        b"inode:",
        b"retire:bytes:",
    ] {
        r2_run(prefix, 2, Some(2)).await;
    }
}

// ─────────────────────────────── (K) completion ───────────────────────────────

/// (K1) One step over a store holding one unreadable `record`: the lap reaches the end of the
/// ledger, reports blocked naming the record, drops nothing, and writes no marker.
async fn k1_blocked_on(rig: &Rig, record: &[u8]) {
    assert_eq!(rig.step().await.unwrap(), Reconciled::Blocked);
    let events = rig.audit.take();
    assert!(
        !named(&events, "unreadable-record", record).is_empty(),
        "{}: {events:?}",
        name(record)
    );
    assert!(
        !events
            .iter()
            .any(|e| e.get("action").map(String::as_str) == Some("drop-mark")),
        "a reading that met an unreadable record drops nothing: {events:?}"
    );
    let pass = events
        .iter()
        .find(|event| event.get("action").map(String::as_str) == Some("pass"))
        .expect("the pass's own event");
    assert_eq!(
        pass.get("at_end").map(String::as_str),
        Some("true"),
        "{pass:?}"
    );
    assert_eq!(rig.marker().await, None);
}

/// A committed object carrying a stale mark the cleanup would drop, beside the unreadable record.
async fn k1_with_a_droppable_mark(rig: &Rig) -> Position {
    let at = positions(&rig.object("photos/k1-beside", 299, 29_900, 1).await)[0];
    rig.plant_mark(at, legacy(STALE)).await;
    at
}

/// **(K1)** An inode that does not decode.
#[tokio::test]
async fn k1_an_undecodable_inode_blocks_until_repaired() {
    let rig = Rig::new().await;
    let beside = k1_with_a_droppable_mark(&rig).await;
    let key = md::inode_key(200);
    rig.store
        .plant(vec![(key.clone(), Bytes::from_static(b"not an inode"))])
        .await;
    k1_blocked_on(&rig, &key).await;
    assert_eq!(rig.mark(beside).await, Some(legacy(STALE)));
    rig.store.remove(vec![key]).await;
    rig.certify(2).await;
    assert_eq!(
        rig.mark(beside).await,
        None,
        "dropped once the reading is whole"
    );
}

/// The segmented object `photos/k1s` under inode 201, and its group's `seg:` key `index`.
async fn k1_segmented(rig: &Rig) -> (Vec<ChunkRef>, SegmentGroup) {
    rig.publish_segmented(1, "photos/k1s", 201, 20_100).await
}

/// **(K1)** A `seg:` record that does not decode: the root it belongs to is named.
#[tokio::test]
async fn k1_an_undecodable_segment_record_blocks_until_repaired() {
    let rig = Rig::new().await;
    k1_with_a_droppable_mark(&rig).await;
    let (_, group) = k1_segmented(&rig).await;
    let seg = seg_key(&group, 1).unwrap();
    let kept = rig.store.value(&seg).await.unwrap();
    rig.store
        .plant(vec![(seg.clone(), Bytes::from_static(b"not a segment"))])
        .await;
    k1_blocked_on(&rig, &md::inode_key(201)).await;
    rig.store.plant(vec![(seg, kept)]).await;
    rig.certify(2).await;
}

/// **(K1)** A segmented map whose `seg:` records all decode but whose extents disagree with the
/// root's table (the resolver's `SegmentBoundsMismatch`): blocked naming the root. After the map
/// is repaired the lap drops the stale mark on it and certifies; a production Complete then
/// supersedes the object, and GC before the drain reclaims nothing.
#[tokio::test]
async fn k1_a_segment_extents_mismatch_blocks_until_repaired() {
    let rig = Rig::new().await;
    let (chunks, group) = k1_segmented(&rig).await;
    let at = positions(&chunks);
    rig.plant_mark(at[7], legacy(STALE)).await;
    let (zero, one) = (seg_key(&group, 0).unwrap(), seg_key(&group, 1).unwrap());
    let (first, second) = (
        rig.store.value(&zero).await.unwrap(),
        rig.store.value(&one).await.unwrap(),
    );
    assert!(
        md::decode::<SegmentRecord>(&second).is_ok(),
        "each record decodes"
    );
    rig.store
        .plant(vec![
            (zero.clone(), second.clone()),
            (one.clone(), first.clone()),
        ])
        .await;
    k1_blocked_on(&rig, &md::inode_key(201)).await;
    assert_eq!(rig.mark(at[7]).await, Some(legacy(STALE)));

    rig.store.plant(vec![(zero, first), (one, second)]).await;
    rig.certify(2).await;
    assert_eq!(rig.mark(at[7]).await, None);
    rig.clock.advance(GRACE);
    rig.supersede(2, "photos/k1s", 201, 20_900).await;
    rig.gc_before_the_drain().await;
    rig.assert_kept(&at);
}

/// **(K1)** A segmented map with a `seg:` index gap (the resolver's `SegmentAbsent`).
#[tokio::test]
async fn k1_a_segment_gap_blocks_until_repaired() {
    let rig = Rig::new().await;
    k1_with_a_droppable_mark(&rig).await;
    let (_, group) = k1_segmented(&rig).await;
    let seg = seg_key(&group, 1).unwrap();
    let kept = rig.store.value(&seg).await.unwrap();
    rig.store.remove(vec![seg.clone()]).await;
    k1_blocked_on(&rig, &md::inode_key(201)).await;
    rig.store.plant(vec![(seg, kept)]).await;
    rig.certify(2).await;
}

/// **(K1)** A `part:` record that does not decode.
#[tokio::test]
async fn k1_an_undecodable_part_record_blocks_until_repaired() {
    let rig = Rig::new().await;
    k1_with_a_droppable_mark(&rig).await;
    let id = rig.session(1, "photos/k1p").await;
    let key = part_key(&id, part(1));
    rig.store
        .plant(vec![(key.clone(), Bytes::from_static(b"not a part"))])
        .await;
    k1_blocked_on(&rig, &key).await;
    rig.plant_parts(&id, &[(1, chunks_from(20_200, 1))]).await;
    rig.certify(2).await;
}

/// **(K1)** An `sidx:` entry whose key names no chunk: its positions are unknown.
#[tokio::test]
async fn k1_an_unparsable_staged_index_entry_blocks_until_repaired() {
    let rig = Rig::new().await;
    k1_with_a_droppable_mark(&rig).await;
    let id = rig.session(1, "photos/k1x").await;
    let key = format!("sidx:{id}:garbage").into_bytes();
    rig.store
        .plant(vec![(key.clone(), Bytes::from_static(b"{}"))])
        .await;
    k1_blocked_on(&rig, &key).await;
    rig.store.remove(vec![key]).await;
    rig.certify(2).await;
}

/// **(K1)** A `retire:bytes:` obligation that does not decode.
#[tokio::test]
async fn k1_an_undecodable_obligation_blocks_until_repaired() {
    let rig = Rig::new().await;
    k1_with_a_droppable_mark(&rig).await;
    rig.session(1, "photos/k1o-session").await;
    rig.hold_drain(true);
    let key = b"retire:bytes:g:999:1".to_vec();
    rig.store
        .plant(vec![(
            key.clone(),
            Bytes::from_static(b"not an obligation"),
        )])
        .await;
    k1_blocked_on(&rig, &key).await;
    rig.store.remove(vec![key]).await;
    rig.certify(2).await;
}

/// **(K1)** An obligation whose named positions the pass cannot establish: a production Complete's
/// generation obligation over a segmented prior whose `seg:` group does not read.
#[tokio::test]
async fn k1_an_obligation_whose_group_does_not_read_blocks_until_repaired() {
    let rig = Rig::new().await;
    k1_with_a_droppable_mark(&rig).await;
    let (_, group) = k1_segmented(&rig).await;
    rig.hold_drain(true);
    rig.supersede(2, "photos/k1s", 201, 20_950).await;
    let seg = seg_key(&group, 0).unwrap();
    let kept = rig.store.value(&seg).await.unwrap();
    rig.store
        .plant(vec![(seg.clone(), Bytes::from_static(b"not a segment"))])
        .await;
    k1_blocked_on(&rig, &seg).await;
    rig.store.plant(vec![(seg, kept)]).await;
    rig.certify(2).await;
}

// ─────────────────────────────── (P) bounded reads ───────────────────────────────

/// **(P1)** The lap completes on a store whose `inode:` count, staged-record count and `retire:`
/// count each exceed the backend's scan cap: the cleanup pages every class. (GC reads `inode:`
/// with one whole-prefix scan and fails past the cap on this base, so no GC pass runs here.)
#[tokio::test]
async fn p1_the_lap_completes_past_the_scan_cap() {
    const CAP: usize = 4;
    let rig = Rig::capped(CAP).await;
    let mut committed = Vec::new();
    for i in 0..6 {
        let object = format!("photos/p1-{i}");
        committed.extend(
            rig.object(&object, 300 + i, 30_000 + 10 * ChunkId::from(i), 1)
                .await,
        );
    }
    for n in 1..=2 {
        let id = rig.session(n, &format!("photos/p1-session-{n}")).await;
        let first = 31_000 + 100 * ChunkId::from(n);
        let parts: Vec<_> = (1..=3)
            .map(|p| (p, chunks_from(first + ChunkId::from(p), 1)))
            .collect();
        rig.plant_parts(&id, &parts).await;
    }
    rig.hold_drain(true);
    let mut owed = Vec::new();
    for n in 20..26 {
        let chunks = chunks_from(32_000 + ChunkId::from(n), 1);
        rig.fleet.store_all(&chunks);
        let (key, value, _) = chunks_obligation(n, &chunks);
        rig.store.plant(vec![(key, value)]).await;
        owed.extend(chunks);
    }
    assert!(rig.store.under(b"inode:").await.len() > CAP);
    let staged = rig.store.under(b"part:").await.len() + rig.store.under(b"mpu:").await.len();
    assert!(staged > CAP);
    assert!(rig.store.under(b"retire:").await.len() > CAP);
    let marked = [positions(&committed)[4], positions(&owed)[10]];
    for position in marked {
        rig.plant_mark(position, legacy(STALE)).await;
    }

    rig.certify(3).await;
    let events = rig.audit.take();
    for position in marked {
        assert!(dropped(position, &events), "{position:?}: {events:?}");
    }
}

/// **(P3)** One reading per class per pass, counted in a step: the store tells the cleanup's reads
/// from the other legs' (the cleanup is the step's last leg, and its first read after the fence
/// record is the marker's), and counts every key handed out and every keyed read that found
/// nothing. Two drops lose their commit — another writer rewrites both marks first — and each is
/// settled by one more read.
///
/// - No key under a reference-class prefix is handed out twice, but a segmented root's `inode:`
///   key, which the shared resolver re-reads once (`metadata.rs`, `read_segments`).
/// - At most one window of `orphan:` entries — here the whole ledger — is handed out.
/// - The total stays within the bound `build-notes.md` states: the marker and lap reads, the
///   ledger's entries, every reference record once, one re-read per segmented root, and one read
///   per lost drop.
#[tokio::test]
async fn p3_one_reading_per_class_per_pass() {
    let rig = Rig::new().await;
    let flat = positions(&rig.object("photos/p3-a", 400, 40_000, 2).await);
    let other = positions(&rig.object("photos/p3-b", 401, 40_100, 1).await);
    let (segmented, _) = rig.publish_segmented(1, "photos/p3-s", 402, 40_200).await;
    let segmented = positions(&segmented);
    let (prior, _) = rig.publish_segmented(2, "photos/p3-g", 403, 40_600).await;
    rig.supersede(3, "photos/p3-g", 403, 40_990).await;
    let id = rig.session(4, "photos/p3-staged").await;
    let staged = chunks_from(41_000, 2);
    rig.plant_parts(&id, &[(1, staged[..1].to_vec()), (2, staged[1..].to_vec())])
        .await;
    let placement = StagedPlacement::new(RS21, vec![0, 1, 2]).unwrap();
    let entry = OwnedEntry::new(id.clone(), T0 + 10 * GRACE, placement).to_pending();
    rig.store
        .plant(vec![(sidx_key(&id, part(3), 41_100), md::encode(&entry))])
        .await;
    let owed = chunks_from(41_200, 1);
    rig.fleet.store_all(&owed);
    let (key, value, _) = chunks_obligation(9, &owed);
    rig.store.plant(vec![(key, value)]).await;
    rig.hold_drain(true);

    let losing = [flat[0], other[1]];
    let marked = [
        losing[0],
        losing[1],
        segmented[40],
        positions(&prior)[3],
        positions(&staged)[0],
        positions(&owed)[2],
    ];
    for position in marked {
        rig.plant_mark(position, legacy(STALE)).await;
    }
    let meta = rig.store.inner.clone();
    rig.store.arm(
        When::Drop,
        Box::new(move || {
            Box::pin(async move {
                let mut batch = WriteBatch::new();
                for position in losing {
                    batch.puts.push((mark_key(position), legacy(STALE + 1)));
                }
                assert_eq!(meta.commit(batch).await.unwrap(), CommitOutcome::Committed);
            })
        }),
    );

    let prefixes: [&[u8]; 6] = [
        b"mpu:",
        b"sidx:",
        b"part:",
        b"inode:",
        b"seg:",
        b"retire:bytes:",
    ];
    let mut references = 0;
    for prefix in prefixes {
        references += rig.store.under(prefix).await.len();
    }
    let ledger = rig.store.under(b"orphan:").await.len();
    let segmented_roots = 1;
    *rig.store.counting.lock().unwrap() = None;
    rig.store.count_next.store(true, Ordering::SeqCst);
    rig.step().await.unwrap();
    let counted = rig
        .store
        .counting
        .lock()
        .unwrap()
        .take()
        .expect("the cleanup's reads were counted");
    assert!(rig.store.fired(), "two drops lost their commit");
    let events = rig.audit.take();
    let pass = events
        .iter()
        .find(|event| event.get("action").map(String::as_str) == Some("pass"))
        .expect("the pass's own event");
    assert_eq!(pass.get("moot").map(String::as_str), Some("2"), "{pass:?}");

    let mut times: BTreeMap<&[u8], usize> = BTreeMap::new();
    for key in &counted.handed {
        *times.entry(key.as_slice()).or_default() += 1;
    }
    let root = md::inode_key(402);
    for (key, n) in &times {
        if prefixes.iter().any(|prefix| key.starts_with(prefix)) {
            let allowed = if *key == root.as_slice() { 2 } else { 1 };
            assert!(*n <= allowed, "{} handed out {n} times", name(key));
        }
    }
    let window = counted
        .handed
        .iter()
        .filter(|key| key.starts_with(b"orphan:"))
        .count();
    assert!(
        window <= ledger + losing.len(),
        "{window} ledger entries handed out, {ledger} stored"
    );
    let total = counted.handed.len() + counted.misses;
    let bound = 2 + ledger + references + segmented_roots + losing.len();
    assert!(total <= bound, "{total} reads, bound {bound}: {counted:?}");
}

// ─────────────────────────────── (T) restore ───────────────────────────────

/// The stored fence record's generation, or `None` before any restore.
async fn fence_generation(rig: &Rig) -> Option<u64> {
    let stored = rig.store.value(FENCE_KEY).await?;
    Some(
        decode_fence_generation(&stored)
            .expect("the restore's own fence")
            .generation(),
    )
}

/// **(T1)** A marker certified before a restore is not valid after it: the production post-restore
/// pass opens a new fence generation and leaves the old marker's bytes, which now name another;
/// GC holds every mark, the restored stale ones included. The cleanup walks again and writes a
/// marker valid for the new generation.
#[tokio::test]
async fn t1_a_restore_invalidates_the_marker() {
    let rig = Rig::new().await;
    let object = positions(&rig.object("photos/t1", 500, 50_000, 1).await);
    rig.certify(2).await;
    let before = rig.store.value(MARKER_KEY).await.unwrap();
    assert_eq!(rig.marker().await.unwrap().0, "none");

    let free = chunks_from(50_100, 1);
    rig.fleet.store_all(&free);
    let free = positions(&free);
    rig.plant_mark(object[0], legacy(STALE)).await;
    rig.plant_mark(free[0], legacy(STALE)).await;
    restore_on(&rig.store.inner, &rig.fleet, rig.now()).await;
    assert_eq!(fence_generation(&rig).await, Some(1));
    assert_eq!(
        rig.store.value(MARKER_KEY).await,
        Some(before),
        "the old marker's bytes"
    );

    rig.clock.advance(3 * GRACE);
    rig.audit.take_skips();
    assert_eq!(rig.gc().await, Reconciled::Partial);
    rig.assert_kept(&object);
    rig.assert_kept(&free);
    let skips = rig.audit.take_skips();
    assert!(
        skips.iter().filter(|reason| *reason == UNPROVEN).count() >= 2,
        "the restored marks held as unproven: {skips:?}"
    );

    rig.certify(2).await;
    let (fence, certified) = rig.marker().await.unwrap();
    assert_eq!(fence, "1", "valid for the new generation");
    assert_eq!(
        rig.mark(object[0]).await,
        None,
        "the committed object's stale mark dropped"
    );
    rig.clock.set(certified + GRACE);
    rig.gc().await;
    rig.assert_kept(&object);
    assert!(
        !rig.fleet.holds(free[0]),
        "the unnamed mark is GC's ordinary input again"
    );
}

/// **(T2)** A restore's new fence generation landing between the certifying pass's reads and its
/// marker commit makes the commit lose: no marker for the old generation. The next step certifies
/// under the new one.
#[tokio::test]
async fn t2_a_restore_before_the_marker_commit_wins() {
    let rig = Rig::new().await;
    rig.object("photos/t2", 510, 51_000, 1).await;
    let meta = rig.store.inner.clone();
    let fleet = rig.fleet.clone();
    let now = rig.now();
    rig.store.arm(
        When::Certify,
        Box::new(move || Box::pin(async move { restore_on(&meta, &fleet, now).await })),
    );

    rig.step().await.unwrap();
    assert!(
        rig.store.fired(),
        "the restore ran before the marker's commit"
    );
    assert_eq!(rig.marker().await, None, "no marker for the old generation");
    assert_eq!(fence_generation(&rig).await, Some(1));

    rig.certify(2).await;
    assert_eq!(rig.marker().await.unwrap().0, "1");
}

// ─────────────────────────────── (W) the walk's position ───────────────────────────────

/// **(W1)** A stored lap record the walk could not have written — a position that is not a
/// canonical `orphan_key` the walk could have judged, a record that does not decode exactly, or
/// one naming a state the walk cannot be in — restarts the lap from the head, never panics, and
/// never writes the marker past a mark that blocks. Each case then goes through a production
/// publish and supersede and GC before the drain: nothing is reclaimed.
#[tokio::test]
async fn w1_a_lap_record_the_walk_could_not_have_written_restarts_the_lap() {
    let cases: [&[u8]; 11] = [
        b"{\"after\":\"ff\"}",
        b"fence=none clean=yes after=orphan:~",
        b"fence=none clean=yes after=6f727068616e3a7e",
        b"fence=none clean=yes after=orphan:\xff",
        b"fence=none clean=yes after=0:51200",
        b"fence=none clean=yes after=0:51200:0:0",
        b"fence=none clean=yes after=0:051200:0",
        b"fence=none clean=yes",
        b"fence=none clean=maybe after=0:51200:0",
        b"fence=none clean=yes after=0:51200:0 more",
        b"fence=0 clean=yes after=9:99999:9",
    ];
    for (i, case) in cases.into_iter().enumerate() {
        let rig = Rig::new().await;
        let id = rig.session(1, "photos/w1").await;
        let chunks = chunks_from(51_200, 1);
        rig.plant_parts(&id, &[(1, chunks.clone())]).await;
        let at = positions(&chunks);
        rig.plant_mark(at[0], legacy(STALE)).await;
        rig.store
            .plant(vec![(LAP_KEY.to_vec(), Bytes::copy_from_slice(case))])
            .await;

        assert_eq!(rig.step().await.unwrap(), Reconciled::Blocked, "case {i}");
        let events = rig.audit.take();
        assert!(
            events
                .iter()
                .any(|e| e.get("action").map(String::as_str) == Some("lap-restarted")),
            "case {i}: {events:?}"
        );
        assert!(
            blocked_on(&events, &part_key(&id, part(1))),
            "case {i}: {events:?}"
        );
        assert_eq!(rig.marker().await, None, "case {i}");

        rig.complete(&id, "photos/w1", &[1], 512).await;
        rig.clock.advance(GRACE);
        rig.supersede(2, "photos/w1", 512, 51_900).await;
        rig.clock.advance(2 * GRACE);
        rig.gc_before_the_drain().await;
        rig.assert_kept(&at);
    }
}

/// **(W2)** Malformed ledger keys — under `orphan:`, not spelled by `orphan_key` — never pin the
/// walk: the lap reads past them to a stale mark after them in key order, drops it, and certifies;
/// each is named, and none is touched.
#[tokio::test]
async fn w2_malformed_ledger_keys_never_pin_the_walk() {
    let rig = Rig::new().await;
    let at = positions(&rig.object("photos/w2", 520, 52_000, 1).await);
    let malformed: [&[u8]; 4] = [
        b"orphan:0:01:0",
        b"orphan:0:1:0~",
        b"orphan:0:x",
        b"orphan:0:\xff",
    ];
    for key in malformed {
        rig.store.plant(vec![(key.to_vec(), legacy(STALE))]).await;
    }
    let last = *at.last().unwrap();
    assert!(
        malformed.iter().all(|key| key.to_vec() < mark_key(last)),
        "the mark sorts after them"
    );
    rig.plant_mark(last, legacy(STALE)).await;

    rig.certify(2).await;
    let events = rig.audit.take();
    assert!(dropped(last, &events), "{events:?}");
    for key in malformed {
        assert!(
            !named(&events, "malformed-orphan-key", key).is_empty(),
            "{}: {events:?}",
            name(key)
        );
        assert_eq!(rig.store.value(key).await, Some(legacy(STALE)), "untouched");
    }
}
