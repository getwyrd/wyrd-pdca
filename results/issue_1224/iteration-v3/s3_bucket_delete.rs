//! S3 **DeleteBucket** behind the bucket's deletion fence (#1224, ADR-0046 decision 5), served
//! in-process through `wyrd_server::cli::serve_s3` over a real `Gateway` on a redb store in memory,
//! with signed raw HTTP requests, buckets created over S3 by CreateBucket (#1221), and a handle on
//! the store the test reads records through.
//!
//! The legs, each on a fresh store, in bucket `photos` (`no-bucket` never exists):
//!
//! * (A) an empty bucket: `DELETE /photos` is `204`; then a HEAD of it is `404` with an empty body,
//!   a PUT into it `404 NoSuchBucket`, and the store holds neither its record nor any fence key.
//!   The bucket can be created again;
//! * (B) a bucket that is not empty — one object, or one `Open` upload and no object — is
//!   `409 BucketNotEmpty`, its record unchanged, no fence left, and a PUT into it then succeeds;
//! * (C) `DELETE /no-bucket` is `404 NoSuchBucket`; a DELETE naming a bucket subresource or a
//!   bucket name with `/` never deletes the bucket;
//! * (D1) delete first: the delete is held after its fence landed and before it removes the record
//!   (a store-wrapper hook). An object PUT, a DeleteObject, a multipart Create, and a multipart
//!   Complete of a session opened before the delete each answer `404 NoSuchBucket` and commit
//!   nothing. Resumed, the delete answers `204` when the bucket is empty, or `409 BucketNotEmpty`
//!   (fence released) when it holds the session or an object, and after a `409` the same write
//!   succeeds;
//! * (D2) writer first: each of the four writers is held after its reads and before its own
//!   publishing or removing commit; the delete then lands its fence and is held there, and the
//!   writer is resumed. The writer's commit must not land: PUT and DeleteObject answer
//!   `404 NoSuchBucket` with the store unchanged, Create answers `404` with no session written,
//!   and a Complete held just before its flip loses the flip, is classified by the lost-flip
//!   re-read as a fenced bucket, and answers `404 NoSuchBucket` with the session not `Completed`
//!   and no object published;
//! * (D1, D2) the two writers that name a key as it is spelled, the in-process buffered PUT
//!   (`Gateway::put_object`) and the CLI's `wyrd put` (`cli::cluster_store_put`), honour the
//!   fence in both orders as the S3 PUT does, and one that read `photos` with no record lands
//!   nothing under a bucket created, or created and held, under it;
//! * (E) concurrent deletes remove the bucket at most once, and a loser never removes a fence it
//!   does not hold; a stale fence — bytes planted as a crashed delete would leave them, or a
//!   delete stopped after its fence landed — is taken over by a later DELETE, which completes,
//!   and the stopped attempt's later steps then fail their precondition; a delete whose client
//!   hangs up after its fence landed still ends and releases it; a session record the emptiness
//!   check cannot read fails the delete;
//! * (F) a terminal session outlives its bucket: an aborted upload (`Aborting`) holding a staged
//!   part, and a `Completed` one whose object was deleted once its tombstone window
//!   (`W_TOMBSTONE_MILLIS`) has passed, do not keep the bucket from being deleted; the multipart
//!   reaper, run in process, then retires what the session owes and removes its record with no
//!   bucket record present, and the admission count drops by exactly one; and once the bucket is
//!   created again it lists no upload and the old upload id is `404 NoSuchUpload`;
//! * (G) a bucket created again is a new bucket: a PUT, a multipart Create or a DeleteObject
//!   pinned to the bucket before a delete removed it never lands in, or removes from, the bucket
//!   created again under its name, even at the same creation time.
//!
//! Beside the legs the brief names, (B) also holds a `Completing` upload (it keeps the bucket) and
//! a bucket whose name prefixes another's; (C) a DELETE whose body did not arrive whole and as
//! signed; and (E) a delete that loses a step to a finished delete, and one that fails part-way.
//!
//! The races are driven by [`Hooked`], a wrapper on the base's public `MetadataStore` trait that
//! holds one chosen commit before or after it reaches the store, fails a chosen commit or scan,
//! or fixes the creation time of the bucket records it puts. The test names the fence key by its
//! spelling in ADR-0046 decision 5 (`bucket-deleting:{name}`) and uses no symbol the change adds
//! (`Gateway::put_object` and `cli::cluster_store_put` are the base's own),
//! so on a base without DeleteBucket it builds and fails by assertion: every DELETE of a bucket
//! answers `400 InvalidRequest` there, and a delete the test holds answers before it reaches its
//! hold.
//!
//! Every response is parsed strictly: its framing must prove the body whole (a `content-length`
//! equal to the bytes received, or a chunked body ending exactly at its final CRLF), so a torn
//! answer cannot pass for the expected one. The multipart legs run with
//! `WYRD_S3_MULTIPART_REAPER_DEPLOYED=true`; every start in the file holds one file-local lock from
//! setting the variable until the gateway has answered a request.

#![forbid(unsafe_code)]

use std::net::SocketAddr;
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use async_trait::async_trait;
use bytes::Bytes;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::oneshot;
use tokio::task::JoinHandle;
use wyrd_chunkstore_fs::FsChunkStore;
use wyrd_coordination_mem::MemCoordination;
use wyrd_core::metadata::{dirent_key, ORPHAN_PREFIX};
use wyrd_core::multipart::{
    decode_admission_record, decode_session_record, mpu_key, part_range, retire_session_range,
    sidx_range, RetireMode, SessionRecord, SessionState, UploadId, MPUCTL_KEY, WALL_CLOCK_SOURCE,
};
use wyrd_custodian::reaper::W_TOMBSTONE_MILLIS;
use wyrd_custodian::{
    reconcile_step, Custodian, FencedZone, ReaperContext, ReaperPolicy, Reconciled,
};
use wyrd_gateway_s3::crypto::{hex, hmac_sha256, sha256};
use wyrd_gateway_s3::sigv4::{
    format_amz_date, sign, sign_with_payload_hash_and_headers, signing_key_for, Credentials,
    SignedHeaders,
};
use wyrd_metadata_redb::RedbMetadataStore;
use wyrd_server::cli::{cluster_store_put, serve_s3};
use wyrd_server::{Gateway, GatewayError, DEFAULT_DURABILITY};
use wyrd_testkit::{Clock, ManualClock};
use wyrd_traits::{
    CommitOutcome, CommitUnknownResult, MetadataStore, Result, ScanPage, WriteBatch,
};

const ACCESS_KEY: &str = "AKIAIOSFODNN7EXAMPLE";
const SECRET_KEY: &str = "wJalrXUtnFEMI/K7MDENG/bPxRfiCYEXAMPLEKEY";
const REGION: &str = "us-east-1";

/// The variable a deployment declares its multipart reaper with.
const REAPER_DECLARATION: &str = "WYRD_S3_MULTIPART_REAPER_DEPLOYED";

/// The bucket the test creates over S3 and deletes.
const BUCKET: &str = "photos";
/// A bucket name S3 allows that no leg ever creates.
const NO_BUCKET: &str = "no-bucket";
/// The prefix of every bucket's deletion fence, as ADR-0046 decision 5 spells it.
const FENCE_PREFIX: &[u8] = b"bucket-deleting:";
/// Every object key sits under the root inode (the flat `{bucket}/{key}` encoding).
const ROOT: u64 = 0;
/// The store's shared inode allocator, which a multipart Complete draws from before core runs.
const NEXT_INODE_KEY: &[u8] = b"meta:next_inode";
/// Bytes a deletion fence holds when a delete crashed after landing it: the test plants them.
const STALE_TOKEN: &[u8] = b"a-token-of-a-delete-that-crashed";
/// A bucket whose name is `photos` less its last letter: its objects' keys prefix those of
/// `photos`, so only the `/` after a bucket's name tells the two apart.
const SHORTER: &str = "photo";
/// The most bytes a DeleteBucket body may carry on the wire.
const DELETE_BODY_CAP: usize = 4096;
/// The `x-amz-content-sha256` of an `aws-chunked` body with no trailer.
const STREAMING: &str = "STREAMING-AWS4-HMAC-SHA256-PAYLOAD";
/// SHA-256 of the empty string, the fixed `Hash("")` line of every chunk string-to-sign.
const EMPTY_SHA256: &str = "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855";
/// The one creation time (G) gives every bucket record, as two creations in one millisecond, or
/// on a clock stepped back, would read it.
const SAME_MILLISECOND: u64 = 1_700_000_000_000;

/// How long one request/response exchange may take before the test fails instead of hanging.
const HTTP_TIMEOUT: Duration = Duration::from_secs(30);
/// How long a held request may take to reach its hold, or a resumed one to answer.
const DEADLINE: Duration = Duration::from_secs(30);
/// How many reaper passes may run before the session must be gone.
const REAPER_PASSES: usize = 8;
/// The chunk size the CLI's `wyrd put` composition writes with in (D).
const CLI_CHUNK_SIZE: usize = 4096;
/// How long (E)'s hang-up leg gives the server to see a client go away before it lets the held
/// delete go on.
const HANG_UP_GRACE: Duration = Duration::from_secs(2);
/// A well-formed upload id no upload in this file is given: (E) plants a torn record under it.
const TORN_UPLOAD_ID: &str = "0123456789abcdef0123456789abcdef";

// ---- the store the test keeps a handle on ---------------------------------------------------

/// Picks the commit a [`Trap`] holds.
type Pick = Box<dyn Fn(&WriteBatch) -> bool + Send + Sync>;

/// Whether a [`Trap`] holds its commit before it reaches the store or after it landed.
#[derive(Clone, Copy, PartialEq, Eq)]
enum When {
    Before,
    After,
}

/// One commit [`Hooked`] holds: the first its pick chooses, once. The trap tells the test it has
/// the commit, then waits for the test to release it.
struct Trap {
    pick: Pick,
    when: When,
    reached: oneshot::Sender<()>,
    release: oneshot::Receiver<()>,
}

/// One commit [`Hooked`] fails, the first its pick chooses, once: it answers
/// `CommitUnknownResult`, either never reaching the store (`Before`) or after it landed (`After`),
/// as a backend answers a commit whose outcome it could not learn.
struct Fault {
    pick: Pick,
    when: When,
}

/// The test's side of a [`Trap`].
struct Hold {
    reached: oneshot::Receiver<()>,
    release: oneshot::Sender<()>,
}

impl Hold {
    /// Let the held commit go on.
    fn release(self) {
        // The request may have been dropped by a failing test; nothing then waits.
        let _ = self.release.send(());
    }
}

/// The gateway's metadata store: the redb store in memory, which this wrapper forwards every call
/// to and which the test reads and plants records in directly. Each armed [`Trap`] holds the first
/// commit its pick chooses, each armed [`Fault`] fails the first commit its pick chooses, and each
/// failing scan prefix fails the first scan under it; once a creation time is fixed, every bucket
/// record a commit puts carries it. Every other call is forwarded unchanged.
#[derive(Clone)]
struct Hooked {
    inner: Arc<RedbMetadataStore>,
    traps: Arc<Mutex<Vec<Trap>>>,
    faults: Arc<Mutex<Vec<Fault>>>,
    failing_scans: Arc<Mutex<Vec<Vec<u8>>>>,
    creation_time: Arc<Mutex<Option<u64>>>,
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

fn bucket_record_key(name: &str) -> Vec<u8> {
    format!("bucket:{name}").into_bytes()
}

/// The deletion fence of bucket `name` (ADR-0046 decision 5).
fn fence_key(name: &str) -> Vec<u8> {
    let mut key = FENCE_PREFIX.to_vec();
    key.extend_from_slice(name.as_bytes());
    key
}

/// The dirent of object `key` in `photos`.
fn object_dirent(key: &str) -> Vec<u8> {
    dirent_key(ROOT, &format!("{BUCKET}/{key}"))
}

fn session_key(upload_id: &str) -> Vec<u8> {
    mpu_key(&UploadId::new(upload_id).expect("a well-formed upload id"))
}

/// A batch that puts `key`.
fn puts(key: Vec<u8>) -> impl Fn(&WriteBatch) -> bool + Send + Sync + 'static {
    move |batch| batch.puts.iter().any(|(put, _)| *put == key)
}

/// A batch that deletes `key`.
fn deletes(key: Vec<u8>) -> impl Fn(&WriteBatch) -> bool + Send + Sync + 'static {
    move |batch| batch.deletes.contains(&key)
}

/// A batch that puts a key under `prefix`.
fn puts_under(prefix: &'static [u8]) -> impl Fn(&WriteBatch) -> bool + Send + Sync + 'static {
    move |batch| batch.puts.iter().any(|(put, _)| put.starts_with(prefix))
}

/// A batch that deletes `photos`' fence and not its record: a delete releasing its fence.
fn releases_the_fence() -> impl Fn(&WriteBatch) -> bool + Send + Sync + 'static {
    let (fence, record) = (fence_key(BUCKET), bucket_record_key(BUCKET));
    move |batch| batch.deletes.contains(&fence) && !batch.deletes.contains(&record)
}

/// The error a backend answers for a commit it cannot say landed or not.
fn unknown_result() -> CommitUnknownResult {
    CommitUnknownResult {
        backend: "test",
        code: None,
        detail: "the test store does not say whether the commit landed".to_string(),
        may_still_commit: false,
    }
}

/// `record`, a bucket record's JSON, with its `created_millis` set to `millis` and every other
/// byte as written.
fn with_creation_time(record: &Bytes, millis: u64) -> Bytes {
    let text = std::str::from_utf8(record).expect("a bucket record is UTF-8");
    let field = "\"created_millis\":";
    let start = text
        .find(field)
        .unwrap_or_else(|| panic!("a bucket record names its creation time: {text}"))
        + field.len();
    let digits = text[start..].bytes().take_while(u8::is_ascii_digit).count();
    assert!(digits > 0, "the creation time is digits: {text}");
    Bytes::from(format!(
        "{}{millis}{}",
        &text[..start],
        &text[start + digits..]
    ))
}

