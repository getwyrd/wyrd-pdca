//! Issue #557: GC's **expired-lease reclaim races the batches that pin the lease**.
//!
//! A write's bytes are protected, until its commit publishes them, only by a `pending:` lease. Every
//! batch that publishes or extends such a write requires the lease's exact bytes: the create
//! (`metadata::create_leased`), both overwrites (`metadata::commit_chunk_map_superseding_leased` and
//! `metadata::commit_named_chunk_map_superseding_leased`) and the renewal
//! (`metadata::renew_pending`). A GC pass that reclaims expired leases must therefore never delete
//! a byte while such a batch can still commit, nor judge a chunk by a reading that a committed one
//! is missing from.
//!
//! Every leg drives the real [`reconcile_step`] over stores that let one writer act at a chosen
//! point **inside** the pass. The writer's clock reads one millisecond before its lease's expiry;
//! the pass runs at the expiry. The rule each race leg asserts ([`Rig::assert_the_rule`]): **if the
//! writer's batch answered `Committed`, every fragment of its chunk is still on disk after the
//! pass; if bytes are gone, the writer was answered `Conflict`.**
//!
//! - (a), (b), (c): the create lands right after the pass's `inode:` scan, right after its
//!   `pending:` scan, and once the pass has deleted the chunk's first fragment;
//! - (d), (e): the renewal, after the `pending:` scan and after the first delete;
//! - the two overwrites at the same three points;
//! - (f), (g), (h): what the fix must not break — no evidence lost to a pass that dies, one losing
//!   chunk costing only itself, and a `Defer` pass that writes nothing under `pending:`;
//! - then the edges of GC's own ledger step: an unknown result licenses no delete, a lease a pass
//!   already took is not taken again, a commit's size is bounded, and only the chunk's own key
//!   counts as its lease.

#![forbid(unsafe_code)]

use std::collections::{BTreeMap, BTreeSet};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Mutex;

use async_trait::async_trait;
use bytes::Bytes;
use wyrd_coordination_mem::MemCoordination;
use wyrd_core::metadata::{
    self, ChunkRef, EcScheme, InodeId, InodeRecord, InodeState, NamePin, ObjectMeta, PendingEntry,
};
use wyrd_core::multipart::{MAX_BATCH_OPS, RETIRE_BYTES_PREFIX};
use wyrd_custodian::{
    reconcile_step, Custodian, ExpiredPendingPolicy, FencedZone, GcContext, ReconcileError,
    Reconciled,
};
use wyrd_traits::{
    BoxError, ChunkId, ChunkStore, CommitOutcome, CommitUnknownResult, DServerId, FragmentId,
    Health, MetadataStore, Result, ScanPage, WriteBatch,
};

const ROOT: InodeId = 0;
const INODE: InodeId = 7;
const NAME: &str = "raced";
/// The writer's chunk, and the chunk the overwritten object held before it.
const CHUNK: ChunkId = 0x5570;
const PRIOR_CHUNK: ChunkId = 0x5571;
const RS21: EcScheme = EcScheme::ReedSolomon { k: 2, m: 1 };
/// A chunk's fragments, one on each D server.
const FRAGMENTS: u16 = 3;

/// The lease's expiry, which is also the instant every pass runs at.
const EXPIRY: u64 = 100;
/// The writer's clock: one millisecond short of the expiry, so it still reads its lease as live.
const WRITER_NOW: u64 = EXPIRY - 1;
/// What a renewal extends the lease to.
const RENEWED: u64 = 10_000;

const PENDING: &[u8] = b"pending:";
const INODES: &[u8] = b"inode:";

/// A batch that pins the chunk's lease.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Writer {
    Create,
    Overwrite,
    OverwriteNamed,
    Renew,
}

/// Where in the pass the writer acts.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Cut {
    /// Right after the pass's first read of this prefix has returned.
    AfterScan(&'static [u8]),
    /// Right after the pass's first fragment delete has taken effect.
    AfterFirstDelete,
}

