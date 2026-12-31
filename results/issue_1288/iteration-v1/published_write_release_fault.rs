//! A write whose publishing commit landed answers success, whatever becomes of the second commit
//! that removes its `pending:` entries (issue #1288).
//!
//! Every write path that releases its leases after a winning commit runs over a store that
//! forwards to an in-memory redb and faults exactly one kind of batch: the one that only deletes
//! `pending:` keys. The paths are the buffered and streaming PUT, CopyObject over the S3 wire (all
//! through `Gateway`), and the two whole-write functions of `wyrd put`. The removal fails in every
//! way a store can fail it ([`REMOVAL_FAULTS`]), the unknown result both with the batch applied
//! and without. The legs, by the brief's success criterion:
//!
//! * (a), (b) the write answers success, with the facts a healthy store gives, and reads back;
//! * (c) it logs one warning: the key, the removals attempted, the cause, and that the entries
//!   *may* have been left, which is all that is true in both unknown cases;
//! * (d) entries left behind harm neither a read, an overwrite nor a delete;
//! * (e) a **publishing** commit that fails or loses still answers its error or its conflict.
//!
//! It names nothing the fix adds, so on the base tree it compiles and fails by assertion.

#![forbid(unsafe_code)]
// wall-clock exempt (test crate): the SigV4 date of a request to a live in-process server is real
// wall time; nothing here mixes clock sources within one asserted lifecycle (#619).
#![allow(clippy::disallowed_methods)]

use std::future::Future;
use std::io;
use std::net::SocketAddr;
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime};

use async_trait::async_trait;
use aws_smithy_types::date_time::Format;
use aws_smithy_types::DateTime;
use bytes::Bytes;
use serde_json::Value;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use wyrd_chunkstore_fs::FsChunkStore;
use wyrd_coordination_mem::MemCoordination;
use wyrd_core::metadata::EcScheme;
use wyrd_core::placement::Topology;
use wyrd_core::{read, write};
use wyrd_gateway_core::{
    ContainerCreateAnswer, ContainerGateway, ContentHash, ObjectGateway, PublishedObject,
};
use wyrd_gateway_s3::crypto;
use wyrd_gateway_s3::sigv4::{format_amz_date, sign_with_payload_hash_and_headers, Credentials};
use wyrd_gateway_s3::{S3Config, S3Gateway};
use wyrd_metadata_redb::RedbMetadataStore;
use wyrd_server::logging::{dispatch, LogConfig};
use wyrd_server::Gateway;
use wyrd_traits::{
    CommitOutcome, CommitUnknownResult, MetadataStore, Result, ScanPage, WriteBatch,
};

const ROOT: u64 = 0;
const CHUNK: usize = 1024;
/// Every body here is this many chunks, so this many pending entries.
const CHUNKS: usize = 3;
const BUCKET: &str = "bucket";
/// Upper bound on one test's work: a write that never answers fails the test, not hangs it.
const DEADLINE: Duration = Duration::from_secs(60);
/// In every injected error, so an answer or a log line can be traced to it.
const INJECTED: &str = "injected commit fault";

// ---- the store ---------------------------------------------------------------------------------

/// How the faulted commit ends.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Fault {
    /// A plain error; nothing applied.
    Error,
    /// `CommitUnknownResult`; nothing applied.
    UnknownNotApplied,
    /// `CommitUnknownResult` from a batch that **was** applied.
    UnknownApplied,
    /// `Conflict`; nothing applied.
    Conflict,
}

/// Every way the removal can fail.
const REMOVAL_FAULTS: [Fault; 4] = [
    Fault::Error,
    Fault::UnknownNotApplied,
    Fault::UnknownApplied,
    Fault::Conflict,
];

/// Which batch the store faults.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Target {
    /// The batch with no puts, whose deletes are all `pending:` keys.
    Removal,
    /// The batch that writes an inode record: the publishing commit.
    Publication,
}

impl Target {
    fn is(self, batch: &WriteBatch) -> bool {
        match self {
            Target::Removal => {
                batch.puts.is_empty()
                    && !batch.deletes.is_empty()
                    && batch.deletes.iter().all(|key| key.starts_with(b"pending:"))
            }
            Target::Publication => batch.puts.iter().any(|(key, _)| key.starts_with(b"inode:")),
        }
    }
}