impl Hooked {
    fn new() -> Self {
        Self {
            inner: Arc::new(RedbMetadataStore::in_memory().expect("redb")),
            traps: Arc::new(Mutex::new(Vec::new())),
            faults: Arc::new(Mutex::new(Vec::new())),
            failing_scans: Arc::new(Mutex::new(Vec::new())),
            creation_time: Arc::new(Mutex::new(None)),
        }
    }

    /// Fail the next commit `pick` chooses with `CommitUnknownResult`, `when` says where.
    fn fail(&self, when: When, pick: impl Fn(&WriteBatch) -> bool + Send + Sync + 'static) {
        lock(&self.faults).push(Fault {
            pick: Box::new(pick),
            when,
        });
    }

    /// Fail the next `scan` or `scan_page` of a prefix starting with `prefix`.
    fn fail_scan(&self, prefix: &[u8]) {
        lock(&self.failing_scans).push(prefix.to_vec());
    }

    /// Give every bucket record a commit puts from now on the creation time `millis`.
    fn fix_creation_time(&self, millis: u64) {
        *lock(&self.creation_time) = Some(millis);
    }

    /// Whether a scan of `prefix` is one a failing prefix names: that prefix is then spent.
    fn scan_fails(&self, prefix: &[u8]) -> bool {
        let mut failing = lock(&self.failing_scans);
        let chosen = failing.iter().position(|fail| prefix.starts_with(fail));
        chosen.map(|index| failing.remove(index)).is_some()
    }

    /// Hold the next commit `pick` chooses, `when` says where, until the returned hold is
    /// released.
    fn hold(&self, when: When, pick: impl Fn(&WriteBatch) -> bool + Send + Sync + 'static) -> Hold {
        let (reached_tx, reached_rx) = oneshot::channel();
        let (release_tx, release_rx) = oneshot::channel();
        lock(&self.traps).push(Trap {
            pick: Box::new(pick),
            when,
            reached: reached_tx,
            release: release_rx,
        });
        Hold {
            reached: reached_rx,
            release: release_tx,
        }
    }

    async fn read(&self, key: &[u8]) -> Option<Bytes> {
        self.inner.get(key).await.expect("read a record")
    }

    /// Every record the store holds, in key order.
    async fn snapshot(&self) -> Vec<(Vec<u8>, Bytes)> {
        self.inner.scan(b"").await.expect("scan the store")
    }

    /// The keys of every deletion fence the store holds.
    async fn fences(&self) -> Vec<String> {
        self.inner
            .scan(FENCE_PREFIX)
            .await
            .expect("scan the fences")
            .into_iter()
            .map(|(key, _)| String::from_utf8_lossy(&key).into_owned())
            .collect()
    }

    /// Commit `batch` straight to the redb store, which must take it.
    async fn plant(&self, batch: WriteBatch, what: &str) {
        let outcome = self.inner.commit(batch).await.expect(what);
        assert_eq!(outcome, CommitOutcome::Committed, "{what}");
    }

    /// The decoded session record of `upload_id`, if it has one.
    async fn session(&self, upload_id: &str) -> Option<SessionRecord> {
        self.read(&session_key(upload_id))
            .await
            .map(|bytes| decode_session_record(&bytes).expect("a canonical session record"))
    }

    /// The admission ledger's count of sessions (`mpuctl`), 0 before any.
    async fn count(&self) -> u64 {
        self.read(MPUCTL_KEY).await.map_or(0, |bytes| {
            decode_admission_record(&bytes)
                .expect("a canonical admission ledger")
                .count()
        })
    }
}

#[async_trait]
impl MetadataStore for Hooked {
    async fn get(&self, key: &[u8]) -> Result<Option<Bytes>> {
        self.inner.get(key).await
    }

    async fn scan(&self, prefix: &[u8]) -> Result<Vec<(Vec<u8>, Bytes)>> {
        if self.scan_fails(prefix) {
            return Err("the test store fails this scan".into());
        }
        self.inner.scan(prefix).await
    }

    async fn scan_page(
        &self,
        prefix: &[u8],
        after: Option<&[u8]>,
        limit: usize,
    ) -> Result<ScanPage> {
        if self.scan_fails(prefix) {
            return Err("the test store fails this scan".into());
        }
        self.inner.scan_page(prefix, after, limit).await
    }

    async fn commit(&self, mut batch: WriteBatch) -> Result<CommitOutcome> {
        if let Some(millis) = *lock(&self.creation_time) {
            for (key, value) in &mut batch.puts {
                if key.starts_with(b"bucket:") {
                    *value = with_creation_time(value, millis);
                }
            }
        }
        let fault = {
            let mut faults = lock(&self.faults);
            let chosen = faults.iter().position(|fault| (fault.pick)(&batch));
            chosen.map(|index| faults.remove(index))
        };
        if let Some(fault) = fault {
            if fault.when == When::After {
                self.inner.commit(batch).await?;
            }
            return Err(Box::new(unknown_result()));
        }
        let trap = {
            let mut traps = lock(&self.traps);
            let chosen = traps.iter().position(|trap| (trap.pick)(&batch));
            chosen.map(|index| traps.remove(index))
        };
        let Some(trap) = trap else {
            return self.inner.commit(batch).await;
        };
        match trap.when {
            When::Before => {
                let _ = trap.reached.send(());
                let _ = trap.release.await;
                self.inner.commit(batch).await
            }
            When::After => {
                let outcome = self.inner.commit(batch).await;
                let _ = trap.reached.send(());
                let _ = trap.release.await;
                outcome
            }
        }
    }
}

// ---- the served gateway -----------------------------------------------------------------------

fn credentials() -> Credentials {
    Credentials {
        access_key_id: ACCESS_KEY.to_string(),
        secret_access_key: SECRET_KEY.to_string(),
    }
}

/// The gateway the test serves, over the store it keeps a handle on.
type TestGateway = Gateway<Hooked, FsChunkStore, MemCoordination>;

/// A gateway serving on loopback over a fresh store, and the test's handles on that store and on
/// the gateway itself (for its in-process buffered PUT).
struct Served {
    addr: SocketAddr,
    store: Hooked,
    gateway: Arc<TestGateway>,
    server: JoinHandle<()>,
    /// The chunk store's directory, which must outlive the gateway.
    dir: tempfile::TempDir,
}

impl Drop for Served {
    fn drop(&mut self) {
        self.server.abort();
    }
}

/// **The one way this file starts a gateway**: over a fresh store, served through `serve_s3` in a
/// deployment that declares the multipart reaper, and answering by the time this returns.
/// `serve_s3` reads `WYRD_S3_MULTIPART_REAPER_DEPLOYED` once, first, before it serves anything, so
/// this holds a file-local lock from setting the variable until the gateway has answered a
/// request, after that read.
async fn start() -> Served {
    static STARTING: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());
    let starting = STARTING.lock().await;
    std::env::set_var(REAPER_DECLARATION, "true");
    let store = Hooked::new();
    let dir = tempfile::tempdir().expect("temp dir");
    let gateway = Arc::new(Gateway::new(
        store.clone(),
        FsChunkStore::open(dir.path()).expect("fs store"),
        MemCoordination::new(),
    ));
    let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind");
    let addr = listener.local_addr().expect("addr");
    let serving = Arc::clone(&gateway);
    let server = tokio::spawn(async move {
        serve_s3(
            serving,
            vec![credentials()],
            REGION.to_string(),
            listener,
            None,
        )
        .await
        .expect("serve_s3");
    });
    let served = Served {
        addr,
        store,
        gateway,
        server,
        dir,
    };
    // HeadBucket of an absent bucket is `404` on the base and after the fix.
    let probe = send(addr, "HEAD", "/probe", "", b"").await;
    assert_eq!(probe.status, 404, "the start-up probe: {}", probe.text());
    drop(starting);
    served
}

/// A fresh gateway with `photos` created over S3.
async fn start_with_bucket() -> Served {
    let served = start().await;
    served.create_bucket().await;
    served
}

/// A request in flight on its own task.
type InFlight = JoinHandle<Reply>;

impl Served {
    async fn send(&self, method: &str, path: &str, query: &str, body: &[u8]) -> Reply {
        send(self.addr, method, path, query, body).await
    }

    /// Send a request on its own task, to be held in the store and answered later.
    fn spawn(&self, method: &'static str, path: &str, query: &str, body: &[u8]) -> InFlight {
        let addr = self.addr;
        let (path, query, body) = (path.to_string(), query.to_string(), body.to_vec());
        tokio::spawn(async move { send(addr, method, &path, &query, &body).await })
    }

    /// CreateBucket `photos`, which must succeed and write its record.
    async fn create_bucket(&self) {
        self.send("PUT", &format!("/{BUCKET}"), "", b"")
            .await
            .expect(200, None, "CreateBucket photos");
        assert!(
            self.store.read(&bucket_record_key(BUCKET)).await.is_some(),
            "CreateBucket wrote the photos record"
        );
    }

    async fn delete_bucket(&self, bucket: &str) -> Reply {
        self.send("DELETE", &format!("/{bucket}"), "", b"").await
    }

    /// CreateBucket `name`, which must succeed.
    async fn create_named(&self, name: &str) {
        self.send("PUT", &format!("/{name}"), "", b"").await.expect(
            200,
            None,
            &format!("CreateBucket {name}"),
        );
    }

    /// Every record the store holds under `prefix`.
    async fn under(&self, prefix: &[u8]) -> Vec<(Vec<u8>, Bytes)> {
        self.store.inner.scan(prefix).await.expect("scan a range")
    }

    async fn head_bucket(&self) -> Reply {
        self.send("HEAD", &format!("/{BUCKET}"), "", b"").await
    }

    async fn put(&self, key: &str, body: &[u8]) -> Reply {
        self.send("PUT", &format!("/{BUCKET}/{key}"), "", body)
            .await
    }

    async fn get(&self, key: &str) -> Reply {
        self.send("GET", &format!("/{BUCKET}/{key}"), "", b"").await
    }

    async fn delete(&self, key: &str) -> Reply {
        self.send("DELETE", &format!("/{BUCKET}/{key}"), "", b"")
            .await
    }

    async fn create_upload(&self, key: &str) -> Reply {
        self.send("POST", &format!("/{BUCKET}/{key}"), "uploads", b"")
            .await
    }

    /// CreateMultipartUpload of `key`, which must succeed: its upload id.
    async fn create(&self, key: &str) -> String {
        let reply = self.create_upload(key).await;
        reply.expect(200, None, &format!("CreateMultipartUpload {key}"));
        reply
            .element("UploadId")
            .unwrap_or_else(|| panic!("no <UploadId> in {}", reply.text()))
    }

    /// UploadPart of `bytes` as part 1 of `upload_id` on `key`, which must succeed: its ETag as
    /// answered, quoted.
    async fn upload(&self, key: &str, upload_id: &str, bytes: &[u8]) -> String {
        let query = format!("partNumber=1&uploadId={upload_id}");
        let reply = self
            .send("PUT", &format!("/{BUCKET}/{key}"), &query, bytes)
            .await;
        reply.expect(200, None, &format!("UploadPart 1 of {upload_id}"));
        reply
            .header("etag")
            .expect("an UploadPart answers its ETag")
    }

    async fn complete(&self, key: &str, upload_id: &str, etag: &str) -> Reply {
        self.send(
            "POST",
            &format!("/{BUCKET}/{key}"),
            &format!("uploadId={upload_id}"),
            &complete_xml(etag),
        )
        .await
    }

    async fn abort(&self, key: &str, upload_id: &str) -> Reply {
        self.send(
            "DELETE",
            &format!("/{BUCKET}/{key}"),
            &format!("uploadId={upload_id}"),
            b"",
        )
        .await
    }

    /// Fail unless the store holds no deletion fence at all.
    async fn assert_no_fence(&self, context: &str) {
        assert_eq!(
            self.store.fences().await,
            Vec::<String>::new(),
            "{context}: a deletion fence was left"
        );
    }

    /// Fail unless `photos` is gone: no record, no fence, and a HEAD of it `404`.
    async fn assert_bucket_gone(&self, context: &str) {
        assert_eq!(
            self.store.read(&bucket_record_key(BUCKET)).await,
            None,
            "{context}: the photos record is still there"
        );
        self.assert_no_fence(context).await;
        self.head_bucket()
            .await
            .expect_head_not_found(&format!("{context}: HEAD /photos"));
    }

    /// Send `DELETE /photos` and hold it just after its fence landed, before it reads whether the
    /// bucket is empty: the deletion is under way and the bucket is held.
    async fn delete_held_at_fence(&self, context: &str) -> (InFlight, Hold) {
        let mut hold = self.store.hold(When::After, puts(fence_key(BUCKET)));
        let mut deleting = self.spawn("DELETE", &format!("/{BUCKET}"), "", b"");
        reached(&mut hold, &mut deleting, context).await;
        assert!(
            self.store.read(&fence_key(BUCKET)).await.is_some(),
            "{context}: the held delete's fence stands"
        );
        (deleting, hold)
    }
}

/// Wait until `request` reaches `hold`. A request that answers first, or never reaches it,
/// fails the test.
async fn reached(hold: &mut Hold, request: &mut InFlight, context: &str) {
    tokio::select! {
        reached = &mut hold.reached => {
            reached.unwrap_or_else(|_| panic!("{context}: the trap was dropped unreached"));
        }
        answered = &mut *request => {
            let reply = answered.expect("the request task");
            panic!(
                "{context}: answered {} before it reached its hold: {}",
                reply.status,
                reply.text()
            );
        }
        () = tokio::time::sleep(DEADLINE) => {
            panic!("{context}: did not reach its hold within {DEADLINE:?}");
        }
    }
}

/// The answer of a request in flight.
async fn answer(request: InFlight, context: &str) -> Reply {
    tokio::time::timeout(DEADLINE, request)
        .await
        .unwrap_or_else(|_| panic!("{context}: no answer within {DEADLINE:?}"))
        .expect("the request task")
}

