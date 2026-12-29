//! Issue #974 — a part request with `max_part_chunks = 0` can stage no byte of any body, so
//! `StageRequest`'s check refuses it as `Stop::InvalidRequest`, naming the field, before anything
//! is read or written: by `stage_part` and by `reserve_slot` alike. Every store call, fragment
//! write and body poll is logged, so "nothing" here means no read either, not only an unchanged
//! store. A bound of 1, the smallest that can be honoured, still works through both.

#![forbid(unsafe_code)]

use std::future::Future;
use std::sync::{Arc, Mutex};
use std::task::Poll;

use async_trait::async_trait;
use bytes::Bytes;
use futures_util::stream::{self, Stream};
use wyrd_core::metadata::{self, EcScheme, SegmentNonce};
use wyrd_core::multipart::create::{create_session, CreateRequest, CreateRuntime};
use wyrd_core::multipart::stage::{
    reserve_slot, stage_part, StageClock, StageError, StageOutcome, StageRequest, StageRuntime,
    Stop,
};
use wyrd_core::multipart::{AttemptId, CreateOutcome, PartNumber, ReserveOutcome, UploadId};
use wyrd_core::placement::Topology;
use wyrd_metadata_redb::RedbMetadataStore;
use wyrd_traits::{
    ChunkId, ChunkStore, CommitOutcome, DServerId, FragmentId, Health, MetadataStore,
    PlacementChunkStore, Result, ScanPage, WriteBatch,
};

const T0: u64 = 1_000_000;
/// Bytes per chunk, and the length of the body every request here brings.
const CHUNK: usize = 64;

/// Everything a call did outside itself, in order: `get`, `scan`, `commit`, `put`, `body`.
#[derive(Clone, Default)]
struct Log(Arc<Mutex<Vec<&'static str>>>);

impl Log {
    fn push(&self, what: &'static str) {
        self.0.lock().unwrap().push(what);
    }

    fn entries(&self) -> Vec<&'static str> {
        self.0.lock().unwrap().clone()
    }

    fn count(&self, what: &str) -> usize {
        self.entries()
            .iter()
            .filter(|entry| **entry == what)
            .count()
    }
}

/// A real store, every call on it logged.
struct Store {
    inner: RedbMetadataStore,
    log: Log,
}

#[async_trait]
impl MetadataStore for Store {
    async fn get(&self, key: &[u8]) -> Result<Option<Bytes>> {
        self.log.push("get");
        self.inner.get(key).await
    }

    async fn get_many(&self, keys: &[&[u8]]) -> Result<Vec<Option<Bytes>>> {
        self.log.push("get");
        self.inner.get_many(keys).await
    }

    async fn scan(&self, prefix: &[u8]) -> Result<Vec<(Vec<u8>, Bytes)>> {
        self.log.push("scan");
        self.inner.scan(prefix).await
    }

    async fn scan_page(
        &self,
        prefix: &[u8],
        after: Option<&[u8]>,
        limit: usize,
    ) -> Result<ScanPage> {
        self.log.push("scan");
        self.inner.scan_page(prefix, after, limit).await
    }

    async fn commit(&self, batch: WriteBatch) -> Result<CommitOutcome> {
        self.log.push("commit");
        self.inner.commit(batch).await
    }
}

/// D servers that take every fragment, each write logged.
struct Fleet(Log);