/// What became of the ledger commit whose result the store could not report.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Fate {
    Landed,
    Lost,
}

/// The one metadata store, ordered as every backend's scan is.
#[derive(Default)]
struct MemMeta {
    kv: Mutex<BTreeMap<Vec<u8>, Bytes>>,
}

#[async_trait]
impl MetadataStore for MemMeta {
    async fn get(&self, key: &[u8]) -> Result<Option<Bytes>> {
        Ok(self.kv.lock().unwrap().get(key).cloned())
    }

    async fn scan(&self, prefix: &[u8]) -> Result<Vec<(Vec<u8>, Bytes)>> {
        let kv = self.kv.lock().unwrap();
        Ok(kv
            .iter()
            .filter(|(key, _)| key.starts_with(prefix))
            .map(|(key, value)| (key.clone(), value.clone()))
            .collect())
    }

    async fn scan_page(
        &self,
        prefix: &[u8],
        after: Option<&[u8]>,
        limit: usize,
    ) -> Result<ScanPage> {
        wyrd_testkit::test_double_scan_page(self, prefix, after, limit).await
    }

    async fn commit(&self, batch: WriteBatch) -> Result<CommitOutcome> {
        let mut kv = self.kv.lock().unwrap();
        for pre in &batch.preconditions {
            if kv.get(&pre.key).cloned() != pre.expected {
                return Ok(CommitOutcome::Conflict);
            }
        }
        for key in batch.deletes {
            kv.remove(&key);
        }
        kv.extend(batch.puts);
        Ok(CommitOutcome::Committed)
    }
}

/// The store, the fleet, and the one thing that happens to a pass while it runs.
#[derive(Default)]
struct Rig {
    meta: MemMeta,
    /// The fragments each D server holds, by chunk and index.
    servers: [Mutex<BTreeSet<(ChunkId, u16)>>; FRAGMENTS as usize],
    /// The writer still waiting for its cut, and what its batch was answered.
    race: Mutex<Option<(Cut, Writer)>>,
    answer: Mutex<Option<CommitOutcome>>,
    /// Fragment deletes the passes have asked for, and which of them (from 1) fails; 0 is none.
    deletes: AtomicUsize,
    fail_delete: AtomicUsize,
    /// The next commit touching `pending:` reports an unknown result, having met this fate.
    unknown: Mutex<Option<Fate>>,
    /// Every batch the passes sent.
    sent: Mutex<Vec<WriteBatch>>,
}

/// The pass's own view of the metadata store.
struct Meta<'r>(&'r Rig);

/// The pass's own view of one D server.
struct DServer<'r> {
    rig: &'r Rig,
    id: DServerId,
}

/// Every key `batch` requires, puts or deletes under `pending:`.
fn pending_keys(batch: &WriteBatch) -> Vec<Vec<u8>> {
    let required = batch.preconditions.iter().map(|pre| &pre.key);
    let put = batch.puts.iter().map(|(key, _)| key);
    required
        .chain(put)
        .chain(&batch.deletes)
        .filter(|key| key.starts_with(PENDING))
        .cloned()
        .collect()
}