/// A `<CompleteMultipartUpload>` body naming part 1 by `etag` (as answered, quoted), its quotes
/// escaped as an SDK escapes them.
fn complete_xml(etag: &str) -> Vec<u8> {
    format!(
        "<CompleteMultipartUpload xmlns=\"http://s3.amazonaws.com/doc/2006-03-01/\"><Part>\
         <ETag>{}</ETag><PartNumber>1</PartNumber></Part></CompleteMultipartUpload>",
        etag.replace('"', "&quot;")
    )
    .into_bytes()
}

// ---- DeleteBucket bodies that are not whole and as signed --------------------------------------

/// The material a client's chunk signer holds (as `s3_bucket_create_head.rs`'s).
struct ChunkSigner {
    signing_key: [u8; 32],
    date_time: String,
    scope: String,
}

impl ChunkSigner {
    /// The SigV4 chunk signature for `data` chained from `previous` (AWS "Transferring Payload
    /// in Multiple Chunks"), written from the public `crypto` primitives.
    fn sign(&self, previous: &str, data: &[u8]) -> String {
        let string_to_sign = format!(
            "AWS4-HMAC-SHA256-PAYLOAD\n{}\n{}\n{}\n{}\n{}",
            self.date_time,
            self.scope,
            previous,
            EMPTY_SHA256,
            hex(&sha256(data))
        );
        hex(&hmac_sha256(&self.signing_key, string_to_sign.as_bytes()))
    }

    /// Frame `content` in `chunk`-byte signed chunks, then the terminating zero-length chunk
    /// `0;chunk-signature=…\r\n\r\n`.
    fn frame(&self, seed: &str, content: &[u8], chunk: usize) -> Vec<u8> {
        let mut out = Vec::new();
        let mut prev = seed.to_string();
        for data in content.chunks(chunk) {
            prev = self.sign(&prev, data);
            out.extend_from_slice(
                format!("{:x};chunk-signature={prev}\r\n", data.len()).as_bytes(),
            );
            out.extend_from_slice(data);
            out.extend_from_slice(b"\r\n");
        }
        prev = self.sign(&prev, b"");
        out.extend_from_slice(format!("0;chunk-signature={prev}\r\n\r\n").as_bytes());
        out
    }
}

/// How one `DELETE /photos` frames its body.
#[derive(Debug, Clone, Copy)]
enum Framing {
    /// Signed as the empty body, sent other bytes.
    DigestMismatch,
    /// `UNSIGNED-PAYLOAD`, ten bytes fewer sent than its `Content-Length`, then the write half
    /// shut.
    Truncated,
    /// `UNSIGNED-PAYLOAD`, `Transfer-Encoding: chunked` with a malformed chunk-size line.
    BadChunkSize,
    /// `UNSIGNED-PAYLOAD`, `Transfer-Encoding: chunked` carrying one chunk and no last chunk,
    /// then the write half shut.
    ChunkedCutShort,
    /// `STREAMING-AWS4-HMAC-SHA256-PAYLOAD` and a body that is not `aws-chunked` framing.
    NotAwsChunked,
    /// `aws-chunked`, the seed signed correctly and every chunk signed with the wrong key.
    BadChunkSignature,
    /// Signed correctly, one byte over the cap.
    OverCap,
    /// `aws-chunked`, the seed and every chunk signed correctly: whole and as signed.
    AwsChunked,
    /// Signed correctly, exactly the cap: whole and as signed.
    AtCap,
}

/// The bytes the framings above carry where they carry some.
const SOME_BYTES: &[u8] = b"bytes a DeleteBucket does not use";

impl Served {
    /// `DELETE /photos` with its body framed as `framing` says, and the raw answer.
    async fn delete_with_body(&self, framing: Framing) -> Vec<u8> {
        let (addr, path) = (self.addr, format!("/{BUCKET}"));
        let path = path.as_str();
        let unsigned = || sign_seed(addr, "DELETE", path, "UNSIGNED-PAYLOAD", &[], &amz_date());
        match framing {
            Framing::DigestMismatch => {
                let signed = sign(
                    "DELETE",
                    path,
                    "",
                    &addr.to_string(),
                    &amz_date(),
                    b"",
                    &credentials(),
                    REGION,
                    "s3",
                );
                let length = SOME_BYTES.len().to_string();
                let head = request_head(
                    addr,
                    "DELETE",
                    path,
                    "",
                    &signed,
                    &[("content-length", &length)],
                );
                exchange(addr, &head, SOME_BYTES, false).await
            }
            Framing::Truncated => {
                let length = (SOME_BYTES.len() + 10).to_string();
                let head = request_head(
                    addr,
                    "DELETE",
                    path,
                    "",
                    &unsigned(),
                    &[("content-length", &length)],
                );
                exchange(addr, &head, SOME_BYTES, true).await
            }
            Framing::BadChunkSize | Framing::ChunkedCutShort => {
                let head = request_head(
                    addr,
                    "DELETE",
                    path,
                    "",
                    &unsigned(),
                    &[("transfer-encoding", "chunked")],
                );
                let (size, shut) = match framing {
                    Framing::BadChunkSize => ("zz".to_string(), false),
                    _ => (format!("{:x}", SOME_BYTES.len()), true),
                };
                let mut framed = format!("{size}\r\n").into_bytes();
                framed.extend_from_slice(SOME_BYTES);
                framed.extend_from_slice(b"\r\n");
                if !shut {
                    framed.extend_from_slice(b"0\r\n\r\n");
                }
                exchange(addr, &head, &framed, shut).await
            }
            Framing::NotAwsChunked => {
                let decoded = SOME_BYTES.len().to_string();
                let signed_headers = [("x-amz-decoded-content-length", decoded.as_str())];
                let seed = sign_seed(
                    addr,
                    "DELETE",
                    path,
                    STREAMING,
                    &signed_headers,
                    &amz_date(),
                );
                let length = SOME_BYTES.len().to_string();
                let head = request_head(
                    addr,
                    "DELETE",
                    path,
                    "",
                    &seed,
                    &[
                        signed_headers[0],
                        ("content-encoding", "aws-chunked"),
                        ("content-length", &length),
                    ],
                );
                exchange(addr, &head, SOME_BYTES, false).await
            }
            Framing::BadChunkSignature | Framing::AwsChunked => {
                let chunk_secret = match framing {
                    Framing::BadChunkSignature => "not-the-secret-the-seed-was-signed-with",
                    _ => SECRET_KEY,
                };
                let date = amz_date();
                let decoded = SOME_BYTES.len().to_string();
                let signed_headers = [("x-amz-decoded-content-length", decoded.as_str())];
                let seed = sign_seed(addr, "DELETE", path, STREAMING, &signed_headers, &date);
                let seed_signature = seed
                    .authorization
                    .rsplit("Signature=")
                    .next()
                    .expect("authorization carries a Signature=")
                    .to_string();
                let signer = ChunkSigner {
                    signing_key: signing_key_for(chunk_secret, &date[..8], REGION, "s3"),
                    date_time: date.clone(),
                    scope: format!("{}/{REGION}/s3/aws4_request", &date[..8]),
                };
                let framed = signer.frame(&seed_signature, SOME_BYTES, 16);
                let length = framed.len().to_string();
                let head = request_head(
                    addr,
                    "DELETE",
                    path,
                    "",
                    &seed,
                    &[
                        signed_headers[0],
                        ("content-encoding", "aws-chunked"),
                        ("content-length", &length),
                    ],
                );
                exchange(addr, &head, &framed, false).await
            }
            Framing::OverCap | Framing::AtCap => {
                let size = match framing {
                    Framing::OverCap => DELETE_BODY_CAP + 1,
                    _ => DELETE_BODY_CAP,
                };
                let content = vec![b'x'; size];
                let signed = sign(
                    "DELETE",
                    path,
                    "",
                    &addr.to_string(),
                    &amz_date(),
                    &content,
                    &credentials(),
                    REGION,
                    "s3",
                );
                let length = content.len().to_string();
                let head = request_head(
                    addr,
                    "DELETE",
                    path,
                    "",
                    &signed,
                    &[("content-length", &length)],
                );
                exchange(addr, &head, &content, false).await
            }
        }
    }
}

// ---- the multipart reaper ---------------------------------------------------------------------

/// The deployed reaper's record-only pass (`reconcile_step` with only its reaper input, as the
/// operator one-shot and the no-fleet custodian run it), on a clock reading `now_millis`.
async fn reaper_pass(served: &Served, now_millis: u64) -> Reconciled {
    let coordination = MemCoordination::new();
    let custodian = Custodian::elect(&coordination, "zone-1224")
        .await
        .expect("leader election over the in-memory coordination seam");
    let mut zone = FencedZone::new();
    zone.install(custodian.leadership());
    let clock = ManualClock::new(now_millis);
    let policy = ReaperPolicy::default();
    let reaper = ReaperContext {
        meta: served.store.inner.as_ref(),
        clock: &clock,
        clock_source: WALL_CLOCK_SOURCE,
        policy: &policy,
    };
    reconcile_step(
        &zone,
        &custodian,
        None,
        None,
        None,
        None,
        Some(&reaper),
        clock.now_millis(),
    )
    .await
    .expect("a reaper pass")
}

/// Run reaper passes at `now_millis` until `upload_id`'s session record is gone.
async fn reap_until_gone(served: &Served, upload_id: &str, now_millis: u64) {
    let mut passes = 0;
    while served.store.session(upload_id).await.is_some() {
        assert!(
            passes < REAPER_PASSES,
            "the reaper removed session {upload_id} within {REAPER_PASSES} passes"
        );
        let step = reaper_pass(served, now_millis).await;
        assert_ne!(step, Reconciled::Blocked, "pass {passes} was refused");
        passes += 1;
    }
}

fn wall_millis() -> u64 {
    // wall-clock exempt (test crate): the reaper's clock must read the deployment wall clock the
    // gateway stamps sessions from, so the tombstone window is judged against those stamps.
    #[allow(clippy::disallowed_methods)]
    let now = SystemTime::now();
    now.duration_since(UNIX_EPOCH)
        .expect("after the epoch")
        .as_millis() as u64
}

// ---- the wire -----------------------------------------------------------------------------------

/// One HTTP response: its status, its headers and its de-framed body.
struct Reply {
    status: u16,
    headers: Vec<(String, String)>,
    body: Vec<u8>,
}

impl Reply {
    fn text(&self) -> String {
        String::from_utf8_lossy(&self.body).into_owned()
    }

    /// The value of the first header named `name`, if any.
    fn header(&self, name: &str) -> Option<String> {
        self.headers
            .iter()
            .find(|(found, _)| found.eq_ignore_ascii_case(name))
            .map(|(_, value)| value.clone())
    }

    /// The text of the body's first `<name>` element, if any.
    fn element(&self, name: &str) -> Option<String> {
        let text = self.text();
        let open = format!("<{name}>");
        let close = format!("</{name}>");
        let start = text.find(&open)? + open.len();
        let end = start + text[start..].find(&close)?;
        Some(text[start..end].to_string())
    }

    /// Fail unless this is exactly `status` with S3 error code `code` (`None`: no error code).
    fn expect(&self, status: u16, code: Option<&str>, context: &str) {
        assert_eq!(
            (self.status, self.element("Code").as_deref()),
            (status, code),
            "{context}: {}",
            self.text()
        );
    }

    /// Fail unless this is a `404` HEAD answer: the status, and no body at all.
    fn expect_head_not_found(&self, context: &str) {
        assert_eq!(self.status, 404, "{context}: {}", self.text());
        assert!(
            self.body.is_empty(),
            "{context}: a HEAD answered a body: {}",
            self.text()
        );
    }
}

fn amz_date() -> String {
    // wall-clock exempt (test crate): a SigV4 request date must be the real clock the gateway
    // checks a signature's freshness against; no lifecycle under test reads it.
    #[allow(clippy::disallowed_methods)]
    let now = SystemTime::now();
    format_amz_date(now)
}

/// Send one SigV4-signed `method` on `path` with `query` and `body`, and read and strictly parse
/// the whole response.
async fn send(addr: SocketAddr, method: &str, path: &str, query: &str, body: &[u8]) -> Reply {
    let signed = sign(
        method,
        path,
        query,
        &addr.to_string(),
        &amz_date(),
        body,
        &credentials(),
        REGION,
        "s3",
    );
    let length = body.len().to_string();
    let head = request_head(
        addr,
        method,
        path,
        query,
        &signed,
        &[("content-length", &length)],
    );
    let raw = exchange(addr, &head, body, false).await;
    parsed(&raw, method, path, query)
}

/// `raw` parsed as the answer to `method` on `path`, or the test fails naming the request.
fn parsed(raw: &[u8], method: &str, path: &str, query: &str) -> Reply {
    parse_response(raw, method == "HEAD").unwrap_or_else(|e| {
        panic!(
            "{method} {path}?{query}: {e}\nraw response: {}",
            String::from_utf8_lossy(raw)
        )
    })
}

/// Sign the seed of a request on `addr` whose `x-amz-content-sha256` is `payload_hash`, signing
/// the headers `signed` beside it.
fn sign_seed(
    addr: SocketAddr,
    method: &str,
    path: &str,
    payload_hash: &str,
    signed: &[(&str, &str)],
    date: &str,
) -> SignedHeaders {
    sign_with_payload_hash_and_headers(
        method,
        path,
        "",
        &addr.to_string(),
        date,
        payload_hash,
        signed,
        &credentials(),
        REGION,
        "s3",
    )
}

/// The head of a request signed as `signed`, with the headers `headers` beside the signed ones,
/// ending in its blank line.
fn request_head(
    addr: SocketAddr,
    method: &str,
    path: &str,
    query: &str,
    signed: &SignedHeaders,
    headers: &[(&str, &str)],
) -> String {
    let target = if query.is_empty() {
        path.to_string()
    } else {
        format!("{path}?{query}")
    };
    let mut head = format!(
        "{method} {target} HTTP/1.1\r\nhost: {addr}\r\nauthorization: {}\r\nx-amz-date: {}\r\n\
         x-amz-content-sha256: {}\r\nconnection: close\r\n",
        signed.authorization, signed.amz_date, signed.content_sha256,
    );
    for (name, value) in headers {
        head.push_str(&format!("{name}: {value}\r\n"));
    }
    head.push_str("\r\n");
    head
}

