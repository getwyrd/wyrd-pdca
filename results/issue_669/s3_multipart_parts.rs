//! **S3 UploadPart, ListParts and ListMultipartUploads** (issue #669, the third child of #508): a
//! part is committed exactly once per accepted request, byte for byte what the client signed,
//! under the upload it names on the target it names, and nothing that is not an accepted
//! UploadPart commits or replaces a part. The two listings show what is staged, page by page,
//! with no entry lost or repeated across pages.
//!
//! Every gateway here is served in-process by the production entry point
//! `wyrd_server::cli::serve_s3`, over a real `Gateway` on a redb store in memory and chunks on a
//! temp dir, with the chunk size lowered (64 KiB, 4 KiB in one test) so a part of a few hundred
//! KiB spans several chunks. The test keeps its own handle on that store through [`Watched`],
//! which forwards every call to it and logs the call; on request it holds or doubts a **part
//! commit** (a batch that puts a `part:` key) and lets every other batch through, or answers one
//! chosen read as absent. Nothing else is stubbed: the router, the SigV4 verifier, the gateway,
//! core's staging and part commit, and the erasure-coded chunk writes all run as in production.
//! Every answer is checked as an exact status and an exact S3 error code.
//!
//! * **(A) UploadPart**: [`parts_uploaded_out_of_order_each_answer_their_own_sha256_etag`],
//!   [`a_re_uploaded_part_number_keeps_only_the_last_writers_part`],
//!   [`a_part_number_outside_1_to_10000_is_invalid_argument`],
//!   [`a_part_past_the_chunk_bound_is_entity_too_large_and_the_session_stays_usable`],
//!   [`upload_part_and_list_parts_after_abort_are_no_such_upload`],
//!   [`concurrent_parts_of_one_upload_all_commit`] and
//!   [`a_part_that_loses_a_same_number_race_is_not_a_lost_upload`].
//! * **(B) Payload integrity**: [`a_body_that_does_not_match_its_signed_digest_commits_nothing`],
//!   [`every_payload_form_commits_the_bytes_the_client_sent`] (signed `aws-chunked`, as a stock
//!   SDK streams a file, `UNSIGNED-PAYLOAD`, and a chunk signature that does not verify),
//!   [`an_aws_chunked_part_is_taken_only_from_a_body_that_ends_where_its_framing_ends`],
//!   [`a_part_body_that_sends_nothing_is_a_request_timeout`] and
//!   [`a_slow_part_body_that_keeps_sending_is_not_cut_off`]. The last two wait out the front
//!   door's real 30 s bound on a silent body, which this file cannot shorten without API the base
//!   lacks; they run beside the rest, so the file takes about 40 s.
//! * **(C) UploadPartCopy is refused before anything is staged**:
//!   [`a_copy_source_part_is_refused_before_anything_is_staged`].
//! * **(D) ListParts**: [`list_parts_pages_are_computed_and_resume_without_loss`] and
//!   [`a_completing_session_lists_its_frozen_parts_and_takes_no_new_one`].
//! * **(D2) ListMultipartUploads**: [`the_upload_listing_shows_open_and_completing_sessions_only`],
//!   [`the_upload_listing_is_paged_and_resumes_without_loss`] and
//!   [`an_upload_key_xml_cannot_carry_is_listed_only_percent_encoded`].
//! * **(E) Target and alias**: [`an_upload_id_acts_only_on_its_own_target`], and the session's
//!   clock as part of what a part is written under:
//!   [`a_part_of_an_upload_under_another_clock_is_refused_before_anything_is_reserved`].
//! * **(F) Behind the gate**: [`the_part_verbs_serve_only_once_the_reaper_is_declared`]. It lives
//!   in this file, not a binary of its own: every gateway start here goes through [`serve`], which
//!   holds a file-local lock while it sets or removes `WYRD_S3_MULTIPART_REAPER_DEPLOYED` and until
//!   the `serve_s3` it starts has answered a request, and `serve_s3` reads the variable before it
//!   serves anything. So no test changes the variable under another's start. Every gateway but
//!   (F)'s undeclared one is served with it `true`.
//! * **(H) The part commit is never dropped once sent**:
//!   [`a_dropped_upload_part_still_settles_its_part_commit`] and
//!   [`a_part_commit_left_in_doubt_answers_500`].
//!
//! Waits are deadlines on a polled condition, never a fixed sleep. On the base (#668, before
//! #669) every test fails by assertion, never by a build error, because this file uses only API
//! the base already has: the three verbs answer `501 NotImplemented` there, so the first part
//! upload or listing each test makes fails, and (H) finds no part commit to hold.

#![forbid(unsafe_code)]

use std::future::Future;
use std::net::SocketAddr;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant, SystemTime};

use async_trait::async_trait;
use aws_credential_types::Credentials as SdkCredentials;
use aws_sdk_s3::config::Region;
use aws_sdk_s3::error::DisplayErrorContext;
use aws_sdk_s3::primitives::ByteStream;
use aws_sdk_s3::Client;
use bytes::Bytes;
use futures_util::stream;
use sha2::{Digest as _, Sha256};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::oneshot;
use tokio::task::JoinHandle;
use wyrd_chunkstore_fs::FsChunkStore;
use wyrd_coordination_mem::MemCoordination;
use wyrd_core::multipart::{
    decode_part_summary, decode_session_record, mpu_key, part_key, psum_key, PartNumber,
    PartSummary, SessionRecord, SessionState, UploadId, MAX_PART_CHUNKS, PART_PREFIX, SIDX_PREFIX,
    SLOT_PREFIX,
};
use wyrd_gateway_core::{ContentHash, MultipartGateway, MultipartListPartsAnswer};
use wyrd_gateway_s3::sigv4::{
    format_amz_date, sign_with_payload_hash_and_headers, signing_key_for, Credentials,
    SignedHeaders, StreamingContext,
};
use wyrd_gateway_s3::streaming::sign_chunk;
use wyrd_metadata_redb::RedbMetadataStore;
use wyrd_server::cli::serve_s3;
use wyrd_server::Gateway;
use wyrd_traits::{
    BoxError, CommitOutcome, CommitUnknownResult, MetadataStore, Result, ScanPage, WriteBatch,
};

const ACCESS_KEY: &str = "AKIAIOSFODNN7EXAMPLE";
const SECRET_KEY: &str = "wJalrXUtnFEMI/K7MDENG/bPxRfiCYEXAMPLEKEY";
const REGION: &str = "us-east-1";

/// The variable a deployment declares its multipart reaper with.
const REAPER_DECLARATION: &str = "WYRD_S3_MULTIPART_REAPER_DEPLOYED";

/// The bucket every test addresses, a second one (E) and (D2) name, and the object most uploads
/// target.
const BUCKET: &str = "b";
const OTHER_BUCKET: &str = "b2";
const K: &str = "/b/k";

/// The chunk size the gateways here split a part into, lowered from the production 1 MiB.
const CHUNK: usize = 64 * 1024;
/// The chunk size of the part-size bound test, so a part of `MAX_PART_CHUNKS` chunks stays well
/// under a MiB.
const SMALL_CHUNK: usize = 4 * 1024;
const MIB: usize = 1024 * 1024;

/// How long one request/response exchange may take before the test fails instead of hanging.
const HTTP_TIMEOUT: Duration = Duration::from_secs(30);
/// How long the S3 front door waits on an UploadPart body that sends nothing before it refuses
/// it (`wyrd_gateway_s3`, `PART_BODY_IDLE`), which the stalled and slow-body tests wait out.
const PART_BODY_IDLE: Duration = Duration::from_secs(30);
/// How long an exchange that waits out [`PART_BODY_IDLE`] may take.
const PACED_TIMEOUT: Duration = Duration::from_secs(90);
/// How long a polled condition may take to hold.
const DEADLINE: Duration = Duration::from_secs(30);
/// How long a poll waits between two looks.
const POLL: Duration = Duration::from_millis(10);

/// An upload id never issued here, of the well-formed shape, and one that is not an upload id.
const UNKNOWN_ID: &str = "fedcba9876543210fedcba9876543210";
const MALFORMED_ID: &str = "zz";

type Backend = Gateway<Watched, FsChunkStore, MemCoordination>;

// ---- the store the test keeps a handle on ---------------------------------------------------

/// One store call [`Watched`] saw, in the order it saw them.
#[derive(Debug, Clone)]
enum Call {
    /// A point read, and what it found.
    Get { key: Vec<u8>, found: Option<Bytes> },
    /// A point read the test asked to answer as absent, although the store held the key.
    Hidden { key: Vec<u8> },
    /// A prefix read.
    Scan,
    /// A paged prefix read.
    ScanPage,
    /// A commit, as the keys it puts.
    Commit { puts: Vec<Vec<u8>> },
    /// The test released the held part commit.
    Released,
    /// The held part commit's future ran to its return.
    HeldReturned,
    /// The held part commit's future was dropped before it returned.
    HeldDropped,
}

/// A part commit the test asked [`Watched`] to hold. Once released, its batch is committed to the
/// redb store and the answer is that the outcome is unknown and the batch out of flight
/// (`may_still_commit: false`). A plain `Committed` would end core's call with no further read,
/// so it would prove nothing about who settles the commit.
struct Trap {
    /// Told the held batch once the commit is held.
    held: oneshot::Sender<WriteBatch>,
    /// The test's release.
    release: oneshot::Receiver<()>,
}

#[derive(Default)]
struct Watch {
    calls: Vec<Call>,
    /// Hold the next part commit.
    trap: Option<Trap>,
    /// Answer every part commit `CommitUnknownResult { may_still_commit: true }`, unapplied.
    doubting_parts: bool,
    /// A key whose next read answers absent.
    hidden: Option<Vec<u8>>,
}

/// The gateway's metadata store: the redb store in memory, which this wrapper forwards every call
/// to and which the test reads directly. It logs every call the gateway makes, and holds or doubts
/// part commits on request, letting the setup, reservation, intent, renewal and compensation
/// batches through.
#[derive(Clone)]
struct Watched {
    inner: Arc<RedbMetadataStore>,
    watch: Arc<Mutex<Watch>>,
}

/// Logs how a held commit's future ended: run to its return, or dropped before it.
struct HeldCommit {
    watch: Arc<Mutex<Watch>>,
    returned: bool,
}

impl Drop for HeldCommit {
    fn drop(&mut self) {
        let call = if self.returned {
            Call::HeldReturned
        } else {
            Call::HeldDropped
        };
        lock(&self.watch).calls.push(call);
    }
}

fn lock(watch: &Mutex<Watch>) -> MutexGuard<'_, Watch> {
    watch.lock().unwrap_or_else(PoisonError::into_inner)
}

fn unknown(may_still_commit: bool) -> BoxError {
    Box::new(CommitUnknownResult {
        backend: "test",
        code: None,
        detail: "the test's store wrapper".to_string(),
        may_still_commit,
    })
}