struct Inner {
    redb: RedbMetadataStore,
    armed: Mutex<Option<(Target, Fault)>>,
    /// How many batches were faulted.
    hits: Mutex<usize>,
}

/// An in-memory redb that faults the batches it is armed for and forwards every other call.
#[derive(Clone)]
struct Faulty(Arc<Inner>);

impl Faulty {
    fn new() -> Self {
        Self(Arc::new(Inner {
            redb: RedbMetadataStore::in_memory().expect("redb"),
            armed: Mutex::new(None),
            hits: Mutex::new(0),
        }))
    }

    fn arm(&self, target: Target, fault: Fault) {
        *self.0.armed.lock().unwrap() = Some((target, fault));
    }

    fn heal(&self) {
        *self.0.armed.lock().unwrap() = None;
    }

    /// The batches faulted since the last call.
    fn take_hits(&self) -> usize {
        std::mem::take(&mut *self.0.hits.lock().unwrap())
    }

    /// The pending entries in the store.
    async fn pending(&self) -> usize {
        self.0.redb.scan(b"pending:").await.expect("scan").len()
    }
}

#[async_trait]
impl MetadataStore for Faulty {
    async fn get(&self, key: &[u8]) -> Result<Option<Bytes>> {
        self.0.redb.get(key).await
    }

    async fn get_many(&self, keys: &[&[u8]]) -> Result<Vec<Option<Bytes>>> {
        self.0.redb.get_many(keys).await
    }

    async fn scan(&self, prefix: &[u8]) -> Result<Vec<(Vec<u8>, Bytes)>> {
        self.0.redb.scan(prefix).await
    }

    async fn scan_page(
        &self,
        prefix: &[u8],
        after: Option<&[u8]>,
        limit: usize,
    ) -> Result<ScanPage> {
        self.0.redb.scan_page(prefix, after, limit).await
    }

    async fn commit(&self, batch: WriteBatch) -> Result<CommitOutcome> {
        let armed = *self.0.armed.lock().unwrap();
        let Some((_, fault)) = armed.filter(|(target, _)| target.is(&batch)) else {
            return self.0.redb.commit(batch).await;
        };
        *self.0.hits.lock().unwrap() += 1;
        match fault {
            Fault::Error => Err(INJECTED.into()),
            Fault::Conflict => Ok(CommitOutcome::Conflict),
            Fault::UnknownNotApplied => Err(unknown()),
            Fault::UnknownApplied => {
                assert_eq!(self.0.redb.commit(batch).await?, CommitOutcome::Committed);
                Err(unknown())
            }
        }
    }
}

/// One error for both unknown cases: a caller cannot tell them apart.
fn unknown() -> wyrd_traits::BoxError {
    Box::new(CommitUnknownResult {
        backend: "test",
        code: None,
        detail: INJECTED.to_string(),
        may_still_commit: false,
    })
}

// ---- the log -----------------------------------------------------------------------------------

#[derive(Clone, Default)]
struct Log(Arc<Mutex<Vec<u8>>>);

impl Log {
    /// Every event logged since the last call (the subscriber keeps warnings and errors).
    fn take(&self) -> Vec<Value> {
        let bytes = std::mem::take(&mut *self.0.lock().unwrap());
        String::from_utf8(bytes)
            .expect("UTF-8 log")
            .lines()
            .map(|line| serde_json::from_str(line).expect("a JSON log line"))
            .collect()
    }
}

impl io::Write for Log {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        self.0.lock().unwrap().extend_from_slice(buf);
        Ok(buf.len())
    }
    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

impl<'w> tracing_subscriber::fmt::MakeWriter<'w> for Log {
    type Writer = Self;
    fn make_writer(&'w self) -> Self {
        self.clone()
    }
}

/// Run `job` under the binary's own JSON subscriber at `warn`, writing into the [`Log`] it is
/// given. One thread runs everything, the served gateway included, so its events land there too.
fn logged<F: Future<Output = ()>>(job: impl FnOnce(Log) -> F) {
    let log = Log::default();
    let dispatch = dispatch(
        &LogConfig::new(Some("warn"), Some("json")).expect("log config"),
        log.clone(),
        tracing_subscriber::layer::Identity::new(),
    );
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .expect("tokio runtime");
    tracing::dispatcher::with_default(&dispatch, || {
        runtime.block_on(async {
            tokio::time::timeout(DEADLINE, job(log))
                .await
                .expect("the test's work ends in time");
        });
    });
}

