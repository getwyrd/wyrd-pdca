//! Issue #1298: the `pending:` lease sweep (`write::sweep_expired_leases`) over leases GC has
//! revoked.
//!
//! GC revokes an expired lease before it deletes any of the chunk's bytes, and keeps the entry
//! until the chunk's last fragment is gone: until then it is the one record naming them. Every leg
//! drives the production [`reconcile_step`] and [`sweep_expired_leases`] over one in-memory
//! metadata store and a fragment fleet. The rule:
//!
//! **The sweep deletes an entry only while it still holds the exact expired, unrevoked value the
//! sweep read.**
//!
//! A pass is made to revoke a lease and reclaim nothing on it by a row under `retire:bytes:`: while
//! any is present GC reclaims nothing on an expired lease. Deleting the row ends the hold.

#![forbid(unsafe_code)]

use std::collections::BTreeMap;
use std::future::Future;
use std::pin::Pin;
use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use bytes::Bytes;
use wyrd_coordination_mem::MemCoordination;
use wyrd_core::metadata::{self, PendingEntry};
use wyrd_core::multipart::{MAX_BATCH_OPS, RETIRE_BYTES_PREFIX};
use wyrd_core::write::{sweep_expired_leases, WriteError};
use wyrd_custodian::{reconcile_step, Custodian, ExpiredPendingPolicy, FencedZone, GcContext};
use wyrd_traits::{
    BoxError, ChunkId, ChunkStore, CommitOutcome, DServerId, FragmentId, Health, MetadataStore,
    Result, ScanPage, WriteBatch,
};

/// When the lease GC revokes expires, and the instant the pass that revokes it runs at.
const NOW: u64 = 100;
/// An instant long after, at which only a renewed lease is still live.
const MUCH_LATER: u64 = 10_000 * NOW;
const RENEWED: u64 = 10 * MUCH_LATER;

/// The chunk whose lease GC revokes: fragment `i` on D server `i`.
const REVOKED: ChunkId = 1_298;
const FRAGMENTS: u16 = 3;

const LEASES: &[u8] = b"pending:";

// ---- the stores ----

/// What left the stores, in the order it went.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Gone {
    Fragment(ChunkId, u16),
    Entry(Vec<u8>),
}

type GoneLog = Arc<Mutex<Vec<Gone>>>;

/// The metadata both GC and the sweep work on.
#[derive(Default)]
struct Mem {
    kv: Mutex<BTreeMap<Vec<u8>, Bytes>>,
    gone: GoneLog,
}

impl Mem {
    fn entry(&self, chunk: ChunkId) -> Option<Bytes> {
        self.kv
            .lock()
            .unwrap()
            .get(&metadata::pending_key(chunk))
            .cloned()
    }

    fn leases(&self) -> BTreeMap<Vec<u8>, Bytes> {
        let mut leases = self.kv.lock().unwrap().clone();
        leases.retain(|key, _| key.starts_with(LEASES));
        leases
    }
}

#[async_trait]
impl MetadataStore for Mem {
    async fn get(&self, key: &[u8]) -> Result<Option<Bytes>> {
        Ok(self.kv.lock().unwrap().get(key).cloned())
    }

    async fn scan(&self, prefix: &[u8]) -> Result<Vec<(Vec<u8>, Bytes)>> {
        let mut rows = self.kv.lock().unwrap().clone();
        rows.retain(|key, _| key.starts_with(prefix));
        Ok(rows.into_iter().collect())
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
            if kv.remove(&key).is_some() && key.starts_with(LEASES) {
                self.gone.lock().unwrap().push(Gone::Entry(key));
            }
        }
        kv.extend(batch.puts);
        Ok(CommitOutcome::Committed)
    }
}

/// What others do while a sweep is between its read and its first commit.
type Others<'a> = Pin<Box<dyn Future<Output = ()> + Send + 'a>>;

/// The sweep's handle on the metadata: every call forwarded, others let in once, straight after its
/// read of `pending:` returns, and its commits recorded.
struct SweepMeta<'a> {
    live: &'a Mem,
    others: Mutex<Option<Others<'a>>>,
    commits: Mutex<Vec<WriteBatch>>,
    /// The commit, counted from 1, that faults without landing.
    fault_at: Option<usize>,
}

impl<'a> SweepMeta<'a> {
    fn over(live: &'a Mem) -> Self {
        Self {
            live,
            others: Mutex::default(),
            commits: Mutex::default(),
            fault_at: None,
        }
    }

    async fn read(&self, prefix: &[u8]) {
        if prefix == LEASES {
            let others = self.others.lock().unwrap().take();
            if let Some(others) = others {
                others.await;
            }
        }
    }
}