#[async_trait]
impl MetadataStore for Meta<'_> {
    async fn get(&self, key: &[u8]) -> Result<Option<Bytes>> {
        self.0.meta.get(key).await
    }

    async fn scan(&self, prefix: &[u8]) -> Result<Vec<(Vec<u8>, Bytes)>> {
        let read = self.0.meta.scan(prefix).await?;
        self.0.reached(|cut| scanned(cut, prefix)).await;
        Ok(read)
    }

    async fn scan_page(
        &self,
        prefix: &[u8],
        after: Option<&[u8]>,
        limit: usize,
    ) -> Result<ScanPage> {
        let page = self.0.meta.scan_page(prefix, after, limit).await?;
        self.0.reached(|cut| scanned(cut, prefix)).await;
        Ok(page)
    }

    async fn commit(&self, batch: WriteBatch) -> Result<CommitOutcome> {
        self.0.sent.lock().unwrap().push(batch.clone());
        let fate = if pending_keys(&batch).is_empty() {
            None
        } else {
            self.0.unknown.lock().unwrap().take()
        };
        match fate {
            None => self.0.meta.commit(batch).await,
            Some(fate) => {
                if fate == Fate::Landed {
                    self.0.meta.commit(batch).await?;
                }
                Err(Box::new(CommitUnknownResult {
                    backend: "rig",
                    code: None,
                    detail: format!("{fate:?}"),
                    may_still_commit: false,
                }))
            }
        }
    }
}

fn scanned(cut: Cut, prefix: &[u8]) -> bool {
    cut == Cut::AfterScan(PENDING) && prefix == PENDING
        || cut == Cut::AfterScan(INODES) && prefix == INODES
}

#[async_trait]
impl ChunkStore for DServer<'_> {
    async fn put_fragment(&self, id: FragmentId, _: Bytes, _: Option<u64>) -> Result<()> {
        panic!("a GC pass wrote fragment {id:?}")
    }

    async fn get_fragment(&self, id: FragmentId) -> Result<Option<Bytes>> {
        Ok(self
            .rig
            .holds(self.id, id)
            .then(|| Bytes::from_static(b"f")))
    }

    async fn list_fragments(&self) -> Result<Vec<FragmentId>> {
        let held = self.rig.servers[self.id as usize].lock().unwrap();
        let listed = held.iter();
        Ok(listed
            .map(|&(chunk, index)| FragmentId { chunk, index })
            .collect())
    }

    async fn delete_fragment(&self, id: FragmentId) -> Result<()> {
        let nth = self.rig.deletes.fetch_add(1, Ordering::Relaxed) + 1;
        if nth == self.rig.fail_delete.load(Ordering::Relaxed) {
            return Err(BoxError::from(format!("delete {nth} failed")));
        }
        self.rig.servers[self.id as usize]
            .lock()
            .unwrap()
            .remove(&(id.chunk, id.index));
        self.rig.reached(|cut| cut == Cut::AfterFirstDelete).await;
        Ok(())
    }

    async fn health(&self) -> Result<Health> {
        Ok(Health::Healthy)
    }
}

/// `chunk`'s committed map: one fragment on each D server.
fn map_of(chunk: ChunkId) -> Vec<ChunkRef> {
    vec![ChunkRef {
        id: chunk,
        scheme: RS21,
        len: 8,
        placement: (0..u64::from(FRAGMENTS)).collect(),
    }]
}

fn object_of(chunk: ChunkId) -> InodeRecord {
    InodeRecord {
        size: 8,
        chunk_map: map_of(chunk).into(),
        state: InodeState::Committed,
        version: 1,
        ..Default::default()
    }
}

fn lease(lease_expiry_millis: u64) -> PendingEntry {
    PendingEntry {
        lease_expiry_millis,
        owner: None,
        staged: None,
    }
}

async fn elect() -> (FencedZone, Custodian) {
    let leader = Custodian::elect(&MemCoordination::new(), "zone-gc")
        .await
        .unwrap();
    let mut zone = FencedZone::new();
    zone.install(leader.leadership());
    (zone, leader)
}

impl Rig {
    /// A store whose `chunks` each hold a lease expiring at [`EXPIRY`] and all their fragments.
    async fn leasing(chunks: impl IntoIterator<Item = ChunkId>) -> Self {
        let rig = Self::default();
        for chunk in chunks {
            rig.write_chunk(chunk, EXPIRY).await;
        }
        rig
    }

