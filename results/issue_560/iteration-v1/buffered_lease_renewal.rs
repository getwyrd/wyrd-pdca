//! Issue #560: a **buffered** create whose data phase outruns the pending-lease TTL while it is
//! still making steady progress must commit, not lose to its own lapsed leases.
//!
//! The buffered helpers (`write::write_new_object` / `write::write_new_object_placed`) stamp
//! every chunk's pending lease from the caller's clock, write every fragment, then commit with a
//! lease-conditional create evaluated at the commit instant (issue #490). If nothing keeps those
//! leases live in between, any data phase longer than the TTL commits over a lapsed lease and
//! answers `Conflict` however steadily the writer progressed, and a retry fails the same way.
//!
//! The model of a slow backend: the chunk store is wrapped so that every fragment write
//! advances a shared logical clock (an `Arc<AtomicU64>`) by a fixed step once it lands, and the
//! helpers read that clock through their `now_fn`. Under `EcScheme::None` each chunk is exactly
//! one fragment, so one fragment write is one completed chunk — one progress point.
//!
//! BINDING legs (red before #560's fix, green after): progress points `TTL/4` apart (inside the
//! streaming path's `TTL/2` keep-alive guarantee) over eight chunks, so the data phase runs to
//! `2 × TTL`. Both helpers must answer `Committed`, the key must resolve and read back
//! byte-identical, and the pending ledger must be released. Without lease keeping the stamp
//! reads 0 (expiry `TTL`) and the commit reads `2 × TTL`, so both answer `Conflict`.
//!
//! Guard leg (green before and after): progress points a full `TTL` apart are a stall, and a
//! lapsed lease is never revived — the create still answers `Conflict`, publishes nothing, and
//! leaves its pending entries for the sweep.

#![forbid(unsafe_code)]

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;

use async_trait::async_trait;
use bytes::Bytes;
use pollster::block_on;
use wyrd_chunkstore_fs::FsChunkStore;
use wyrd_core::metadata::EcScheme;
use wyrd_core::placement::Topology;
use wyrd_core::{read, write};
use wyrd_metadata_redb::RedbMetadataStore;
use wyrd_traits::{
    ChunkId, ChunkStore, CommitOutcome, FragmentId, Health, MetadataStore, PlacementChunkStore,
    Result,
};

const ROOT: u64 = 0;
/// The pending-lease lifetime the helpers stamp.
const TTL: u64 = 30_000;
/// Bytes per chunk: with [`CHUNKS`] chunks the payload is `CHUNK * CHUNKS` bytes.
const CHUNK: usize = 8;
/// Eight chunks at `TTL/4` per completed chunk is a data phase of `2 × TTL`.
const CHUNKS: usize = 8;
const KEY: &str = "slow";

/// A chunk store over a slow backend: each fragment write advances the shared logical clock by
/// `step` once the inner write has landed, so the clock reads the data phase's elapsed time.
struct SlowChunks {
    inner: FsChunkStore,
    clock: Arc<AtomicU64>,
    step: u64,
}

#[async_trait]
impl ChunkStore for SlowChunks {
    async fn put_fragment(
        &self,
        id: FragmentId,
        fragment: Bytes,
        deadline_millis: Option<u64>,
    ) -> Result<()> {
        let written = self.inner.put_fragment(id, fragment, deadline_millis).await;
        self.clock.fetch_add(self.step, Ordering::SeqCst);
        written
    }

    async fn get_fragment(&self, id: FragmentId) -> Result<Option<Bytes>> {
        self.inner.get_fragment(id).await
    }

    async fn list_fragments(&self) -> Result<Vec<FragmentId>> {
        self.inner.list_fragments().await
    }

    async fn delete_fragment(&self, id: FragmentId) -> Result<()> {
        self.inner.delete_fragment(id).await
    }

    async fn health(&self) -> Result<Health> {
        self.inner.health().await
    }
}

// The default `put_fragment_at` delegates to `put_fragment` above, so every placed write is
// slowed too.
impl PlacementChunkStore for SlowChunks {}

/// A redb metadata store, a slow chunk store over an `FsChunkStore` in a tempdir, and the
/// logical clock its fragment writes advance by `step`.
fn backends(
    step: u64,
) -> (
    RedbMetadataStore,
    SlowChunks,
    Arc<AtomicU64>,
    tempfile::TempDir,
) {
    let dir = tempfile::tempdir().unwrap();
    let clock = Arc::new(AtomicU64::new(0));
    let chunks = SlowChunks {
        inner: FsChunkStore::open(dir.path().join("frags")).unwrap(),
        clock: Arc::clone(&clock),
        step,
    };
    let meta = RedbMetadataStore::in_memory().unwrap();
    (meta, chunks, clock, dir)
}

