//! Issue #1298: the lease sweep (`write::sweep_expired_leases`) against `pending:` entries that GC
//! has revoked, or revokes under it.
//!
//! GC revokes an expired lease before it deletes any of its chunk's bytes: it sets the entry's
//! expiry to zero, and the entry then stays until the chunk's last fragment is gone (#557). In
//! between it can be the only record that names those fragments, so a sweep that deletes it strands
//! them on disk for good. The rule:
//!
//! **A sweep deletes a `pending:` entry only while the entry still holds the exact expired,
//! unrevoked value the sweep read.**
//!
//! Every leg drives the production sweep, and the first two the production GC pass
//! ([`reconcile_step`]) too, over one metadata store (redb, in memory) and three on-disk D servers.
//! To make a pass revoke a lease and reclaim nothing under it, a leg plants one `retire:bytes:`
//! row: while any is present GC holds everything an expired lease would let it reclaim. Deleting
//! the row ends the hold.

#![forbid(unsafe_code)]

use std::collections::BTreeSet;
use std::future::Future;
use std::pin::Pin;
use std::sync::Mutex;

use async_trait::async_trait;
use bytes::Bytes;
use tempfile::TempDir;
use wyrd_chunkstore_fs::FsChunkStore;
use wyrd_coordination_mem::MemCoordination;
use wyrd_core::metadata::{self, PendingEntry};
use wyrd_core::multipart::MAX_BATCH_OPS;
use wyrd_core::write::{encode_ec_fragment, sweep_expired_leases, WriteError};
use wyrd_custodian::{reconcile_step, Custodian, ExpiredPendingPolicy, FencedZone, GcContext};
use wyrd_metadata_redb::RedbMetadataStore;
use wyrd_traits::{
    BoxError, ChunkId, ChunkStore, CommitOutcome, DServerId, FragmentId, MetadataStore, Result,
    ScanPage, WriteBatch,
};

/// The expiry of the lease each held pass revokes, and the instant that pass runs at.
const EXPIRY: u64 = 100;
/// An instant long after every expiry here but [`RENEWED`].
const MUCH_LATER: u64 = 1_000_000;
/// What a writer renews its lease to.
const RENEWED: u64 = 10 * MUCH_LATER;
/// A chunk's fragments: RS(2,1), fragment `i` on D server `i`.
const FRAGMENTS: u16 = 3;
/// The row that holds GC's reclaim on expired leases while it is present.
const HOLD: &[u8] = b"retire:bytes:held-by-this-test";

/// The metadata, the D servers, and the elected custodian whose passes run over them.
struct Rig {
    meta: RedbMetadataStore,
    disks: Vec<FsChunkStore>,
    _dirs: TempDir,
    zone: FencedZone,
    custodian: Custodian,
    _coord: MemCoordination,
}

impl Rig {
    async fn new() -> Self {
        let coord = MemCoordination::new();
        let custodian = Custodian::elect(&coord, "zone-gc").await.unwrap();
        let mut zone = FencedZone::new();
        zone.install(custodian.leadership());
        let dirs = TempDir::new().unwrap();
        let open = |id: u16| FsChunkStore::open(dirs.path().join(id.to_string())).unwrap();
        Self {
            meta: RedbMetadataStore::in_memory().unwrap(),
            disks: (0..FRAGMENTS).map(open).collect(),
            _dirs: dirs,
            zone,
            custodian,
            _coord: coord,
        }
    }

    /// Commit `batch`, which nothing here competes with.
    async fn commit(&self, batch: WriteBatch) {
        let outcome = self.meta.commit(batch).await.unwrap();
        assert_eq!(outcome, CommitOutcome::Committed);
    }

    /// Lease `chunk` until `expiry`, as a writer's intent does.
    async fn lease(&self, chunk: ChunkId, expiry: u64) {
        let put = metadata::put_pending(&self.meta, chunk, &lease_until(expiry)).await;
        assert_eq!(put.unwrap(), CommitOutcome::Committed);
    }