    async fn write_chunk(&self, chunk: ChunkId, expiry: u64) {
        let put = metadata::put_pending(&self.meta, chunk, &lease(expiry)).await;
        assert_eq!(put.unwrap(), CommitOutcome::Committed);
        for (dserver, index) in self.servers.iter().zip(0..) {
            dserver.lock().unwrap().insert((chunk, index));
        }
    }

    fn holds(&self, dserver: DServerId, id: FragmentId) -> bool {
        let held = self.servers[dserver as usize].lock().unwrap();
        held.contains(&(id.chunk, id.index))
    }

    /// How many of `chunk`'s fragments are on disk.
    fn on_disk(&self, chunk: ChunkId) -> u16 {
        let placed = (0..FRAGMENTS).map(|index| FragmentId { chunk, index });
        placed
            .filter(|&id| self.holds(DServerId::from(id.index), id))
            .count() as u16
    }

    async fn entry(&self, chunk: ChunkId) -> Option<Bytes> {
        self.meta.get(&metadata::pending_key(chunk)).await.unwrap()
    }

    /// Run the waiting writer if `now` says its cut has been reached.
    async fn reached(&self, now: impl Fn(Cut) -> bool) {
        let writer = {
            let mut race = self.race.lock().unwrap();
            race.take_if(|(cut, _)| now(*cut))
        };
        if let Some((_, writer)) = writer {
            let answer = self.write(writer).await;
            *self.answer.lock().unwrap() = Some(answer);
        }
    }

    /// The writer's batch, as production builds and sends it.
    async fn write(&self, writer: Writer) -> CommitOutcome {
        let (meta, leases, map) = (&self.meta, &[CHUNK], map_of(CHUNK));
        match writer {
            Writer::Create => {
                let record = object_of(CHUNK);
                metadata::create_leased(meta, None, ROOT, NAME, INODE, &record, leases, WRITER_NOW)
                    .await
            }
            Writer::Overwrite => {
                metadata::commit_chunk_map_superseding_leased(
                    meta,
                    None,
                    INODE,
                    &object_of(PRIOR_CHUNK),
                    map,
                    8,
                    WRITER_NOW,
                    leases,
                    WRITER_NOW,
                    &ObjectMeta::default(),
                )
                .await
            }
            Writer::OverwriteNamed => {
                let name = NamePin::read(meta, ROOT, NAME).await.unwrap().unwrap();
                metadata::commit_named_chunk_map_superseding_leased(
                    meta,
                    None,
                    &name,
                    &object_of(PRIOR_CHUNK),
                    map,
                    8,
                    WRITER_NOW,
                    leases,
                    WRITER_NOW,
                    &ObjectMeta::default(),
                )
                .await
            }
            Writer::Renew => {
                metadata::renew_pending(meta, leases, WRITER_NOW, &lease(RENEWED)).await
            }
        }
        .unwrap()
    }

    /// One GC pass at the lease's expiry.
    async fn pass(
        &self,
        expired_pending: ExpiredPendingPolicy,
    ) -> std::result::Result<Reconciled, ReconcileError> {
        let (zone, custodian) = elect().await;
        let meta = Meta(self);
        let servers: Vec<DServer> = (0..DServerId::from(FRAGMENTS))
            .map(|id| DServer { rig: self, id })
            .collect();
        let fleet: Vec<(DServerId, &dyn ChunkStore)> = servers
            .iter()
            .map(|server| (server.id, server as &dyn ChunkStore))
            .collect();
        let ctx = GcContext {
            meta: &meta,
            fleet: &fleet,
            grace_window_millis: 60_000,
            expired_pending,
        };
        reconcile_step(
            &zone,
            &custodian,
            Some(&ctx),
            None,
            None,
            None,
            None,
            EXPIRY,
        )
        .await
    }

    async fn reclaim(&self) -> Reconciled {
        self.pass(ExpiredPendingPolicy::Reclaim).await.unwrap()
    }

