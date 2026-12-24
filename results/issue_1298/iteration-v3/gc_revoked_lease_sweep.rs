//! Issue #1298: the lease sweep (`write::sweep_expired_leases`) against `pending:` entries that GC
//! has revoked, or that change while the sweep runs.
//!
//! Before GC deletes a byte of an expired chunk it revokes the chunk's lease, and it keeps the
//! revoked entry until the last fragment is gone (#557). Until then the entry may be the only record
//! naming what is left. The rule: **a sweep deletes an entry only while it still holds the exact
//! expired, unrevoked value the sweep read.**
//!
//! Every leg drives the production [`reconcile_step`] and [`sweep_expired_leases`] over one redb
//! metadata store and a fleet of in-memory D servers. A row under `retire:bytes:` makes a GC pass
//! revoke without reclaiming: while one is present, GC reclaims nothing on an expired lease.
//!
//! * **(a)**–**(c)** a revoked entry outlives every sweep, GC then reclaims its chunk, and ordinary
//!   leases beside it are swept as they always were;
//! * **(d)** an entry revoked or renewed between the sweep's read and its commit is left alone;
//! * **(e)** a long sweep goes in bounded commits, and a store error in one of them undoes none of
//!   the commits before it;
//! * an entry under a key no writer spells is skipped and reported, whatever it holds.

#![forbid(unsafe_code)]

use std::collections::{BTreeMap, HashMap};
use std::sync::Mutex;

use async_trait::async_trait;
use bytes::Bytes;
use futures_util::future::BoxFuture;
use wyrd_coordination_mem::MemCoordination;
use wyrd_core::metadata::{self, PendingEntry};
use wyrd_core::multipart::{RecordError, MAX_BATCH_OPS};
use wyrd_core::write::{sweep_expired_leases, WriteError};
use wyrd_custodian::{
    reconcile_step, Custodian, ExpiredPendingPolicy, FencedZone, GcContext, Reconciled,
};
use wyrd_metadata_redb::RedbMetadataStore;
use wyrd_traits::{
    BoxError, ChunkId, ChunkStore, CommitOutcome, DServerId, FragmentId, Health, MetadataStore,
    Result, ScanPage, WriteBatch,
};

const LEASES: &[u8] = b"pending:";
/// The row that holds GC's expired-lease reclaim. GC asks only whether one is present.
const HOLD: &[u8] = b"retire:bytes:held";

/// When the first lease of each leg expires, and the instant of its first GC pass.
const EXPIRY: u64 = 100;
/// Far past every expiry a leg starts with.
const MUCH_LATER: u64 = 1_000_000;
/// The expiry GC gives a lease it revokes, as the ledger stores it.
const REVOKED: u64 = 0;

/// Each chunk written here has one fragment on every D server.
const FRAGMENTS: u16 = 3;

// ---- the stores ----

/// One D server's fragments.
#[derive(Default)]
struct Disk(Mutex<HashMap<FragmentId, Bytes>>);

#[async_trait]
impl ChunkStore for Disk {
    async fn put_fragment(&self, id: FragmentId, bytes: Bytes, _: Option<u64>) -> Result<()> {
        self.0.lock().unwrap().insert(id, bytes);
        Ok(())
    }

    async fn get_fragment(&self, id: FragmentId) -> Result<Option<Bytes>> {
        Ok(self.0.lock().unwrap().get(&id).cloned())
    }

    async fn list_fragments(&self) -> Result<Vec<FragmentId>> {
        Ok(self.0.lock().unwrap().keys().copied().collect())
    }

    async fn delete_fragment(&self, id: FragmentId) -> Result<()> {
        self.0.lock().unwrap().remove(&id);
        Ok(())
    }

    async fn health(&self) -> Result<Health> {
        Ok(Health::Healthy)
    }
}

/// The sweep's handle on the shared store: every call forwarded, with what a leg adds to it.
struct SweepMeta<'a> {
    live: &'a RedbMetadataStore,
    /// What others do once, straight after the sweep's first read of `pending:` was answered.
    gap: Mutex<Option<BoxFuture<'a, ()>>>,
    /// The commit that fails with a store error and does not land, counted from 1.
    fails: Option<usize>,
    /// The operations each commit carried: its preconditions, puts and deletes together.
    commits: Mutex<Vec<usize>>,
}

impl<'a> SweepMeta<'a> {
    fn over(live: &'a RedbMetadataStore) -> Self {
        Self {
            live,
            gap: Mutex::default(),
            fails: None,
            commits: Mutex::default(),
        }
    }