// ---- what every faulted removal must show ------------------------------------------------------

/// Criteria (b) and (c) after one write of `key`: the removal was faulted once, its entries are
/// left exactly when the fault did not apply the batch, and one warning reports it, true of
/// either. `left_before` is the number of entries left by earlier writes.
async fn assert_reported(store: &Faulty, log: &Log, key: &str, fault: Fault, left_before: usize) {
    let context = format!("{key} under {fault:?}");
    assert_eq!(store.take_hits(), 1, "{context}: the removal was faulted");
    let left = if fault == Fault::UnknownApplied {
        0
    } else {
        CHUNKS
    };
    assert_eq!(
        store.pending().await,
        left_before + left,
        "{context}: entries in the store"
    );

    let events = log.take();
    let [event] = events.as_slice() else {
        panic!("{context}: one event, not {events:?}");
    };
    assert_eq!(event["level"], "WARN", "{context}: {event}");
    let fields = &event["fields"];
    assert_eq!(fields["key"], key, "{context}: {event}");
    assert_eq!(fields["attempted"], CHUNKS, "{context}: {event}");
    let cause = fields["error"].as_str().expect("a cause");
    let want = if fault == Fault::Conflict {
        "conflict"
    } else {
        INJECTED
    };
    assert!(cause.contains(want), "{context}: the cause: {event}");
    let message = fields["message"].as_str().expect("a message");
    assert!(
        message.contains("may have been left behind"),
        "{context}: it claims no more than is known: {event}"
    );
}

/// A body of [`CHUNKS`] chunks, different for every `seed`.
fn body(seed: u8) -> Vec<u8> {
    (0..CHUNK * CHUNKS - 7)
        .map(|i| (i % 251) as u8 ^ seed)
        .collect()
}

fn sha256_hex(bytes: &[u8]) -> String {
    crypto::hex(&crypto::sha256(bytes))
}

// ---- the gateway -------------------------------------------------------------------------------

type Served = Gateway<Faulty, FsChunkStore, MemCoordination>;

struct Fixture {
    store: Faulty,
    gateway: Arc<Served>,
    dir: tempfile::TempDir,
}

/// A gateway over a healthy [`Faulty`] with [`BUCKET`] created.
async fn fixture() -> Fixture {
    let dir = tempfile::tempdir().expect("temp dir");
    let store = Faulty::new();
    let gateway = Arc::new(
        Gateway::new(
            store.clone(),
            FsChunkStore::open(dir.path()).expect("fs store"),
            MemCoordination::new(),
        )
        .with_chunk_size(CHUNK),
    );
    assert_eq!(
        gateway.create_container(BUCKET).await.expect("create"),
        ContainerCreateAnswer::Created
    );
    Fixture {
        store,
        gateway,
        dir,
    }
}

impl Fixture {
    async fn stream(&self, key: &str, bytes: &[u8]) -> Result<PublishedObject> {
        let pieces: Vec<Result<Bytes>> = bytes
            .chunks(700)
            .map(|piece| Ok(Bytes::copy_from_slice(piece)))
            .collect();
        self.gateway
            .publish_object_streaming(
                key,
                futures_util::stream::iter(pieces),
                bytes.len() as u64,
                ContentHash::Expected(sha256_hex(bytes)),
                Some("text/plain".to_string()),
            )
            .await
    }

    async fn read(&self, key: &str) -> Option<Vec<u8>> {
        self.gateway.get_object(key).await.expect("GET")
    }

    /// (d): with entries left behind by earlier writes, the healed store overwrites, reads and
    /// deletes `key`.
    async fn assert_harmless(&self, log: &Log, key: &str, context: &str) {
        self.store.heal();
        let left = self.store.pending().await;
        let bytes = body(200);
        self.gateway
            .put_object(key, &bytes)
            .await
            .unwrap_or_else(|err| panic!("{context}: the later overwrite: {err}"));
        assert_eq!(self.read(key).await, Some(bytes), "{context}");
        assert_eq!(
            self.store.pending().await,
            left,
            "{context}: a healthy write leaves none of its own"
        );
        assert!(
            self.gateway.delete_object(key).await.expect("DELETE"),
            "{context}: the delete found the object"
        );
        assert_eq!(self.read(key).await, None, "{context}: deleted");
        let events = log.take();
        assert!(
            events.is_empty(),
            "{context}: nothing to warn of: {events:?}"
        );
    }
}