#[async_trait]
impl MetadataStore for SweepMeta<'_> {
    async fn get(&self, key: &[u8]) -> Result<Option<Bytes>> {
        self.live.get(key).await
    }

    async fn scan(&self, prefix: &[u8]) -> Result<Vec<(Vec<u8>, Bytes)>> {
        let rows = self.live.scan(prefix).await;
        self.read(prefix).await;
        rows
    }

    async fn scan_page(
        &self,
        prefix: &[u8],
        after: Option<&[u8]>,
        limit: usize,
    ) -> Result<ScanPage> {
        let page = self.live.scan_page(prefix, after, limit).await;
        self.read(prefix).await;
        page
    }

    async fn commit(&self, batch: WriteBatch) -> Result<CommitOutcome> {
        let nth = {
            let mut commits = self.commits.lock().unwrap();
            commits.push(batch.clone());
            commits.len()
        };
        if self.fault_at == Some(nth) {
            return Err(BoxError::from("simulated metadata fault on a commit"));
        }
        self.live.commit(batch).await
    }
}

/// One D server's fragments.
struct Disk {
    frags: Mutex<BTreeMap<(ChunkId, u16), Bytes>>,
    gone: GoneLog,
}

#[async_trait]
impl ChunkStore for Disk {
    async fn put_fragment(&self, id: FragmentId, bytes: Bytes, _: Option<u64>) -> Result<()> {
        let mut frags = self.frags.lock().unwrap();
        frags.insert((id.chunk, id.index), bytes);
        Ok(())
    }

    async fn get_fragment(&self, id: FragmentId) -> Result<Option<Bytes>> {
        let frags = self.frags.lock().unwrap();
        Ok(frags.get(&(id.chunk, id.index)).cloned())
    }

    async fn list_fragments(&self) -> Result<Vec<FragmentId>> {
        let frags = self.frags.lock().unwrap();
        let id = |&(chunk, index): &(ChunkId, u16)| FragmentId { chunk, index };
        Ok(frags.keys().map(id).collect())
    }

    async fn delete_fragment(&self, id: FragmentId) -> Result<()> {
        if (self.frags.lock().unwrap().remove(&(id.chunk, id.index))).is_some() {
            let gone = Gone::Fragment(id.chunk, id.index);
            self.gone.lock().unwrap().push(gone);
        }
        Ok(())
    }

    async fn health(&self) -> Result<Health> {
        Ok(Health::Healthy)
    }
}

// ---- the rig ----

fn lease_until(lease_expiry_millis: u64) -> PendingEntry {
    PendingEntry {
        lease_expiry_millis,
        owner: None,
        staged: None,
    }
}

/// The row whose presence holds back every reclaim on an expired lease.
fn hold_key() -> Vec<u8> {
    [RETIRE_BYTES_PREFIX, b"held"].concat()
}

/// The metadata, a fleet, and the elected custodian whose passes run over both.
struct Rig {
    meta: Mem,
    disks: Vec<Disk>,
    zone: FencedZone,
    custodian: Custodian,
    _coord: MemCoordination,
}

impl Rig {
    /// [`REVOKED`] written whole under a lease that expires at [`NOW`], no object naming it, and
    /// the hold in place.
    async fn new() -> Self {
        let coord = MemCoordination::new();
        let custodian = Custodian::elect(&coord, "zone-sweep").await.unwrap();
        let mut zone = FencedZone::new();
        zone.install(custodian.leadership());
        let meta = Mem::default();
        let disks = (0..FRAGMENTS)
            .map(|index| Disk {
                frags: Mutex::new(BTreeMap::from([(
                    (REVOKED, index),
                    Bytes::from_static(b"bytes"),
                )])),
                gone: Arc::clone(&meta.gone),
            })
            .collect();
        let rig = Self {
            meta,
            disks,
            zone,
            custodian,
            _coord: coord,
        };
        rig.lease(REVOKED, NOW).await;
        rig.commit(WriteBatch::new().put(hold_key(), Bytes::from_static(b"held")))
            .await;
        rig
    }

    async fn commit(&self, batch: WriteBatch) {
        let outcome = self.meta.commit(batch).await.unwrap();
        assert_eq!(outcome, CommitOutcome::Committed);
    }

    async fn lease(&self, chunk: ChunkId, expiry: u64) {
        let put = metadata::put_pending(&self.meta, chunk, &lease_until(expiry)).await;
        assert_eq!(put.unwrap(), CommitOutcome::Committed);
    }

    async fn end_the_hold(&self) {
        self.commit(WriteBatch::new().delete(hold_key())).await;
    }

    /// How many fragments of [`REVOKED`] are on disk.
    fn on_disk(&self) -> usize {
        let held = |disk: &Disk| disk.frags.lock().unwrap().len();
        self.disks.iter().map(held).sum()
    }