/// The helpers' `now_fn`: an atomic read of the logical clock (`Fn + Send + Sync`).
fn reader(clock: &Arc<AtomicU64>) -> impl Fn() -> u64 + Send + Sync {
    let clock = Arc::clone(clock);
    move || clock.load(Ordering::SeqCst)
}

/// A fresh chunk-id minter starting just above `base`.
fn ids_from(base: u128) -> impl FnMut() -> ChunkId {
    let mut n = base;
    move || {
        n += 1;
        n
    }
}

fn payload() -> Vec<u8> {
    (0..(CHUNK * CHUNKS) as u32).map(|i| i as u8).collect()
}

/// The post-conditions of a slow create that kept its leases: it committed after a data phase
/// that really ran to `2 × TTL`, the key resolves and reads back byte-identical, and the
/// pending ledger was released.
async fn assert_published(
    outcome: CommitOutcome,
    meta: &RedbMetadataStore,
    chunks: &SlowChunks,
    clock: &AtomicU64,
    data: &[u8],
) {
    assert!(
        clock.load(Ordering::SeqCst) >= 2 * TTL,
        "the fixture must run the data phase past the TTL (clock={}, TTL={TTL})",
        clock.load(Ordering::SeqCst),
    );
    assert_eq!(
        outcome,
        CommitOutcome::Committed,
        "a buffered create making progress every TTL/4 must keep its leases live through a \
         2 x TTL data phase and commit; without lease keeping the stamp reads 0 (expiry TTL) \
         and the commit reads 2 x TTL, so it answers Conflict"
    );
    assert!(
        read::resolve(meta, ROOT, KEY).await.unwrap().is_some(),
        "the committed create must bind the key"
    );
    assert_eq!(
        read::read_path(meta, chunks, ROOT, KEY)
            .await
            .unwrap()
            .as_deref(),
        Some(data),
        "the committed object reads back byte-identical"
    );
    assert!(
        meta.scan(b"pending:").await.unwrap().is_empty(),
        "a winning commit releases every pending entry"
    );
}

/// `write_new_object`: progress points `TTL/4` apart over a `2 × TTL` data phase commit.
#[test]
fn slow_buffered_create_keeps_its_leases_and_commits() {
    block_on(async {
        let (meta, chunks, clock, _dir) = backends(TTL / 4);
        let data = payload();

        let outcome = write::write_new_object(
            &meta,
            &chunks,
            ROOT,
            KEY,
            1,
            &data,
            CHUNK,
            EcScheme::None,
            reader(&clock),
            TTL,
            ids_from(100),
        )
        .await
        .unwrap();

        assert_published(outcome, &meta, &chunks, &clock, &data).await;
    });
}

/// `write_new_object_placed`: the same slow data phase through the failure-domain-placed helper.
#[test]
fn slow_buffered_placed_create_keeps_its_leases_and_commits() {
    block_on(async {
        let (meta, chunks, clock, _dir) = backends(TTL / 4);
        let data = payload();
        // A one-server topology: `EcScheme::None` places a single fragment per chunk.
        let mut topo = Topology::default();
        topo.register(0, "A");

        let outcome = write::write_new_object_placed(
            &meta,
            &chunks,
            ROOT,
            KEY,
            1,
            &data,
            CHUNK,
            EcScheme::None,
            &topo,
            reader(&clock),
            TTL,
            ids_from(200),
        )
        .await
        .unwrap();

        assert_published(outcome, &meta, &chunks, &clock, &data).await;
    });
}

/// The other side of the guarantee: progress points a full `TTL` apart are a stall. The first
/// completed chunk lands exactly at its lease's expiry, so keeping the leases would have to
/// revive a lapsed one, which is never done (issue #490): the create answers `Conflict`,
/// publishes nothing, and leaves its pending entries for the sweep.
#[test]
fn stalled_buffered_create_still_fails_closed() {
    block_on(async {
        let (meta, chunks, clock, _dir) = backends(TTL);
        let data = payload();

        let outcome = write::write_new_object(
            &meta,
            &chunks,
            ROOT,
            KEY,
            1,
            &data,
            CHUNK,
            EcScheme::None,
            reader(&clock),
            TTL,
            ids_from(300),
        )
        .await
        .unwrap();

        assert_eq!(
            outcome,
            CommitOutcome::Conflict,
            "a writer stalled a full TTL between progress points must lose its leases and \
             fail closed"
        );
        assert_eq!(
            read::resolve(&meta, ROOT, KEY).await.unwrap(),
            None,
            "the refused create must publish nothing under the key"
        );
        assert!(
            !meta.scan(b"pending:").await.unwrap().is_empty(),
            "a refused create leaves its pending entries for the sweep"
        );
    });
}