/// Whether `batch` is a part commit: the one batch of an UploadPart that puts a `part:` key.
fn puts_a_part(batch: &WriteBatch) -> bool {
    batch
        .puts
        .iter()
        .any(|(key, _)| key.starts_with(PART_PREFIX))
}

impl Watched {
    fn new(inner: RedbMetadataStore) -> Self {
        Self {
            inner: Arc::new(inner),
            watch: Arc::default(),
        }
    }

    fn log(&self, call: Call) {
        lock(&self.watch).calls.push(call);
    }

    /// Where the log stands now.
    fn mark(&self) -> usize {
        lock(&self.watch).calls.len()
    }

    /// Every call logged since `mark`.
    fn calls_since(&self, mark: usize) -> Vec<Call> {
        lock(&self.watch).calls[mark..].to_vec()
    }

    /// The keys each commit logged since `mark` puts, one entry per commit.
    fn commits_since(&self, mark: usize) -> Vec<Vec<Vec<u8>>> {
        self.calls_since(mark)
            .into_iter()
            .filter_map(|call| match call {
                Call::Commit { puts } => Some(puts),
                _ => None,
            })
            .collect()
    }

    /// How many part commits were sent since `mark`.
    fn part_commits_since(&self, mark: usize) -> usize {
        self.commits_since(mark)
            .iter()
            .filter(|puts| puts.iter().any(|key| key.starts_with(PART_PREFIX)))
            .count()
    }

    /// Hold the next part commit: the receiver hears its batch once it is held, and the sender
    /// releases it.
    fn hold_next_part_commit(&self) -> (oneshot::Receiver<WriteBatch>, oneshot::Sender<()>) {
        let (held, on_held) = oneshot::channel();
        let (release, on_release) = oneshot::channel();
        lock(&self.watch).trap = Some(Trap {
            held,
            release: on_release,
        });
        (on_held, release)
    }

    /// From now on, answer every part commit as possibly still landing, and apply none.
    fn doubt_part_commits(&self) {
        lock(&self.watch).doubting_parts = true;
    }

    /// Answer the next read of `key` as absent, whatever the store holds: one interleaving, made
    /// repeatable. Every read after it is ordinary.
    fn hide_next_read(&self, key: Vec<u8>) {
        lock(&self.watch).hidden = Some(key);
    }

    /// The held commit's future: it waits for the release, then applies the batch inside this
    /// future and answers that the outcome is unknown.
    async fn held(&self, batch: WriteBatch, trap: Trap) -> Result<CommitOutcome> {
        let mut guard = HeldCommit {
            watch: Arc::clone(&self.watch),
            returned: false,
        };
        let _ = trap.held.send(batch.clone());
        let release = trap.release.await;
        self.log(Call::Released);
        let answer = match release {
            Err(_) => Err("the test went away without releasing a held commit".into()),
            Ok(()) => match self.inner.commit(batch).await {
                Ok(CommitOutcome::Committed) => Err(unknown(false)),
                other => {
                    Err(format!("a held batch did not apply at its release: {other:?}").into())
                }
            },
        };
        guard.returned = true;
        answer
    }

    // ---- the test's own reads and writes, straight to the redb store (not logged) ----

    /// The session record of `upload_id`, if any.
    async fn session(&self, upload_id: &str) -> Option<Bytes> {
        self.inner
            .get(&session_key(upload_id))
            .await
            .expect("read the session")
    }

    /// The decoded session record of `upload_id`, which must exist.
    async fn record(&self, upload_id: &str) -> SessionRecord {
        let bytes = self
            .session(upload_id)
            .await
            .unwrap_or_else(|| panic!("upload {upload_id} has no mpu: record"));
        decode_session_record(&bytes).expect("a canonical session record")
    }

    /// The `psum:` summary of part `part_number` of `upload_id`, if one is committed.
    async fn summary(&self, upload_id: &str, part_number: u32) -> Option<PartSummary> {
        let number = PartNumber::new(part_number).expect("a part number in range");
        let key = psum_key(&upload_id_of(upload_id), number);
        let bytes = self.inner.get(&key).await.expect("read the part summary")?;
        Some(decode_part_summary(&bytes).expect("a canonical part summary"))
    }

    /// Commit `batch` straight to the redb store, which must take it.
    async fn plant(&self, batch: WriteBatch, what: &str) {
        let outcome = self.inner.commit(batch).await.expect(what);
        assert_eq!(outcome, CommitOutcome::Committed, "{what}");
    }

    async fn seed_bucket(&self, name: &str) {
        let key = format!("bucket:{name}").into_bytes();
        let value = format!("{{\"name\":\"{name}\",\"created_millis\":0}}").into_bytes();
        self.plant(WriteBatch::new().put(key, value), "commit bucket marker")
            .await;
    }

    /// Plant upload `upload_id`'s session, `Open@0` as Create wrote it, at `epoch` with `attempts`
    /// and the state `state` spells for its record, as the canonical bytes core decodes.
    async fn restate(
        &self,
        upload_id: &str,
        epoch: u64,
        attempts: u32,
        state: impl FnOnce(&SessionRecord) -> String,
    ) {
        let open = self.session(upload_id).await.expect("a session to plant");
        let record = decode_session_record(&open).expect("a canonical session record");
        let text = std::str::from_utf8(&open).expect("a session record is JSON text");
        let tail = "\"epoch\":0,\"attempts\":0,\"state\":{\"kind\":\"Open\"}}";
        let head = text
            .strip_suffix(tail)
            .unwrap_or_else(|| panic!("not the Open@0 record Create writes: {text}"));
        let planted = Bytes::from(format!(
            "{head}\"epoch\":{epoch},\"attempts\":{attempts},\"state\":{}}}",
            state(&record)
        ));
        let decoded = decode_session_record(&planted).expect("the planted record is canonical");
        assert_eq!(decoded.epoch(), epoch);
        let batch = WriteBatch::new()
            .require(session_key(upload_id), open)
            .put(session_key(upload_id), planted);
        self.plant(batch, &format!("plant upload {upload_id}"))
            .await;
    }
}

#[async_trait]
impl MetadataStore for Watched {
    async fn get(&self, key: &[u8]) -> Result<Option<Bytes>> {
        let hidden = {
            let mut watch = lock(&self.watch);
            let hide = watch.hidden.as_deref() == Some(key);
            if hide {
                watch.hidden = None;
            }
            hide
        };
        if hidden {
            self.log(Call::Hidden { key: key.to_vec() });
            return Ok(None);
        }
        let found = self.inner.get(key).await?;
        self.log(Call::Get {
            key: key.to_vec(),
            found: found.clone(),
        });
        Ok(found)
    }

    async fn scan(&self, prefix: &[u8]) -> Result<Vec<(Vec<u8>, Bytes)>> {
        self.log(Call::Scan);
        self.inner.scan(prefix).await
    }

    async fn scan_page(
        &self,
        prefix: &[u8],
        after: Option<&[u8]>,
        limit: usize,
    ) -> Result<ScanPage> {
        self.log(Call::ScanPage);
        self.inner.scan_page(prefix, after, limit).await
    }

    async fn commit(&self, batch: WriteBatch) -> Result<CommitOutcome> {
        let part = puts_a_part(&batch);
        let (doubted, trap) = {
            let mut watch = lock(&self.watch);
            watch.calls.push(Call::Commit {
                puts: batch.puts.iter().map(|(key, _)| key.clone()).collect(),
            });
            let trap = if part { watch.trap.take() } else { None };
            (part && watch.doubting_parts, trap)
        };
        if doubted {
            return Err(unknown(true));
        }
        match trap {
            Some(trap) => self.held(batch, trap).await,
            None => self.inner.commit(batch).await,
        }
    }
}

// ---- the served gateway -----------------------------------------------------------------------

/// Whether the deployment a gateway is served in declares the multipart reaper.
#[derive(Debug, Clone, Copy)]
enum Reaper {
    Declared,
    Undeclared,
}

fn credentials() -> Credentials {
    Credentials {
        access_key_id: ACCESS_KEY.to_string(),
        secret_access_key: SECRET_KEY.to_string(),
    }
}

/// A gateway serving on loopback, and the test's handles on it.
struct Served {
    addr: SocketAddr,
    /// The gateway's store, which the test reads and plants records in.
    store: Watched,
    /// The gateway itself, for the calls (H) makes at the adapter boundary.
    gateway: Arc<Backend>,
    /// The serving task, cancelled when this is dropped.
    server: JoinHandle<()>,
    /// The chunk store's directory, which must outlive every gateway over it.
    dir: Arc<tempfile::TempDir>,
}

impl Drop for Served {
    fn drop(&mut self) {
        self.server.abort();
    }
}

/// A fresh store with bucket `b`, served at [`CHUNK`] with the reaper declared.
async fn start() -> Served {
    start_sized(CHUNK).await
}

/// A fresh store with bucket `b`, served at `chunk_size` with the reaper declared.
async fn start_sized(chunk_size: usize) -> Served {
    let dir = Arc::new(tempfile::tempdir().expect("temp dir"));
    let store = Watched::new(RedbMetadataStore::in_memory().expect("redb"));
    store.seed_bucket(BUCKET).await;
    serve(store, dir, chunk_size, Reaper::Declared).await
}

/// **The one way this file starts a gateway**: over `store` and the chunks under `dir`, split at
/// `chunk_size`, served through `serve_s3` in a deployment that declares the reaper or not, and
/// answering by the time this returns.
///
/// `serve_s3` reads `WYRD_S3_MULTIPART_REAPER_DEPLOYED` once, first, before it serves anything
/// (`crates/server/src/cli/s3_role.rs`, `serve_s3`). So this holds a file-local lock from setting
/// or removing the variable until the gateway has answered a request, after that read: no start
/// changes the variable while another start is between its own setting and that read.
async fn serve(
    store: Watched,
    dir: Arc<tempfile::TempDir>,
    chunk_size: usize,
    reaper: Reaper,
) -> Served {
    static STARTING: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());
    let starting = STARTING.lock().await;
    match reaper {
        Reaper::Declared => std::env::set_var(REAPER_DECLARATION, "true"),
        Reaper::Undeclared => std::env::remove_var(REAPER_DECLARATION),
    }
    let gateway = Arc::new(
        Gateway::new(
            store.clone(),
            FsChunkStore::open(dir.path()).expect("fs store"),
            MemCoordination::new(),
        )
        .with_chunk_size(chunk_size),
    );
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
    // `serve_s3` reads the declaration and recovers the store before it serves, so once a request
    // is answered the read is done and nothing of the start-up is left to commit.
    let probe = send(addr, "GET", "/b/no-such-key", "", b"").await;
    assert_eq!(probe.status, 404, "the probe GET: {}", probe.text());
    drop(starting);
    served
}