/// Write `head` and `body` to a fresh connection, shut its write half if `shut` says so, and read
/// every byte the server sends before it closes. Bounded: a server that never closes fails the
/// test instead of hanging it.
async fn exchange(addr: SocketAddr, head: &str, body: &[u8], shut: bool) -> Vec<u8> {
    let talk = async {
        let mut stream = TcpStream::connect(addr).await.expect("connect");
        stream.write_all(head.as_bytes()).await.expect("write head");
        // A server that answers before it has read the whole body may close or reset the
        // connection under the write: what it sent before that is the answer.
        let _ = stream.write_all(body).await;
        if shut {
            let _ = stream.shutdown().await;
        }
        let mut raw = Vec::new();
        let _ = stream.read_to_end(&mut raw).await;
        raw
    };
    tokio::time::timeout(HTTP_TIMEOUT, talk)
        .await
        .unwrap_or_else(|_| panic!("no end of the response within {HTTP_TIMEOUT:?}: {head}"))
}

fn find(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    haystack.windows(needle.len()).position(|w| w == needle)
}

/// Parse one HTTP/1.1 response whose framing must prove the body whole: a `content-length`
/// equal to the bytes received, or a chunked body that ends exactly at its final CRLF. A HEAD,
/// `204` or `304` has no body at all. The rules of `s3_bucket_existence.rs`'s parser; a test
/// crate has no shared module to put it in.
fn parse_response(raw: &[u8], head_only: bool) -> std::result::Result<Reply, String> {
    let head_end = find(raw, b"\r\n\r\n").ok_or("no end of the header section")?;
    let head = std::str::from_utf8(&raw[..head_end]).map_err(|e| format!("head: {e}"))?;
    let mut lines = head.split("\r\n");
    let status_line = lines.next().ok_or("empty response")?;
    let mut parts = status_line.splitn(3, ' ');
    if !matches!(parts.next(), Some("HTTP/1.1" | "HTTP/1.0")) {
        return Err(format!("status line `{status_line}`: bad version"));
    }
    let status = parts
        .next()
        .filter(|code| code.len() == 3 && code.bytes().all(|b| b.is_ascii_digit()))
        .and_then(|code| code.parse::<u16>().ok())
        .ok_or_else(|| format!("status line `{status_line}`: bad status code"))?;
    let mut headers = Vec::new();
    let mut content_length = None;
    let mut chunked = false;
    for line in lines {
        let (name, value) = line
            .split_once(':')
            .ok_or_else(|| format!("header line `{line}` has no colon"))?;
        let value = value.trim();
        if name.eq_ignore_ascii_case("content-length") {
            if content_length.is_some()
                || value.is_empty()
                || !value.bytes().all(|b| b.is_ascii_digit())
            {
                return Err(format!("bad or repeated content-length `{value}`"));
            }
            content_length = Some(
                value
                    .parse::<usize>()
                    .map_err(|e| format!("content-length `{value}`: {e}"))?,
            );
        } else if name.eq_ignore_ascii_case("transfer-encoding") {
            if chunked || !value.eq_ignore_ascii_case("chunked") {
                return Err(format!(
                    "unsupported or repeated transfer-encoding `{value}`"
                ));
            }
            chunked = true;
        }
        headers.push((name.to_string(), value.to_string()));
    }
    let rest = &raw[head_end + 4..];
    let body = if head_only || status == 204 || status == 304 {
        if !rest.is_empty() {
            return Err(format!("{} bytes after a bodyless response", rest.len()));
        }
        Vec::new()
    } else {
        match (chunked, content_length) {
            (true, Some(_)) => return Err("both chunked and content-length".to_string()),
            (true, None) => decode_chunked(rest)?,
            (false, Some(declared)) => {
                if rest.len() != declared {
                    return Err(format!(
                        "content-length declared {declared} bytes, received {}",
                        rest.len()
                    ));
                }
                rest.to_vec()
            }
            (false, None) => {
                return Err("neither content-length nor chunked: body length unprovable".into())
            }
        }
    };
    Ok(Reply {
        status,
        headers,
        body,
    })
}

/// Decode a chunked body that must end exactly at the final CRLF.
fn decode_chunked(mut rest: &[u8]) -> std::result::Result<Vec<u8>, String> {
    let mut body = Vec::new();
    loop {
        let line_end = find(rest, b"\r\n").ok_or("chunk-size line without CRLF (truncated)")?;
        let line =
            std::str::from_utf8(&rest[..line_end]).map_err(|e| format!("chunk size: {e}"))?;
        let size_hex = line.split(';').next().unwrap_or_default();
        if size_hex.is_empty() || !size_hex.bytes().all(|b| b.is_ascii_hexdigit()) {
            return Err(format!("bad chunk-size line `{line}`"));
        }
        let size = usize::from_str_radix(size_hex, 16)
            .map_err(|e| format!("chunk-size line `{line}`: {e}"))?;
        rest = &rest[line_end + 2..];
        if size == 0 {
            break;
        }
        let framed = size
            .checked_add(2)
            .filter(|&framed| rest.len() >= framed)
            .ok_or_else(|| format!("chunk of {size} bytes truncated"))?;
        if &rest[size..framed] != b"\r\n" {
            return Err("chunk data not followed by CRLF".to_string());
        }
        body.extend_from_slice(&rest[..size]);
        rest = &rest[framed..];
    }
    loop {
        let line_end =
            find(rest, b"\r\n").ok_or("chunked body lacks its final CRLF (truncated)")?;
        if line_end == 0 {
            rest = &rest[2..];
            break;
        }
        rest = &rest[line_end + 2..];
    }
    if !rest.is_empty() {
        return Err(format!("{} bytes after the chunked body", rest.len()));
    }
    Ok(body)
}

// ---- (A) an empty bucket ----------------------------------------------------------------------

/// (A) DeleteBucket of an empty bucket is `204`: its record and its fence are gone, a HEAD of it is
/// `404` with no body and a PUT into it `404 NoSuchBucket`. The bucket can be created again, and
/// deleted again by a DELETE carrying the operation name an SDK adds (`?x-id=DeleteBucket`).
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_an_empty_bucket_is_deleted_and_can_be_created_again() {
    let served = start_with_bucket().await;
    served
        .delete_bucket(BUCKET)
        .await
        .expect(204, None, "DELETE /photos");
    served.assert_bucket_gone("after DELETE /photos").await;
    served.put("k", b"bytes for a deleted bucket").await.expect(
        404,
        Some("NoSuchBucket"),
        "PUT /photos/k after DELETE /photos",
    );
    assert_eq!(
        served.store.read(&object_dirent("k")).await,
        None,
        "the PUT into the deleted bucket wrote its object"
    );
    served.assert_bucket_gone("after the refused PUT").await;

    served.create_bucket().await;
    served.head_bucket().await.expect(200, None, "HEAD /photos");
    served.put("k", b"bytes").await.expect(
        200,
        None,
        "PUT /photos/k into the bucket created again",
    );
    served
        .delete("k")
        .await
        .expect(204, None, "DELETE /photos/k");
    served
        .send("DELETE", &format!("/{BUCKET}"), "x-id=DeleteBucket", b"")
        .await
        .expect(204, None, "DELETE /photos?x-id=DeleteBucket");
    served
        .assert_bucket_gone("after DELETE /photos?x-id=DeleteBucket")
        .await;
}

// ---- (B) a bucket that is not empty -----------------------------------------------------------

/// (B) A bucket holding one object is `409 BucketNotEmpty`: its record is unchanged, no fence is
/// left, its object is still served, and a PUT into it then succeeds.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn b_a_bucket_holding_an_object_is_not_deleted() {
    let served = start_with_bucket().await;
    served
        .put("k", b"the object")
        .await
        .expect(200, None, "PUT /photos/k");
    let record = served.store.read(&bucket_record_key(BUCKET)).await;

    served.delete_bucket(BUCKET).await.expect(
        409,
        Some("BucketNotEmpty"),
        "DELETE /photos holding k",
    );
    assert_eq!(
        served.store.read(&bucket_record_key(BUCKET)).await,
        record,
        "the photos record changed"
    );
    served.assert_no_fence("after the refused delete").await;
    let get = served.get("k").await;
    get.expect(200, None, "GET /photos/k after the refused delete");
    assert_eq!(get.body, b"the object");
    served
        .put("k2", b"another")
        .await
        .expect(200, None, "PUT /photos/k2 after the refused delete");
}

/// (B) A bucket holding one `Open` upload and no object is `409 BucketNotEmpty`, as one holding an
/// object is: its record is unchanged, no fence is left, the upload is still `Open`, and a PUT into
/// the bucket then succeeds.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn b_a_bucket_holding_an_open_upload_is_not_deleted() {
    let served = start_with_bucket().await;
    let upload = served.create("k").await;
    let record = served.store.read(&bucket_record_key(BUCKET)).await;

    served.delete_bucket(BUCKET).await.expect(
        409,
        Some("BucketNotEmpty"),
        "DELETE /photos holding an Open upload",
    );
    assert_eq!(
        served.store.read(&bucket_record_key(BUCKET)).await,
        record,
        "the photos record changed"
    );
    served.assert_no_fence("after the refused delete").await;
    let session = served.store.session(&upload).await.expect("the session");
    assert!(
        matches!(session.state(), SessionState::Open {}),
        "the upload is still Open: {:?}",
        session.state()
    );
    served
        .put("k2", b"another")
        .await
        .expect(200, None, "PUT /photos/k2 after the refused delete");
}

/// (B) A bucket holding one `Completing` upload and no object — a Complete held just before its
/// flip, its own fence landed — is `409 BucketNotEmpty`: such an upload can still publish. Its
/// record is unchanged and no fence is left; the Complete, let go, publishes its object.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn b_a_bucket_holding_a_completing_upload_is_not_deleted() {
    let served = start_with_bucket().await;
    let upload = served.create("k").await;
    let etag = served.upload("k", &upload, b"the one part").await;
    let mut flipping = served.store.hold(When::Before, puts(object_dirent("k")));
    let mut completer = served.spawn(
        "POST",
        &format!("/{BUCKET}/k"),
        &format!("uploadId={upload}"),
        &complete_xml(&etag),
    );
    reached(
        &mut flipping,
        &mut completer,
        "the Complete, before its flip",
    )
    .await;
    let session = served.store.session(&upload).await.expect("the session");
    assert!(
        matches!(session.state(), SessionState::Completing { .. }),
        "the upload is Completing: {:?}",
        session.state()
    );
    assert_eq!(
        served.store.read(&object_dirent("k")).await,
        None,
        "no object yet"
    );
    let record = served.store.read(&bucket_record_key(BUCKET)).await;

    served.delete_bucket(BUCKET).await.expect(
        409,
        Some("BucketNotEmpty"),
        "DELETE /photos holding a Completing upload",
    );
    assert_eq!(
        served.store.read(&bucket_record_key(BUCKET)).await,
        record,
        "the photos record changed"
    );
    served.assert_no_fence("after the refused delete").await;

    flipping.release();
    answer(completer, "the held Complete").await.expect(
        200,
        None,
        "the Complete, let go after the refused delete",
    );
    let get = served.get("k").await;
    get.expect(200, None, "GET /photos/k after the Complete");
    assert_eq!(get.body, b"the one part");
}

/// (B) A bucket is judged by its own objects and uploads alone. `photo`'s keys prefix `photos`'
/// (`photo` + `s/k`), so only the `/` after the name tells them apart: `photo` is empty, `204`,
/// while `photos` holds an object, then, the object deleted, an `Open` upload; `photos` keeps its
/// record, its object and its upload.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn b_a_bucket_is_judged_by_its_own_objects_and_uploads_alone() {
    let served = start_with_bucket().await;
    let record = served.store.read(&bucket_record_key(BUCKET)).await;
    served
        .put("k", b"an object of photos")
        .await
        .expect(200, None, "PUT /photos/k");
    served.create_named(SHORTER).await;
    served.delete_bucket(SHORTER).await.expect(
        204,
        None,
        "DELETE /photo while photos holds an object",
    );
    assert_eq!(
        served.store.read(&bucket_record_key(SHORTER)).await,
        None,
        "the photo record is still there"
    );
    let get = served.get("k").await;
    get.expect(200, None, "GET /photos/k after DELETE /photo");
    assert_eq!(get.body, b"an object of photos");

    served
        .delete("k")
        .await
        .expect(204, None, "DELETE /photos/k");
    let upload = served.create("k").await;
    served.create_named(SHORTER).await;
    served.delete_bucket(SHORTER).await.expect(
        204,
        None,
        "DELETE /photo while photos holds an Open upload",
    );
    let session = served.store.session(&upload).await.expect("the session");
    assert!(
        matches!(session.state(), SessionState::Open {}),
        "the photos upload is still Open: {:?}",
        session.state()
    );
    assert_eq!(
        served.store.read(&bucket_record_key(BUCKET)).await,
        record,
        "the photos record changed"
    );
    served.assert_no_fence("after the deletes of photo").await;
}

// ---- (C) a bucket that does not exist, and requests that are not DeleteBucket ------------------

/// (C) `DELETE /no-bucket` is `404 NoSuchBucket` and writes nothing: no record, no fence.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn c_a_bucket_never_created_is_no_such_bucket() {
    let served = start_with_bucket().await;
    let before = served.store.snapshot().await;
    served
        .delete_bucket(NO_BUCKET)
        .await
        .expect(404, Some("NoSuchBucket"), "DELETE /no-bucket");
    assert_eq!(
        served.store.snapshot().await,
        before,
        "DELETE /no-bucket wrote to the store"
    );
}