    /// What the writer was answered. A leg whose cut the pass never reached proves nothing.
    fn answered(&self) -> CommitOutcome {
        let answer = self.answer.lock().unwrap().take();
        answer.expect("the pass never reached the writer's cut")
    }

    /// **The rule**: a writer told `Committed` still has every fragment, and bytes are gone only
    /// under a writer told `Conflict`. Bytes that are left are still named by the ledger.
    async fn assert_the_rule(&self, leg: &str, answer: CommitOutcome) {
        let left = self.on_disk(CHUNK);
        if answer == CommitOutcome::Committed {
            assert_eq!(
                left, FRAGMENTS,
                "leg {leg}: the writer was answered `Committed` and GC deleted its bytes"
            );
        } else {
            assert!(
                left == 0 || self.entry(CHUNK).await.is_some(),
                "leg {leg}: {left} fragment(s) of the refused writer's chunk are on disk and no \
                 record names them"
            );
        }
    }
}

/// Race `writer` against one pass, acting at `cut`, and hold the rule over what is left — then
/// again after a second pass over the same store, which no writer races.
async fn race(leg: &str, writer: Writer, cut: Cut) -> (Rig, CommitOutcome, Reconciled) {
    let rig = Rig::leasing([CHUNK]).await;
    if matches!(writer, Writer::Overwrite | Writer::OverwriteNamed) {
        let prior = object_of(PRIOR_CHUNK);
        let created = metadata::create(&rig.meta, ROOT, NAME, INODE, &prior).await;
        assert_eq!(created.unwrap(), CommitOutcome::Committed);
    }
    *rig.race.lock().unwrap() = Some((cut, writer));

    let outcome = rig.reclaim().await;
    let answer = rig.answered();
    rig.assert_the_rule(leg, answer).await;

    rig.reclaim().await;
    rig.assert_the_rule(leg, answer).await;
    (rig, answer, outcome)
}

#[tokio::test]
async fn a_a_create_right_after_the_inode_scan() {
    race("(a)", Writer::Create, Cut::AfterScan(INODES)).await;
}

#[tokio::test]
async fn b_a_create_right_after_the_pending_scan() {
    race("(b)", Writer::Create, Cut::AfterScan(PENDING)).await;
}

#[tokio::test]
async fn c_a_create_once_the_first_fragment_is_deleted() {
    let (_, answer, _) = race("(c)", Writer::Create, Cut::AfterFirstDelete).await;
    assert_eq!(answer, CommitOutcome::Conflict);
}

/// The renewal lands between GC's reading of the lease and anything GC does about it. The renewed
/// lease is the writer's: it still reads as renewed, the commit it was renewed for lands, and the
/// pass, which lost a lease it had read as expired, does not certify the store.
#[tokio::test]
async fn d_a_renewal_right_after_the_pending_scan() {
    let (rig, answer, outcome) = race("(d)", Writer::Renew, Cut::AfterScan(PENDING)).await;
    assert_eq!(answer, CommitOutcome::Committed);
    assert_eq!(outcome, Reconciled::Partial);
    assert_eq!(
        rig.entry(CHUNK).await,
        Some(metadata::encode(&lease(RENEWED)))
    );
    assert_eq!(rig.write(Writer::Create).await, CommitOutcome::Committed);
}

#[tokio::test]
async fn e_a_renewal_once_the_first_fragment_is_deleted() {
    let (_, answer, _) = race("(e)", Writer::Renew, Cut::AfterFirstDelete).await;
    assert_eq!(answer, CommitOutcome::Conflict);
}

/// Both overwrites pin the lease as the create does, and get the same answer at every cut.
#[tokio::test]
async fn both_overwrites_keep_the_rule_at_every_cut() {
    for writer in [Writer::Overwrite, Writer::OverwriteNamed] {
        for cut in [
            Cut::AfterScan(INODES),
            Cut::AfterScan(PENDING),
            Cut::AfterFirstDelete,
        ] {
            race(&format!("{writer:?} at {cut:?}"), writer, cut).await;
        }
    }
}