#[async_trait]
impl ChunkStore for Fleet {
    async fn put_fragment(&self, _: FragmentId, _: Bytes, _: Option<u64>) -> Result<()> {
        Err("a staged write must address a D server (put_fragment_at)".into())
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
    async fn put_fragment_at(
        &self,
        _: DServerId,
        _: FragmentId,
        _: Bytes,
        _: Option<u64>,
    ) -> Result<()> {
        self.0.push("put");
        Ok(())
    }
}

/// A clock that stands still, a timer that never fires, and one identity to create with.
struct Runtime;

impl CreateRuntime for Runtime {
    fn mint(&mut self) -> (UploadId, SegmentNonce) {
        (
            UploadId::new(format!("{:032x}", 1)).unwrap(),
            SegmentNonce::new(format!("{:032x}", 2)).unwrap(),
        )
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

/// A store with one `Open` upload in it, and what a request for a part of it borrows.
struct Rig {
    store: Store,
    fleet: Fleet,
    log: Log,
    topology: Topology,
    upload: UploadId,
    attempt: AttemptId,
}

impl Rig {
    async fn new() -> Self {
        let inner = RedbMetadataStore::in_memory().unwrap();
        let marker = br#"{"name":"photos","created_at_millis":1}"#.as_slice();
        inner
            .commit(WriteBatch::new().put(metadata::bucket_key("photos"), marker))
            .await
            .unwrap();
        let profile = metadata::decode(
            br#"{"w_ref":16,"max_part_chunks":1,"max_parts_per_session":1,"max_inflight_parts":1,"max_staged_chunks":1}"#,
        )
        .expect("a legal profile");
        let create = CreateRequest {
            bucket: "photos",
            parent: 0,
            object: "photos/object",
            content_type: None,
            created_at_millis: T0,
            clock_source: "wall",
        };
        let created = create_session(&inner, &profile, &create, &mut Runtime)
            .await
            .expect("the create ran");
        let CreateOutcome::Created { upload_id } = created else {
            panic!("expected Created, got {created:?}");
        };
        let mut topology = Topology::default();
        topology.register(0, "d0".to_owned());
        let log = Log::default();
        Self {
            store: Store {
                inner,
                log: log.clone(),
            },
            fleet: Fleet(log.clone()),
            log,
            topology,
            upload: upload_id,
            attempt: AttemptId::new(format!("{:032x}", 3)).unwrap(),
        }
    }

    /// A request that is valid but for `max_part_chunks`, if that is not.
    fn request(&self, max_part_chunks: u32) -> StageRequest<'_> {
        StageRequest {
            upload_id: &self.upload,
            part_number: PartNumber::new(1).unwrap(),
            attempt_id: &self.attempt,
            max_inflight_parts: 1,
            lease_ttl_millis: 10_000,
            chunk_size: CHUNK,
            scheme: EcScheme::None,
            topology: &self.topology,
            write_window_millis: 3_000,
            max_part_chunks,
            body_idle_millis: 1_000_000,
        }
    }

    /// One chunk's worth of body, each poll logged.
    fn body(&self) -> impl Stream<Item = Result<Bytes>> + Unpin {
        let log = self.log.clone();
        let mut piece = Some(Bytes::from(vec![7u8; CHUNK]));
        stream::poll_fn(move |_| {
            log.push("body");
            Poll::Ready(piece.take().map(Ok))
        })
    }

    async fn stage(&self, max_part_chunks: u32) -> std::result::Result<StageOutcome, StageError> {
        let request = self.request(max_part_chunks);
        stage_part(
            &self.store,
            &self.fleet,
            &mut Runtime,
            &request,
            self.body(),
        )
        .await
    }

    /// Every record the store holds.
    async fn records(&self) -> Vec<(Vec<u8>, Bytes)> {
        self.store.inner.scan(b"").await.unwrap()
    }
}

/// `outcome` is the typed refusal of the request, and its reason names the field.
fn assert_refused_for_the_field<T: std::fmt::Debug>(outcome: std::result::Result<T, StageError>) {
    match outcome {
        Err(StageError::Stopped {
            cause: Stop::InvalidRequest { reason },
            ..
        }) => assert!(
            reason.starts_with("max_part_chunks is 0"),
            "the reason names the field: {reason:?}"
        ),
        other => panic!("expected InvalidRequest, got {other:?}"),
    }
}

#[tokio::test]
async fn stage_part_refuses_a_zero_chunk_bound_before_touching_anything() {
    let rig = Rig::new().await;
    let before = rig.records().await;
    let outcome = rig.stage(0).await;
    assert_refused_for_the_field(outcome);
    assert_eq!(
        rig.log.entries(),
        Vec::<&str>::new(),
        "no store read, commit, fragment write or body read"
    );
    assert_eq!(rig.records().await, before, "nothing written");
}

#[tokio::test]
async fn reserve_slot_refuses_a_zero_chunk_bound_before_touching_anything() {
    let rig = Rig::new().await;
    let before = rig.records().await;
    let outcome = reserve_slot(&rig.store, &rig.request(0), T0).await;
    assert_refused_for_the_field(outcome);
    assert_eq!(
        rig.log.entries(),
        Vec::<&str>::new(),
        "no store read or commit"
    );
    assert_eq!(rig.records().await, before, "nothing written");
}

/// The smallest bound that can be honoured. This also shows that the log sees each kind of call
/// the refusals above are shown not to make.
#[tokio::test]
async fn a_chunk_bound_of_one_still_stages_and_reserves() {
    let rig = Rig::new().await;
    match rig.stage(1).await {
        Ok(StageOutcome::Staged(attempt)) => {
            assert_eq!(attempt.chunks().len(), 1);
            assert_eq!(attempt.len(), CHUNK as u64);
            assert!(!attempt.chunk_bound_exceeded());
        }
        other => panic!("expected Staged, got {other:?}"),
    }
    assert_eq!(rig.log.count("commit"), 2, "the reserve and one intent");
    assert_eq!(rig.log.count("put"), 1, "one fragment");
    for what in ["get", "scan", "body"] {
        assert!(rig.log.count(what) > 0, "{what} is logged");
    }

    let rig = Rig::new().await;
    let outcome = reserve_slot(&rig.store, &rig.request(1), T0).await;
    assert!(
        matches!(outcome, Ok(ReserveOutcome::Reserved { .. })),
        "{outcome:?}"
    );
}