    /// Put `chunk`'s fragments on the D servers.
    async fn write_fragments(&self, chunk: ChunkId) {
        for (disk, index) in self.disks.iter().zip(0..) {
            let fragment = encode_ec_fragment(chunk, index, 2, 1, b"shard");
            let put = disk.put_fragment(FragmentId { chunk, index }, fragment, None);
            put.await.unwrap();
        }
    }

    /// How many of `chunk`'s fragments are on disk.
    async fn on_disk(&self, chunk: ChunkId) -> usize {
        let mut held = 0;
        for disk in &self.disks {
            let listed = disk.list_fragments().await.unwrap();
            held += listed.iter().filter(|frag| frag.chunk == chunk).count();
        }
        held
    }

    /// The bytes `chunk`'s `pending:` entry holds, if it has one.
    async fn entry(&self, chunk: ChunkId) -> Option<Bytes> {
        self.meta.get(&metadata::pending_key(chunk)).await.unwrap()
    }

    /// How many `pending:` entries the store holds.
    async fn entries(&self) -> usize {
        self.meta.scan(b"pending:").await.unwrap().len()
    }

    async fn hold_reclaims(&self) {
        let row = Bytes::from_static(b"held");
        self.commit(WriteBatch::new().put(HOLD.to_vec(), row)).await;
    }

    async fn end_hold(&self) {
        self.commit(WriteBatch::new().delete(HOLD.to_vec())).await;
    }

    /// One GC pass at `now`, reclaiming on expired leases.
    async fn gc_pass(&self, now: u64) {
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

    /// A held GC pass at [`EXPIRY`] revokes `chunk`'s lease and leaves its fragments. Returns the
    /// entry as the pass wrote it.
    async fn revoke_under_hold(&self, chunk: ChunkId) -> Bytes {
        let leased = self.entry(chunk).await.expect("leased before the pass");
        self.gc_pass(EXPIRY).await;
        let revoked = self.entry(chunk).await.expect("the pass kept the entry");
        assert_ne!(revoked, leased, "the pass revoked the lease");
        assert_eq!(
            revoked,
            metadata::encode(&lease_until(0)),
            "a revoked entry's stored bytes are what they have been since #557"
        );
        assert_eq!(self.on_disk(chunk).await, usize::from(FRAGMENTS));
        revoked
    }

    /// With the hold gone, a GC pass at `now` deletes `chunk`'s fragments and then its entry.
    async fn assert_gc_finishes(&self, chunk: ChunkId, now: u64) {
        self.end_hold().await;
        self.gc_pass(now).await;
        assert_eq!(
            self.on_disk(chunk).await,
            0,
            "GC reclaims what it had revoked"
        );
        assert_eq!(self.entry(chunk).await, None, "and then the entry goes");
    }
}

fn lease_until(lease_expiry_millis: u64) -> PendingEntry {
    PendingEntry {
        lease_expiry_millis,
        owner: None,
        staged: None,
    }
}

fn set<T: Ord>(items: impl IntoIterator<Item = T>) -> BTreeSet<T> {
    items.into_iter().collect()
}

/// What other parties do in the gap between a sweep's read and its commits.
type Others<'a> = Pin<Box<dyn Future<Output = ()> + Send + 'a>>;

/// The sweep's handle on the metadata: every call is forwarded to the shared store and every commit
/// recorded. `others` act once, straight after the sweep's read of `pending:` has returned.
struct SweepMeta<'a> {
    live: &'a RedbMetadataStore,
    others: Mutex<Option<Others<'a>>>,
    commits: Mutex<Vec<WriteBatch>>,
    /// The commit that fails without landing, counted from 1.
    fails: Option<usize>,
}

impl<'a> SweepMeta<'a> {
    fn over(rig: &'a Rig) -> Self {
        Self {
            live: &rig.meta,
            others: Mutex::default(),
            commits: Mutex::default(),
            fails: None,
        }
    }