/// (C) A DELETE that names a bucket subresource S3 has and this gateway does not serve (`?abac`,
/// `?lifecycle`) is `501 NotImplemented`, and a bucket segment that decodes to contain `/` is
/// `400 InvalidBucketName`: none of them deletes the bucket or writes a fence.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn c_a_delete_that_is_not_delete_bucket_never_deletes_the_bucket() {
    let served = start_with_bucket().await;
    let before = served.store.snapshot().await;
    for query in ["abac", "lifecycle"] {
        served
            .send("DELETE", &format!("/{BUCKET}"), query, b"")
            .await
            .expect(
                501,
                Some("NotImplemented"),
                &format!("DELETE /photos?{query}"),
            );
    }
    served
        .send("DELETE", &format!("/{BUCKET}%2Fsub"), "", b"")
        .await
        .expect(400, Some("InvalidBucketName"), "DELETE /photos%2Fsub");
    assert_eq!(
        served.store.snapshot().await,
        before,
        "a DELETE that is not DeleteBucket wrote to the store"
    );
    served.head_bucket().await.expect(200, None, "HEAD /photos");
}

/// (C) A DeleteBucket whose body did not arrive whole and as signed, or is past the cap, removes
/// nothing, on an empty bucket it would otherwise remove: a digest that does not match is
/// `400 XAmzContentSHA256Mismatch`; fewer bytes than the `Content-Length`, a malformed chunk-size
/// line and a `chunked` body with no last chunk are `400 IncompleteBody`; a body that is not
/// `aws-chunked` framing is `400 InvalidRequest`; a chunk signature that does not verify
/// `403 SignatureDoesNotMatch`; one byte over the cap `400 MaxMessageLengthExceeded`. The store is
/// unchanged by each, and the bucket still answers HEAD. A body whole and as signed, `aws-chunked`
/// or exactly the cap, is `204`.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn c_a_delete_whose_body_is_not_whole_and_as_signed_removes_nothing() {
    let served = start_with_bucket().await;
    let before = served.store.snapshot().await;
    let path = format!("/{BUCKET}");
    for (framing, status, code) in [
        (Framing::DigestMismatch, 400, "XAmzContentSHA256Mismatch"),
        (Framing::Truncated, 400, "IncompleteBody"),
        (Framing::BadChunkSize, 400, "IncompleteBody"),
        (Framing::ChunkedCutShort, 400, "IncompleteBody"),
        (Framing::NotAwsChunked, 400, "InvalidRequest"),
        (Framing::BadChunkSignature, 403, "SignatureDoesNotMatch"),
        (Framing::OverCap, 400, "MaxMessageLengthExceeded"),
    ] {
        let context = format!("DELETE /photos, {framing:?}");
        let raw = served.delete_with_body(framing).await;
        parsed(&raw, "DELETE", &path, "").expect(status, Some(code), &context);
        assert_eq!(
            served.store.snapshot().await,
            before,
            "{context}: the store changed"
        );
        served.head_bucket().await.expect(200, None, &context);
    }

    for framing in [Framing::AwsChunked, Framing::AtCap] {
        let context = format!("DELETE /photos, {framing:?}");
        let raw = served.delete_with_body(framing).await;
        parsed(&raw, "DELETE", &path, "").expect(204, None, &context);
        served.assert_bucket_gone(&context).await;
        served.create_bucket().await;
    }
}

// ---- (D1) the delete first --------------------------------------------------------------------

/// (D1) A PUT into a bucket a delete holds is `404 NoSuchBucket` and commits nothing. Resumed on an
/// empty bucket the delete is `204`; on one holding another object it is `409 BucketNotEmpty`, its
/// fence released, and the same PUT then succeeds.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn d1_a_put_into_a_bucket_being_deleted_commits_nothing() {
    let served = start_with_bucket().await;
    let (deleting, hold) = served.delete_held_at_fence("D1 PUT, empty").await;
    let before = served.store.snapshot().await;
    served
        .put("k", b"a write the delete holds off")
        .await
        .expect(
            404,
            Some("NoSuchBucket"),
            "PUT /photos/k while the delete holds photos",
        );
    assert_eq!(
        served.store.snapshot().await,
        before,
        "the PUT committed while the delete held photos"
    );
    hold.release();
    answer(deleting, "the held delete of the empty bucket")
        .await
        .expect(204, None, "the held delete of the empty bucket, resumed");
    served.assert_bucket_gone("after the resumed delete").await;

    served.create_bucket().await;
    served
        .put("other", b"an object the delete finds")
        .await
        .expect(200, None, "PUT /photos/other");
    let (deleting, hold) = served.delete_held_at_fence("D1 PUT, not empty").await;
    let before = served.store.snapshot().await;
    served
        .put("k", b"a write the delete holds off")
        .await
        .expect(
            404,
            Some("NoSuchBucket"),
            "PUT /photos/k while the delete holds photos",
        );
    assert_eq!(
        served.store.snapshot().await,
        before,
        "the PUT committed while the delete held photos"
    );
    hold.release();
    answer(deleting, "the held delete of photos holding other")
        .await
        .expect(
            409,
            Some("BucketNotEmpty"),
            "the held delete of photos holding other, resumed",
        );
    served.assert_no_fence("after the refused delete").await;
    served.put("k", b"the write, again").await.expect(
        200,
        None,
        "PUT /photos/k after the refused delete",
    );
}

/// (D1) A DeleteObject in a bucket a delete holds is `404 NoSuchBucket` and removes nothing, while
/// a GET still serves the object. Resumed, the delete is `409 BucketNotEmpty`, its fence released,
/// and the DeleteObject then succeeds. On the bucket left empty a DeleteObject is again
/// `404 NoSuchBucket` under a held delete, which, resumed, is `204`.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn d1_a_delete_object_in_a_bucket_being_deleted_commits_nothing() {
    let served = start_with_bucket().await;
    served
        .put("k", b"the object")
        .await
        .expect(200, None, "PUT /photos/k");

    let (deleting, hold) = served.delete_held_at_fence("D1 DeleteObject").await;
    let before = served.store.snapshot().await;
    served.delete("k").await.expect(
        404,
        Some("NoSuchBucket"),
        "DELETE /photos/k while the delete holds photos",
    );
    assert_eq!(
        served.store.snapshot().await,
        before,
        "the DeleteObject committed while the delete held photos"
    );
    let get = served.get("k").await;
    get.expect(200, None, "GET /photos/k while the delete holds photos");
    assert_eq!(get.body, b"the object");
    hold.release();
    answer(deleting, "the held delete of photos holding k")
        .await
        .expect(
            409,
            Some("BucketNotEmpty"),
            "the held delete of photos holding k, resumed",
        );
    served.assert_no_fence("after the refused delete").await;
    served
        .delete("k")
        .await
        .expect(204, None, "DELETE /photos/k after the refused delete");

    let (deleting, hold) = served.delete_held_at_fence("D1 DeleteObject, empty").await;
    let before = served.store.snapshot().await;
    served.delete("k").await.expect(
        404,
        Some("NoSuchBucket"),
        "DELETE /photos/k of no object while the delete holds photos",
    );
    assert_eq!(
        served.store.snapshot().await,
        before,
        "the DeleteObject committed while the delete held photos"
    );
    hold.release();
    answer(deleting, "the held delete of the empty bucket")
        .await
        .expect(204, None, "the held delete of the empty bucket, resumed");
    served.assert_bucket_gone("after the resumed delete").await;
}

/// (D1) A multipart Create in a bucket a delete holds is `404 NoSuchBucket` and commits nothing: no
/// session, the admission ledger as it was. Resumed on an empty bucket the delete is `204`; on one
/// holding an object it is `409 BucketNotEmpty`, and the Create then succeeds.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn d1_a_multipart_create_in_a_bucket_being_deleted_commits_nothing() {
    let served = start_with_bucket().await;
    let (deleting, hold) = served.delete_held_at_fence("D1 Create, empty").await;
    let before = served.store.snapshot().await;
    served.create_upload("k").await.expect(
        404,
        Some("NoSuchBucket"),
        "CreateMultipartUpload /photos/k while the delete holds photos",
    );
    assert_eq!(
        served.store.snapshot().await,
        before,
        "the Create committed while the delete held photos"
    );
    hold.release();
    answer(deleting, "the held delete of the empty bucket")
        .await
        .expect(204, None, "the held delete of the empty bucket, resumed");
    served.assert_bucket_gone("after the resumed delete").await;

    served.create_bucket().await;
    served
        .put("other", b"an object the delete finds")
        .await
        .expect(200, None, "PUT /photos/other");
    let (deleting, hold) = served.delete_held_at_fence("D1 Create, not empty").await;
    let before = served.store.snapshot().await;
    served.create_upload("k").await.expect(
        404,
        Some("NoSuchBucket"),
        "CreateMultipartUpload /photos/k while the delete holds photos",
    );
    assert_eq!(
        served.store.snapshot().await,
        before,
        "the Create committed while the delete held photos"
    );
    hold.release();
    answer(deleting, "the held delete of photos holding other")
        .await
        .expect(
            409,
            Some("BucketNotEmpty"),
            "the held delete of photos holding other, resumed",
        );
    served.assert_no_fence("after the refused delete").await;
    served.create("k").await;
}

/// (D1) A multipart Complete of a session opened before the delete, in a bucket the delete holds,
/// is `404 NoSuchBucket` and commits nothing but the inode the gateway mints before core runs: the
/// session is still `Open` and no object is published. Resumed, the delete finds the session and is
/// `409 BucketNotEmpty`, its fence released, and the Complete then publishes.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn d1_a_multipart_complete_in_a_bucket_being_deleted_commits_nothing() {
    let served = start_with_bucket().await;
    let upload = served.create("k").await;
    let etag = served.upload("k", &upload, b"the one part").await;

    let (deleting, hold) = served.delete_held_at_fence("D1 Complete").await;
    let before = served.store.snapshot().await;
    served.complete("k", &upload, &etag).await.expect(
        404,
        Some("NoSuchBucket"),
        "CompleteMultipartUpload /photos/k while the delete holds photos",
    );
    let unminted = |records: Vec<(Vec<u8>, Bytes)>| -> Vec<(Vec<u8>, Bytes)> {
        records
            .into_iter()
            .filter(|(key, _)| key != NEXT_INODE_KEY)
            .collect()
    };
    assert_eq!(
        unminted(served.store.snapshot().await),
        unminted(before),
        "the Complete committed while the delete held photos"
    );
    let session = served.store.session(&upload).await.expect("the session");
    assert!(
        matches!(session.state(), SessionState::Open {}),
        "the upload is still Open: {:?}",
        session.state()
    );
    hold.release();
    answer(deleting, "the held delete of photos holding the upload")
        .await
        .expect(
            409,
            Some("BucketNotEmpty"),
            "the held delete of photos holding the upload, resumed",
        );
    served.assert_no_fence("after the refused delete").await;
    served.complete("k", &upload, &etag).await.expect(
        200,
        None,
        "CompleteMultipartUpload after the refused delete",
    );
    let get = served.get("k").await;
    get.expect(200, None, "GET /photos/k after the Complete");
    assert_eq!(get.body, b"the one part");
}

// ---- (D2) the writer first --------------------------------------------------------------------

/// (D2) A PUT held after its reads and before the commit that publishes its object, under which a
/// delete then lands its fence: resumed, the PUT is `404 NoSuchBucket` and its commit changed
/// nothing. The delete, resumed, finds the bucket empty and is `204`.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn d2_a_put_whose_commit_meets_the_fence_lands_nothing() {
    let served = start_with_bucket().await;
    let mut writing = served.store.hold(When::Before, puts(object_dirent("k")));
    let mut writer = served.spawn("PUT", &format!("/{BUCKET}/k"), "", b"the object");
    reached(&mut writing, &mut writer, "the PUT, before its commit").await;
    let (deleting, hold) = served.delete_held_at_fence("D2 PUT").await;
    let before = served.store.snapshot().await;

    writing.release();
    answer(writer, "the held PUT").await.expect(
        404,
        Some("NoSuchBucket"),
        "the PUT whose commit met the delete's fence",
    );
    assert_eq!(
        served.store.snapshot().await,
        before,
        "the PUT's commit changed the store"
    );
    assert_eq!(
        served.store.read(&object_dirent("k")).await,
        None,
        "the PUT published its object"
    );
    hold.release();
    answer(deleting, "the held delete")
        .await
        .expect(204, None, "the held delete, resumed");
    served.assert_bucket_gone("after the resumed delete").await;
}

/// (D2) A DeleteObject held after its reads and before the commit that removes the object, under
/// which a delete then lands its fence: resumed, the DeleteObject is `404 NoSuchBucket` and its
/// commit changed nothing. The delete, resumed, finds the object and is `409 BucketNotEmpty`, and
/// the DeleteObject then succeeds.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn d2_a_delete_object_whose_commit_meets_the_fence_removes_nothing() {
    let served = start_with_bucket().await;
    served
        .put("k", b"the object")
        .await
        .expect(200, None, "PUT /photos/k");
    let mut removing = served.store.hold(When::Before, deletes(object_dirent("k")));
    let mut remover = served.spawn("DELETE", &format!("/{BUCKET}/k"), "", b"");
    reached(
        &mut removing,
        &mut remover,
        "the DeleteObject, before its commit",
    )
    .await;
    let (deleting, hold) = served.delete_held_at_fence("D2 DeleteObject").await;
    let before = served.store.snapshot().await;

    removing.release();
    answer(remover, "the held DeleteObject").await.expect(
        404,
        Some("NoSuchBucket"),
        "the DeleteObject whose commit met the delete's fence",
    );
    assert_eq!(
        served.store.snapshot().await,
        before,
        "the DeleteObject's commit changed the store"
    );
    hold.release();
    answer(deleting, "the held delete").await.expect(
        409,
        Some("BucketNotEmpty"),
        "the held delete of photos holding k, resumed",
    );
    served.assert_no_fence("after the refused delete").await;
    served
        .delete("k")
        .await
        .expect(204, None, "DELETE /photos/k after the refused delete");
}