impl Served {
    /// `CreateMultipartUpload` of the object at `path`, which must succeed: its upload id.
    async fn create(&self, path: &str) -> String {
        let reply = send(self.addr, "POST", path, "uploads", b"").await;
        reply.expect(200, None, &format!("CreateMultipartUpload {path}"));
        reply
            .element("UploadId")
            .unwrap_or_else(|| panic!("no <UploadId> in {}", reply.text()))
    }

    /// `AbortMultipartUpload` of `upload_id` on the object at `path`.
    async fn abort(&self, path: &str, upload_id: &str) -> Reply {
        let query = format!("uploadId={upload_id}");
        send(self.addr, "DELETE", path, &query, b"").await
    }

    /// `UploadPart` of `bytes` as part `part_number` of `upload_id` on the object at `path`,
    /// signed over `bytes`.
    async fn upload(&self, path: &str, upload_id: &str, part_number: u32, bytes: &[u8]) -> Reply {
        let query = format!("partNumber={part_number}&uploadId={upload_id}");
        send(self.addr, "PUT", path, &query, bytes).await
    }

    /// `ListParts` of `upload_id` on the object at `path`, with the parameters `extra`.
    async fn list(&self, path: &str, upload_id: &str, extra: &str) -> Reply {
        let query = if extra.is_empty() {
            format!("uploadId={upload_id}")
        } else {
            format!("{extra}&uploadId={upload_id}")
        };
        send(self.addr, "GET", path, &query, b"").await
    }

    /// The whole part set ListParts answers for `upload_id` on `path`, which must be one page.
    async fn listed_parts(&self, path: &str, upload_id: &str) -> Vec<WirePart> {
        let reply = self.list(path, upload_id, "").await;
        reply.expect(200, None, &format!("ListParts of {upload_id} on {path}"));
        assert_eq!(
            reply.element("IsTruncated").as_deref(),
            Some("false"),
            "the whole part set on one page: {}",
            reply.text()
        );
        parts_of(&reply)
    }

    /// `ListMultipartUploads` of `bucket`, with the parameters `extra`.
    async fn uploads(&self, bucket: &str, extra: &str) -> Reply {
        let query = if extra.is_empty() {
            "uploads".to_string()
        } else {
            format!("uploads&{extra}")
        };
        send(self.addr, "GET", &format!("/{bucket}"), &query, b"").await
    }
}

/// A real `aws-sdk-s3` client pointed at the loopback gateway, with retries off so every answer
/// is the gateway's first.
fn sdk_client(addr: SocketAddr) -> Client {
    let http_client = aws_smithy_http_client::Builder::new().build_http();
    let config = aws_sdk_s3::Config::builder()
        .behavior_version_latest()
        .region(Region::new(REGION))
        .endpoint_url(format!("http://{addr}"))
        .credentials_provider(SdkCredentials::new(
            ACCESS_KEY, SECRET_KEY, None, None, "static",
        ))
        .http_client(http_client)
        .force_path_style(true)
        .retry_config(aws_sdk_s3::config::retry::RetryConfig::disabled())
        .stalled_stream_protection(aws_sdk_s3::config::StalledStreamProtectionConfig::disabled())
        .build();
    Client::from_conf(config)
}

/// A Create of `key` in bucket `b` over the SDK, which must succeed: its upload id.
async fn sdk_create(s3: &Client, key: &str) -> String {
    s3.create_multipart_upload()
        .bucket(BUCKET)
        .key(key)
        .send()
        .await
        .unwrap_or_else(|err| panic!("CreateMultipartUpload {key}: {}", DisplayErrorContext(&err)))
        .upload_id()
        .expect("the answer names an upload id")
        .to_string()
}

/// An UploadPart of `bytes` as part `part_number` over the SDK, which must succeed: its ETag.
async fn sdk_upload(s3: &Client, upload_id: &str, part_number: i32, bytes: &[u8]) -> String {
    s3.upload_part()
        .bucket(BUCKET)
        .key("k")
        .upload_id(upload_id)
        .part_number(part_number)
        .body(ByteStream::from(bytes.to_vec()))
        .send()
        .await
        .unwrap_or_else(|err| {
            panic!(
                "UploadPart {part_number} of {} bytes: {}",
                bytes.len(),
                DisplayErrorContext(&err)
            )
        })
        .e_tag()
        .unwrap_or_else(|| panic!("UploadPart {part_number} answered no ETag"))
        .to_string()
}

/// The whole part set of `upload_id` on `/b/k`, read over the SDK in one ListParts.
async fn sdk_parts(s3: &Client, upload_id: &str) -> Vec<WirePart> {
    let listed = s3
        .list_parts()
        .bucket(BUCKET)
        .key("k")
        .upload_id(upload_id)
        .send()
        .await
        .unwrap_or_else(|err| panic!("ListParts: {}", DisplayErrorContext(&err)));
    assert_eq!(listed.is_truncated(), Some(false), "one page");
    listed.parts().iter().map(sdk_part).collect()
}

fn sdk_part(part: &aws_sdk_s3::types::Part) -> WirePart {
    WirePart {
        number: u32::try_from(part.part_number().expect("a part number")).expect("positive"),
        etag: part.e_tag().expect("an ETag").to_string(),
        size: u64::try_from(part.size().expect("a size")).expect("not negative"),
    }
}

// ---- the wire -----------------------------------------------------------------------------------

/// One HTTP response: its status, its headers, and its de-framed body.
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
        element_in(&self.text(), name)
    }

    /// Fail unless this is `status` with S3 error code `code` (`None`: no error body).
    fn expect(&self, status: u16, code: Option<&str>, context: &str) {
        assert_eq!(
            (self.status, self.element("Code").as_deref()),
            (status, code),
            "{context}: {}",
            self.text()
        );
    }

    /// Fail unless this is the `<Message>` of an error that names `what`.
    fn expect_message_naming(&self, what: &str, context: &str) {
        let message = self
            .element("Message")
            .unwrap_or_else(|| panic!("{context}: no <Message> in {}", self.text()));
        assert!(
            message.contains(what),
            "{context}: the message names {what}: {message:?}"
        );
    }
}

/// The text of the first `<name>` element of `text`, if any.
fn element_in(text: &str, name: &str) -> Option<String> {
    let open = format!("<{name}>");
    let close = format!("</{name}>");
    let start = text.find(&open)? + open.len();
    let end = start + text[start..].find(&close)?;
    Some(text[start..end].to_string())
}

/// The `x-amz-date` of a request signed now.
fn amz_date() -> String {
    // wall-clock exempt (test crate): a SigV4 request date must be the real clock the gateway
    // checks a signature's freshness against; no lifecycle under test reads it.
    #[allow(clippy::disallowed_methods)]
    let now = SystemTime::now();
    format_amz_date(now)
}

/// Send one SigV4-signed request whose payload hash is `body`'s own.
async fn send(addr: SocketAddr, method: &str, path: &str, query: &str, body: &[u8]) -> Reply {
    send_signed(addr, method, path, query, &sha256_hex(body), &[], body).await
}

/// Send `method` on `path` with `query`, signed as carrying a payload that hashes to
/// `payload_hash` and with the headers `signed_extra` signed beside the usual ones, then send
/// `body` (whatever it hashes to) and read the whole response. `path` and `query` go on the wire
/// exactly as given and are signed as given.
async fn send_signed(
    addr: SocketAddr,
    method: &str,
    path: &str,
    query: &str,
    payload_hash: &str,
    signed_extra: &[(&str, &str)],
    body: &[u8],
) -> Reply {
    let signed = sign_with_payload_hash_and_headers(
        method,
        path,
        query,
        &addr.to_string(),
        &amz_date(),
        payload_hash,
        signed_extra,
        &credentials(),
        REGION,
        "s3",
    );
    let length = body.len().to_string();
    let mut headers = vec![("content-length", length.as_str())];
    headers.extend_from_slice(signed_extra);
    let raw = exchange(
        addr,
        &head(addr, method, path, query, &signed, &headers),
        body,
    )
    .await;
    parse_response(&raw, method == "HEAD").unwrap_or_else(|e| {
        panic!(
            "{method} {path}?{query}: {e}\nraw response: {}",
            String::from_utf8_lossy(&raw)
        )
    })
}