/// (f) **No evidence lost.** The second of a chunk's three deletes fails and ends the pass. Every
/// fragment still on disk is still named by the chunk's `pending:` entry, and the next pass reclaims
/// all of them and only then removes the entry.
#[tokio::test]
async fn f_a_pass_that_dies_between_two_deletes_leaves_the_rest_named() {
    let rig = Rig::leasing([CHUNK]).await;
    rig.fail_delete.store(2, Ordering::Relaxed);
    let died = rig.pass(ExpiredPendingPolicy::Reclaim).await;
    assert!(died.is_err(), "the failed delete must end the pass");
    assert_eq!(rig.on_disk(CHUNK), FRAGMENTS - 1);
    assert!(
        rig.entry(CHUNK).await.is_some(),
        "fragments are on disk and no record names them"
    );

    assert_eq!(rig.reclaim().await, Reconciled::Changed);
    assert_eq!(rig.on_disk(CHUNK), 0);
    assert_eq!(rig.entry(CHUNK).await, None);
}

/// (g) **One loser costs only itself.** One chunk's writer renews its lease after GC read it as
/// expired; the other expired chunks of the same pass are reclaimed all the same. (What becomes of
/// the winner's own bytes is leg (d)'s.)
#[tokio::test]
async fn g_one_chunk_whose_writer_wins_costs_no_other_chunk() {
    let others = [CHUNK - 1, CHUNK + 1, CHUNK + 2];
    let rig = Rig::leasing(others.into_iter().chain([CHUNK])).await;
    *rig.race.lock().unwrap() = Some((Cut::AfterScan(PENDING), Writer::Renew));

    assert_eq!(rig.reclaim().await, Reconciled::Changed);
    assert_eq!(rig.answered(), CommitOutcome::Committed);
    for chunk in others {
        assert_eq!(rig.on_disk(chunk), 0, "chunk {chunk:#x} was not reclaimed");
        assert_eq!(rig.entry(chunk).await, None);
    }
}

/// (h) **`Defer` is unchanged**: the pass writes nothing to any `pending:` entry.
#[tokio::test]
async fn h_a_deferring_pass_writes_nothing_under_pending() {
    let rig = Rig::leasing([CHUNK]).await;
    rig.pass(ExpiredPendingPolicy::Defer).await.unwrap();
    let sent = rig.sent.lock().unwrap().clone();
    assert!(sent.iter().all(|batch| pending_keys(batch).is_empty()));
    assert_eq!(
        rig.entry(CHUNK).await,
        Some(metadata::encode(&lease(EXPIRY)))
    );
    assert_eq!(rig.on_disk(CHUNK), FRAGMENTS);
}

/// **An unknown result licenses no delete.** The pass's first commit on the lease is answered with
/// an unknown result, whether or not it landed: the pass ends with every fragment on disk and the
/// entry naming them, and the next pass reclaims the chunk.
#[tokio::test]
async fn an_unknown_ledger_commit_licenses_no_delete() {
    for fate in [Fate::Landed, Fate::Lost] {
        let rig = Rig::leasing([CHUNK]).await;
        *rig.unknown.lock().unwrap() = Some(fate);
        assert!(
            rig.pass(ExpiredPendingPolicy::Reclaim).await.is_err(),
            "{fate:?}"
        );
        assert_eq!(rig.on_disk(CHUNK), FRAGMENTS, "{fate:?}");
        assert!(rig.entry(CHUNK).await.is_some(), "{fate:?}");

        assert_eq!(rig.reclaim().await, Reconciled::Changed, "{fate:?}");
        assert_eq!(rig.on_disk(CHUNK), 0, "{fate:?}");
        assert_eq!(rig.entry(CHUNK).await, None, "{fate:?}");
    }
}