    async fn answered(&self, prefix: &[u8]) {
        if prefix == LEASES {
            let gap = self.gap.lock().unwrap().take();
            if let Some(others_act) = gap {
                others_act.await;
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
        self.answered(prefix).await;
        read
    }

    async fn scan_page(
        &self,
        prefix: &[u8],
        after: Option<&[u8]>,
        limit: usize,
    ) -> Result<ScanPage> {
        let read = self.live.scan_page(prefix, after, limit).await;
        self.answered(prefix).await;
        read
    }

    async fn commit(&self, batch: WriteBatch) -> Result<CommitOutcome> {
        let sent = {
            let mut commits = self.commits.lock().unwrap();
            commits.push(batch.preconditions.len() + batch.puts.len() + batch.deletes.len());
            commits.len()
        };
        if self.fails == Some(sent) {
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

/// The ids a sweep answered with. It promises no order.
fn sorted(mut chunks: Vec<ChunkId>) -> Vec<ChunkId> {
    chunks.sort_unstable();
    chunks
}

/// One metadata store and a fleet, and the elected custodian whose GC passes run over them.
struct Rig {
    meta: RedbMetadataStore,
    disks: [Disk; FRAGMENTS as usize],
    zone: FencedZone,
    custodian: Custodian,
    _coord: MemCoordination,
}

impl Rig {
    async fn new() -> Self {
        let coord = MemCoordination::new();
        let custodian = Custodian::elect(&coord, "zone-sweep").await.unwrap();
        let mut zone = FencedZone::new();
        zone.install(custodian.leadership());
        Self {
            meta: RedbMetadataStore::in_memory().unwrap(),
            disks: Default::default(),
            zone,
            custodian,
            _coord: coord,
        }
    }

    async fn lease(&self, chunk: ChunkId, expiry: u64) {
        let put = metadata::put_pending(&self.meta, chunk, &lease_until(expiry)).await;
        assert_eq!(put.unwrap(), CommitOutcome::Committed);
    }

    /// What a write that died before its commit leaves: the chunk's fragments, and its lease.
    async fn crashed_write(&self, chunk: ChunkId, expiry: u64) {
        for (disk, index) in self.disks.iter().zip(0..) {
            let bytes = Bytes::from_static(b"bytes");
            disk.put_fragment(FragmentId { chunk, index }, bytes, None)
                .await
                .unwrap();
        }
        self.lease(chunk, expiry).await;
    }

    async fn commit(&self, batch: WriteBatch) {
        let outcome = self.meta.commit(batch).await.unwrap();
        assert_eq!(outcome, CommitOutcome::Committed);
    }

    /// From here on a GC pass revokes expired leases and reclaims nothing on them.
    async fn hold(&self) {
        self.commit(WriteBatch::new().put(HOLD.to_vec(), "owed"))
            .await;
    }

    async fn end_hold(&self) {
        self.commit(WriteBatch::new().delete(HOLD.to_vec())).await;
    }

    async fn entry(&self, chunk: ChunkId) -> Option<Bytes> {
        self.meta.get(&metadata::pending_key(chunk)).await.unwrap()
    }

    /// The whole of the `pending:` ledger.
    async fn ledger(&self) -> BTreeMap<Vec<u8>, Bytes> {
        self.meta.scan(LEASES).await.unwrap().into_iter().collect()
    }

    /// How many fragments of `chunk` are on disk.
    fn on_disk(&self, chunk: ChunkId) -> usize {
        let held = |disk: &Disk| {
            let frags = disk.0.lock().unwrap();
            frags.keys().filter(|frag| frag.chunk == chunk).count()
        };
        self.disks.iter().map(held).sum()
    }

    /// One GC pass at `now`, reclaiming on expired leases.
    async fn gc(&self, now: u64) -> Reconciled {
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
        reconcile_step(
            &self.zone,
            &self.custodian,
            Some(&ctx),
            None,
            None,
            None,
            None,
            now,
        )
        .await
        .expect("nothing faults this pass")
    }

    /// A held GC pass at `now`, which must revoke the lease of `chunk` and keep its fragments.
    /// Returns the entry it wrote.
    async fn held_gc_revokes(&self, chunk: ChunkId, now: u64) -> Bytes {
        let before = self.entry(chunk).await.expect("the chunk is leased");
        assert_eq!(self.gc(now).await, Reconciled::Partial, "the pass is held");
        let revoked = self
            .entry(chunk)
            .await
            .expect("a held pass keeps the entry");
        assert_ne!(revoked, before, "the pass did not revoke the lease");
        let read = metadata::decode_pending_entry(&revoked).unwrap();
        assert_eq!(read, lease_until(REVOKED));
        assert_eq!(self.on_disk(chunk), usize::from(FRAGMENTS));
        revoked
    }

    /// With the hold ended, one GC pass at `now` finishes the revoked `chunk`: no fragment of it is
    /// left on disk, and then no entry.
    async fn next_gc_reclaims(&self, chunk: ChunkId, now: u64) {
        self.end_hold().await;
        assert_eq!(self.gc(now).await, Reconciled::Changed);
        assert_eq!(
            self.on_disk(chunk),
            0,
            "fragments of the revoked chunk are left on disk for good"
        );
        assert_eq!(self.entry(chunk).await, None);
    }
}

// ---- (a), (b), (c): a revoked entry, and ordinary leases beside it ----

#[tokio::test]
async fn a_revoked_entry_outlives_every_sweep_until_gc_has_reclaimed_its_chunk() {
    const GARBAGE: ChunkId = 1;
    const AT_ONE: ChunkId = 2;
    const AT_NOW: ChunkId = 3;
    const PAST_NOW: ChunkId = 4;

    let rig = Rig::new().await;
    rig.crashed_write(GARBAGE, EXPIRY).await;
    rig.hold().await;
    let revoked = rig.held_gc_revokes(GARBAGE, EXPIRY).await;

    // (a) at the pass's own instant, with (c) ordinary leases written since.
    rig.lease(AT_ONE, 1).await;
    rig.lease(AT_NOW, EXPIRY).await;
    rig.lease(PAST_NOW, EXPIRY + 1).await;
    let live = rig.entry(PAST_NOW).await;
    let swept = sweep_expired_leases(&rig.meta, EXPIRY).await;
    let swept = swept.expect("a revoked entry is no fault");
    assert_eq!(sorted(swept), [AT_ONE, AT_NOW]);
    assert_eq!(rig.entry(GARBAGE).await.as_ref(), Some(&revoked));
    assert_eq!(rig.entry(AT_ONE).await, None);
    assert_eq!(rig.entry(AT_NOW).await, None);
    assert_eq!(rig.entry(PAST_NOW).await, live);

    // (a) again, much later: by then the last ordinary lease has expired too.
    let swept = sweep_expired_leases(&rig.meta, MUCH_LATER).await;
    let swept = swept.expect("a revoked entry is no fault");
    assert_eq!(swept, [PAST_NOW]);
    assert_eq!(rig.entry(GARBAGE).await, Some(revoked));

    // (b) the entry still names the chunk, so GC finishes it.
    rig.next_gc_reclaims(GARBAGE, MUCH_LATER).await;
}

// ---- (d): entries that change between the sweep's read and its commit ----

#[tokio::test]
async fn an_entry_that_changes_after_the_sweep_read_it_is_left_as_it_now_is() {
    const REVOKED_IN_GAP: ChunkId = 1;
    const RENEWED_IN_GAP: ChunkId = 2;
    const UNTOUCHED: ChunkId = 3;
    // All three are expired to the sweep. To the pass and the writer, whose clocks read EXPIRY,
    // only the first is.
    const SWEEP_NOW: u64 = EXPIRY + 1;

    let rig = Rig::new().await;
    rig.crashed_write(REVOKED_IN_GAP, EXPIRY).await;
    rig.lease(RENEWED_IN_GAP, SWEEP_NOW).await;
    rig.lease(UNTOUCHED, SWEEP_NOW).await;
    rig.hold().await;

    let written = Mutex::new(None);
    let mut meta = SweepMeta::over(&rig.meta);
    meta.gap = Mutex::new(Some(Box::pin(async {
        let revoked = rig.held_gc_revokes(REVOKED_IN_GAP, EXPIRY).await;
        let (leased, until) = ([RENEWED_IN_GAP], lease_until(MUCH_LATER));
        let renewal = metadata::renew_pending(&rig.meta, &leased, EXPIRY, &until).await;
        assert_eq!(renewal.unwrap(), CommitOutcome::Committed);
        let renewed = rig.entry(RENEWED_IN_GAP).await.unwrap();
        *written.lock().unwrap() = Some((revoked, renewed));
    })));
    let swept = sweep_expired_leases(&meta, SWEEP_NOW).await;

    let written = written.lock().unwrap().take();
    let (revoked, renewed) = written.expect("the sweep read the ledger, and the others then acted");
    let swept = swept.expect("an entry that changed is no fault");
    assert_eq!(swept, [UNTOUCHED]);
    assert_eq!(rig.entry(UNTOUCHED).await, None);
    assert_eq!(rig.entry(REVOKED_IN_GAP).await, Some(revoked));
    assert_eq!(rig.entry(RENEWED_IN_GAP).await, Some(renewed));

    rig.next_gc_reclaims(REVOKED_IN_GAP, SWEEP_NOW).await;
}

// ---- (e): bounded commits ----

/// Write one more lease than a commit may carry operations, all expired at [`EXPIRY`].
async fn a_long_ledger(rig: &Rig) -> Vec<ChunkId> {
    let chunks: Vec<ChunkId> = (1..=ChunkId::from(MAX_BATCH_OPS) + 1).collect();
    let lease = metadata::encode(&lease_until(EXPIRY));
    let batch = chunks.iter().fold(WriteBatch::new(), |batch, &chunk| {
        batch.put(metadata::pending_key(chunk), lease.clone())
    });
    rig.commit(batch).await;
    chunks
}

#[tokio::test]
async fn a_long_sweep_deletes_and_reports_every_lease_in_bounded_commits() {
    let rig = Rig::new().await;
    let chunks = a_long_ledger(&rig).await;

    let meta = SweepMeta::over(&rig.meta);
    let swept = sweep_expired_leases(&meta, EXPIRY).await.unwrap();

    assert_eq!(sorted(swept), chunks);
    assert_eq!(rig.ledger().await, BTreeMap::new());
    let commits = meta.commits.lock().unwrap().clone();
    assert!(
        commits.iter().all(|&ops| ops <= MAX_BATCH_OPS as usize),
        "a commit carried more than {MAX_BATCH_OPS} operations: {commits:?}"
    );
}

#[tokio::test]
async fn a_store_error_ends_the_sweep_and_undoes_none_of_its_earlier_commits() {
    let rig = Rig::new().await;
    let chunks = a_long_ledger(&rig).await;

    let mut meta = SweepMeta::over(&rig.meta);
    meta.fails = Some(2);
    let fault = sweep_expired_leases(&meta, EXPIRY)
        .await
        .expect_err("the sweep's second commit failed");

    assert_eq!(fault.to_string(), "simulated store fault on a commit");
    let commits = meta.commits.lock().unwrap().len();
    assert_eq!(commits, 2, "the sweep went on after the store failed");
    let left = rig.ledger().await.len();
    assert!(
        (1..chunks.len()).contains(&left),
        "of {} leases the first commit deleted some and the second none, and {left} are left",
        chunks.len()
    );
}

// ---- keys no writer spells ----

/// Each of these keys parses to chunk 7 or 8, whose own keys are `pending:7` and `pending:8`, or to
/// no chunk at all. So the sweep acts on none of them, whatever they hold, and names each.
#[tokio::test]
async fn an_entry_under_a_key_no_writer_spells_is_skipped_and_reported() {
    const OWN_ENTRY: ChunkId = 7;
    const EXPIRED: ChunkId = 9;

    let rig = Rig::new().await;
    let misspelled = [
        ("pending:+8", EXPIRY),
        ("pending:007", REVOKED),
        ("pending:07", EXPIRY),
        ("pending:08", MUCH_LATER),
        ("pending:none", EXPIRY),
    ]
    .map(|(key, expiry)| {
        let value = metadata::encode(&lease_until(expiry));
        (key.as_bytes().to_vec(), value)
    });
    let rows = misspelled.iter().cloned();
    rig.commit(rows.fold(WriteBatch::new(), |batch, (key, value)| {
        batch.put(key, value)
    }))
    .await;
    rig.lease(OWN_ENTRY, MUCH_LATER).await;
    let left = rig.ledger().await;
    rig.lease(EXPIRED, EXPIRY).await;

    // The second sweep finds nothing to delete, and still leaves and names every one.
    for expected in [vec![EXPIRED], vec![]] {
        let fault = sweep_expired_leases(&rig.meta, EXPIRY)
            .await
            .expect_err("a sweep that skipped entries reports them");
        let Some(WriteError::UnreadablePendingEntries { reclaimed, skipped }) =
            fault.downcast_ref::<WriteError>()
        else {
            panic!("the sweep failed instead of skipping: {fault}");
        };
        assert_eq!(reclaimed, &expected);
        let mut named: Vec<Vec<u8>> = Vec::new();
        for (key, reason) in skipped {
            let malformed = matches!(reason, RecordError::MalformedKey { .. });
            assert!(malformed, "{}: {reason}", key.escape_ascii());
            named.push(key.clone());
        }
        named.sort();
        assert_eq!(named, misspelled.clone().map(|(key, _)| key));
        assert_eq!(rig.ledger().await, left);
    }
}