#[test]
fn a_published_buffered_put_answers_success_when_the_removal_fails() {
    logged(|log| async move {
        for fault in REMOVAL_FAULTS {
            let on = fixture().await;
            on.store.arm(Target::Removal, fault);
            let key = "bucket/buffered";
            let mut left = 0;
            for (write, seed) in [("create", 1), ("overwrite", 2)] {
                let bytes = body(seed);
                let context = format!("buffered {write} under {fault:?}");
                on.gateway
                    .put_object(key, &bytes)
                    .await
                    .unwrap_or_else(|err| panic!("{context}: the object was published: {err}"));
                assert_reported(&on.store, &log, key, fault, left).await;
                left = on.store.pending().await;
                assert_eq!(on.read(key).await, Some(bytes), "{context}: reads back");
            }
            on.assert_harmless(&log, key, &format!("buffered under {fault:?}"))
                .await;
        }
    });
}

#[test]
fn a_published_streaming_put_answers_the_same_facts_when_the_removal_fails() {
    logged(|log| async move {
        for fault in REMOVAL_FAULTS {
            let on = fixture().await;
            on.store.arm(Target::Removal, fault);
            let key = "bucket/streamed";
            let mut left = 0;
            for (write, seed) in [("create", 3), ("overwrite", 4)] {
                let bytes = body(seed);
                let context = format!("streaming {write} under {fault:?}");
                let answer = on
                    .stream(key, &bytes)
                    .await
                    .unwrap_or_else(|err| panic!("{context}: the object was published: {err}"));
                assert_reported(&on.store, &log, key, fault, left).await;
                left = on.store.pending().await;

                // What a healthy store answers: the body's digest and the time stored.
                let stored = on
                    .gateway
                    .head_object(key)
                    .await
                    .expect("HEAD")
                    .expect("the object exists");
                assert_eq!(answer.etag, sha256_hex(&bytes), "{context}");
                assert_eq!(stored.etag.as_ref(), Some(&answer.etag), "{context}");
                assert!(answer.modified.is_some(), "{context}: a time");
                assert_eq!(answer.modified, stored.modified, "{context}");
                assert_eq!(on.read(key).await, Some(bytes), "{context}: reads back");
            }
            on.assert_harmless(&log, key, &format!("streaming under {fault:?}"))
                .await;
        }
    });
}

/// (e): a publishing commit that fails or loses answers so, publishes nothing, and does not try to
/// remove the entries (which stay for the sweep), so it reports no failed removal either.
#[test]
fn a_put_whose_publishing_commit_fails_still_answers_its_failure() {
    logged(|log| async move {
        for (fault, want) in [
            (Fault::Error, INJECTED),
            (Fault::UnknownNotApplied, INJECTED),
            (Fault::Conflict, "concurrent writer"),
        ] {
            let on = fixture().await;
            let old = body(5);
            on.gateway
                .put_object("bucket/held", &old)
                .await
                .expect("the healthy PUT");
            on.store.arm(Target::Publication, fault);
            let mut left = 0;
            for (key, held) in [("bucket/held", Some(&old)), ("bucket/new", None)] {
                let bytes = body(6);
                let buffered = on.gateway.put_object(key, &bytes).await;
                let streamed = on.stream(key, &bytes).await.map(|_| ());
                for (path, answer) in [("buffered", buffered), ("streaming", streamed)] {
                    let err = answer.expect_err("an unpublished write fails");
                    assert!(err.to_string().contains(want), "{path} {fault:?}: {err}");
                }
                assert_eq!(
                    on.store.take_hits(),
                    2,
                    "{fault:?}: both commits were faulted"
                );
                assert_eq!(on.read(key).await.as_ref(), held, "{key} {fault:?}");
                left += 2 * CHUNKS;
                assert_eq!(
                    on.store.pending().await,
                    left,
                    "{key} {fault:?}: kept leases"
                );
            }
            let events = log.take();
            assert!(events.is_empty(), "{fault:?}: {events:?}");
        }
    });
}