    /// One GC pass at `now` under [`ExpiredPendingPolicy::Reclaim`].
    async fn gc(&self, now: u64) {
        let fleet: Vec<(DServerId, &dyn ChunkStore)> = (0..)
            .zip(&self.disks)
            .map(|(id, disk)| (id, disk as &dyn ChunkStore))
            .collect();
        let ctx = GcContext {
            meta: &self.meta,
            fleet: &fleet,
            grace_window_millis: 50,
            expired_pending: ExpiredPendingPolicy::Reclaim,
        };
        let (zone, custodian) = (&self.zone, &self.custodian);
        reconcile_step(zone, custodian, Some(&ctx), None, None, None, None, now)
            .await
            .expect("nothing faults this pass");
    }

    /// A held GC pass at [`NOW`], which revokes [`REVOKED`]'s lease and reclaims nothing. Returns
    /// the entry as the pass left it.
    async fn revoke(&self) -> Bytes {
        let leased = self.meta.entry(REVOKED);
        self.gc(NOW).await;
        let entry = self.meta.entry(REVOKED).expect("the pass kept the entry");
        assert_ne!(Some(&entry), leased.as_ref(), "the pass revoked no lease");
        assert_eq!(
            self.on_disk(),
            usize::from(FRAGMENTS),
            "a held pass reclaimed bytes"
        );
        entry
    }

    /// The next GC pass, once the hold is gone, deletes every fragment of [`REVOKED`] and then its
    /// entry.
    async fn reclaims_once_the_hold_ends(&self, now: u64) {
        self.end_the_hold().await;
        self.meta.gone.lock().unwrap().clear();
        self.gc(now).await;
        assert_eq!(
            self.on_disk(),
            0,
            "the chunk's fragments are on disk for good: {:?}",
            self.meta.leases()
        );
        let mut expected: Vec<Gone> = (0..FRAGMENTS)
            .map(|index| Gone::Fragment(REVOKED, index))
            .collect();
        expected.push(Gone::Entry(metadata::pending_key(REVOKED)));
        assert_eq!(*self.meta.gone.lock().unwrap(), expected);
    }
}

fn unreadable(fault: &BoxError) -> (&[ChunkId], Vec<&[u8]>) {
    match fault.downcast_ref::<WriteError>() {
        Some(WriteError::UnreadablePendingEntries { reclaimed, skipped }) => {
            let keys = skipped.iter().map(|(key, _)| key.as_slice()).collect();
            (reclaimed, keys)
        }
        _ => panic!("expected UnreadablePendingEntries: {fault}"),
    }
}

// ---- the legs ----

/// **(a), (c)** The sweep leaves an entry GC has revoked exactly as it is and does not report its
/// chunk, at the pass's instant and much later. In the same store it deletes and reports ordinary
/// expired leases, the one expiring at `now` and one with the smallest expiry a lease can have, and
/// keeps one that expires a millisecond later.
#[tokio::test]
async fn a_c_the_sweep_leaves_a_revoked_entry_and_takes_the_ordinary_ones() {
    let rig = Rig::new().await;
    let revoked = rig.revoke().await;
    let (at_now, long_ago, live) = (10, 11, 12);
    rig.lease(at_now, NOW).await;
    rig.lease(long_ago, 1).await;
    rig.lease(live, NOW + 1).await;

    for (now, expired) in [(NOW, vec![at_now, long_ago]), (MUCH_LATER, vec![live])] {
        let kept = rig.meta.leases().len() - expired.len();
        let swept = sweep_expired_leases(&rig.meta, now).await;
        assert_eq!(swept.expect("leaving an entry is no fault"), expired);
        assert_eq!(
            rig.meta.entry(REVOKED).as_ref(),
            Some(&revoked),
            "the sweep at {now} touched the entry GC revoked"
        );
        assert_eq!(
            rig.meta.leases().len(),
            kept,
            "at {now}: {:?}",
            rig.meta.leases()
        );
    }
}

/// **(b)** What a sweep over a revoked lease must not cost: once nothing holds the chunk's
/// fragments, the next GC pass still finds them named, deletes them all, and then the entry.
#[tokio::test]
async fn b_gc_reclaims_the_chunk_after_a_sweep_met_its_revoked_entry() {
    let rig = Rig::new().await;
    rig.revoke().await;
    for now in [NOW, MUCH_LATER] {
        sweep_expired_leases(&rig.meta, now).await.unwrap();
    }
    rig.reclaims_once_the_hold_ends(MUCH_LATER).await;
}

