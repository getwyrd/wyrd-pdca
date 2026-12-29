//! A part request with `max_part_chunks = 0` allows no chunk, so no staging can honour it: both
//! entry points of `wyrd_core::multipart::stage` refuse it, naming the field, before they read the
//! store, commit, write a fragment or poll the body (#974). It used to reserve a slot and answer a
//! staged part of no chunks. A bound of 1 is the smallest valid one.
//!
//! Everything a call touches is counted. The bound-of-1 cases are the counters' own check: there
//! every one of them moves.

#![forbid(unsafe_code)]

use std::future::Future;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::task::Poll;

use async_trait::async_trait;
use bytes::Bytes;
use futures_util::stream;
use pollster::block_on;
use wyrd_core::metadata::{bucket_key, decode, EcScheme, SegmentNonce};
use wyrd_core::multipart::create::{create_session, CreateRequest, CreateRuntime};
use wyrd_core::multipart::stage::{
    reserve_slot, stage_part, StageClock, StageError, StageOutcome, StageRequest, StageRuntime,
    Stop,
};
use wyrd_core::multipart::{
    AttemptId, Budget, CreateOutcome, PartNumber, ReserveOutcome, UploadId, MAX_INFLIGHT_PARTS,
};
use wyrd_core::placement::Topology;
use wyrd_metadata_redb::RedbMetadataStore;
use wyrd_traits::{
    ChunkId, ChunkStore, CommitOutcome, FragmentId, Health, MetadataStore, PlacementChunkStore,
    Result, ScanPage, WriteBatch,
};

const T0: u64 = 1_000_000;
/// Bytes per chunk, and the length of the body: one full chunk.
const CHUNK: usize = 64;

fn upload_id() -> UploadId {
    UploadId::new(format!("{:032x}", 1)).unwrap()
}

/// The caller's runtime: one upload identity, one chunk id, a clock that stands still and a timer
/// that never fires.
struct Runtime;

impl CreateRuntime for Runtime {
    fn mint(&mut self) -> (UploadId, SegmentNonce) {
        let nonce = SegmentNonce::new(format!("{:032x}", 2)).unwrap();
        (upload_id(), nonce)
    }

    fn jitter(&mut self) -> u64 {
        0
    }

    fn wait(&mut self, _millis: u64) -> impl Future<Output = ()> + Send {
        std::future::ready(())
    }
}

impl StageClock for Runtime {
    fn now_millis(&self) -> u64 {
        T0
    }
}

impl StageRuntime for Runtime {
    fn next_chunk_id(&mut self) -> ChunkId {
        1
    }

    fn wait(&self, _millis: u64) -> impl Future<Output = ()> + Send {
        std::future::pending()
    }
}

/// In-memory redb, counting every read and every commit.
struct Store {
    redb: RedbMetadataStore,
    reads: AtomicUsize,
    commits: AtomicUsize,
}

impl Store {
    fn read(&self) -> &RedbMetadataStore {
        self.reads.fetch_add(1, Ordering::SeqCst);
        &self.redb
    }
}

#[async_trait]
impl MetadataStore for Store {
    async fn get(&self, key: &[u8]) -> Result<Option<Bytes>> {
        self.read().get(key).await
    }

    async fn get_many(&self, keys: &[&[u8]]) -> Result<Vec<Option<Bytes>>> {
        self.read().get_many(keys).await
    }

    async fn scan(&self, prefix: &[u8]) -> Result<Vec<(Vec<u8>, Bytes)>> {
        self.read().scan(prefix).await
    }

    async fn scan_page(
        &self,
        prefix: &[u8],
        after: Option<&[u8]>,
        limit: usize,
    ) -> Result<ScanPage> {
        self.read().scan_page(prefix, after, limit).await
    }

    async fn commit(&self, batch: WriteBatch) -> Result<CommitOutcome> {
        self.commits.fetch_add(1, Ordering::SeqCst);
        self.redb.commit(batch).await
    }
}

/// D servers that accept every fragment, counting them.
struct Fleet {
    puts: AtomicUsize,
}

#[async_trait]
impl ChunkStore for Fleet {
    async fn put_fragment(&self, _: FragmentId, _: Bytes, _: Option<u64>) -> Result<()> {
        Err("a staged write must address a D server".into())
    }

    async fn get_fragment(&self, _: FragmentId) -> Result<Option<Bytes>> {
        Ok(None)
    }

    async fn list_fragments(&self) -> Result<Vec<FragmentId>> {
        Ok(Vec::new())
    }

    async fn delete_fragment(&self, _: FragmentId) -> Result<()> {
        Ok(())
    }

    async fn health(&self) -> Result<Health> {
        Ok(Health::Healthy)
    }
}

#[async_trait]
impl PlacementChunkStore for Fleet {
    async fn put_fragment_at(&self, _: u64, _: FragmentId, _: Bytes, _: Option<u64>) -> Result<()> {
        self.puts.fetch_add(1, Ordering::SeqCst);
        Ok(())
    }
}

/// What the calls on one [`Rig`] have touched.
#[derive(Debug, PartialEq, Eq)]
struct Touched {
    reads: usize,
    commits: usize,
    puts: usize,
    body_polls: usize,
}

const NOTHING: Touched = Touched {
    reads: 0,
    commits: 0,
    puts: 0,
    body_polls: 0,
};

/// One open upload, and counters that start once it exists.
struct Rig {
    store: Store,
    fleet: Fleet,
    body_polls: AtomicUsize,
}