/// **A chunk may wait several passes, and costs the ledger one write.** While a retirement
/// obligation holds expired-lease garbage, its bytes and its entry stay. A pass that finds the
/// lease already taken by an earlier one does not write it again, its writer is refused at any
/// clock reading, and the chunk is reclaimed once the obligation is gone.
#[tokio::test]
async fn a_held_chunk_stays_named_and_its_lease_is_taken_once() {
    let rig = Rig::leasing([CHUNK]).await;
    let owed = [RETIRE_BYTES_PREFIX, b"held"].concat();
    let install = WriteBatch::new().put(owed.clone(), Bytes::from_static(b"{}"));
    rig.meta.commit(install).await.unwrap();

    assert_eq!(rig.reclaim().await, Reconciled::Partial);
    rig.sent.lock().unwrap().clear();
    assert_eq!(rig.reclaim().await, Reconciled::Partial);
    let sent = rig.sent.lock().unwrap().clone();
    assert!(sent.iter().all(|batch| pending_keys(batch).is_empty()));
    assert_eq!(rig.on_disk(CHUNK), FRAGMENTS);
    for now in [0, 1, WRITER_NOW] {
        let renewed = metadata::renew_pending(&rig.meta, &[CHUNK], now, &lease(RENEWED)).await;
        assert_eq!(renewed.unwrap(), CommitOutcome::Conflict, "at {now}");
    }

    let drained = WriteBatch::new().delete(owed);
    rig.meta.commit(drained).await.unwrap();
    assert_eq!(rig.reclaim().await, Reconciled::Changed);
    assert_eq!(rig.on_disk(CHUNK), 0);
    assert_eq!(rig.entry(CHUNK).await, None);
}

/// **Bounded commits, and a loser among many.** More expired chunks than one conditional commit
/// may carry, one of them renewed under the pass: every batch the pass sends stays inside the
/// operation budget, the renewed chunk keeps its bytes, and every other chunk is reclaimed.
#[tokio::test]
async fn many_expired_leases_are_taken_in_bounded_commits() {
    let budget = MAX_BATCH_OPS as usize;
    let chunks: Vec<ChunkId> = (CHUNK..).take(budget * 3 / 4).collect();
    let rig = Rig::leasing(chunks.iter().copied()).await;
    *rig.race.lock().unwrap() = Some((Cut::AfterScan(PENDING), Writer::Renew));

    assert_eq!(rig.reclaim().await, Reconciled::Changed);
    rig.assert_the_rule("bounded", rig.answered()).await;
    for &chunk in chunks.iter().filter(|&&chunk| chunk != CHUNK) {
        assert_eq!(rig.on_disk(chunk), 0, "chunk {chunk:#x} was not reclaimed");
        assert_eq!(rig.entry(chunk).await, None);
    }
    for batch in rig.sent.lock().unwrap().iter() {
        let ops = batch.preconditions.len() + batch.puts.len() + batch.deletes.len();
        assert!(ops <= budget, "a batch of {ops} operations, over {budget}");
    }
}

/// **Only the chunk's own key is its lease.** An expired entry under a spelling no writer uses
/// parses to a chunk whose own lease is live. No writer pins that key, so nothing GC does to it
/// can refuse the chunk's commit: it licenses no reclaim, and is left in place.
#[tokio::test]
async fn an_entry_under_another_spelling_licenses_nothing() {
    let rig = Rig::default();
    rig.write_chunk(CHUNK, RENEWED).await;
    let alias = format!("pending:0{CHUNK}").into_bytes();
    let stray = metadata::encode(&lease(EXPIRY));
    let plant = WriteBatch::new().put(alias.clone(), stray.clone());
    rig.meta.commit(plant).await.unwrap();

    rig.reclaim().await;
    let answer = rig.write(Writer::Create).await;
    assert_eq!(answer, CommitOutcome::Committed);
    rig.assert_the_rule("alias", answer).await;
    assert_eq!(rig.meta.get(&alias).await.unwrap(), Some(stray));
}