    async fn read(&self, prefix: &[u8]) {
        if prefix == b"pending:" {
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
        let sent = {
            let mut commits = self.commits.lock().unwrap();
            commits.push(batch.clone());
            commits.len()
        };
        if self.fails == Some(sent) {
            return Err(BoxError::from("simulated store fault"));
        }
        self.live.commit(batch).await
    }
}

/// **(a), (b), (c)** A sweep leaves the entry GC revoked, at the pass's instant and long after it,
/// so that GC still reclaims the chunk once it may. Ordinary leases beside it are swept as ever:
/// at their expiry, not before it, and however small the expiry.
#[tokio::test]
async fn a_sweep_leaves_a_revoked_lease_to_gc_and_still_takes_the_ordinary_ones() {
    const REVOKED: ChunkId = 1;
    const EXPIRED_NOW: ChunkId = 2;
    const EXPIRED_AT_ONE: ChunkId = 3;
    const LIVE: ChunkId = 4;
    let rig = Rig::new().await;
    rig.write_fragments(REVOKED).await;
    rig.lease(REVOKED, EXPIRY).await;
    rig.hold_reclaims().await;
    let revoked = rig.revoke_under_hold(REVOKED).await;

    rig.lease(EXPIRED_NOW, EXPIRY).await;
    rig.lease(EXPIRED_AT_ONE, 1).await;
    rig.lease(LIVE, EXPIRY + 1).await;
    let live = rig.entry(LIVE).await;

    let swept = sweep_expired_leases(&rig.meta, EXPIRY).await.unwrap();
    assert_eq!(set(swept), set([EXPIRED_NOW, EXPIRED_AT_ONE]));
    assert_eq!(rig.entry(REVOKED).await.as_ref(), Some(&revoked));
    assert_eq!(rig.entry(EXPIRED_NOW).await, None);
    assert_eq!(rig.entry(EXPIRED_AT_ONE).await, None);
    assert_eq!(rig.entry(LIVE).await, live);

    let swept = sweep_expired_leases(&rig.meta, MUCH_LATER).await.unwrap();
    assert_eq!(swept, [LIVE], "its lease has expired by now");
    assert_eq!(rig.entry(REVOKED).await.as_ref(), Some(&revoked));

    rig.assert_gc_finishes(REVOKED, MUCH_LATER).await;
}

/// **(d)** Two of the three leases a sweep reads as expired change before its commit: a GC pass
/// revokes X, and a writer whose clock is behind the sweep's renews Y. Each keeps the entry it now
/// has and is not reported, and neither costs Z its sweep.
#[tokio::test]
async fn an_entry_that_changes_after_the_sweep_read_it_is_not_the_sweeps() {
    const X: ChunkId = 1;
    const Y: ChunkId = 2;
    const Z: ChunkId = 3;
    let rig = Rig::new().await;
    rig.write_fragments(X).await;
    rig.lease(X, EXPIRY).await;
    rig.lease(Y, EXPIRY + 1).await;
    rig.lease(Z, EXPIRY + 1).await;
    rig.hold_reclaims().await;

    let revoked = Mutex::new(None);
    let mut meta = SweepMeta::over(&rig);
    meta.others = Mutex::new(Some(Box::pin(async {
        let entry = rig.revoke_under_hold(X).await;
        *revoked.lock().unwrap() = Some(entry);
        let renewed = metadata::renew_pending(&rig.meta, &[Y], EXPIRY, &lease_until(RENEWED)).await;
        assert_eq!(renewed.unwrap(), CommitOutcome::Committed);
    })));
    let swept = sweep_expired_leases(&meta, EXPIRY + 1).await.unwrap();
    drop(meta);

    let revoked = revoked.into_inner().unwrap();
    assert!(revoked.is_some(), "the others acted in the gap");
    assert_eq!(swept, [Z]);
    assert_eq!(rig.entry(Z).await, None);
    assert_eq!(rig.entry(X).await, revoked);
    let renewed = metadata::encode(&lease_until(RENEWED));
    assert_eq!(rig.entry(Y).await, Some(renewed));

    rig.assert_gc_finishes(X, EXPIRY + 1).await;
}

/// Leases for a sweep that needs several commits: one more than a batch's operations.
async fn lease_more_than_a_batch(rig: &Rig) -> BTreeSet<ChunkId> {
    let chunks = set(1..=ChunkId::from(MAX_BATCH_OPS) + 1);
    for &chunk in &chunks {
        rig.lease(chunk, EXPIRY).await;
    }
    chunks
}

/// **(e)** Every expired lease is swept however many there are, and no commit passes the operation
/// bound.
#[tokio::test]
async fn a_large_sweep_is_whole_and_its_commits_are_bounded() {
    let rig = Rig::new().await;
    let chunks = lease_more_than_a_batch(&rig).await;

    let meta = SweepMeta::over(&rig);
    let swept = sweep_expired_leases(&meta, EXPIRY).await.unwrap();
    assert_eq!(swept.len(), chunks.len(), "each is reported once");
    assert_eq!(set(swept), chunks);
    assert_eq!(rig.entries().await, 0);
    for batch in meta.commits.lock().unwrap().iter() {
        let operations = batch.preconditions.len() + batch.puts.len() + batch.deletes.len();
        assert!(
            operations <= MAX_BATCH_OPS as usize,
            "one commit carries {operations} operations"
        );
    }
}

/// A store fault ends the sweep with the store's error. What its earlier commits deleted stays
/// deleted, and the next sweep takes exactly the rest.
#[tokio::test]
async fn a_store_fault_ends_the_sweep_and_undoes_nothing() {
    let rig = Rig::new().await;
    let chunks = lease_more_than_a_batch(&rig).await;

    let mut meta = SweepMeta::over(&rig);
    meta.fails = Some(2);
    let fault = sweep_expired_leases(&meta, EXPIRY).await.unwrap_err();
    assert_eq!(fault.to_string(), "simulated store fault");
    let commits = meta.commits.lock().unwrap().len();
    assert_eq!(commits, 2, "nothing is sent after the fault");
    let left = rig.entries().await;
    assert!(0 < left && left < chunks.len(), "{left} entries are left");

    let swept = sweep_expired_leases(&rig.meta, EXPIRY).await.unwrap();
    assert_eq!(swept.len(), left);
    assert_eq!(rig.entries().await, 0);
}

/// A key no writer spells names no chunk's lease, whatever its value says: expired, live or
/// revoked. The sweep leaves such an entry in place and reports it, and still sweeps the lease of
/// the chunk the key could be mistaken for. GC skips and names such a key too.
#[tokio::test]
async fn an_entry_under_a_key_no_writer_spells_is_reported_and_left() {
    const CHUNK: ChunkId = 7;
    for key in [&b"pending:07"[..], b"pending:+7", b"pending:seven"] {
        for expiry in [EXPIRY, EXPIRY + 1, 0] {
            let leg = format!("{} until {expiry}", key.escape_ascii());
            let rig = Rig::new().await;
            let value = metadata::encode(&lease_until(expiry));
            rig.commit(WriteBatch::new().put(key.to_vec(), value.clone()))
                .await;
            for beside in [&[][..], &[CHUNK]] {
                for &chunk in beside {
                    rig.lease(chunk, EXPIRY).await;
                }
                let fault = sweep_expired_leases(&rig.meta, EXPIRY)
                    .await
                    .expect_err(&leg);
                let Some(WriteError::UnreadablePendingEntries { reclaimed, skipped }) =
                    fault.downcast_ref()
                else {
                    panic!("{leg}: {fault}");
                };
                assert_eq!(reclaimed, beside, "{leg}");
                assert_eq!(rig.entry(CHUNK).await, None, "{leg}");
                let skipped: Vec<&[u8]> = skipped.iter().map(|(key, _)| &key[..]).collect();
                assert_eq!(skipped, [key], "{leg}");
                let left = rig.meta.get(key).await.unwrap();
                assert_eq!(left.as_ref(), Some(&value), "{leg}");
            }
        }
    }
}