/// (D2) A multipart Create held after its reads and before the commit that writes its session,
/// under which a delete then lands its fence: resumed, the Create is `404 NoSuchBucket` and writes
/// no session. The delete, resumed, finds the bucket empty and is `204`.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn d2_a_multipart_create_whose_commit_meets_the_fence_writes_no_session() {
    let served = start_with_bucket().await;
    let mut creating = served.store.hold(When::Before, puts_under(b"mpu:"));
    let mut creator = served.spawn("POST", &format!("/{BUCKET}/k"), "uploads", b"");
    reached(&mut creating, &mut creator, "the Create, before its commit").await;
    let (deleting, hold) = served.delete_held_at_fence("D2 Create").await;
    let before = served.store.snapshot().await;

    creating.release();
    answer(creator, "the held Create").await.expect(
        404,
        Some("NoSuchBucket"),
        "the Create whose commit met the delete's fence",
    );
    assert_eq!(
        served.store.snapshot().await,
        before,
        "the Create's commit changed the store"
    );
    assert_eq!(
        served
            .store
            .inner
            .scan(b"mpu:")
            .await
            .expect("scan the sessions"),
        Vec::new(),
        "the Create wrote a session"
    );
    hold.release();
    answer(deleting, "the held delete")
        .await
        .expect(204, None, "the held delete, resumed");
    served.assert_bucket_gone("after the resumed delete").await;
}

/// (D2) A multipart Complete held just before its flip — its own fence landed, the session
/// `Completing` — under which a delete then lands its fence: resumed, the flip loses, the lost-flip
/// re-read finds the bucket fenced, and the Complete is `404 NoSuchBucket`, the session not
/// `Completed` and no object published. The delete, resumed, finds the session live and is
/// `409 BucketNotEmpty`, and the Complete then publishes.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn d2_a_multipart_complete_whose_flip_meets_the_fence_publishes_nothing() {
    let served = start_with_bucket().await;
    let upload = served.create("k").await;
    let etag = served.upload("k", &upload, b"the one part").await;
    let mut flipping = served.store.hold(When::Before, puts(object_dirent("k")));
    let mut completer = served.spawn(
        "POST",
        &format!("/{BUCKET}/k"),
        &format!("uploadId={upload}"),
        &complete_xml(&etag),
    );
    reached(
        &mut flipping,
        &mut completer,
        "the Complete, before its flip",
    )
    .await;
    let session = served.store.session(&upload).await.expect("the session");
    assert!(
        matches!(session.state(), SessionState::Completing { .. }),
        "the Complete's fence landed before its flip: {:?}",
        session.state()
    );
    let (deleting, hold) = served.delete_held_at_fence("D2 Complete").await;

    flipping.release();
    answer(completer, "the held Complete").await.expect(
        404,
        Some("NoSuchBucket"),
        "the Complete whose flip met the delete's fence",
    );
    let session = served.store.session(&upload).await.expect("the session");
    assert!(
        !matches!(session.state(), SessionState::Completed { .. }),
        "the flip landed: {:?}",
        session.state()
    );
    assert_eq!(
        served.store.read(&object_dirent("k")).await,
        None,
        "the Complete published its object"
    );
    hold.release();
    answer(deleting, "the held delete").await.expect(
        409,
        Some("BucketNotEmpty"),
        "the held delete of photos holding the upload, resumed",
    );
    served.assert_no_fence("after the refused delete").await;
    served.complete("k", &upload, &etag).await.expect(
        200,
        None,
        "CompleteMultipartUpload after the refused delete",
    );
    let get = served.get("k").await;
    get.expect(200, None, "GET /photos/k after the Complete");
    assert_eq!(get.body, b"the one part");
}

// ---- (D) the writers that name a key as it is spelled ----------------------------------------

/// A writer that writes a root name as it is spelled, whether or not its first segment was
/// created as a bucket: the gateway's in-process buffered PUT and the CLI's `wyrd put`. A name
/// `photos/…` is among the names a DeleteBucket of `photos` checks are empty, so each must honour
/// the fence as an S3 PUT does.
#[derive(Debug, Clone, Copy)]
enum AsNamed {
    /// `Gateway::put_object`.
    Buffered,
    /// `wyrd_server::cli::cluster_store_put`, the composition `wyrd put` runs.
    Cli,
}

/// Both writers (D) drives.
const AS_NAMED: [AsNamed; 2] = [AsNamed::Buffered, AsNamed::Cli];

/// How a write made as named ended.
#[derive(Debug, PartialEq, Eq)]
enum PutEnd {
    /// The object was published.
    Stored,
    /// Refused for its bucket: the buffered PUT's `NoSuchContainer`, or the CLI's error naming
    /// `photos`.
    NoBucket,
    /// The CLI's `Conflict`: an object is already at the name.
    Exists,
    /// The buffered PUT's `Conflict`: something changed under the write.
    Raced,
    /// Any other error, by its text.
    Failed(String),
}

impl Served {
    /// Write `bytes` under `photos/{key}` as `writer` does, on a task of its own.
    fn spawn_as_named(&self, writer: AsNamed, key: &str, bytes: &[u8]) -> JoinHandle<PutEnd> {
        let name = format!("{BUCKET}/{key}");
        let bytes = bytes.to_vec();
        match writer {
            AsNamed::Buffered => {
                let gateway = Arc::clone(&self.gateway);
                tokio::spawn(async move {
                    match gateway.put_object(&name, &bytes).await {
                        Ok(()) => PutEnd::Stored,
                        Err(err) => match err.downcast_ref::<GatewayError>() {
                            Some(GatewayError::NoSuchContainer) => PutEnd::NoBucket,
                            Some(GatewayError::Conflict) => PutEnd::Raced,
                            _ => PutEnd::Failed(err.to_string()),
                        },
                    }
                })
            }
            AsNamed::Cli => {
                let store = self.store.clone();
                let path = self.dir.path().join("cli");
                std::fs::create_dir_all(&path).expect("the CLI's chunk directory");
                let chunks = FsChunkStore::open(&path).expect("the CLI's chunk store");
                let bucket = format!("the bucket `{BUCKET}`");
                tokio::spawn(async move {
                    let stored = cluster_store_put(
                        &store,
                        &chunks,
                        &name,
                        &bytes,
                        CLI_CHUNK_SIZE,
                        DEFAULT_DURABILITY,
                    )
                    .await;
                    match stored {
                        Ok(CommitOutcome::Committed) => PutEnd::Stored,
                        Ok(CommitOutcome::Conflict) => PutEnd::Exists,
                        Err(err) if err.to_string().contains(&bucket) => PutEnd::NoBucket,
                        Err(err) => PutEnd::Failed(err.to_string()),
                    }
                })
            }
        }
    }

    /// Write `bytes` under `photos/{key}` as `writer` does.
    async fn put_as_named(&self, writer: AsNamed, key: &str, bytes: &[u8]) -> PutEnd {
        settled(
            self.spawn_as_named(writer, key, bytes),
            "a write made as named",
        )
        .await
    }
}

/// Wait until `task` reaches `hold`. A task that ends first, or never reaches it, fails the test.
async fn reached_task<T: std::fmt::Debug>(
    hold: &mut Hold,
    task: &mut JoinHandle<T>,
    context: &str,
) {
    tokio::select! {
        reached = &mut hold.reached => {
            reached.unwrap_or_else(|_| panic!("{context}: the trap was dropped unreached"));
        }
        ended = &mut *task => {
            panic!("{context}: ended {ended:?} before it reached its hold");
        }
        () = tokio::time::sleep(DEADLINE) => {
            panic!("{context}: did not reach its hold within {DEADLINE:?}");
        }
    }
}

/// The end of a task in flight.
async fn settled<T>(task: JoinHandle<T>, context: &str) -> T {
    tokio::time::timeout(DEADLINE, task)
        .await
        .unwrap_or_else(|_| panic!("{context}: no end within {DEADLINE:?}"))
        .expect("the writer's task")
}

/// (D1) The writers that name a key as it is spelled honour the fence as an S3 PUT does: under a
/// held delete, each is refused for its bucket and commits nothing, and the delete, resumed on the
/// empty bucket, is `204`. On a bucket holding an object the delete, resumed, is
/// `409 BucketNotEmpty`, and the writer then stores its object in the bucket.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn d1_a_buffered_or_cli_put_into_a_bucket_being_deleted_commits_nothing() {
    for writer in AS_NAMED {
        let served = start_with_bucket().await;
        let context = format!("D1 {writer:?}, empty");
        let (deleting, hold) = served.delete_held_at_fence(&context).await;
        let before = served.store.snapshot().await;
        assert_eq!(
            served
                .put_as_named(writer, "k", b"a write the delete holds off")
                .await,
            PutEnd::NoBucket,
            "{context}: the write under the held delete"
        );
        assert_eq!(
            served.store.snapshot().await,
            before,
            "{context}: the write committed while the delete held photos"
        );
        hold.release();
        answer(deleting, &context).await.expect(
            204,
            None,
            &format!("{context}: the held delete, resumed"),
        );
        served.assert_bucket_gone(&context).await;

        served.create_bucket().await;
        served
            .put("other", b"an object the delete finds")
            .await
            .expect(200, None, "PUT /photos/other");
        let context = format!("D1 {writer:?}, not empty");
        let (deleting, hold) = served.delete_held_at_fence(&context).await;
        let before = served.store.snapshot().await;
        assert_eq!(
            served
                .put_as_named(writer, "k", b"a write the delete holds off")
                .await,
            PutEnd::NoBucket,
            "{context}: the write under the held delete"
        );
        assert_eq!(
            served.store.snapshot().await,
            before,
            "{context}: the write committed while the delete held photos"
        );
        hold.release();
        answer(deleting, &context).await.expect(
            409,
            Some("BucketNotEmpty"),
            &format!("{context}: the held delete, resumed"),
        );
        served.assert_no_fence(&context).await;
        assert_eq!(
            served.put_as_named(writer, "k", b"the write, again").await,
            PutEnd::Stored,
            "{context}: the write after the refused delete"
        );
        // HEAD reads the object's record alone, so it answers for the CLI's object too, whose
        // fragments are in a chunk store of its own.
        served
            .send("HEAD", &format!("/{BUCKET}/k"), "", b"")
            .await
            .expect(200, None, &format!("{context}: HEAD /photos/k"));
    }
}

/// (D2) Each writer that names a key as it is spelled, held after its reads and before the commit
/// that publishes its object, under which a delete then lands its fence: resumed, the write is
/// refused for its bucket and its commit changed nothing. The delete, resumed, finds the bucket
/// empty and is `204`, and no object is left under the name of the deleted bucket.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn d2_a_buffered_or_cli_put_whose_commit_meets_the_fence_lands_nothing() {
    for writer in AS_NAMED {
        let served = start_with_bucket().await;
        let context = format!("D2 {writer:?}");
        let mut writing = served.store.hold(When::Before, puts(object_dirent("k")));
        let mut write = served.spawn_as_named(writer, "k", b"the object");
        reached_task(&mut writing, &mut write, &context).await;
        let (deleting, hold) = served.delete_held_at_fence(&context).await;
        let before = served.store.snapshot().await;

        writing.release();
        assert_eq!(
            settled(write, &context).await,
            PutEnd::NoBucket,
            "{context}: the write whose commit met the delete's fence"
        );
        assert_eq!(
            served.store.snapshot().await,
            before,
            "{context}: the write's commit changed the store"
        );
        hold.release();
        answer(deleting, &context).await.expect(
            204,
            None,
            &format!("{context}: the held delete, resumed"),
        );
        served.assert_bucket_gone(&context).await;
        assert_eq!(
            served.store.read(&object_dirent("k")).await,
            None,
            "{context}: an object was left under the deleted bucket"
        );
    }
}

/// (D2) A writer that names a key as it is spelled writes under a name with no bucket as a write
/// in no bucket, but never while a delete holds the name. Held after reading `photos` with no
/// record and no fence, and before its commit, under which `photos` is created and a delete lands
/// its fence: resumed, the write is refused for its bucket and commits nothing, and the delete,
/// resumed, is `204` with no object left. With no bucket and no fence, the same write is then
/// stored as named, in no bucket, as before. Last, a write held the same way while `photos` is
/// only created under it publishes nothing either: its commit requires the name still without a
/// record, as it read it, so it answers that the bucket changed (the buffered PUT's `Conflict`,
/// the CLI's error naming the bucket).
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn d2_a_put_as_named_under_no_bucket_never_lands_under_a_bucket_being_deleted() {
    for writer in AS_NAMED {
        let served = start().await;
        let context = format!("D2 {writer:?}, no bucket");
        let mut writing = served.store.hold(When::Before, puts(object_dirent("k")));
        let mut write = served.spawn_as_named(writer, "k", b"the object");
        reached_task(&mut writing, &mut write, &context).await;
        served.create_bucket().await;
        let (deleting, hold) = served.delete_held_at_fence(&context).await;
        let before = served.store.snapshot().await;

        writing.release();
        assert_eq!(
            settled(write, &context).await,
            PutEnd::NoBucket,
            "{context}: the write whose commit met the bucket created and fenced under it"
        );
        assert_eq!(
            served.store.snapshot().await,
            before,
            "{context}: the write's commit changed the store"
        );
        hold.release();
        answer(deleting, &context).await.expect(
            204,
            None,
            &format!("{context}: the held delete, resumed"),
        );
        served.assert_bucket_gone(&context).await;
        assert_eq!(
            served.store.read(&object_dirent("k")).await,
            None,
            "{context}: an object was left under the deleted bucket"
        );

        assert_eq!(
            served
                .put_as_named(writer, "k", b"a write in no bucket")
                .await,
            PutEnd::Stored,
            "{context}: the write made as named with no bucket and no fence"
        );
        assert!(
            served.store.read(&object_dirent("k")).await.is_some(),
            "{context}: the write made as named published nothing"
        );
        served
            .head_bucket()
            .await
            .expect_head_not_found(&format!("{context}: HEAD /photos after the write"));

        let context = format!("D2 {writer:?}, a bucket created under the write");
        let mut writing = served.store.hold(When::Before, puts(object_dirent("k2")));
        let mut write = served.spawn_as_named(writer, "k2", b"the object");
        reached_task(&mut writing, &mut write, &context).await;
        served.create_bucket().await;
        writing.release();
        let changed = match writer {
            AsNamed::Buffered => PutEnd::Raced,
            AsNamed::Cli => PutEnd::NoBucket,
        };
        assert_eq!(
            settled(write, &context).await,
            changed,
            "{context}: the write whose commit met the bucket created under it"
        );
        assert_eq!(
            served.store.read(&object_dirent("k2")).await,
            None,
            "{context}: the write published into the bucket created under it"
        );
    }
}

