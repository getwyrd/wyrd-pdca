//! Issue #1327: a D server that holds more fragment ids than fit one gRPC message must still
//! be listable over [`GrpcChunkStore`], and a listing is either complete or an error.
//!
//! The D-server service here hosts an in-memory [`ChunkStore`] double that holds ids and no
//! bytes, on a loopback listener, so the listing crosses the real HTTP/2 framing, the real
//! prost encoding and tonic's default 4 MiB decode limit.
//!
//! This file calls only API that predates the fix, so it also builds against the unfixed tree.
//! There the 400,000-id leg fails with tonic's "decoded message length too large". The leg
//! whose store fails part way is red there too, but only because a listing in one reply never
//! reaches a second piece: it guards the fix, it does not reproduce the defect.

#![forbid(unsafe_code)]

use std::collections::HashSet;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;

use async_trait::async_trait;
use bytes::Bytes;
use tokio_stream::wrappers::TcpListenerStream;
use tonic::transport::Server;
use wyrd_chunkstore_grpc::{ChunkStoreServer, ChunkStoreService, GrpcChunkStore};
use wyrd_proto::v0::chunk_store_client::ChunkStoreClient;
use wyrd_proto::v0::FragmentListRequest;
use wyrd_traits::{ChunkStore, FragmentId, Health, Result};

/// More than twice what one message carries: an id takes about 24 bytes on the wire, and the
/// limit is 4 MiB (about 174,700 ids).
const BEYOND_ONE_MESSAGE: usize = 400_000;

/// A listing that fits one message, though not by much: about 2.4 MB.
const WITHIN_ONE_MESSAGE: usize = 100_000;

/// `n` distinct ids, in no useful order: the trait promises none. Several fragments share a
/// chunk, and both ends of the id space are among them.
fn ids(n: usize) -> Vec<FragmentId> {
    // Multiplying by an odd constant is a bijection modulo 2^128, so distinct chunk numbers
    // stay distinct while consecutive ones land far apart.
    const SCATTER: u128 = 0x9e37_79b9_7f4a_7c15_f39c_c060_5ced_c835;
    let mut ids: Vec<FragmentId> = (0..n - 1)
        .map(|i| FragmentId {
            chunk: (i as u128 / 3).wrapping_mul(SCATTER),
            index: (i % 3) as u16,
        })
        .collect();
    ids.push(FragmentId {
        chunk: u128::MAX,
        index: u16::MAX,
    });
    ids
}

/// A D server's store that holds ids and no bytes. It implements only what every
/// [`ChunkStore`] must.
struct IdsOnly {
    ids: Vec<FragmentId>,
    /// How many times the service has asked this store for a listing.
    listings: AtomicUsize,
    /// The listing (counted from 1) that fails, if any.
    fails_on: Option<usize>,
}

impl IdsOnly {
    fn holding(ids: Vec<FragmentId>) -> Self {
        Self {
            ids,
            listings: AtomicUsize::new(0),
            fails_on: None,
        }
    }
}

#[async_trait]
impl ChunkStore for IdsOnly {
    async fn put_fragment(&self, _: FragmentId, _: Bytes, _: Option<u64>) -> Result<()> {
        Err("this double only lists".into())
    }

    async fn get_fragment(&self, _: FragmentId) -> Result<Option<Bytes>> {
        Err("this double only lists".into())
    }

    async fn list_fragments(&self) -> Result<Vec<FragmentId>> {
        let nth = self.listings.fetch_add(1, Ordering::Relaxed) + 1;
        if self.fails_on == Some(nth) {
            return Err("the disk failed part way through the listing".into());
        }
        Ok(self.ids.clone())
    }

    async fn delete_fragment(&self, _: FragmentId) -> Result<()> {
        Err("this double only lists".into())
    }

    async fn health(&self) -> Result<Health> {
        Ok(Health::Healthy)
    }
}