// ---- CopyObject, over the S3 wire --------------------------------------------------------------

fn credentials() -> Credentials {
    Credentials {
        access_key_id: "AKIAIOSFODNN7EXAMPLE".to_string(),
        secret_access_key: "wJalrXUtnFEMI/K7MDENG/bPxRfiCYEXAMPLEKEY".to_string(),
    }
}

/// Serve `gateway` over S3 on loopback.
async fn serve(gateway: Arc<Served>) -> SocketAddr {
    let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind");
    let addr = listener.local_addr().expect("addr");
    let config = S3Config::new(vec![credentials()]);
    tokio::spawn(async move {
        S3Gateway::new(gateway, config)
            .serve(listener)
            .await
            .expect("serve");
    });
    addr
}

/// Send one signed request with no body and read its whole answer, head and body, as text.
async fn send(addr: SocketAddr, method: &str, path: &str, signed: &[(&str, &str)]) -> String {
    let auth = sign_with_payload_hash_and_headers(
        method,
        path,
        "",
        &addr.to_string(),
        &format_amz_date(SystemTime::now()),
        &sha256_hex(b""),
        signed,
        &credentials(),
        "us-east-1",
        "s3",
    );
    let mut head = format!(
        "{method} {path} HTTP/1.1\r\nhost: {addr}\r\nauthorization: {}\r\nx-amz-date: {}\r\n\
         x-amz-content-sha256: {}\r\nconnection: close\r\ncontent-length: 0\r\n",
        auth.authorization, auth.amz_date, auth.content_sha256,
    );
    for (name, value) in signed {
        head.push_str(&format!("{name}: {value}\r\n"));
    }
    head.push_str("\r\n");
    let mut stream = TcpStream::connect(addr).await.expect("connect");
    stream.write_all(head.as_bytes()).await.expect("send");
    let mut raw = Vec::new();
    stream.read_to_end(&mut raw).await.expect("receive");
    String::from_utf8(raw).expect("a text answer")
}

fn element(answer: &str, name: &str) -> String {
    let (_, rest) = answer
        .split_once(&format!("<{name}>"))
        .unwrap_or_else(|| panic!("no <{name}> in {answer}"));
    let (value, _) = rest.split_once(&format!("</{name}>")).expect("closed");
    value.replace("&quot;", "\"")
}

fn header(answer: &str, name: &str) -> String {
    answer
        .lines()
        .filter_map(|line| line.split_once(':'))
        .find(|(found, _)| found.eq_ignore_ascii_case(name))
        .map(|(_, value)| value.trim().to_string())
        .unwrap_or_else(|| panic!("no {name} in {answer}"))
}

#[test]
fn a_published_copy_answers_the_same_facts_when_the_removal_fails() {
    logged(|log| async move {
        // The first round, over a healthy store, holds this test to what a copy answers anyway.
        for fault in std::iter::once(None).chain(REMOVAL_FAULTS.map(Some)) {
            let on = fixture().await;
            let bytes = body(7);
            on.gateway
                .put_object("bucket/source", &bytes)
                .await
                .expect("the healthy source PUT");
            let addr = serve(Arc::clone(&on.gateway)).await;
            if let Some(fault) = fault {
                on.store.arm(Target::Removal, fault);
            }
            let mut left = 0;
            // To a new key, over it, and onto the source itself (a commit conditional on the
            // version read).
            for (key, directive) in [
                ("bucket/copied", "COPY"),
                ("bucket/copied", "COPY"),
                ("bucket/source", "REPLACE"),
            ] {
                let context = format!("copy to {key} under {fault:?}");
                let path = format!("/{key}");
                let answer = send(
                    addr,
                    "PUT",
                    &path,
                    &[
                        ("x-amz-copy-source", "/bucket/source"),
                        ("x-amz-metadata-directive", directive),
                    ],
                )
                .await;
                assert!(
                    answer.starts_with("HTTP/1.1 200 ") && answer.contains("<CopyObjectResult"),
                    "{context}: the object was published: {answer}"
                );
                if let Some(fault) = fault {
                    assert_reported(&on.store, &log, key, fault, left).await;
                    left = on.store.pending().await;
                }

                let head = send(addr, "HEAD", &path, &[]).await;
                let etag = element(&answer, "ETag");
                assert_eq!(etag, format!("\"{}\"", sha256_hex(&bytes)), "{context}");
                assert_eq!(etag, header(&head, "etag"), "{context}");
                let answered =
                    DateTime::from_str(&element(&answer, "LastModified"), Format::DateTime)
                        .expect("an ISO 8601 time");
                let shown = DateTime::from_str(&header(&head, "last-modified"), Format::HttpDate)
                    .expect("an HTTP date");
                assert_eq!(answered.secs(), shown.secs(), "{context}");
                assert_eq!(on.read(key).await.as_ref(), Some(&bytes), "{context}");
            }
            on.assert_harmless(&log, "bucket/copied", &format!("copy under {fault:?}"))
                .await;
        }
    });
}