impl Rig {
    fn new() -> Self {
        let redb = RedbMetadataStore::in_memory().unwrap();
        let bucket = br#"{"name":"photos","created_at_millis":1}"#;
        let marker = WriteBatch::new().put(bucket_key("photos"), Bytes::from_static(bucket));
        assert_eq!(
            block_on(redb.commit(marker)).unwrap(),
            CommitOutcome::Committed
        );
        let profile: Budget = decode(
            br#"{"w_ref":16,"max_part_chunks":1,"max_parts_per_session":1,"max_inflight_parts":1,"max_staged_chunks":1}"#,
        )
        .unwrap();
        let create = CreateRequest {
            bucket: "photos",
            parent: 0,
            object: "photos/object",
            content_type: None,
            created_at_millis: T0,
            clock_source: "wall",
        };
        let created = block_on(create_session(&redb, &profile, &create, &mut Runtime)).unwrap();
        assert!(matches!(created, CreateOutcome::Created { upload_id: id } if id == upload_id()));
        Self {
            store: Store {
                redb,
                reads: AtomicUsize::new(0),
                commits: AtomicUsize::new(0),
            },
            fleet: Fleet {
                puts: AtomicUsize::new(0),
            },
            body_polls: AtomicUsize::new(0),
        }
    }

    fn touched(&self) -> Touched {
        Touched {
            reads: self.store.reads.load(Ordering::SeqCst),
            commits: self.store.commits.load(Ordering::SeqCst),
            puts: self.fleet.puts.load(Ordering::SeqCst),
            body_polls: self.body_polls.load(Ordering::SeqCst),
        }
    }

    /// `stage_part` for a body of one chunk, under a bound of `max_part_chunks`.
    fn stage(&self, max_part_chunks: u32) -> std::result::Result<StageOutcome, Box<StageError>> {
        let mut pieces = [Bytes::from_static(&[7; CHUNK])].into_iter();
        let body = stream::poll_fn(|_| {
            self.body_polls.fetch_add(1, Ordering::SeqCst);
            Poll::Ready(pieces.next().map(Ok))
        });
        with_request(max_part_chunks, |request| {
            block_on(stage_part(
                &self.store,
                &self.fleet,
                &mut Runtime,
                request,
                body,
            ))
            .map_err(Box::new)
        })
    }

    /// `reserve_slot`, under a bound of `max_part_chunks`.
    fn reserve(
        &self,
        max_part_chunks: u32,
    ) -> std::result::Result<ReserveOutcome, Box<StageError>> {
        with_request(max_part_chunks, |request| {
            block_on(reserve_slot(&self.store, request, T0)).map_err(Box::new)
        })
    }
}

/// `run` on a request that is valid in every field but, perhaps, `max_part_chunks`.
fn with_request<T>(max_part_chunks: u32, run: impl FnOnce(&StageRequest<'_>) -> T) -> T {
    let mut topology = Topology::default();
    topology.register(0, "d0".to_owned());
    run(&StageRequest {
        upload_id: &upload_id(),
        part_number: PartNumber::new(1).unwrap(),
        attempt_id: &AttemptId::new(format!("{:032x}", 3)).unwrap(),
        max_inflight_parts: MAX_INFLIGHT_PARTS,
        lease_ttl_millis: 10_000,
        chunk_size: CHUNK,
        scheme: EcScheme::None,
        topology: &topology,
        write_window_millis: 3_000,
        max_part_chunks,
        body_idle_millis: 5_000,
    })
}

/// `outcome` is the refusal of a request, and its reason names `max_part_chunks`.
fn assert_refused_by_name<T: std::fmt::Debug>(outcome: std::result::Result<T, Box<StageError>>) {
    match outcome.map_err(|err| *err) {
        Err(StageError::Stopped {
            cause: Stop::InvalidRequest { reason },
            ..
        }) => assert!(reason.contains("max_part_chunks"), "{reason:?}"),
        other => panic!("expected InvalidRequest, got {other:?}"),
    }
}

#[test]
fn stage_part_refuses_a_zero_chunk_bound_touching_nothing() {
    let rig = Rig::new();
    assert_refused_by_name(rig.stage(0));
    assert_eq!(rig.touched(), NOTHING);
}

#[test]
fn reserve_slot_refuses_a_zero_chunk_bound_touching_nothing() {
    let rig = Rig::new();
    assert_refused_by_name(rig.reserve(0));
    assert_eq!(rig.touched(), NOTHING);
}

#[test]
fn a_chunk_bound_of_one_still_stages_one_chunk() {
    let rig = Rig::new();
    let attempt = match rig.stage(1) {
        Ok(StageOutcome::Staged(attempt)) => attempt,
        other => panic!("expected Staged, got {other:?}"),
    };
    assert_eq!(attempt.chunks().len(), 1);
    assert_eq!(attempt.len(), CHUNK as u64);
    assert!(!attempt.chunk_bound_exceeded(), "one chunk is the bound");
    let touched = rig.touched();
    assert!(touched.reads > 0, "{touched:?}");
    assert_eq!(touched.commits, 2, "the reserve and one intent");
    assert_eq!(touched.puts, 1, "the chunk's one fragment");
    assert_eq!(touched.body_polls, 2, "the piece, and the body's end");
}

#[test]
fn a_chunk_bound_of_one_still_reserves_a_slot() {
    let rig = Rig::new();
    let outcome = rig.reserve(1);
    assert!(
        matches!(outcome, Ok(ReserveOutcome::Reserved { .. })),
        "{outcome:?}"
    );
    assert_eq!(rig.touched().commits, 1);
}