/// Serve `store` as a D server on an ephemeral loopback port and return its endpoint. The
/// listener is bound before anyone dials, so there is no startup race.
async fn serve(store: Arc<IdsOnly>) -> (String, tokio::task::JoinHandle<()>) {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
        .await
        .expect("bind loopback");
    let endpoint = format!("http://{}", listener.local_addr().expect("local addr"));
    let server = tokio::spawn(async move {
        Server::builder()
            .add_service(ChunkStoreServer::new(ChunkStoreService::from_arc(store)))
            .serve_with_incoming(TcpListenerStream::new(listener))
            .await
            .expect("serve");
    });
    (endpoint, server)
}

/// Assert that `listed` is every id of `held`, each exactly once.
fn assert_each_exactly_once(listed: Vec<FragmentId>, held: Vec<FragmentId>) {
    let count = listed.len();
    let listed: HashSet<FragmentId> = listed.into_iter().collect();
    assert_eq!(listed.len(), count, "an id was listed more than once");
    assert_eq!(count, held.len(), "the listing has the wrong length");
    let held: HashSet<FragmentId> = held.into_iter().collect();
    assert!(listed == held, "the listing names other ids than are held");
}

/// The success criterion: 400,000 ids, each returned exactly once, with no message-size limit
/// raised on either end.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_d_server_with_more_ids_than_one_message_carries_is_listed_whole() {
    let held = ids(BEYOND_ONE_MESSAGE);
    let (endpoint, server) = serve(Arc::new(IdsOnly::holding(held.clone()))).await;
    let client = GrpcChunkStore::connect(endpoint).await.expect("connect");

    let listed = client
        .list_fragments()
        .await
        .expect("the size of one gRPC message must not decide whether a D server can be listed");
    assert_each_exactly_once(listed, held);
    server.abort();
}

/// A store whose listing fails part way fails the whole call. What was listed before the fault
/// is never returned as an `Ok`: GC would read it as "nothing else is held here".
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_listing_that_fails_part_way_is_an_error_and_never_a_shorter_listing() {
    let store = Arc::new(IdsOnly {
        fails_on: Some(3),
        ..IdsOnly::holding(ids(BEYOND_ONE_MESSAGE))
    });
    let (endpoint, server) = serve(Arc::clone(&store)).await;
    let client = GrpcChunkStore::connect(endpoint).await.expect("connect");

    let outcome = client.list_fragments().await;
    assert!(
        outcome.is_err(),
        "a listing that failed part way was returned as {} ids",
        outcome.map_or(0, |listed| listed.len())
    );
    assert_eq!(
        store.listings.load(Ordering::Relaxed),
        3,
        "the store must have served two pieces before it failed"
    );
    server.abort();
}

/// An old client sends today's empty request. It gets the whole listing in the one message it
/// reads: a piece of it would look complete to that client.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn an_old_client_gets_the_whole_listing_when_it_fits_one_message() {
    let held = ids(WITHIN_ONE_MESSAGE);
    let (endpoint, server) = serve(Arc::new(IdsOnly::holding(held.clone()))).await;
    let mut old_client = ChunkStoreClient::connect(endpoint).await.expect("connect");

    let response = old_client
        .list_fragments(FragmentListRequest::default())
        .await
        .expect("a listing that fits one message is answered as before");
    let listed = response
        .into_inner()
        .ids
        .into_iter()
        .map(|id| {
            let chunk = id.chunk.expect("a chunk id");
            FragmentId {
                chunk: (u128::from(chunk.hi) << 64) | u128::from(chunk.lo),
                index: u16::try_from(id.index).expect("a u16 index"),
            }
        })
        .collect();
    assert_each_exactly_once(listed, held);
    server.abort();
}

/// The same old client against a D server whose listing does not fit: an error, never a part of
/// the listing it would take as the whole.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn an_old_client_gets_an_error_when_the_listing_does_not_fit_one_message() {
    let (endpoint, server) = serve(Arc::new(IdsOnly::holding(ids(BEYOND_ONE_MESSAGE)))).await;
    let mut old_client = ChunkStoreClient::connect(endpoint).await.expect("connect");

    let outcome = old_client
        .list_fragments(FragmentListRequest::default())
        .await;
    assert!(
        outcome.is_err(),
        "an old client was handed {} of {BEYOND_ONE_MESSAGE} ids as the whole listing",
        outcome.map_or(0, |response| response.into_inner().ids.len())
    );
    server.abort();
}