/// **(d)** Between the sweep's read and its commit, a GC pass whose clock is a millisecond behind
/// revokes one of the leases it read as expired, and a writer by the same clock renews another.
/// Both entries stay as they were left, and the third, which nobody touched, is deleted and
/// reported.
#[tokio::test]
async fn d_an_entry_changed_after_the_sweep_read_it_is_left_as_it_is() {
    let rig = Rig::new().await;
    let (renewed, untouched) = (2_000, 3_000);
    rig.lease(renewed, NOW + 1).await;
    rig.lease(untouched, NOW + 1).await;

    let left: Mutex<Option<(Bytes, Bytes)>> = Mutex::default();
    let meta = SweepMeta::over(&rig.meta);
    *meta.others.lock().unwrap() = Some(Box::pin(async {
        let revoked = rig.revoke().await;
        let extended = lease_until(RENEWED);
        let renewal = metadata::renew_pending(&rig.meta, &[renewed], NOW, &extended).await;
        assert_eq!(renewal.unwrap(), CommitOutcome::Committed);
        *left.lock().unwrap() = Some((revoked, metadata::encode(&extended)));
    }));

    let swept = sweep_expired_leases(&meta, NOW + 1).await;
    let (by_gc, by_writer) = left.lock().unwrap().take().expect("others acted");
    assert_eq!(swept.expect("a changed entry is no fault"), [untouched]);
    assert_eq!(rig.meta.entry(REVOKED), Some(by_gc), "GC's revoked entry");
    assert_eq!(rig.meta.entry(renewed), Some(by_writer), "a renewed lease");
    assert_eq!(rig.meta.entry(untouched), None);

    rig.reclaims_once_the_hold_ends(NOW + 1).await;
}

/// **(e)** A sweep over more expired leases than one batch may carry operations deletes and reports
/// every one, in commits that each stay within the bound. A store error part-way ends the call;
/// what was deleted by then stays deleted, and the next sweep takes the rest.
#[tokio::test]
async fn e_a_sweep_commits_in_bounded_batches() {
    let count = MAX_BATCH_OPS as usize + 1;
    let every: Vec<ChunkId> = (0..count).map(|i| 10_000 + i as ChunkId).collect();
    let store = Mem::default();
    let plant = || async {
        for &chunk in &every {
            let put = metadata::put_pending(&store, chunk, &lease_until(NOW)).await;
            assert_eq!(put.unwrap(), CommitOutcome::Committed);
        }
    };

    plant().await;
    let meta = SweepMeta::over(&store);
    assert_eq!(sweep_expired_leases(&meta, NOW).await.unwrap(), every);
    assert_eq!(store.leases(), BTreeMap::new());
    let commits = meta.commits.into_inner().unwrap();
    for batch in &commits {
        let ops = batch.preconditions.len() + batch.puts.len() + batch.deletes.len();
        assert!(ops <= MAX_BATCH_OPS as usize, "one commit of {ops}");
    }

    plant().await;
    let mut meta = SweepMeta::over(&store);
    meta.fault_at = Some(2);
    let fault = sweep_expired_leases(&meta, NOW).await;
    fault.expect_err("the second commit faults, and the sweep goes no further");
    assert_eq!(meta.commits.lock().unwrap().len(), 2);
    let deleted = commits[0].deletes.len();
    assert!(deleted > 0, "the first commit deleted nothing");
    let rest = sweep_expired_leases(&store, NOW).await.unwrap();
    assert_eq!(rest, every[deleted..]);
}

/// An expired entry under a key no writer spells names no chunk, or names one leased under another
/// key: `pending:07` reads as chunk 7, whose entry is `pending:7`. The sweep leaves it in place and
/// names it, whatever else it sweeps. In particular it never reports chunk 7 as reclaimed on it
/// while GC's revoked entry for that chunk stands.
#[tokio::test]
async fn an_entry_under_a_key_no_writer_spells_is_skipped_and_reported() {
    let ordinary = 10;
    for swept_beside in [None, Some(ordinary)] {
        for odd in ["pending:not-a-chunk", "pending:01298", "pending:+1298"] {
            let rig = Rig::new().await;
            rig.revoke().await;
            let odd = odd.as_bytes();
            let expired = metadata::encode(&lease_until(NOW));
            rig.commit(WriteBatch::new().put(odd, expired)).await;
            let before = rig.meta.leases();
            if let Some(chunk) = swept_beside {
                rig.lease(chunk, NOW).await;
            }

            let leg = format!("{}, beside {swept_beside:?}", odd.escape_ascii());
            let swept = sweep_expired_leases(&rig.meta, NOW).await;
            assert_eq!(rig.meta.leases(), before, "{leg}: {swept:?}");
            let fault = swept.expect_err(&leg);
            let (reclaimed, skipped) = unreadable(&fault);
            assert_eq!(reclaimed, swept_beside.as_slice(), "{leg}");
            assert_eq!(skipped, [odd], "{leg}");
        }
    }
}