/// The head of a request signed as `signed`, with the headers `headers` beside the signed ones,
/// ending in its blank line.
fn head(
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

/// Write `head` and `body` to a fresh connection and read every byte the server sends before it
/// closes. Bounded: a server that never closes fails the test instead of hanging it.
async fn exchange(addr: SocketAddr, head: &str, body: &[u8]) -> Vec<u8> {
    let talk = async {
        let mut stream = TcpStream::connect(addr).await.expect("connect");
        stream.write_all(head.as_bytes()).await.expect("write head");
        stream.write_all(body).await.expect("write body");
        let mut raw = Vec::new();
        // A server that answers before it has read the whole body may reset the connection
        // rather than close it: what arrived before the reset is the answer.
        let _ = stream.read_to_end(&mut raw).await;
        raw
    };
    tokio::time::timeout(HTTP_TIMEOUT, talk)
        .await
        .unwrap_or_else(|_| panic!("no end of the response within {HTTP_TIMEOUT:?}: {head}"))
}

/// Write `head`, then each of `pieces` after its delay, then, when `close_write`, close the
/// sending half of the connection; read every byte the server sends before it closes, and parse
/// it. A write that fails ends the sending: a server that answered early may have closed first,
/// and what it sent is the answer. Bounded by [`PACED_TIMEOUT`].
async fn exchange_paced(
    addr: SocketAddr,
    head: &str,
    pieces: Vec<(Duration, Vec<u8>)>,
    close_write: bool,
) -> Reply {
    let talk = async {
        let mut stream = TcpStream::connect(addr).await.expect("connect");
        stream.write_all(head.as_bytes()).await.expect("write head");
        for (gap, piece) in pieces {
            tokio::time::sleep(gap).await;
            if stream.write_all(&piece).await.is_err() {
                break;
            }
        }
        if close_write {
            let _ = stream.shutdown().await;
        }
        let mut raw = Vec::new();
        let _ = stream.read_to_end(&mut raw).await;
        raw
    };
    let raw = tokio::time::timeout(PACED_TIMEOUT, talk)
        .await
        .unwrap_or_else(|_| panic!("no end of the response within {PACED_TIMEOUT:?}: {head}"));
    parse_response(&raw, false).unwrap_or_else(|e| {
        panic!(
            "{head}: {e}\nraw response: {}",
            String::from_utf8_lossy(&raw)
        )
    })
}

/// A signed `aws-chunked` UploadPart of `object` as part `part_number` of `upload_id` on `/b/k`,
/// as a stock SDK streams one (`STREAMING-AWS4-HMAC-SHA256-PAYLOAD`): framed in chunks of `frame`
/// bytes, each chunk's signature chained off the request's seed signature, then the terminating
/// zero-length chunk. With `tampered` set, that chunk's signature is not the one its bytes sign.
struct ChunkedPart {
    query: String,
    signed: SignedHeaders,
    decoded_len: String,
    framed: Vec<u8>,
}

impl ChunkedPart {
    fn new(
        addr: SocketAddr,
        upload_id: &str,
        part_number: u32,
        object: &[u8],
        frame: usize,
        tampered: Option<usize>,
    ) -> Self {
        let query = format!("partNumber={part_number}&uploadId={upload_id}");
        let amz_date = amz_date();
        let date = &amz_date[..8];
        let decoded_len = object.len().to_string();
        let signed = sign_with_payload_hash_and_headers(
            "PUT",
            K,
            &query,
            &addr.to_string(),
            &amz_date,
            "STREAMING-AWS4-HMAC-SHA256-PAYLOAD",
            &[
                ("content-encoding", "aws-chunked"),
                ("x-amz-decoded-content-length", &decoded_len),
            ],
            &credentials(),
            REGION,
            "s3",
        );
        let (_, seed) = signed
            .authorization
            .rsplit_once("Signature=")
            .expect("the Authorization header ends in its signature");
        let ctx = StreamingContext {
            seed_signature: seed.to_string(),
            signing_key: signing_key_for(SECRET_KEY, date, REGION, "s3"),
            date_time: amz_date.clone(),
            scope: format!("{date}/{REGION}/s3/aws4_request"),
            signed: true,
            trailer: None,
            decoded_content_length: Some(object.len() as u64),
        };
        let mut framed = Vec::new();
        let mut previous = ctx.seed_signature.clone();
        for (index, data) in object.chunks(frame).chain([&[][..]]).enumerate() {
            let signature = sign_chunk(&ctx, &previous, data);
            let sent = if tampered == Some(index) {
                sign_chunk(&ctx, &previous, b"other bytes")
            } else {
                signature.clone()
            };
            framed.extend_from_slice(
                format!("{:x};chunk-signature={sent}\r\n", data.len()).as_bytes(),
            );
            framed.extend_from_slice(data);
            framed.extend_from_slice(b"\r\n");
            previous = signature;
        }
        Self {
            query,
            signed,
            decoded_len,
            framed,
        }
    }

    /// The request head, declaring `content_length` bytes of body.
    fn head(&self, addr: SocketAddr, content_length: usize) -> String {
        let content_length = content_length.to_string();
        head(
            addr,
            "PUT",
            K,
            &self.query,
            &self.signed,
            &[
                ("content-length", &content_length),
                ("content-encoding", "aws-chunked"),
                ("x-amz-decoded-content-length", &self.decoded_len),
            ],
        )
    }

    /// Send the framed body whole, declared at its own length.
    async fn send(&self, addr: SocketAddr) -> Reply {
        let raw = exchange(addr, &self.head(addr, self.framed.len()), &self.framed).await;
        parse_response(&raw, false).unwrap_or_else(|e| {
            panic!(
                "aws-chunked UploadPart: {e}\nraw response: {}",
                String::from_utf8_lossy(&raw)
            )
        })
    }
}

fn find(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    haystack.windows(needle.len()).position(|w| w == needle)
}

/// Parse one HTTP/1.1 response whose framing must prove the body whole: a `content-length`
/// equal to the bytes received, or a chunked body that ends exactly at its final CRLF. A HEAD,
/// `204` or `304` has no body at all. The rules of `s3_multipart_sessions.rs`'s parser; a test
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
    let bodyless = head_only || status == 204 || status == 304;
    let body = if bodyless {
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

// ---- helpers ------------------------------------------------------------------------------------

/// One part as a listing names it: its number, its quoted ETag, its size.
#[derive(Debug, Clone, PartialEq, Eq)]
struct WirePart {
    number: u32,
    etag: String,
    size: u64,
}

/// The part `bytes` uploaded as `number` must list as: its own SHA-256, quoted.
fn wire_part(number: u32, bytes: &[u8]) -> WirePart {
    WirePart {
        number,
        etag: quoted_sha256(bytes),
        size: bytes.len() as u64,
    }
}

/// The `<Part>` entries of a `ListPartsResult`, in document order.
fn parts_of(reply: &Reply) -> Vec<WirePart> {
    let text = reply.text();
    text.split("<Part>")
        .skip(1)
        .map(|entry| {
            let entry = &entry[..entry.find("</Part>").expect("a closed <Part>")];
            let field = |name: &str| {
                element_in(entry, name)
                    .unwrap_or_else(|| panic!("a <Part> with no <{name}>: {entry}"))
            };
            WirePart {
                number: field("PartNumber").parse().expect("a part number"),
                etag: field("ETag").replace("&quot;", "\""),
                size: field("Size").parse().expect("a size"),
            }
        })
        .collect()
}

/// The `(Key, UploadId)` of each `<Upload>` of a `ListMultipartUploadsResult`, in document order.
fn uploads_of(reply: &Reply) -> Vec<(String, String)> {
    let text = reply.text();
    text.split("<Upload>")
        .skip(1)
        .map(|entry| {
            let entry = &entry[..entry.find("</Upload>").expect("a closed <Upload>")];
            let field = |name: &str| {
                element_in(entry, name)
                    .unwrap_or_else(|| panic!("an <Upload> with no <{name}>: {entry}"))
            };
            (field("Key"), field("UploadId"))
        })
        .collect()
}

/// `len` bytes of a pattern seeded by `seed`: two seeds give two different bodies.
fn body(seed: u8, len: usize) -> Vec<u8> {
    let mut state = 0x9e37_79b9_7f4a_7c15_u64 ^ u64::from(seed).wrapping_mul(0x0100_0000_01b3);
    (0..len)
        .map(|_| {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            state.to_le_bytes()[3]
        })
        .collect()
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

/// The lowercase-hex SHA-256 of `bytes`.
fn sha256_hex(bytes: &[u8]) -> String {
    hex(&Sha256::digest(bytes))
}

/// The ETag an UploadPart of `bytes` must answer: that part's own SHA-256, lowercase hex, quoted.
/// Never the composed `<hex>-<n>` multipart form and never an MD5 (32 hex characters).
fn quoted_sha256(bytes: &[u8]) -> String {
    format!("\"{}\"", sha256_hex(bytes))
}

fn upload_id_of(upload_id: &str) -> UploadId {
    UploadId::new(upload_id).expect("a well-formed upload id")
}

fn session_key(upload_id: &str) -> Vec<u8> {
    mpu_key(&upload_id_of(upload_id))
}

fn part_key_of(upload_id: &str, part_number: u32) -> Vec<u8> {
    let number = PartNumber::new(part_number).expect("a part number in range");
    part_key(&upload_id_of(upload_id), number)
}

fn is_open(record: &SessionRecord) -> bool {
    matches!(record.state(), SessionState::Open {})
}

/// Poll `probe` until it answers `Some`, failing at [`DEADLINE`].
async fn eventually<T, F, Fut>(what: &str, mut probe: F) -> T
where
    F: FnMut() -> Fut,
    Fut: Future<Output = Option<T>>,
{
    let deadline = Instant::now() + DEADLINE;
    loop {
        if let Some(found) = probe().await {
            return found;
        }
        assert!(Instant::now() < deadline, "{what}: not within {DEADLINE:?}");
        tokio::time::sleep(POLL).await;
    }
}

/// The `Completing` state of a fence at `epoch`, publishing to the session's own target.
fn completing(record: &SessionRecord, epoch: u64) -> String {
    let name = serde_json::to_string(record.object()).expect("a name is a JSON string");
    format!(
        "{{\"kind\":\"Completing\",\"fenced_at_millis\":{},\"segments_written\":0,\
         \"publish_target\":{{\"parent\":{},\"name\":{name},\"epoch\":{epoch}}}}}",
        record.created_at_millis() + 1,
        record.parent()
    )
}

/// A `Completed` state, published as some generation of some inode.
fn completed(record: &SessionRecord) -> String {
    format!(
        "{{\"kind\":\"Completed\",\"completion\":{{\"inode\":7,\"version\":1,\"etag\":\"{}-1\",\
         \"completed_at_millis\":{},\"complete_fingerprint\":\"{}\"}}}}",
        "ab".repeat(32),
        record.created_at_millis() + 2,
        "cd".repeat(32)
    )
}

// ---- (A) UploadPart -----------------------------------------------------------------------------

/// **(A)** Parts uploaded out of order with `aws-sdk-s3` each answer `200` with their own SHA-256,
/// quoted: part 3 shorter than one chunk, part 1 of 5 MiB + 7 B (80 whole chunks and one of 7
/// bytes, so not a whole multiple of the chunk size), part 2 exactly two chunks. ListParts names
/// them ascending with those sizes and ETags, and each part's committed summary counts the chunks
/// its body spans, so the multi-chunk path ran.
#[tokio::test]
async fn parts_uploaded_out_of_order_each_answer_their_own_sha256_etag() {
    let served = start().await;
    let s3 = sdk_client(served.addr);
    let upload_id = sdk_create(&s3, "k").await;

    let three = body(3, 1000);
    let one = body(1, 5 * MIB + 7);
    let two = body(2, 2 * CHUNK);
    for (number, bytes) in [(3, &three), (1, &one), (2, &two)] {
        let etag = sdk_upload(&s3, &upload_id, number, bytes).await;
        assert_eq!(
            etag,
            quoted_sha256(bytes),
            "part {number}'s ETag is its own SHA-256, quoted"
        );
    }

    let expected = vec![wire_part(1, &one), wire_part(2, &two), wire_part(3, &three)];
    assert_eq!(sdk_parts(&s3, &upload_id).await, expected, "over the SDK");
    assert_eq!(
        served.listed_parts(K, &upload_id).await,
        expected,
        "over the wire"
    );

    for (number, bytes, chunks) in [(1, &one, 81), (2, &two, 2), (3, &three, 1)] {
        let summary = served
            .store
            .summary(&upload_id, number)
            .await
            .unwrap_or_else(|| panic!("part {number} has no committed summary"));
        assert_eq!(
            (summary.chunks, summary.len),
            (chunks, bytes.len() as u64),
            "part {number}: {} bytes at {CHUNK}-byte chunks",
            bytes.len()
        );
    }
}

/// **(A)** Uploading a part number again replaces it: the last writer's bytes are the part, with
/// its ETag and size, and the number still holds one part.
#[tokio::test]
async fn a_re_uploaded_part_number_keeps_only_the_last_writers_part() {
    let served = start().await;
    let s3 = sdk_client(served.addr);
    let upload_id = sdk_create(&s3, "k").await;

    let first = body(11, 3 * CHUNK + 1);
    let last = body(12, CHUNK + 9);
    let kept = body(13, 100);
    assert_eq!(
        sdk_upload(&s3, &upload_id, 2, &first).await,
        quoted_sha256(&first)
    );
    assert_eq!(
        sdk_upload(&s3, &upload_id, 1, &kept).await,
        quoted_sha256(&kept)
    );
    assert_eq!(
        sdk_upload(&s3, &upload_id, 2, &last).await,
        quoted_sha256(&last),
        "the re-upload answers its own ETag"
    );

    assert_eq!(
        sdk_parts(&s3, &upload_id).await,
        vec![wire_part(1, &kept), wire_part(2, &last)],
        "part 2 is the last writer's, and part 1 is untouched"
    );
    let summary = served.store.summary(&upload_id, 2).await.expect("part 2");
    assert_eq!(
        (summary.chunks, summary.len),
        (2, last.len() as u64),
        "the committed record is the re-upload's"
    );
}

/// **(A)** A part number outside `1..=10000` is `400 InvalidArgument`, checked before the upload
/// id (an unknown upload answers the same), and sends no commit. The edges `1` and `10000` are
/// parts like any other.
#[tokio::test]
async fn a_part_number_outside_1_to_10000_is_invalid_argument() {
    let served = start().await;
    let upload_id = served.create(K).await;

    let mark = served.store.mark();
    for number in [0, 10_001] {
        for id in [upload_id.as_str(), UNKNOWN_ID] {
            served.upload(K, id, number, b"part bytes").await.expect(
                400,
                Some("InvalidArgument"),
                &format!("UploadPart {number} of upload {id}"),
            );
        }
    }
    assert!(
        served.store.commits_since(mark).is_empty(),
        "a refused part number sends no commit"
    );
    assert_eq!(served.listed_parts(K, &upload_id).await, vec![]);

    let first = body(21, CHUNK + 1);
    let last = body(22, 10);
    for (number, bytes) in [(1, &first), (10_000, &last)] {
        let reply = served.upload(K, &upload_id, number, bytes).await;
        reply.expect(200, None, &format!("UploadPart {number}"));
        assert_eq!(reply.header("etag"), Some(quoted_sha256(bytes)));
    }
    assert_eq!(
        served.listed_parts(K, &upload_id).await,
        vec![wire_part(1, &first), wire_part(10_000, &last)]
    );
}

/// **(A)** A part of exactly `MAX_PART_CHUNKS` chunks commits; one byte more is `400
/// EntityTooLarge`, commits no part, and leaves the session usable: the next valid part commits.
/// At 4 KiB chunks the bound is about 632 KiB, and the refused body is sent whole, so the
/// refusal comes from staging counting chunks, not from a declared length.
#[tokio::test]
async fn a_part_past_the_chunk_bound_is_entity_too_large_and_the_session_stays_usable() {
    let served = start_sized(SMALL_CHUNK).await;
    let upload_id = served.create(K).await;
    let bound = MAX_PART_CHUNKS as usize * SMALL_CHUNK;

    let at_bound = body(31, bound);
    served.upload(K, &upload_id, 1, &at_bound).await.expect(
        200,
        None,
        "a part of exactly MAX_PART_CHUNKS chunks",
    );
    let summary = served.store.summary(&upload_id, 1).await.expect("part 1");
    assert_eq!(summary.chunks, MAX_PART_CHUNKS);

    let mark = served.store.mark();
    served
        .upload(K, &upload_id, 2, &body(32, bound + 1))
        .await
        .expect(
            400,
            Some("EntityTooLarge"),
            "a part one byte past MAX_PART_CHUNKS chunks",
        );
    assert_eq!(
        served.store.part_commits_since(mark),
        0,
        "the refused part sent no part commit"
    );
    assert_eq!(
        served.listed_parts(K, &upload_id).await,
        vec![wire_part(1, &at_bound)]
    );

    let next = body(33, 3 * SMALL_CHUNK + 1);
    served.upload(K, &upload_id, 2, &next).await.expect(
        200,
        None,
        "the next valid part after the refusal",
    );
    assert_eq!(
        served.listed_parts(K, &upload_id).await,
        vec![wire_part(1, &at_bound), wire_part(2, &next)]
    );
}

/// **(A), (D)** Once the upload is aborted, UploadPart and ListParts are `404 NoSuchUpload`, for
/// a part number it holds and one it does not; so are both for an upload id never issued and for
/// one that is not an upload id.
#[tokio::test]
async fn upload_part_and_list_parts_after_abort_are_no_such_upload() {
    let served = start().await;
    let upload_id = served.create(K).await;
    served
        .upload(K, &upload_id, 1, &body(41, CHUNK + 1))
        .await
        .expect(200, None, "UploadPart before the Abort");
    served.abort(K, &upload_id).await.expect(204, None, "Abort");

    for id in [upload_id.as_str(), UNKNOWN_ID, MALFORMED_ID] {
        for number in [1, 2] {
            served
                .upload(K, id, number, b"after the abort")
                .await
                .expect(
                    404,
                    Some("NoSuchUpload"),
                    &format!("UploadPart {number} of upload {id}"),
                );
        }
        served.list(K, id, "").await.expect(
            404,
            Some("NoSuchUpload"),
            &format!("ListParts of upload {id}"),
        );
    }
}

/// **(A)** Four parts of one upload uploaded at once all commit. A part commit only *requires* the
/// session record and writes its own keys, so parts of different numbers never conflict; a part
/// commit that wrote the session record would serialize them and lose all but one.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn concurrent_parts_of_one_upload_all_commit() {
    let served = start().await;
    let s3 = sdk_client(served.addr);
    let upload_id = sdk_create(&s3, "k").await;

    let mut tasks = Vec::new();
    for number in 1..=4_i32 {
        let client = s3.clone();
        let upload_id = upload_id.clone();
        let bytes = body(50 + number as u8, CHUNK + 100 * number as usize);
        tasks.push(tokio::spawn(async move {
            let answer = client
                .upload_part()
                .bucket(BUCKET)
                .key("k")
                .upload_id(&upload_id)
                .part_number(number)
                .body(ByteStream::from(bytes.clone()))
                .send()
                .await
                .map(|out| out.e_tag().map(str::to_string))
                .map_err(|err| DisplayErrorContext(err).to_string());
            (number, bytes, answer)
        }));
    }
    let mut expected = Vec::new();
    for task in tasks {
        let (number, bytes, answer) = task.await.expect("join");
        let etag = answer.unwrap_or_else(|err| panic!("concurrent part {number}: {err}"));
        assert_eq!(etag, Some(quoted_sha256(&bytes)), "part {number}'s ETag");
        expected.push(wire_part(number as u32, &bytes));
    }
    assert_eq!(served.listed_parts(K, &upload_id).await, expected);
}

/// **(A)** A part attempt whose commit loses a same-number race is never told its upload is gone.
///
/// The interleaving is made by the store wrapper, not by racing two clients: the attempt's read
/// of `part:<id>:00001` before its commit answers absent while the store holds the first
/// attempt's record, exactly what it would see had it read before that record landed. Its commit
/// then requires the key absent and the store answers `Conflict` against the real record. Core
/// reads again, finds a rival's part under a session still `Open`, compensates and answers `409
/// OperationAborted`, a retryable answer; `404 NoSuchUpload` would make a client abandon a live
/// upload. The record that won is untouched, and a retry of the same number replaces it: the last
/// writer wins.
#[tokio::test]
async fn a_part_that_loses_a_same_number_race_is_not_a_lost_upload() {
    let served = start().await;
    let upload_id = served.create(K).await;
    let first = body(61, CHUNK + 3);
    served
        .upload(K, &upload_id, 1, &first)
        .await
        .expect(200, None, "the first attempt");

    let part = part_key_of(&upload_id, 1);
    let mark = served.store.mark();
    served.store.hide_next_read(part.clone());
    served
        .upload(K, &upload_id, 1, &body(62, CHUNK + 3))
        .await
        .expect(
            409,
            Some("OperationAborted"),
            "the attempt that lost the race for part 1",
        );
    let calls = served.store.calls_since(mark);
    assert!(
        calls
            .iter()
            .any(|call| matches!(call, Call::Hidden { key } if *key == part)),
        "the attempt read part 1 and was answered absent"
    );
    assert!(
        served.store.part_commits_since(mark) >= 1,
        "the losing attempt sent its part commit, so the answer is the lost commit's"
    );
    assert!(is_open(&served.store.record(&upload_id).await));
    assert_eq!(
        served.listed_parts(K, &upload_id).await,
        vec![wire_part(1, &first)],
        "the record that won is untouched"
    );

    let retry = body(63, 2 * CHUNK);
    served
        .upload(K, &upload_id, 1, &retry)
        .await
        .expect(200, None, "the retry of part 1");
    assert_eq!(
        served.listed_parts(K, &upload_id).await,
        vec![wire_part(1, &retry)],
        "one record for part 1, the last writer's"
    );
}

// ---- (B) Payload integrity --------------------------------------------------------------------

/// **(B)** A signed UploadPart whose body does not hash to its `x-amz-content-sha256` is `400
/// XAmzContentSHA256Mismatch`, as plain PUT answers it, and commits no part: not over part 1,
/// which keeps its ETag and size, and not as a new part 2. The bodies are four chunks and 100
/// bytes, so staging writes chunks before the digest is known; those chunks are residue under the
/// attempt's own records, and this test does not assert there are none. The session stays usable.
#[tokio::test]
async fn a_body_that_does_not_match_its_signed_digest_commits_nothing() {
    let served = start().await;
    let upload_id = served.create(K).await;
    let staged = body(71, 3 * CHUNK + 11);
    served
        .upload(K, &upload_id, 1, &staged)
        .await
        .expect(200, None, "part 1");
    let before = served.listed_parts(K, &upload_id).await;
    assert_eq!(before, vec![wire_part(1, &staged)]);

    let signed_for = body(72, 4 * CHUNK + 100);
    let sent = body(73, 4 * CHUNK + 100);
    let mark = served.store.mark();
    for number in [1_u32, 2] {
        let query = format!("partNumber={number}&uploadId={upload_id}");
        let attempt = served.store.mark();
        send_signed(
            served.addr,
            "PUT",
            K,
            &query,
            &sha256_hex(&signed_for),
            &[],
            &sent,
        )
        .await
        .expect(
            400,
            Some("XAmzContentSHA256Mismatch"),
            &format!("part {number} whose body is not the one signed"),
        );
        // Each whole chunk's ownership intent (a batch putting its `sidx:` entry) was committed
        // before the body ended, so the digest was checked after chunks were written.
        let intents = served
            .store
            .commits_since(attempt)
            .iter()
            .filter(|puts| puts.iter().any(|key| key.starts_with(SIDX_PREFIX)))
            .count();
        assert!(
            intents >= 4,
            "part {number}: the four whole chunks were staged before the digest was known, \
             {intents} intents"
        );
    }
    assert_eq!(
        served.store.part_commits_since(mark),
        0,
        "a mismatched body sends no part commit"
    );
    assert_eq!(
        served.listed_parts(K, &upload_id).await,
        before,
        "part 1 keeps its ETag and size, and no part 2 appears"
    );

    served.upload(K, &upload_id, 2, &sent).await.expect(
        200,
        None,
        "the same bytes, signed as themselves",
    );
    assert_eq!(
        served.listed_parts(K, &upload_id).await,
        vec![wire_part(1, &staged), wire_part(2, &sent)]
    );
}

/// **(A, B)** An UploadPart streamed as a stock SDK streams a file, signed `aws-chunked`, commits
/// its **de-framed** bytes: its ETag is the SHA-256 of the object, not of the framing, and
/// ListParts sizes it at the object's length. The frames (10,000 bytes) do not line up with the
/// chunks it is stored in, and the part spans three of them. An `UNSIGNED-PAYLOAD` part commits
/// its bytes as sent. A frame whose chunk signature does not verify is `403
/// SignatureDoesNotMatch` and commits nothing: part 1 keeps its ETag and size.
#[tokio::test]
async fn every_payload_form_commits_the_bytes_the_client_sent() {
    let served = start().await;
    let upload_id = served.create(K).await;
    let object = body(61, 2 * CHUNK + 333);
    ChunkedPart::new(served.addr, &upload_id, 1, &object, 10_000, None)
        .send(served.addr)
        .await
        .expect(200, None, "aws-chunked part 1");
    let summary = served.store.summary(&upload_id, 1).await.expect("part 1");
    assert_eq!(summary.chunks, 3, "the part spans three chunks");

    let unsigned = body(62, CHUNK + 9);
    let query = format!("partNumber=2&uploadId={upload_id}");
    let reply = send_signed(
        served.addr,
        "PUT",
        K,
        &query,
        "UNSIGNED-PAYLOAD",
        &[],
        &unsigned,
    )
    .await;
    reply.expect(200, None, "UNSIGNED-PAYLOAD part 2");
    assert_eq!(reply.header("etag"), Some(quoted_sha256(&unsigned)));
    let committed = vec![wire_part(1, &object), wire_part(2, &unsigned)];
    assert_eq!(served.listed_parts(K, &upload_id).await, committed);

    let mark = served.store.mark();
    ChunkedPart::new(
        served.addr,
        &upload_id,
        1,
        &body(63, 30_000),
        10_000,
        Some(1),
    )
    .send(served.addr)
    .await
    .expect(
        403,
        Some("SignatureDoesNotMatch"),
        "a tampered second frame",
    );
    assert_eq!(served.store.part_commits_since(mark), 0);
    assert_eq!(served.listed_parts(K, &upload_id).await, committed);
}

/// **(B)** An `aws-chunked` part is accepted only from a request body that ends where its framing
/// ends. A byte after the terminating chunk, inside the declared `Content-Length`, is `400
/// InvalidRequest`. A `Content-Length` the client does not send whole, the connection's sending
/// half closed after the terminating chunk, is `400 IncompleteBody`. Neither commits a part over
/// part 1, which keeps its ETag and size, and the upload stays usable.
#[tokio::test]
async fn an_aws_chunked_part_is_taken_only_from_a_body_that_ends_where_its_framing_ends() {
    let served = start().await;
    let upload_id = served.create(K).await;
    let staged = body(64, CHUNK + 1);
    served
        .upload(K, &upload_id, 1, &staged)
        .await
        .expect(200, None, "part 1");
    let before = served.listed_parts(K, &upload_id).await;

    let mark = served.store.mark();
    let replacement = body(65, 2 * CHUNK + 7);
    let part = ChunkedPart::new(served.addr, &upload_id, 1, &replacement, 16_384, None);
    let mut trailing = part.framed.clone();
    trailing.extend_from_slice(b"extra");
    let raw = exchange(
        served.addr,
        &part.head(served.addr, trailing.len()),
        &trailing,
    )
    .await;
    let reply = parse_response(&raw, false).expect("an answer");
    reply.expect(
        400,
        Some("InvalidRequest"),
        "bytes after the terminating chunk",
    );
    reply.expect_message_naming("after the terminating", "bytes after the terminating chunk");

    let part = ChunkedPart::new(served.addr, &upload_id, 1, &replacement, 16_384, None);
    exchange_paced(
        served.addr,
        &part.head(served.addr, part.framed.len() + 10),
        vec![(Duration::ZERO, part.framed.clone())],
        true,
    )
    .await
    .expect(
        400,
        Some("IncompleteBody"),
        "a Content-Length not sent whole",
    );

    assert_eq!(served.store.part_commits_since(mark), 0);
    assert_eq!(served.listed_parts(K, &upload_id).await, before);
    ChunkedPart::new(served.addr, &upload_id, 1, &replacement, 16_384, None)
        .send(served.addr)
        .await
        .expect(200, None, "the same part, framed whole");
    assert_eq!(
        served.listed_parts(K, &upload_id).await,
        vec![wire_part(1, &replacement)]
    );
}

/// **(B)** A client that stops sending mid-part is answered `400 RequestTimeout` once it has sent
/// nothing for 30 s, a client's fault and not `500`, and no part is committed over part 1.
#[tokio::test]
async fn a_part_body_that_sends_nothing_is_a_request_timeout() {
    let served = start().await;
    let upload_id = served.create(K).await;
    let staged = body(66, CHUNK + 2);
    served
        .upload(K, &upload_id, 1, &staged)
        .await
        .expect(200, None, "part 1");
    let before = served.listed_parts(K, &upload_id).await;

    let mark = served.store.mark();
    let part = ChunkedPart::new(served.addr, &upload_id, 1, &body(67, 40_000), 20_000, None);
    let half = part.framed[..part.framed.len() / 2].to_vec();
    let started = Instant::now();
    let reply = exchange_paced(
        served.addr,
        &part.head(served.addr, part.framed.len()),
        vec![(Duration::ZERO, half)],
        false,
    )
    .await;
    reply.expect(400, Some("RequestTimeout"), "a body that stopped mid-part");
    assert!(
        started.elapsed() >= PART_BODY_IDLE,
        "refused only once the body sent nothing for {PART_BODY_IDLE:?}: {:?}",
        started.elapsed()
    );
    assert_eq!(served.store.part_commits_since(mark), 0);
    assert_eq!(served.listed_parts(K, &upload_id).await, before);
}

/// **(B)** A slow client that never stops sending is never cut off: one `aws-chunked` chunk sent
/// in pieces 3 s apart takes longer than the 30 s a silent body is given, and the part commits.
/// The bound is measured on the transport, not on the de-framed chunks, which arrive whole only
/// once a chunk's last byte has.
#[tokio::test]
async fn a_slow_part_body_that_keeps_sending_is_not_cut_off() {
    let served = start().await;
    let upload_id = served.create(K).await;
    let object = body(68, 24_000);
    let part = ChunkedPart::new(served.addr, &upload_id, 1, &object, object.len(), None);
    let pieces: Vec<(Duration, Vec<u8>)> = part
        .framed
        .chunks(part.framed.len().div_ceil(13))
        .map(|piece| (Duration::from_secs(3), piece.to_vec()))
        .collect();
    let started = Instant::now();
    let reply = exchange_paced(
        served.addr,
        &part.head(served.addr, part.framed.len()),
        pieces,
        false,
    )
    .await;
    reply.expect(200, None, "one chunk sent over more than 30 s");
    assert!(
        started.elapsed() > PART_BODY_IDLE,
        "{:?}",
        started.elapsed()
    );
    assert_eq!(reply.header("etag"), Some(quoted_sha256(&object)));
    assert_eq!(
        served.listed_parts(K, &upload_id).await,
        vec![wire_part(1, &object)]
    );
}

// ---- (C) UploadPartCopy ---------------------------------------------------------------------------

/// **(C)** An UploadPart carrying `x-amz-copy-source` is an UploadPartCopy, refused `501
/// NotImplemented` naming the operation before anything is read or staged: no store call at all,
/// over part 1 (which keeps its ETag and size) and as a new part 2, though the source object
/// exists.
#[tokio::test]
async fn a_copy_source_part_is_refused_before_anything_is_staged() {
    let served = start().await;
    send(served.addr, "PUT", "/b/source", "", b"the copy source")
        .await
        .expect(200, None, "PUT of the copy source");
    let upload_id = served.create(K).await;
    let staged = body(81, 2 * CHUNK + 1);
    served
        .upload(K, &upload_id, 1, &staged)
        .await
        .expect(200, None, "part 1");
    let before = served.listed_parts(K, &upload_id).await;

    let mark = served.store.mark();
    for number in [1_u32, 2] {
        let query = format!("partNumber={number}&uploadId={upload_id}");
        let reply = send_signed(
            served.addr,
            "PUT",
            K,
            &query,
            &sha256_hex(b""),
            &[("x-amz-copy-source", "/b/source")],
            b"",
        )
        .await;
        let context = format!("UploadPartCopy into part {number}");
        reply.expect(501, Some("NotImplemented"), &context);
        reply.expect_message_naming("UploadPartCopy", &context);
    }
    let calls = served.store.calls_since(mark);
    assert!(calls.is_empty(), "a copy reaches no store call: {calls:?}");
    assert_eq!(served.listed_parts(K, &upload_id).await, before);
}

// ---- (D) ListParts ------------------------------------------------------------------------------

/// **(D)** ListParts pages are computed: five parts at `max-parts=2` are three pages, the first
/// two truncated and naming their last part as `NextPartNumberMarker`, the last not truncated and
/// naming none, and together they list every part once. The SDK's own paginator reads the same
/// three pages. A page parameter that is not canonical digits is `400 InvalidArgument`.
#[tokio::test]
async fn list_parts_pages_are_computed_and_resume_without_loss() {
    let served = start().await;
    let s3 = sdk_client(served.addr);
    let upload_id = served.create(K).await;
    let mut expected = Vec::new();
    for number in 1..=5_u32 {
        let bytes = body(90 + number as u8, 128 * number as usize);
        served.upload(K, &upload_id, number, &bytes).await.expect(
            200,
            None,
            &format!("part {number}"),
        );
        expected.push(wire_part(number, &bytes));
    }

    let mut listed = Vec::new();
    let mut marker = None;
    for (page, (numbers, next)) in [
        (vec![1, 2], Some("2")),
        (vec![3, 4], Some("4")),
        (vec![5], None),
    ]
    .into_iter()
    .enumerate()
    {
        let extra = match &marker {
            None => "max-parts=2".to_string(),
            Some(marker) => format!("max-parts=2&part-number-marker={marker}"),
        };
        let reply = served.list(K, &upload_id, &extra).await;
        let context = format!("ListParts page {} ({extra})", page + 1);
        reply.expect(200, None, &context);
        let parts = parts_of(&reply);
        assert_eq!(
            parts.iter().map(|part| part.number).collect::<Vec<_>>(),
            numbers,
            "{context}: {}",
            reply.text()
        );
        assert_eq!(
            reply.element("IsTruncated").as_deref(),
            Some(if next.is_some() { "true" } else { "false" }),
            "{context}: truncated exactly while a part is left"
        );
        assert_eq!(
            reply.element("NextPartNumberMarker").as_deref(),
            next,
            "{context}"
        );
        assert_eq!(reply.element("MaxParts").as_deref(), Some("2"), "{context}");
        listed.extend(parts);
        marker = next.map(str::to_string);
    }
    assert_eq!(listed, expected, "the pages list every part once");

    let mut pages = s3
        .list_parts()
        .bucket(BUCKET)
        .key("k")
        .upload_id(&upload_id)
        .max_parts(2)
        .into_paginator()
        .send();
    let mut paged = Vec::new();
    let mut count = 0;
    while let Some(page) = pages.next().await {
        let page = page.unwrap_or_else(|err| panic!("SDK page: {}", DisplayErrorContext(&err)));
        count += 1;
        assert!(count <= 3, "the SDK's paginator stops after the last page");
        paged.extend(page.parts().iter().map(sdk_part));
    }
    assert_eq!((count, paged), (3, expected), "the SDK's paginator");

    for extra in ["max-parts=-1", "part-number-marker=02", "max-parts=two"] {
        served.list(K, &upload_id, extra).await.expect(
            400,
            Some("InvalidArgument"),
            &format!("ListParts with {extra}"),
        );
    }
}

/// **(D)** A session planted `Completing` over staged parts (canonical bytes) lists its frozen
/// part set: the same numbers, sizes and ETags. UploadPart is `404 NoSuchUpload` there, for a new
/// number and for one it holds, and sends no part commit; the set stays as it was.
#[tokio::test]
async fn a_completing_session_lists_its_frozen_parts_and_takes_no_new_one() {
    let served = start().await;
    let upload_id = served.create(K).await;
    let one = body(101, 2 * CHUNK + 5);
    let two = body(102, 100);
    for (number, bytes) in [(1, &one), (2, &two)] {
        served.upload(K, &upload_id, number, bytes).await.expect(
            200,
            None,
            &format!("part {number}"),
        );
    }
    let staged = vec![wire_part(1, &one), wire_part(2, &two)];
    assert_eq!(served.listed_parts(K, &upload_id).await, staged);

    served
        .store
        .restate(&upload_id, 1, 1, |record| completing(record, 1))
        .await;
    assert_eq!(
        served.listed_parts(K, &upload_id).await,
        staged,
        "a Completing session lists its frozen part set"
    );

    let mark = served.store.mark();
    for number in [3, 1] {
        served
            .upload(K, &upload_id, number, b"too late")
            .await
            .expect(
                404,
                Some("NoSuchUpload"),
                &format!("UploadPart {number} of a Completing session"),
            );
    }
    assert_eq!(served.store.part_commits_since(mark), 0);
    assert_eq!(served.listed_parts(K, &upload_id).await, staged);
}

// ---- (D2) ListMultipartUploads ------------------------------------------------------------------

/// **(D2)** ListMultipartUploads lists a bucket's `Open` and `Completing` sessions, sorted by key,
/// and not its `Completed` or `Aborting` ones (all three planted as canonical bytes) nor another
/// bucket's. An absent bucket is `404 NoSuchBucket`, not an empty list.
#[tokio::test]
async fn the_upload_listing_shows_open_and_completing_sessions_only() {
    let served = start().await;
    served.store.seed_bucket(OTHER_BUCKET).await;
    let open = served.create("/b/open").await;
    let completing_id = served.create("/b/completing").await;
    let completed_id = served.create("/b/completed").await;
    let aborting_id = served.create("/b/aborting").await;
    let elsewhere = served.create("/b2/open").await;
    served
        .store
        .restate(&completing_id, 1, 1, |record| completing(record, 1))
        .await;
    served.store.restate(&completed_id, 1, 1, completed).await;
    served
        .store
        .restate(&aborting_id, 1, 0, |_| {
            "{\"kind\":\"Aborting\"}".to_string()
        })
        .await;

    let reply = served.uploads(BUCKET, "").await;
    reply.expect(200, None, "ListMultipartUploads of b");
    assert_eq!(
        uploads_of(&reply),
        vec![
            ("completing".to_string(), completing_id),
            ("open".to_string(), open),
        ],
        "Open and Completing, by key: {}",
        reply.text()
    );
    assert_eq!(reply.element("IsTruncated").as_deref(), Some("false"));
    assert_eq!(reply.element("Bucket").as_deref(), Some(BUCKET));

    let reply = served.uploads(OTHER_BUCKET, "").await;
    reply.expect(200, None, "ListMultipartUploads of b2");
    assert_eq!(uploads_of(&reply), vec![("open".to_string(), elsewhere)]);

    served.uploads("no-such-bucket", "").await.expect(
        404,
        Some("NoSuchBucket"),
        "ListMultipartUploads of an absent bucket",
    );
}

/// **(D2)** ListMultipartUploads pages are computed over `(key, upload id)` order: one upload a
/// page, each truncated page names its last upload as the `NextKeyMarker` /
/// `NextUploadIdMarker` pair, and resuming from it lists every upload once, including the two of
/// one key, until a page that is not truncated. A `key-marker` with no `upload-id-marker` resumes
/// after **every** upload of that key. With no `max-uploads` the whole set is one page.
#[tokio::test]
async fn the_upload_listing_is_paged_and_resumes_without_loss() {
    let served = start().await;
    let a = served.create("/b/page-a.bin").await;
    let b_first = served.create("/b/page-b.bin").await;
    let b_second = served.create("/b/page-b.bin").await;
    let c = served.create("/b/page-c.bin").await;
    let (b_low, b_high) = if b_first < b_second {
        (b_first, b_second)
    } else {
        (b_second, b_first)
    };
    let expected: Vec<(String, String)> = vec![
        ("page-a.bin".to_string(), a),
        ("page-b.bin".to_string(), b_low),
        ("page-b.bin".to_string(), b_high),
        ("page-c.bin".to_string(), c.clone()),
    ];

    let mut listed = Vec::new();
    let mut marker: Option<(String, String)> = None;
    loop {
        let extra = match &marker {
            None => "max-uploads=1".to_string(),
            Some((key, id)) => format!("key-marker={key}&max-uploads=1&upload-id-marker={id}"),
        };
        let reply = served.uploads(BUCKET, &extra).await;
        reply.expect(200, None, &format!("ListMultipartUploads ({extra})"));
        let page = uploads_of(&reply);
        assert_eq!(
            page.len(),
            1,
            "max-uploads=1 is one upload: {}",
            reply.text()
        );
        listed.extend(page.iter().cloned());
        assert!(listed.len() <= expected.len(), "listed {listed:?}");
        match reply.element("IsTruncated").as_deref() {
            Some("true") => {
                let next = (
                    reply.element("NextKeyMarker").expect("a NextKeyMarker"),
                    reply
                        .element("NextUploadIdMarker")
                        .expect("a NextUploadIdMarker"),
                );
                assert_eq!(
                    Some(&next),
                    page.last(),
                    "the next markers name the page's last upload"
                );
                marker = Some(next);
            }
            Some("false") => {
                assert_eq!(reply.element("NextKeyMarker"), None);
                break;
            }
            other => panic!("IsTruncated {other:?}: {}", reply.text()),
        }
    }
    assert_eq!(
        listed, expected,
        "every upload once, in (key, upload id) order"
    );

    let reply = served.uploads(BUCKET, "key-marker=page-b.bin").await;
    reply.expect(200, None, "ListMultipartUploads after page-b.bin");
    assert_eq!(
        uploads_of(&reply),
        vec![("page-c.bin".to_string(), c)],
        "a key-marker alone resumes after every upload of its key"
    );

    let reply = served.uploads(BUCKET, "").await;
    reply.expect(200, None, "ListMultipartUploads unpaged");
    assert_eq!(uploads_of(&reply), expected);
    assert_eq!(reply.element("IsTruncated").as_deref(), Some("false"));
}

/// **(D2)** A page names every upload it returns by key. Without `encoding-type=url`, a page that
/// would have to name a key holding U+0001, which XML 1.0 cannot carry, is `400 InvalidArgument`,
/// never a `200` with the key, and the `NextKeyMarker` that resumes after it, left out. Under
/// `encoding-type=url` the key is percent-encoded, and paging one upload at a time resumes from
/// each page's `NextKeyMarker`, decoded as a client decodes it, through every upload once.
#[tokio::test]
async fn an_upload_key_xml_cannot_carry_is_listed_only_percent_encoded() {
    let served = start().await;
    let first = served.create("/b/a").await;
    let control = served.create("/b/k%01").await;
    let last = served.create("/b/z").await;

    let reply = served.uploads(BUCKET, "").await;
    reply.expect(400, Some("InvalidArgument"), "a page naming key k\\u{1}");
    reply.expect_message_naming("encoding-type=url", "a page naming key k\\u{1}");
    served.uploads(BUCKET, "max-uploads=1").await.expect(
        200,
        None,
        "the first page names only key a",
    );

    let mut listed = Vec::new();
    let mut marker = None;
    loop {
        let extra = match &marker {
            None => "encoding-type=url&max-uploads=1".to_string(),
            Some(key) => format!("encoding-type=url&max-uploads=1&key-marker={key}"),
        };
        let reply = served.uploads(BUCKET, &extra).await;
        reply.expect(200, None, &format!("ListMultipartUploads {extra}"));
        listed.extend(uploads_of(&reply));
        if reply.element("IsTruncated").as_deref() == Some("false") {
            break;
        }
        // Sent back as the client got it: still percent-encoded, which the query decodes once.
        let next = reply
            .element("NextKeyMarker")
            .unwrap_or_else(|| panic!("a truncated page with no NextKeyMarker: {}", reply.text()));
        assert!(listed.len() < 3, "pages past the last upload: {listed:?}");
        marker = Some(next);
    }
    assert_eq!(
        listed,
        vec![
            ("a".to_string(), first),
            ("k%01".to_string(), control),
            ("z".to_string(), last),
        ]
    );
}

// ---- (E) Target and alias -----------------------------------------------------------------------

/// **(E)** An upload id acts only on its own target. Naming upload `U` of `/b/k` on `/b/other` or
/// on `/b2/k`, UploadPart and ListParts are `404 NoSuchUpload` and send no commit, and ListParts
/// on `/b/k` lists the parts unchanged. On `/b%2Fa/k`, an alias of `/b/a/k`'s upload, both are
/// `400 InvalidBucketName` with no store call, and that upload's parts stay as they were.
#[tokio::test]
async fn an_upload_id_acts_only_on_its_own_target() {
    let served = start().await;
    served.store.seed_bucket(OTHER_BUCKET).await;
    let upload_id = served.create(K).await;
    let staged = body(111, CHUNK + 1);
    served
        .upload(K, &upload_id, 1, &staged)
        .await
        .expect(200, None, "part 1 on /b/k");
    let before = served.listed_parts(K, &upload_id).await;

    let mark = served.store.mark();
    for path in ["/b/other", "/b2/k"] {
        for number in [1, 2] {
            served
                .upload(path, &upload_id, number, b"misdirected")
                .await
                .expect(
                    404,
                    Some("NoSuchUpload"),
                    &format!("UploadPart {number} of {K}'s upload on {path}"),
                );
        }
        served.list(path, &upload_id, "").await.expect(
            404,
            Some("NoSuchUpload"),
            &format!("ListParts of {K}'s upload on {path}"),
        );
    }
    assert!(
        served.store.commits_since(mark).is_empty(),
        "a request for another target writes nothing"
    );
    assert_eq!(served.listed_parts(K, &upload_id).await, before);

    let nested = served.create("/b/a/k").await;
    served
        .upload("/b/a/k", &nested, 1, &staged)
        .await
        .expect(200, None, "part 1 on /b/a/k");
    let before = served.listed_parts("/b/a/k", &nested).await;
    let mark = served.store.mark();
    served
        .upload("/b%2Fa/k", &nested, 1, b"aliased")
        .await
        .expect(
            400,
            Some("InvalidBucketName"),
            "UploadPart of /b/a/k's upload on /b%2Fa/k",
        );
    served.list("/b%2Fa/k", &nested, "").await.expect(
        400,
        Some("InvalidBucketName"),
        "ListParts of /b/a/k's upload on /b%2Fa/k",
    );
    let calls = served.store.calls_since(mark);
    assert!(
        calls.is_empty(),
        "an alias reaches no store call: {calls:?}"
    );
    assert_eq!(served.listed_parts("/b/a/k", &nested).await, before);
}

/// **(E)** An upload stamped under a clock this gateway does not read takes no part: every stamp
/// a part writes is read from the wall clock, and the reaper trusts every stamp of a session to
/// be under the session's own `clock_source`. UploadPart on such an upload (planted as canonical
/// bytes naming `logical`) is refused before anything is reserved: `500 InternalError` and no
/// commit at all, where on an upload under the wall clock the same request commits.
#[tokio::test]
async fn a_part_of_an_upload_under_another_clock_is_refused_before_anything_is_reserved() {
    let served = start().await;
    let upload_id = served.create(K).await;
    let open = served.store.session(&upload_id).await.expect("a session");
    let text = std::str::from_utf8(&open).expect("a session record is JSON text");
    assert_eq!(
        text.matches("\"clock_source\":\"wall\"").count(),
        1,
        "{text}"
    );
    let foreign =
        Bytes::from(text.replace("\"clock_source\":\"wall\"", "\"clock_source\":\"logical\""));
    let decoded = decode_session_record(&foreign).expect("the planted record is canonical");
    assert_eq!(decoded.clock_source(), "logical");
    served
        .store
        .plant(
            WriteBatch::new()
                .require(session_key(&upload_id), open.clone())
                .put(session_key(&upload_id), foreign.clone()),
            "plant a session under another clock",
        )
        .await;

    let mark = served.store.mark();
    served
        .upload(K, &upload_id, 1, &body(121, CHUNK + 3))
        .await
        .expect(
            500,
            Some("InternalError"),
            "UploadPart of a foreign-clocked upload",
        );
    assert!(
        served.store.commits_since(mark).is_empty(),
        "no slot, intent or part is written under another clock"
    );

    served
        .store
        .plant(
            WriteBatch::new()
                .require(session_key(&upload_id), foreign)
                .put(session_key(&upload_id), open),
            "restore the wall clock",
        )
        .await;
    served
        .upload(K, &upload_id, 1, &body(121, CHUNK + 3))
        .await
        .expect(200, None, "the same part under the wall clock");
}

// ---- (F) Behind the gate ------------------------------------------------------------------------

/// **(F)** Served in a deployment that has not declared the multipart reaper, UploadPart,
/// ListParts and ListMultipartUploads are `503 ServiceUnavailable` naming
/// `WYRD_S3_MULTIPART_REAPER_DEPLOYED`, with no store call, even for a live upload a declared
/// gateway over the same store serves; the declared gateway serves all three.
#[tokio::test]
async fn the_part_verbs_serve_only_once_the_reaper_is_declared() {
    let declared = start().await;
    let upload_id = declared.create(K).await;
    let staged = body(121, CHUNK + 1);
    declared
        .upload(K, &upload_id, 1, &staged)
        .await
        .expect(200, None, "part 1, reaper declared");

    let undeclared = serve(
        declared.store.clone(),
        Arc::clone(&declared.dir),
        CHUNK,
        Reaper::Undeclared,
    )
    .await;
    let mark = declared.store.mark();
    let refusals = [
        (
            "UploadPart",
            undeclared.upload(K, &upload_id, 2, b"undeclared").await,
        ),
        ("ListParts", undeclared.list(K, &upload_id, "").await),
        ("ListMultipartUploads", undeclared.uploads(BUCKET, "").await),
    ];
    for (verb, reply) in refusals {
        let context = format!("{verb} with the reaper undeclared");
        reply.expect(503, Some("ServiceUnavailable"), &context);
        reply.expect_message_naming(REAPER_DECLARATION, &context);
    }
    let calls = declared.store.calls_since(mark);
    assert!(
        calls.is_empty(),
        "the gate is passed before any store call: {calls:?}"
    );

    assert_eq!(
        declared.listed_parts(K, &upload_id).await,
        vec![wire_part(1, &staged)]
    );
    let next = body(122, 10);
    declared
        .upload(K, &upload_id, 2, &next)
        .await
        .expect(200, None, "part 2, reaper declared");
    assert_eq!(
        declared.listed_parts(K, &upload_id).await,
        vec![wire_part(1, &staged), wire_part(2, &next)]
    );
    let reply = declared.uploads(BUCKET, "").await;
    reply.expect(200, None, "ListMultipartUploads, reaper declared");
    assert_eq!(uploads_of(&reply), vec![("k".to_string(), upload_id)]);
}

// ---- (H) The part commit is never dropped once sent ---------------------------------------------

/// **(H)** At the adapter boundary, an UploadPart whose future is dropped while its part commit is
/// in flight still settles that commit. Released as applied-but-unknown, the commit's own future
/// runs to its return; core then settles the unknown answer by reading the part key, the session
/// and its own slot after the release, and the part is listed.
#[tokio::test]
async fn a_dropped_upload_part_still_settles_its_part_commit() {
    let served = start().await;
    let upload_id = served.create(K).await;
    let bytes = body(131, 2 * CHUNK + 5);
    let mark = served.store.mark();
    let (held, release) = served.store.hold_next_part_commit();

    let piece: Result<Bytes> = Ok(Bytes::from(bytes.clone()));
    let mut request = Box::pin(served.gateway.upload_part(
        BUCKET,
        "k",
        &upload_id,
        1,
        stream::iter(vec![piece]),
        ContentHash::Expected(sha256_hex(&bytes)),
    ));
    let batch = tokio::select! {
        answer = &mut request => panic!(
            "UploadPart answered {:?} with no part commit held",
            answer.map_err(|err| err.to_string())
        ),
        held = held => held.expect("the held batch"),
        () = tokio::time::sleep(DEADLINE) => panic!("no part commit within {DEADLINE:?}"),
    };
    drop(request);
    let part = part_key_of(&upload_id, 1);
    assert!(
        batch.puts.iter().any(|(key, _)| *key == part),
        "the held commit is the part commit, putting part 1"
    );
    assert!(
        release.send(()).is_ok(),
        "the held part commit was dropped with the request"
    );

    let session = session_key(&upload_id);
    eventually("the dropped UploadPart's settling reads", || async {
        let calls = served.store.calls_since(mark);
        let released = calls.iter().position(|c| matches!(c, Call::Released))?;
        let after = &calls[released..];
        let part_read = after
            .iter()
            .any(|c| matches!(c, Call::Get { key, found: Some(_) } if *key == part));
        let session_read = after
            .iter()
            .any(|c| matches!(c, Call::Get { key, .. } if *key == session));
        let slot_read = after
            .iter()
            .any(|c| matches!(c, Call::Get { key, .. } if key.starts_with(SLOT_PREFIX)));
        (part_read && session_read && slot_read).then_some(())
    })
    .await;
    eventually("the held commit's future to end", || async {
        let calls = served.store.calls_since(mark);
        calls
            .iter()
            .any(|c| matches!(c, Call::HeldReturned | Call::HeldDropped))
            .then_some(())
    })
    .await;
    let calls = served.store.calls_since(mark);
    assert!(
        calls.iter().any(|c| matches!(c, Call::HeldReturned))
            && !calls.iter().any(|c| matches!(c, Call::HeldDropped)),
        "the held part commit's future ran to its return: {calls:?}"
    );

    match served
        .gateway
        .list_parts(BUCKET, "k", &upload_id)
        .await
        .expect("ListParts")
    {
        MultipartListPartsAnswer::Listed(parts) => assert_eq!(
            parts
                .iter()
                .map(|part| (part.part_number, part.etag.clone(), part.size))
                .collect::<Vec<_>>(),
            vec![(1, sha256_hex(&bytes), bytes.len() as u64)],
            "the released batch took effect"
        ),
        refused => panic!("ListParts answered {refused:?}"),
    }
}

/// **(H)** Over the wire, with every part commit answered `CommitUnknownResult { may_still_commit:
/// true }` and none applied (every other batch goes through), UploadPart answers `500
/// InternalError`: a part that may still land is never answered as a protocol outcome. The
/// wrapper saw the part commit, so the answer is core's in-doubt ending, not an earlier refusal,
/// and no part is listed.
#[tokio::test]
async fn a_part_commit_left_in_doubt_answers_500() {
    let served = start().await;
    let upload_id = served.create(K).await;
    served.store.doubt_part_commits();

    let mark = served.store.mark();
    served
        .upload(K, &upload_id, 1, &body(141, CHUNK + 1))
        .await
        .expect(
            500,
            Some("InternalError"),
            "UploadPart with its part commit in doubt",
        );
    assert!(
        served.store.part_commits_since(mark) >= 1,
        "the wrapper saw a part commit"
    );
    assert!(
        served
            .store
            .commits_since(mark)
            .iter()
            .any(|puts| puts.iter().any(|key| key.starts_with(SLOT_PREFIX))),
        "staging's own batches went through"
    );
    assert!(is_open(&served.store.record(&upload_id).await));
    assert_eq!(
        served.listed_parts(K, &upload_id).await,
        vec![],
        "the doubted part commit was never applied"
    );
}
