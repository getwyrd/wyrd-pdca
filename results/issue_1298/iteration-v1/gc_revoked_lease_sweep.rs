//! Issue #1298: the core lease sweep (`write::sweep_expired_leases`) against a `pending:` entry the
//! custodian GC has revoked.
//!
//! GC revokes an expired lease before it deletes any of the chunk's bytes, and keeps the entry until
//! the last fragment is gone, because the entry is then all that names what is left. Every leg
//! drives the production [`reconcile_step`] and the production sweep over one in-memory metadata
//! store and fleet. The rule: **the sweep deletes an entry only while it still holds the exact
//! expired, unrevoked value the sweep read.**
//!
//! * **(a)**–**(c)** a revoked entry survives sweeps that delete the ordinary expired leases beside
//!   it, and GC then reclaims the whole chunk under it, entry last;
//! * **(d)** an entry GC revokes, or a writer renews, between the sweep's read and its commit is
//!   left as it now is, at no cost to the other expired leases of the call;
//! * **(e)** the sweep's commits are bounded, and what one of them deleted outlives a fault in the
//!   next.
//!
//! A pass revokes without reclaiming while any `retire:bytes:` obligation is present: [`HOLD`].

#![forbid(unsafe_code)]

use std::collections::{BTreeMap, BTreeSet};
use std::future::Future;
use std::pin::Pin;
use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use bytes::Bytes;
use wyrd_coordination_mem::MemCoordination;
use wyrd_core::metadata::{self, PendingEntry};
use wyrd_core::multipart::MAX_BATCH_OPS;
use wyrd_core::write::sweep_expired_leases;
use wyrd_custodian::{reconcile_step, Custodian, ExpiredPendingPolicy, FencedZone, GcContext};
use wyrd_traits::{
    BoxError, ChunkId, ChunkStore, CommitOutcome, DServerId, FragmentId, Health, MetadataStore,
    Result, ScanPage, WriteBatch,
};

/// The instant every GC pass runs at.
const PASS_NOW: u64 = 100;
const MUCH_LATER: u64 = 1_000_000;
/// The obligation that keeps a pass from reclaiming on an expired lease.
const HOLD: &[u8] = b"retire:bytes:held";
/// Fragment `i` of a chunk is on D server `i`.
const FRAGMENTS: u16 = 3;

// ---- the stores ----

/// What was deleted, in order: fragments and metadata keys alike.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Deleted {
    Fragment(ChunkId),
    Key(Vec<u8>),
}

type Log = Arc<Mutex<Vec<Deleted>>>;

#[derive(Default)]
struct Mem {
    kv: Mutex<BTreeMap<Vec<u8>, Bytes>>,
    log: Log,
}

#[async_trait]
impl MetadataStore for Mem {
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
            if kv.remove(&key).is_some() {
                self.log.lock().unwrap().push(Deleted::Key(key));
            }
        }
        kv.extend(batch.puts);
        Ok(CommitOutcome::Committed)
    }
}

/// One D server's fragments.
struct Disk {
    frags: Mutex<BTreeMap<(ChunkId, u16), Bytes>>,
    log: Log,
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
        Ok(frags
            .keys()
            .map(|&(chunk, index)| FragmentId { chunk, index })
            .collect())
    }

    async fn delete_fragment(&self, id: FragmentId) -> Result<()> {
        let held = self.frags.lock().unwrap().remove(&(id.chunk, id.index));
        if held.is_some() {
            self.log.lock().unwrap().push(Deleted::Fragment(id.chunk));
        }
        Ok(())
    }

    async fn health(&self) -> Result<Health> {
        Ok(Health::Healthy)
    }
}

/// What others do while the sweep is between its read and its commit.
type Act<'a> = Pin<Box<dyn Future<Output = ()> + Send + 'a>>;

/// The sweep's handle on the store: every call forwarded, `in_the_gap` run once, straight after the
/// first read of `pending:` was taken, every commit recorded, and the `fault_on`th one (from 1)
/// failed without landing.
struct SweepMeta<'a> {
    live: &'a Mem,
    in_the_gap: Mutex<Option<Act<'a>>>,
    fault_on: Option<usize>,
    commits: Mutex<Vec<WriteBatch>>,
}

impl<'a> SweepMeta<'a> {
    fn new(live: &'a Mem) -> Self {
        Self {
            live,
            in_the_gap: Mutex::new(None),
            fault_on: None,
            commits: Mutex::default(),
        }
    }