// ---- (E) deletes against deletes --------------------------------------------------------------

/// How many DELETE requests (E) sends at once.
const RACERS: usize = 8;

/// Send [`RACERS`] `DELETE /photos` at once and collect every answer.
async fn race_deletes(served: &Served) -> Vec<Reply> {
    let racers: Vec<InFlight> = (0..RACERS)
        .map(|_| served.spawn("DELETE", &format!("/{BUCKET}"), "", b""))
        .collect();
    let mut answers = Vec::new();
    for racer in racers {
        answers.push(answer(racer, "a racing DELETE /photos").await);
    }
    answers
}

/// (E) Concurrent deletes of an empty bucket remove it exactly once: one `204`, every other
/// `404 NoSuchBucket` or `409 OperationAborted`, and no record or fence left. Of a bucket holding
/// an object, none removes it and every one answers `409`, the last fence released.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn e_concurrent_deletes_remove_the_bucket_at_most_once() {
    let served = start_with_bucket().await;
    let answers = race_deletes(&served).await;
    let removed = answers.iter().filter(|reply| reply.status == 204).count();
    assert_eq!(removed, 1, "one racing delete removed photos");
    for reply in answers.iter().filter(|reply| reply.status != 204) {
        let answer = (reply.status, reply.element("Code"));
        assert!(
            answer == (404, Some("NoSuchBucket".to_string()))
                || answer == (409, Some("OperationAborted".to_string())),
            "a losing delete answered {answer:?}: {}",
            reply.text()
        );
    }
    served.assert_bucket_gone("after the racing deletes").await;

    served.create_bucket().await;
    served
        .put("k", b"the object")
        .await
        .expect(200, None, "PUT /photos/k");
    let record = served.store.read(&bucket_record_key(BUCKET)).await;
    let answers = race_deletes(&served).await;
    for reply in &answers {
        let answer = (reply.status, reply.element("Code"));
        assert!(
            answer == (409, Some("BucketNotEmpty".to_string()))
                || answer == (409, Some("OperationAborted".to_string())),
            "a delete of photos holding k answered {answer:?}: {}",
            reply.text()
        );
    }
    assert!(
        answers
            .iter()
            .any(|reply| reply.element("Code").as_deref() == Some("BucketNotEmpty")),
        "no racing delete judged photos"
    );
    assert_eq!(
        served.store.read(&bucket_record_key(BUCKET)).await,
        record,
        "the photos record changed"
    );
    served.assert_no_fence("after the racing deletes").await;
    served
        .put("k2", b"another")
        .await
        .expect(200, None, "PUT /photos/k2 after the racing deletes");
}

/// (E) A delete stopped just after its fence landed is taken over by a later DELETE, which lands
/// its own fence by replacing those exact bytes. The stopped attempt, resumed, loses its removal
/// (its fence is no longer there) and is `409 OperationAborted`, leaving the later attempt's fence
/// standing, so the bucket is still held; the later attempt then removes it, `204`.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn e_a_stopped_delete_is_taken_over_and_its_removal_fails() {
    let served = start_with_bucket().await;
    let (stopped, stopped_hold) = served.delete_held_at_fence("the first delete").await;
    let first = served.store.read(&fence_key(BUCKET)).await;
    let (later, later_hold) = served.delete_held_at_fence("the later delete").await;
    let second = served.store.read(&fence_key(BUCKET)).await;
    assert_ne!(first, second, "the later delete landed its own fence");

    stopped_hold.release();
    answer(stopped, "the stopped delete").await.expect(
        409,
        Some("OperationAborted"),
        "the stopped delete, resumed after its fence was taken over",
    );
    assert_eq!(
        served.store.read(&fence_key(BUCKET)).await,
        second,
        "the stopped delete removed a fence it did not hold"
    );
    assert!(
        served
            .store
            .read(&bucket_record_key(BUCKET))
            .await
            .is_some(),
        "the stopped delete removed photos without its fence"
    );
    served
        .put("k", b"a write the later delete holds off")
        .await
        .expect(
            404,
            Some("NoSuchBucket"),
            "PUT /photos/k while the later delete holds photos",
        );
    later_hold.release();
    answer(later, "the later delete")
        .await
        .expect(204, None, "the later delete, resumed");
    served.assert_bucket_gone("after the later delete").await;
}

/// (E) As above on a bucket holding an object: the stopped attempt, resumed, finds the object and
/// loses the release of its fence (no longer there), so it answers `409 BucketNotEmpty` and leaves
/// the later attempt's fence standing; the later attempt then releases its own, `409`, and a PUT
/// succeeds.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn e_a_stopped_delete_is_taken_over_and_its_release_fails() {
    let served = start_with_bucket().await;
    served
        .put("k", b"the object")
        .await
        .expect(200, None, "PUT /photos/k");
    let (stopped, stopped_hold) = served.delete_held_at_fence("the first delete").await;
    let (later, later_hold) = served.delete_held_at_fence("the later delete").await;
    let second = served.store.read(&fence_key(BUCKET)).await;

    stopped_hold.release();
    answer(stopped, "the stopped delete").await.expect(
        409,
        Some("BucketNotEmpty"),
        "the stopped delete of photos holding k, resumed",
    );
    assert_eq!(
        served.store.read(&fence_key(BUCKET)).await,
        second,
        "the stopped delete released a fence it did not hold"
    );
    later_hold.release();
    answer(later, "the later delete").await.expect(
        409,
        Some("BucketNotEmpty"),
        "the later delete of photos holding k, resumed",
    );
    served.assert_no_fence("after both deletes").await;
    served
        .put("k2", b"another")
        .await
        .expect(200, None, "PUT /photos/k2 after both deletes");
}

/// (E) A fence a crashed delete left (bytes planted in the store) holds the bucket — a PUT is
/// `404 NoSuchBucket` — until a later DELETE takes it over: on an empty bucket that DELETE is
/// `204` and leaves nothing; on one holding an object it is `409 BucketNotEmpty` and releases the
/// fence, so a PUT then succeeds.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn e_a_stale_fence_is_taken_over_by_a_later_delete() {
    let served = start_with_bucket().await;
    served
        .store
        .plant(
            WriteBatch::new().put(fence_key(BUCKET), Bytes::from_static(STALE_TOKEN)),
            "plant a stale fence on photos",
        )
        .await;
    served
        .put("k", b"a write the stale fence holds off")
        .await
        .expect(
            404,
            Some("NoSuchBucket"),
            "PUT /photos/k under a stale fence",
        );
    served
        .delete_bucket(BUCKET)
        .await
        .expect(204, None, "DELETE /photos under a stale fence");
    served.assert_bucket_gone("after the take-over").await;

    served.create_bucket().await;
    served.put("k", b"the object").await.expect(
        200,
        None,
        "PUT /photos/k into the bucket created again",
    );
    served
        .store
        .plant(
            WriteBatch::new().put(fence_key(BUCKET), Bytes::from_static(STALE_TOKEN)),
            "plant a stale fence on photos holding k",
        )
        .await;
    served.delete_bucket(BUCKET).await.expect(
        409,
        Some("BucketNotEmpty"),
        "DELETE /photos holding k under a stale fence",
    );
    served.assert_no_fence("after the take-over").await;
    served
        .put("k2", b"another")
        .await
        .expect(200, None, "PUT /photos/k2 after the take-over");
}

/// (E) A delete that loses a step to a delete that has already removed the bucket is
/// `404 NoSuchBucket`, with nothing removed by it: one held before it lands its fence, and one held
/// before it removes the record, each while a later DELETE runs to `204`.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn e_a_delete_that_loses_to_a_finished_delete_is_no_such_bucket() {
    let served = start_with_bucket().await;
    let mut acquiring = served.store.hold(When::Before, puts(fence_key(BUCKET)));
    let mut first = served.spawn("DELETE", &format!("/{BUCKET}"), "", b"");
    reached(
        &mut acquiring,
        &mut first,
        "the first delete, before its fence",
    )
    .await;
    served
        .delete_bucket(BUCKET)
        .await
        .expect(204, None, "a later DELETE /photos");
    acquiring.release();
    answer(first, "the first delete").await.expect(
        404,
        Some("NoSuchBucket"),
        "the first delete, whose fence would land after the bucket was removed",
    );
    served.assert_bucket_gone("after both deletes").await;

    served.create_bucket().await;
    let mut removing = served
        .store
        .hold(When::Before, deletes(bucket_record_key(BUCKET)));
    let mut first = served.spawn("DELETE", &format!("/{BUCKET}"), "", b"");
    reached(
        &mut removing,
        &mut first,
        "the first delete, before its removal",
    )
    .await;
    served.delete_bucket(BUCKET).await.expect(
        204,
        None,
        "a later DELETE /photos, taking the fence over",
    );
    removing.release();
    answer(first, "the first delete").await.expect(
        404,
        Some("NoSuchBucket"),
        "the first delete, whose removal comes after the later delete's",
    );
    served.assert_bucket_gone("after both deletes").await;
}

/// Where (E) makes a delete of an empty bucket fail part-way, after its fence landed or as it
/// lands.
#[derive(Debug, Clone, Copy)]
enum Failure {
    /// The emptiness check's read of the bucket's objects fails.
    ObjectsRead,
    /// The emptiness check's read of the multipart sessions fails.
    SessionsRead,
    /// The fence lands, and its commit answers `CommitUnknownResult`.
    FenceLandedUnknown,
    /// The removal does not land, and its commit answers `CommitUnknownResult`.
    RemovalLostUnknown,
}

impl Failure {
    /// Make the store fail the next delete as this says.
    fn arm(self, store: &Hooked) {
        match self {
            Failure::ObjectsRead => store.fail_scan(&dirent_key(ROOT, &format!("{BUCKET}/"))),
            Failure::SessionsRead => store.fail_scan(b"mpu:"),
            Failure::FenceLandedUnknown => store.fail(When::After, puts(fence_key(BUCKET))),
            Failure::RemovalLostUnknown => {
                store.fail(When::Before, deletes(bucket_record_key(BUCKET)))
            }
        }
    }
}

/// (E) A delete that fails part-way leaves no fence of its own: it answers `500 InternalError`,
/// and the bucket takes writes again. A check of emptiness whose read of the objects, or of the
/// sessions, fails releases the fence; so does a commit whose outcome the store cannot report,
/// whether it landed (the fence) or not (the removal), and a release whose first attempt the store
/// could not report. A removal that landed though its outcome was unknown leaves the bucket gone,
/// record and fence.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn e_a_delete_that_fails_part_way_leaves_no_fence() {
    let served = start_with_bucket().await;
    let record = served.store.read(&bucket_record_key(BUCKET)).await;

    for failure in [
        Failure::ObjectsRead,
        Failure::SessionsRead,
        Failure::FenceLandedUnknown,
        Failure::RemovalLostUnknown,
    ] {
        let context = format!("DELETE /photos, {failure:?}");
        failure.arm(&served.store);
        served
            .delete_bucket(BUCKET)
            .await
            .expect(500, Some("InternalError"), &context);
        served.assert_no_fence(&context).await;
        assert_eq!(
            served.store.read(&bucket_record_key(BUCKET)).await,
            record,
            "{context}: the photos record changed"
        );
        served
            .put("k", b"a write after the failed delete")
            .await
            .expect(200, None, &format!("PUT /photos/k, after {context}"));
        served
            .delete("k")
            .await
            .expect(204, None, &format!("DELETE /photos/k, after {context}"));
    }

    served
        .put("k", b"an object the delete finds")
        .await
        .expect(200, None, "PUT /photos/k");
    served.store.fail(When::Before, releases_the_fence());
    let context = "DELETE /photos holding k, when its release does not land, answered unknown";
    served
        .delete_bucket(BUCKET)
        .await
        .expect(500, Some("InternalError"), context);
    served.assert_no_fence(context).await;
    served
        .put("k2", b"a write after the failed delete")
        .await
        .expect(200, None, &format!("PUT /photos/k2, after {context}"));
    for key in ["k", "k2"] {
        served
            .delete(key)
            .await
            .expect(204, None, &format!("DELETE /photos/{key}"));
    }

    served
        .store
        .fail(When::After, deletes(bucket_record_key(BUCKET)));
    let context = "DELETE /photos, when its removal lands, answered unknown";
    served
        .delete_bucket(BUCKET)
        .await
        .expect(500, Some("InternalError"), context);
    served.assert_bucket_gone(context).await;
}

/// (E) A session record the emptiness check cannot read fails the delete rather than being
/// skipped: the bucket it names is not known, so it may be this one's upload in progress. A record
/// whose value does not decode, and one whose key names no upload id (its value an `Open` upload
/// in `photos`, moved there from a real one), each answer `500 InternalError`, the delete's fence
/// released and the record kept; once they are gone the delete is `204`.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn e_a_session_record_the_delete_cannot_read_fails_the_delete() {
    let served = start_with_bucket().await;
    let record = served.store.read(&bucket_record_key(BUCKET)).await;

    let upload = served.create("k").await;
    let open = served
        .store
        .read(&session_key(&upload))
        .await
        .expect("the upload's session record");
    let unparsed = b"mpu:not-an-upload-id".to_vec();
    served
        .store
        .plant(
            WriteBatch::new()
                .require(session_key(&upload), open.clone())
                .delete(session_key(&upload))
                .put(unparsed.clone(), open),
            "move the upload's session record under a key naming no upload id",
        )
        .await;
    let torn = session_key(TORN_UPLOAD_ID);
    for (key, value, what) in [
        (
            unparsed,
            None,
            "a session record whose key names no upload id",
        ),
        (
            torn.clone(),
            Some(Bytes::from_static(b"{\"state\":\"torn")),
            "a session record whose value does not decode",
        ),
    ] {
        if let Some(value) = value {
            served
                .store
                .plant(WriteBatch::new().put(key.clone(), value), what)
                .await;
        }
        let planted = served.store.read(&key).await;
        assert!(planted.is_some(), "{what}: planted");
        let context = format!("DELETE /photos over {what}");
        served
            .delete_bucket(BUCKET)
            .await
            .expect(500, Some("InternalError"), &context);
        served.assert_no_fence(&context).await;
        assert_eq!(
            served.store.read(&bucket_record_key(BUCKET)).await,
            record,
            "{context}: the photos record changed"
        );
        assert_eq!(
            served.store.read(&key).await,
            planted,
            "{context}: the record changed"
        );
        served
            .store
            .plant(WriteBatch::new().delete(key), &format!("remove {what}"))
            .await;
    }
    served.delete_bucket(BUCKET).await.expect(
        204,
        None,
        "DELETE /photos once the records are gone",
    );
    served.assert_bucket_gone("after the delete").await;
}