// ---- the two whole-write functions behind `wyrd put` -------------------------------------------

/// `write_new_object`, or `write_new_object_placed` over four single-server domains.
async fn write_new(
    placed: bool,
    store: &Faulty,
    chunks: &FsChunkStore,
    name: &str,
    inode: u64,
    bytes: &[u8],
) -> Result<CommitOutcome> {
    let scheme = EcScheme::ReedSolomon { k: 2, m: 1 };
    // A clock that stands still: no lease is ever due.
    let now = || 1_000;
    let ttl = 30_000;
    let mut next = u128::from(inode) << 64;
    let mint = || {
        next += 1;
        next
    };
    if placed {
        let mut topology = Topology::new(Vec::new());
        for id in 0..4 {
            topology.register(
                id,
                wyrd_core::placement::FailureDomain::new(format!("rack-{id}")),
            );
        }
        write::write_new_object_placed(
            store, chunks, ROOT, name, inode, bytes, CHUNK, scheme, &topology, now, ttl, mint,
        )
        .await
    } else {
        write::write_new_object(
            store, chunks, ROOT, name, inode, bytes, CHUNK, scheme, now, ttl, mint,
        )
        .await
    }
}

#[test]
fn a_published_whole_write_answers_committed_when_the_removal_fails() {
    logged(|log| async move {
        for placed in [false, true] {
            for fault in REMOVAL_FAULTS {
                let on = fixture().await;
                let chunks = FsChunkStore::open(on.dir.path()).expect("fs store");
                on.store.arm(Target::Removal, fault);
                let key = "bucket/whole";
                let bytes = body(8);
                let context = format!("placed: {placed}, under {fault:?}");
                let answer = write_new(placed, &on.store, &chunks, key, 900, &bytes)
                    .await
                    .unwrap_or_else(|err| panic!("{context}: the object was published: {err}"));
                assert_eq!(answer, CommitOutcome::Committed, "{context}");
                assert_reported(&on.store, &log, key, fault, 0).await;
                let found = read::read_path(&on.store, &chunks, ROOT, key).await;
                assert_eq!(found.expect("read"), Some(bytes), "{context}: reads back");
                on.assert_harmless(&log, key, &context).await;
            }
        }
    });
}

#[test]
fn a_whole_write_whose_publishing_commit_fails_still_answers_its_failure() {
    logged(|log| async move {
        for placed in [false, true] {
            for fault in [Fault::Error, Fault::UnknownNotApplied, Fault::Conflict] {
                let on = fixture().await;
                let chunks = FsChunkStore::open(on.dir.path()).expect("fs store");
                on.store.arm(Target::Publication, fault);
                let key = "bucket/whole";
                let context = format!("placed: {placed}, {fault:?}");
                let answer = write_new(placed, &on.store, &chunks, key, 900, &body(9)).await;
                match fault {
                    Fault::Conflict => {
                        assert_eq!(answer.expect("a conflict"), CommitOutcome::Conflict);
                    }
                    _ => {
                        let err = answer.expect_err("an unpublished write fails");
                        assert!(err.to_string().contains(INJECTED), "{context}: {err}");
                    }
                }
                assert_eq!(on.store.take_hits(), 1, "{context}: the commit was faulted");
                assert_eq!(on.read(key).await, None, "{context}");
                assert_eq!(on.store.pending().await, CHUNKS, "{context}: kept leases");
                let events = log.take();
                assert!(events.is_empty(), "{context}: {events:?}");
            }
        }
    });
}