    async fn leases_read(&self, prefix: &[u8]) {
        if prefix.starts_with(b"pending:") {
            let act = self.in_the_gap.lock().unwrap().take();
            if let Some(act) = act {
                act.await;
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
        let read = self.live.scan(prefix).await;
        self.leases_read(prefix).await;
        read
    }

    async fn scan_page(
        &self,
        prefix: &[u8],
        after: Option<&[u8]>,
        limit: usize,
    ) -> Result<ScanPage> {
        let read = self.live.scan_page(prefix, after, limit).await;
        self.leases_read(prefix).await;
        read
    }

    async fn commit(&self, batch: WriteBatch) -> Result<CommitOutcome> {
        let nth = {
            let mut commits = self.commits.lock().unwrap();
            commits.push(batch.clone());
            commits.len()
        };
        if self.fault_on == Some(nth) {
            return Err(BoxError::from("simulated store fault on a commit"));
        }
        self.live.commit(batch).await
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

/// One metadata store and fleet, and the elected custodian whose passes run over them.
struct Rig {
    meta: Mem,
    disks: Vec<Disk>,
    log: Log,
    zone: FencedZone,
    custodian: Custodian,
    _coord: MemCoordination,
}

impl Rig {
    /// A store in which [`HOLD`] is owed.
    async fn held() -> Self {
        let coord = MemCoordination::new();
        let custodian = Custodian::elect(&coord, "zone-gc").await.unwrap();
        let mut zone = FencedZone::new();
        zone.install(custodian.leadership());
        let log = Log::default();
        let rig = Self {
            meta: Mem {
                log: Arc::clone(&log),
                ..Mem::default()
            },
            disks: (0..FRAGMENTS)
                .map(|_| Disk {
                    frags: Mutex::default(),
                    log: Arc::clone(&log),
                })
                .collect(),
            log,
            zone,
            custodian,
            _coord: coord,
        };
        rig.commit(WriteBatch::new().put(HOLD.to_vec(), Bytes::from_static(b"held")))
            .await;
        rig
    }

    async fn commit(&self, batch: WriteBatch) {
        let outcome = self.meta.commit(batch).await.unwrap();
        assert_eq!(outcome, CommitOutcome::Committed);
    }

    async fn release_the_hold(&self) {
        self.commit(WriteBatch::new().delete(HOLD.to_vec())).await;
    }

    async fn lease(&self, chunk: ChunkId, expiry: u64) {
        let put = metadata::put_pending(&self.meta, chunk, &lease_until(expiry)).await;
        assert_eq!(put.unwrap(), CommitOutcome::Committed);
    }

    async fn write(&self, chunk: ChunkId) {
        for (disk, index) in self.disks.iter().zip(0..) {
            let id = FragmentId { chunk, index };
            disk.put_fragment(id, Bytes::from_static(b"bytes"), None)
                .await
                .unwrap();
        }
    }

    fn entry(&self, chunk: ChunkId) -> Option<Bytes> {
        let kv = self.meta.kv.lock().unwrap();
        kv.get(&metadata::pending_key(chunk)).cloned()
    }

    fn on_disk(&self, chunk: ChunkId) -> usize {
        let holds = |disk: &&Disk| {
            let frags = disk.frags.lock().unwrap();
            frags.keys().any(|&(held, _)| held == chunk)
        };
        self.disks.iter().filter(holds).count()
    }

    /// One GC pass at [`PASS_NOW`] that acts on expired leases.
    async fn gc(&self) {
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
        reconcile_step(
            zone,
            custodian,
            Some(&ctx),
            None,
            None,
            None,
            None,
            PASS_NOW,
        )
        .await
        .expect("nothing faults this pass");
    }

    /// One held pass, asserted to revoke `chunk`'s lease and leave its fragments; the entry it
    /// wrote.
    async fn revoke(&self, chunk: ChunkId) -> Bytes {
        let before = self.entry(chunk).expect("the chunk is leased");
        self.gc().await;
        let revoked = self.entry(chunk).expect("a held pass keeps the entry");
        assert_ne!(revoked, before, "the pass did not revoke the lease");
        assert_eq!(self.on_disk(chunk), usize::from(FRAGMENTS));
        revoked
    }

    /// With the hold gone, one pass deletes every fragment of `chunk`, and its entry after them.
    async fn assert_gc_finishes(&self, chunk: ChunkId) {
        self.release_the_hold().await;
        self.log.lock().unwrap().clear();
        self.gc().await;
        assert_eq!(self.on_disk(chunk), 0, "fragments no record names are left");
        assert_eq!(self.entry(chunk), None);
        let mut expected = vec![Deleted::Fragment(chunk); usize::from(FRAGMENTS)];
        expected.push(Deleted::Key(metadata::pending_key(chunk)));
        assert_eq!(*self.log.lock().unwrap(), expected);
    }
}

/// A sweep's answer, its order aside: no chunk is named twice.
fn swept(answer: Result<Vec<ChunkId>>) -> BTreeSet<ChunkId> {
    let chunks = answer.expect("leaving an entry is not a fault");
    let set: BTreeSet<ChunkId> = chunks.iter().copied().collect();
    assert_eq!(set.len(), chunks.len(), "a chunk is reported twice");
    set
}

// ---- the legs ----

/// (a), (b), (c).
#[tokio::test]
async fn a_revoked_entry_outlives_the_sweep_until_gc_has_reclaimed_its_chunk() {
    const REVOKED: ChunkId = 1;
    const AT_NOW: ChunkId = 2;
    const EXPIRY_ONE: ChunkId = 3;
    const LIVE: ChunkId = 4;
    let rig = Rig::held().await;
    rig.write(REVOKED).await;
    rig.lease(REVOKED, PASS_NOW).await;
    let revoked = rig.revoke(REVOKED).await;

    rig.lease(AT_NOW, PASS_NOW).await;
    rig.lease(EXPIRY_ONE, 1).await;
    rig.lease(LIVE, PASS_NOW + 1).await;
    let live = rig.entry(LIVE);

    let first = swept(sweep_expired_leases(&rig.meta, PASS_NOW).await);
    assert_eq!(first, BTreeSet::from([AT_NOW, EXPIRY_ONE]));
    assert_eq!(rig.entry(REVOKED), Some(revoked.clone()));
    assert_eq!((rig.entry(AT_NOW), rig.entry(EXPIRY_ONE)), (None, None));
    assert_eq!(rig.entry(LIVE), live);

    let later = swept(sweep_expired_leases(&rig.meta, MUCH_LATER).await);
    assert_eq!(later, BTreeSet::from([LIVE]));
    assert_eq!(rig.entry(REVOKED), Some(revoked));

    rig.assert_gc_finishes(REVOKED).await;
}

/// (d).
#[tokio::test]
async fn an_entry_that_changes_after_the_sweep_read_it_is_left_as_it_now_is() {
    const X: ChunkId = 1;
    const Y: ChunkId = 2;
    const Z: ChunkId = 3;
    let rig = Rig::held().await;
    rig.write(X).await;
    rig.lease(X, PASS_NOW).await;
    rig.lease(Y, PASS_NOW + 1).await;
    rig.lease(Z, PASS_NOW + 1).await;

    let wrote = Mutex::new(None);
    let meta = SweepMeta::new(&rig.meta);
    *meta.in_the_gap.lock().unwrap() = Some(Box::pin(async {
        let revoked = rig.revoke(X).await;
        let renewal = lease_until(MUCH_LATER);
        let renewed = metadata::renew_pending(&rig.meta, &[Y], PASS_NOW, &renewal).await;
        assert_eq!(renewed.unwrap(), CommitOutcome::Committed);
        *wrote.lock().unwrap() = Some((revoked, rig.entry(Y).expect("just renewed")));
    }));
    let answer = swept(sweep_expired_leases(&meta, PASS_NOW + 1).await);

    let wrote = wrote.lock().unwrap().take();
    let (revoked, renewed) = wrote.expect("the others acted in the gap");
    assert_eq!(answer, BTreeSet::from([Z]));
    assert_eq!(rig.entry(X), Some(revoked));
    assert_eq!(rig.entry(Y), Some(renewed));
    assert_eq!(rig.entry(Z), None);

    rig.assert_gc_finishes(X).await;
}

/// More expired leases than one commit may carry deletes for, even with nothing else in it.
const CROWD: ChunkId = MAX_BATCH_OPS as ChunkId + 1;

/// (e).
#[tokio::test]
async fn a_large_sweep_deletes_every_expired_lease_in_bounded_commits() {
    let rig = Rig::held().await;
    for chunk in 1..=CROWD {
        rig.lease(chunk, PASS_NOW).await;
    }
    let meta = SweepMeta::new(&rig.meta);
    let answer = swept(sweep_expired_leases(&meta, PASS_NOW).await);
    assert_eq!(answer, (1..=CROWD).collect());
    assert!(rig.meta.scan(b"pending:").await.unwrap().is_empty());
    for batch in meta.commits.lock().unwrap().iter() {
        let ops = batch.preconditions.len() + batch.puts.len() + batch.deletes.len();
        assert!(
            ops <= MAX_BATCH_OPS as usize,
            "a commit of {ops} operations"
        );
    }
}

/// (e), with the second commit failed: the call ends with the fault, what the first commit deleted
/// stays deleted, and the next sweep takes the rest.
#[tokio::test]
async fn a_store_fault_ends_the_sweep_and_undoes_none_of_its_earlier_commits() {
    let rig = Rig::held().await;
    for chunk in 1..=CROWD {
        rig.lease(chunk, PASS_NOW).await;
    }
    let mut meta = SweepMeta::new(&rig.meta);
    meta.fault_on = Some(2);
    let answer = sweep_expired_leases(&meta, PASS_NOW).await;
    let fault = answer.expect_err("a store fault is the call's answer");
    assert_eq!(fault.to_string(), "simulated store fault on a commit");

    let commits = meta.commits.into_inner().unwrap();
    assert_eq!(commits.len(), 2, "the sweep went on past the fault");
    let left = (1..=CROWD).filter(|&chunk| rig.entry(chunk).is_some());
    let left: BTreeSet<ChunkId> = left.collect();
    let deleted = commits[0].deletes.len();
    assert!(deleted > 0);
    assert_eq!(left.len() + deleted, CROWD as usize);
    assert_eq!(swept(sweep_expired_leases(&rig.meta, PASS_NOW).await), left);
}