/// (E) A client that hangs up on its DELETE after the fence landed does not leave the fence: the
/// delete runs on to its end. Held just after its fence landed in a bucket holding an object, the
/// DELETE's client goes away; the delete, let go on, finds the object and releases its fence, so
/// the bucket's record is unchanged and the bucket takes writes again. The held commit lives in
/// the delete, not in the request, so it is still held once the server has had time to drop the
/// request.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn e_a_delete_whose_client_hangs_up_still_ends() {
    let served = start_with_bucket().await;
    served
        .put("k", b"an object the delete finds")
        .await
        .expect(200, None, "PUT /photos/k");
    let record = served.store.read(&bucket_record_key(BUCKET)).await;
    let context = "the DELETE whose client hangs up";
    let (deleting, mut hold) = served.delete_held_at_fence(context).await;

    // The client goes away: its connection is closed.
    deleting.abort();
    let _ = deleting.await;
    let dropped = tokio::time::timeout(HANG_UP_GRACE, hold.release.closed())
        .await
        .is_ok();
    assert!(
        !dropped,
        "{context}: the delete's held commit was dropped with the request"
    );
    hold.release();

    let started = tokio::time::Instant::now();
    while !served.store.fences().await.is_empty() {
        assert!(
            started.elapsed() < DEADLINE,
            "{context}: the delete's fence still stands {DEADLINE:?} after the delete was let go on"
        );
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    assert_eq!(
        served.store.read(&bucket_record_key(BUCKET)).await,
        record,
        "{context}: the photos record changed"
    );
    served.put("k2", b"a write after the delete").await.expect(
        200,
        None,
        &format!("PUT /photos/k2, after {context}"),
    );
}

// ---- (F) terminal sessions outlive the bucket --------------------------------------------------

/// Fail unless `photos`, created again, lists no upload and answers `upload_id` `404 NoSuchUpload`.
async fn assert_upload_forgotten(served: &Served, upload_id: &str) {
    served.create_bucket().await;
    let listing = served
        .send("GET", &format!("/{BUCKET}"), "uploads", b"")
        .await;
    listing.expect(200, None, "GET /photos?uploads");
    assert!(
        listing.text().contains("<ListMultipartUploadsResult")
            && !listing.text().contains("<Upload>"),
        "the bucket created again lists no upload: {}",
        listing.text()
    );
    served.abort("k", upload_id).await.expect(
        404,
        Some("NoSuchUpload"),
        "the old upload id in the bucket created again",
    );
}

/// What an aborted upload still owes the store, counted per range: its parts' records (`part:`),
/// its in-flight staging entries (`sidx:`, none once every part committed) and its byte-mode
/// retirement obligation (`retire:bytes:s:`).
async fn owed(served: &Served, upload_id: &str) -> [usize; 3] {
    let id = UploadId::new(upload_id).expect("a well-formed upload id");
    [
        served.under(&part_range(&id)).await.len(),
        served.under(&sidx_range(&id)).await.len(),
        served
            .under(&retire_session_range(RetireMode::Bytes, &id))
            .await
            .len(),
    ]
}

/// (F) An aborted upload (`Aborting`) holding a staged part, and no object: the bucket is empty,
/// `204`, while the upload still owes its staged bytes (its part's records and its retirement
/// obligation are there). The reaper, run in process with no bucket record present, retires the
/// part's bytes to the orphan ledger, drains the obligation and only then removes the session
/// record, and the admission count drops by exactly one. Created again, the bucket lists no upload
/// and the old upload id is `404 NoSuchUpload`.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn f_an_aborted_upload_outlives_its_bucket_and_the_reaper_ends_it() {
    let served = start_with_bucket().await;
    let upload = served.create("k").await;
    served
        .upload("k", &upload, b"staged bytes the abort leaves owed")
        .await;
    served
        .abort("k", &upload)
        .await
        .expect(204, None, "AbortMultipartUpload");
    let session = served.store.session(&upload).await.expect("the session");
    assert!(
        matches!(session.state(), SessionState::Aborting {}),
        "the upload is Aborting: {:?}",
        session.state()
    );
    let counted = served.store.count().await;
    let marks = served.under(ORPHAN_PREFIX).await.len();
    let [parts, staged, obligations] = owed(&served, &upload).await;
    assert!(
        parts > 0 && obligations > 0,
        "the aborted upload owes its staged part: {parts} part, {staged} staging and \
         {obligations} retirement records"
    );

    served.delete_bucket(BUCKET).await.expect(
        204,
        None,
        "DELETE /photos holding an Aborting upload",
    );
    served.assert_bucket_gone("after the delete").await;
    assert_eq!(
        owed(&served, &upload).await,
        [parts, staged, obligations],
        "the delete touched what the aborted upload owes"
    );

    let mut passes = 0;
    while served.store.session(&upload).await.is_some() {
        assert!(
            passes < REAPER_PASSES,
            "the reaper removed session {upload} within {REAPER_PASSES} passes"
        );
        let step = reaper_pass(&served, wall_millis()).await;
        assert_ne!(step, Reconciled::Blocked, "pass {passes} was refused");
        passes += 1;
    }
    assert_eq!(
        owed(&served, &upload).await,
        [0, 0, 0],
        "the session record went while its staged bytes were still owed"
    );
    assert!(
        served.under(ORPHAN_PREFIX).await.len() > marks,
        "the reaper handed the staged part's bytes to the orphan ledger"
    );
    assert_eq!(
        served.store.count().await,
        counted - 1,
        "the reaper gave back the session's admission slot"
    );
    assert_eq!(
        served.store.read(&bucket_record_key(BUCKET)).await,
        None,
        "the reaper wrote a bucket record"
    );
    assert_upload_forgotten(&served, &upload).await;
}

/// (F) A `Completed` upload whose object was then deleted: the bucket is empty, `204`. Within the
/// session's tombstone window the reaper keeps its record; once the window (`W_TOMBSTONE_MILLIS`)
/// has passed, the reaper, with no bucket record present, removes it and the admission count drops
/// by exactly one. Created again, the bucket lists no upload and the old upload id is
/// `404 NoSuchUpload`.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn f_a_completed_upload_outlives_its_bucket_and_the_reaper_ends_it() {
    let served = start_with_bucket().await;
    let upload = served.create("k").await;
    let etag = served.upload("k", &upload, b"the one part").await;
    served
        .complete("k", &upload, &etag)
        .await
        .expect(200, None, "CompleteMultipartUpload");
    served
        .delete("k")
        .await
        .expect(204, None, "DELETE /photos/k");
    let session = served.store.session(&upload).await.expect("the session");
    assert!(
        matches!(session.state(), SessionState::Completed { .. }),
        "the upload is Completed: {:?}",
        session.state()
    );
    let counted = served.store.count().await;

    served.delete_bucket(BUCKET).await.expect(
        204,
        None,
        "DELETE /photos holding a Completed upload",
    );
    served.assert_bucket_gone("after the delete").await;

    let step = reaper_pass(&served, wall_millis()).await;
    assert_ne!(
        step,
        Reconciled::Blocked,
        "a pass within the window was refused"
    );
    assert!(
        served.store.session(&upload).await.is_some(),
        "the reaper removed the Completed session within its tombstone window"
    );
    reap_until_gone(&served, &upload, wall_millis() + W_TOMBSTONE_MILLIS + 1_000).await;
    assert_eq!(
        served.store.count().await,
        counted - 1,
        "the reaper gave back the session's admission slot"
    );
    assert_eq!(
        served.store.read(&bucket_record_key(BUCKET)).await,
        None,
        "the reaper wrote a bucket record"
    );
    assert_upload_forgotten(&served, &upload).await;
}

// ---- (G) a bucket created again is a new bucket ------------------------------------------------

/// The `photos` record now, which must exist.
async fn record_of_photos(served: &Served) -> Bytes {
    served
        .store
        .read(&bucket_record_key(BUCKET))
        .await
        .expect("the photos record")
}

/// Delete `photos`, which must be empty, and create it again in the same millisecond: the store
/// gives every bucket record [`SAME_MILLISECOND`] as its creation time. The record created again
/// must not be the record deleted, byte for byte, or a write pinned to the deleted bucket would
/// hold against the new one.
async fn delete_and_create_again(served: &Served, deleted: &Bytes, context: &str) {
    served
        .delete_bucket(BUCKET)
        .await
        .expect(204, None, &format!("{context}: DELETE /photos"));
    served.assert_bucket_gone(context).await;
    served.create_bucket().await;
    let created = record_of_photos(served).await;
    assert_eq!(
        with_creation_time(&created, SAME_MILLISECOND),
        created,
        "{context}: the record created again has the same creation time"
    );
    assert_ne!(
        &created, deleted,
        "{context}: the record created again is the deleted record, byte for byte"
    );
}

/// (G) A write pinned to a bucket before a delete removed it never lands in the bucket created
/// again under its name, even at the same creation time (two creations in one millisecond, or on
/// a clock stepped back). An object PUT held after its reads and before its commit, across the
/// delete and the creation, is `409 OperationAborted` and publishes nothing; a multipart Create
/// held the same way is `404 NoSuchBucket` and writes no session. A write made after the creation
/// lands in the new bucket.
///
/// A DeleteObject has its own leg below. A Complete has nothing to pin across a delete: its upload
/// is `Open` or `Completing`, which keeps the bucket.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn g_a_write_pinned_to_a_deleted_bucket_never_lands_in_the_bucket_created_again() {
    let served = start().await;
    served.store.fix_creation_time(SAME_MILLISECOND);
    served.create_bucket().await;

    let deleted = record_of_photos(&served).await;
    let mut writing = served.store.hold(When::Before, puts(object_dirent("k")));
    let mut writer = served.spawn("PUT", &format!("/{BUCKET}/k"), "", b"the object");
    reached(&mut writing, &mut writer, "the PUT, before its commit").await;
    delete_and_create_again(&served, &deleted, "under the held PUT").await;
    writing.release();
    answer(writer, "the held PUT").await.expect(
        409,
        Some("OperationAborted"),
        "the PUT pinned to the deleted bucket",
    );
    assert_eq!(
        served.store.read(&object_dirent("k")).await,
        None,
        "the PUT pinned to the deleted bucket published into the new one"
    );
    served.put("k", b"the object, again").await.expect(
        200,
        None,
        "PUT /photos/k into the new bucket",
    );
    served
        .delete("k")
        .await
        .expect(204, None, "DELETE /photos/k");

    let deleted = record_of_photos(&served).await;
    let mut creating = served.store.hold(When::Before, puts_under(b"mpu:"));
    let mut creator = served.spawn("POST", &format!("/{BUCKET}/k"), "uploads", b"");
    reached(&mut creating, &mut creator, "the Create, before its commit").await;
    delete_and_create_again(&served, &deleted, "under the held Create").await;
    creating.release();
    answer(creator, "the held Create").await.expect(
        404,
        Some("NoSuchBucket"),
        "the Create pinned to the deleted bucket",
    );
    assert_eq!(
        served.under(b"mpu:").await,
        Vec::new(),
        "the Create pinned to the deleted bucket wrote a session in the new one"
    );
    served.create("k").await;
}

/// (G) A DeleteObject pinned to a bucket before a delete removed it never removes an object from
/// the bucket created again under its name. Held after its reads and before its commit, the
/// DeleteObject waits while another DeleteObject removes the object, the bucket is deleted and
/// created again (at the same creation time), and an object is published under the same key in
/// the new bucket. Resumed, its commit loses, and its retry finds the bucket is not the one it
/// read: it is `409 OperationAborted`, and the new bucket's object is still there.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn g_a_delete_object_pinned_to_a_deleted_bucket_never_removes_from_the_bucket_created_again()
{
    let served = start().await;
    served.store.fix_creation_time(SAME_MILLISECOND);
    served.create_bucket().await;
    served
        .put("k", b"the first object")
        .await
        .expect(200, None, "PUT /photos/k");

    let mut removing = served.store.hold(When::Before, deletes(object_dirent("k")));
    let mut remover = served.spawn("DELETE", &format!("/{BUCKET}/k"), "", b"");
    reached(
        &mut removing,
        &mut remover,
        "the DeleteObject, before its commit",
    )
    .await;
    served
        .delete("k")
        .await
        .expect(204, None, "another DELETE /photos/k");
    let deleted = record_of_photos(&served).await;
    delete_and_create_again(&served, &deleted, "under the held DeleteObject").await;
    served.put("k", b"the replacement").await.expect(
        200,
        None,
        "PUT /photos/k into the new bucket",
    );
    let replacement = served.store.read(&object_dirent("k")).await;
    assert!(replacement.is_some(), "the replacement was published");

    removing.release();
    answer(remover, "the held DeleteObject").await.expect(
        409,
        Some("OperationAborted"),
        "the DeleteObject pinned to the deleted bucket",
    );
    assert_eq!(
        served.store.read(&object_dirent("k")).await,
        replacement,
        "the DeleteObject pinned to the deleted bucket removed the new bucket's object"
    );
    let read = served.get("k").await;
    read.expect(200, None, "GET /photos/k in the new bucket");
    assert_eq!(read.body, b"the replacement", "the new bucket's object");
}
