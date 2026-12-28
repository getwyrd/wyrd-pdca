//! **No S3 route waits on a silent client past 30 s** (#1191).
//!
//! A client that sends a request head, part of the body it declared, and then nothing, while it
//! keeps its connection open, used to hold a handler, a connection and its buffers until it went
//! away: only UploadPart bounded that wait (#1194, `s3_multipart_parts.rs` (E)). Here every other
//! operation that reads a request body is held to the same rule: it answers `400 RequestTimeout`
//! once the client has sent nothing for 30 s, and it changes nothing.
//!
//! The gateway is served in-process through the real router, SigV4 verifier, `aws-chunked`
//! decoder and write path, over redb in memory and chunks on a temp dir. Each request is written
//! as raw bytes on its own loopback connection, so the test decides what is sent and when.
//!
//! * [`a_client_that_goes_silent_mid_body_is_answered_request_timeout`]: all ten operations, with
//!   PutObject in each payload form, onto a free key and over an object. Every client goes silent
//!   at the same time, so they wait out one bound together.
//! * [`a_slow_client_that_keeps_sending_is_not_cut_off`]: a PutObject, signed and `aws-chunked`,
//!   and a DeleteObjects, sent in pieces 16 s apart over 32 s in all, succeed.
//! * [`the_same_requests_sent_whole_are_served`]: each of those requests, sent whole, does what it
//!   asks for. So "it changed nothing" above is the stall's doing, not a request that never could.
//! * [`a_torn_body_keeps_each_routes_answer`]: a connection closed mid-body is not a silent one,
//!   and still answers what each route answered before the bound.
//!
//! The waits are real time: under a paused tokio clock, real sockets let timers fire early. On
//! the base the first test fails by assertion, every request unanswered after [`NO_ANSWER`]; the
//! other three pass there too. The file uses only API the base has.

#![forbid(unsafe_code)]

use std::collections::BTreeSet;
use std::net::SocketAddr;
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime};

use futures_util::future::join_all;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::task::JoinHandle;
use wyrd_chunkstore_fs::FsChunkStore;
use wyrd_coordination_mem::MemCoordination;
use wyrd_gateway_s3::crypto::{hex, sha256};
use wyrd_gateway_s3::sigv4::{
    format_amz_date, sign_with_payload_hash_and_headers, signing_key_for, Credentials,
    StreamingContext,
};
use wyrd_gateway_s3::streaming::sign_chunk;
use wyrd_gateway_s3::{S3Config, S3Gateway};
use wyrd_metadata_redb::RedbMetadataStore;
use wyrd_server::Gateway;

const ACCESS_KEY: &str = "AKIAIOSFODNN7EXAMPLE";
const SECRET_KEY: &str = "wJalrXUtnFEMI/K7MDENG/bPxRfiCYEXAMPLEKEY";
const REGION: &str = "us-east-1";
const STREAMING: &str = "STREAMING-AWS4-HMAC-SHA256-PAYLOAD";
const UNSIGNED: &str = "UNSIGNED-PAYLOAD";

/// The bound under test: how long the front door waits on a client that sends nothing.
const IDLE: Duration = Duration::from_secs(30);
/// When the test stops waiting for an answer and fails: twice the bound.
const NO_ANSWER: Duration = Duration::from_secs(60);
/// How long any exchange that waits on nothing may take.
const PROMPT: Duration = Duration::from_secs(20);

/// The storage chunk the gateway splits an object into, lowered from the production 1 MiB.
const CHUNK: usize = 64 * 1024;
/// The body of a stalled PutObject: half of it is more than one storage chunk, so a chunk has been
/// leased and written by the time the client goes silent.
const LARGE: usize = 3 * CHUNK + 5;
/// The body of a slow PutObject, smaller than one storage chunk: its first lease is taken only
/// once the body has ended, so no lease expiry can decide the result (#1363).
const SMALL: usize = 24_000;
/// The data one `aws-chunked` chunk of a stalled PutObject carries.
const FRAME: usize = 16 * 1024;

/// The bucket most legs address, and the one only CreateMultipartUpload's leg opens an upload in.
const BUCKET: &str = "objects";
const UPLOADS: &str = "uploads-of-create";

// ---- the gateway --------------------------------------------------------------------------------

/// A gateway serving on loopback; stopped, and its directory removed, when dropped.
struct Served {
    addr: SocketAddr,
    server: JoinHandle<()>,
    _dir: tempfile::TempDir,
}

impl Drop for Served {
    fn drop(&mut self) {
        self.server.abort();
    }
}

fn credentials() -> Credentials {
    Credentials {
        access_key_id: ACCESS_KEY.to_string(),
        secret_access_key: SECRET_KEY.to_string(),
    }
}

/// A fresh store served on an ephemeral port, with the multipart reaper declared: undeclared, the
/// multipart verbs answer `503` before they read a body.
async fn start() -> Served {
    let dir = tempfile::tempdir().expect("temp dir");
    let gateway = Arc::new(
        Gateway::new(
            RedbMetadataStore::in_memory().expect("redb"),
            FsChunkStore::open(dir.path()).expect("fs store"),
            MemCoordination::new(),
        )
        .with_chunk_size(CHUNK),
    );
    let mut config = S3Config::new(vec![credentials()]);
    config.multipart_reaper_deployed = true;
    let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind");
    let addr = listener.local_addr().expect("addr");
    let server = tokio::spawn(async move {
        S3Gateway::new(gateway, config)
            .serve(listener)
            .await
            .expect("serve");
    });
    Served {
        addr,
        server,
        _dir: dir,
    }
}

// ---- the wire -----------------------------------------------------------------------------------

/// One request as it goes on the wire: its head, and the body that head declares.
struct Request {
    head: Vec<u8>,
    body: Vec<u8>,
}

/// The `x-amz-date` of a request signed now.
fn amz_date() -> String {
    // wall-clock exempt (test crate): the gateway checks a signature's freshness against the real
    // clock; no lifecycle under test reads it.
    #[allow(clippy::disallowed_methods)]
    let now = SystemTime::now();
    format_amz_date(now)
}

/// The head of `method` on `target` (a path, and a query after `?`), signed with `payload_hash`
/// and the headers `extra`, declaring `content_length` bytes. Answers the signature too, which
/// seeds an `aws-chunked` body's. It does not ask the server to close the connection.
fn signed_head(
    addr: SocketAddr,
    method: &str,
    target: &str,
    date: &str,
    payload_hash: &str,
    extra: &[(&str, &str)],
) -> (String, String) {
    let (path, query) = target.split_once('?').unwrap_or((target, ""));
    let signed = sign_with_payload_hash_and_headers(
        method,
        path,
        query,
        &addr.to_string(),
        date,
        payload_hash,
        extra,
        &credentials(),
        REGION,
        "s3",
    );
    let seed = signed
        .authorization
        .rsplit_once("Signature=")
        .expect("the Authorization header ends in its signature")
        .1
        .to_string();
    let mut head = format!(
        "{method} {target} HTTP/1.1\r\nhost: {addr}\r\nauthorization: {}\r\nx-amz-date: {}\r\n\
         x-amz-content-sha256: {}\r\n",
        signed.authorization, signed.amz_date, signed.content_sha256,
    );
    for (name, value) in extra {
        head.push_str(&format!("{name}: {value}\r\n"));
    }
    (head, seed)
}

fn with_length(head: String, content_length: usize) -> Vec<u8> {
    format!("{head}content-length: {content_length}\r\n\r\n").into_bytes()
}

/// A request whose payload hash is `body`'s own.
fn signed(addr: SocketAddr, method: &str, target: &str, body: &[u8]) -> Request {
    single_shot(addr, method, target, &hex(&sha256(body)), body)
}

/// A request that carries `body` as it is, signed with `payload_hash`.
fn single_shot(
    addr: SocketAddr,
    method: &str,
    target: &str,
    payload_hash: &str,
    body: &[u8],
) -> Request {
    let (head, _) = signed_head(addr, method, target, &amz_date(), payload_hash, &[]);
    Request {
        head: with_length(head, body.len()),
        body: body.to_vec(),
    }
}

/// A request that carries `content` as signed `aws-chunked`, in chunks of `frame` bytes, as a
/// stock SDK streams a body. An empty `content` is the one terminating chunk an SDK frames the
/// body of a verb that has none in.
fn chunked(
    addr: SocketAddr,
    method: &str,
    target: &str,
    extra: &[(&str, &str)],
    content: &[u8],
    frame: usize,
) -> Request {
    let date = amz_date();
    let decoded = content.len().to_string();
    let mut headers = vec![
        ("content-encoding", "aws-chunked"),
        ("x-amz-decoded-content-length", decoded.as_str()),
    ];
    headers.extend_from_slice(extra);
    let (head, seed) = signed_head(addr, method, target, &date, STREAMING, &headers);
    let ctx = StreamingContext {
        seed_signature: seed.clone(),
        signing_key: signing_key_for(SECRET_KEY, &date[..8], REGION, "s3"),
        date_time: date.clone(),
        scope: format!("{}/{REGION}/s3/aws4_request", &date[..8]),
        signed: true,
        trailer: None,
        decoded_content_length: Some(content.len() as u64),
    };
    let mut body = Vec::new();
    let mut previous = seed;
    for data in content.chunks(frame).chain([&[][..]]) {
        previous = sign_chunk(&ctx, &previous, data);
        body.extend_from_slice(
            format!("{:x};chunk-signature={previous}\r\n", data.len()).as_bytes(),
        );
        body.extend_from_slice(data);
        body.extend_from_slice(b"\r\n");
    }
    Request {
        head: with_length(head, body.len()),
        body,
    }
}

/// An answer: its status, and its body.
#[derive(Debug)]
struct Reply {
    status: u16,
    body: Vec<u8>,
}

impl Reply {
    fn text(&self) -> String {
        String::from_utf8_lossy(&self.body).into_owned()
    }

    /// The text of the body's first `<name>` element, if any.
    fn element(&self, name: &str) -> Option<String> {
        let text = self.text();
        let (_, rest) = text.split_once(&format!("<{name}>"))?;
        let (value, _) = rest.split_once(&format!("</{name}>"))?;
        Some(value.to_string())
    }

    /// The status and the S3 error code.
    fn answer(&self) -> (u16, Option<String>) {
        (self.status, self.element("Code"))
    }
}

/// The body of an answer whose bytes past its head are `raw`, once all of it has arrived: by its
/// `Content-Length`, or by the last chunk of a `chunked` one. `None` while more is to come.
fn whole_body(head: &str, raw: &[u8]) -> Option<Vec<u8>> {
    let header = |name: &str| head.lines().find_map(|line| line.strip_prefix(name));
    if let Some(length) = header("content-length:") {
        let length: usize = length.trim().parse().expect("a content-length");
        return raw.get(..length).map(<[u8]>::to_vec);
    }
    assert_eq!(
        header("transfer-encoding:").map(str::trim),
        Some("chunked"),
        "a body of a declared end: {head}"
    );
    let (mut body, mut rest) = (Vec::new(), raw);
    loop {
        let line_end = rest.windows(2).position(|w| w == b"\r\n")?;
        let size = String::from_utf8_lossy(&rest[..line_end]);
        let size = usize::from_str_radix(size.trim(), 16).expect("a chunk size");
        let data = rest.get(line_end + 2..line_end + 2 + size + 2)?;
        if size == 0 {
            return Some(body);
        }
        body.extend_from_slice(&data[..size]);
        rest = &rest[line_end + 2 + size + 2..];
    }
}

/// Read one whole answer, leaving the connection as the server left it. `Err` says why there is
/// none.
async fn read_reply(stream: &mut TcpStream, head_only: bool) -> Result<Reply, String> {
    let mut raw = Vec::new();
    loop {
        if let Some(at) = raw.windows(4).position(|w| w == b"\r\n\r\n") {
            let head = String::from_utf8_lossy(&raw[..at]).to_ascii_lowercase();
            let status = head
                .split_whitespace()
                .nth(1)
                .and_then(|status| status.parse::<u16>().ok())
                .ok_or_else(|| format!("no status in {head:?}"))?;
            let body = if head_only || status == 204 {
                Some(Vec::new())
            } else {
                whole_body(&head, &raw[at + 4..])
            };
            if let Some(body) = body {
                return Ok(Reply { status, body });
            }
        }
        let read = stream.read_buf(&mut raw).await;
        if !matches!(read, Ok(n) if n > 0) {
            return Err(format!(
                "the connection ended before a whole answer: {read:?}, after {:?}",
                String::from_utf8_lossy(&raw)
            ));
        }
    }
}

/// Send `request` whole, and read its answer.
async fn exchange(addr: SocketAddr, request: &Request) -> Reply {
    let head_only = request.head.starts_with(b"HEAD ");
    let talk = async {
        let mut stream = TcpStream::connect(addr).await.expect("connect");
        stream.write_all(&request.head).await.expect("write head");
        stream.write_all(&request.body).await.expect("write body");
        read_reply(&mut stream, head_only).await
    };
    let line = String::from_utf8_lossy(&request.head);
    let line = line.lines().next().unwrap_or_default();
    tokio::time::timeout(PROMPT, talk)
        .await
        .unwrap_or_else(|_| panic!("{line}: no answer within {PROMPT:?}"))
        .unwrap_or_else(|why| panic!("{line}: {why}"))
}

/// Send a signed request with `body`, and read its answer.
async fn send(addr: SocketAddr, method: &str, target: &str, body: &[u8]) -> Reply {
    exchange(addr, &signed(addr, method, target, body)).await
}

/// [`send`], which must be answered `status`.
async fn must(addr: SocketAddr, method: &str, target: &str, body: &[u8], status: u16) -> Reply {
    let reply = send(addr, method, target, body).await;
    assert_eq!(reply.status, status, "{method} {target}: {}", reply.text());
    reply
}

fn content(seed: usize, len: usize) -> Vec<u8> {
    (0..len).map(|i| ((i * 7 + seed) % 251) as u8).collect()
}

/// Open an upload of `path` with one committed part: its upload id, and that part's ETag.
async fn open_upload(addr: SocketAddr, path: &str) -> (String, String) {
    let created = must(addr, "POST", &format!("{path}?uploads"), b"", 200).await;
    let upload_id = created.element("UploadId").expect("an upload id");
    let part = content(3, 100);
    let target = format!("{path}?partNumber=1&uploadId={upload_id}");
    must(addr, "PUT", &target, &part, 200).await;
    (upload_id, hex(&sha256(&part)))
}

// ---- the operations -----------------------------------------------------------------------------

/// What a leg's request would change, read back over S3.
#[derive(Clone)]
enum Holds {
    /// The object at this path: its bytes, or its absence.
    Object(String),
    /// Whether this bucket exists.
    Bucket(String),
    /// The keys with an open upload in this bucket.
    OpenUploads(String),
    /// Whether this upload, `path?uploadId=…`, is open, and its parts.
    Upload(String),
    /// Each of these.
    Both(Box<Holds>, Box<Holds>),
}

impl Holds {
    /// The state now, as text: two readings are equal exactly when nothing changed between them.
    fn read(
        &self,
        addr: SocketAddr,
    ) -> std::pin::Pin<Box<dyn std::future::Future<Output = String> + '_>> {
        Box::pin(async move {
            match self {
                Self::Object(path) => {
                    let reply = send(addr, "GET", path, b"").await;
                    match reply.answer() {
                        (200, _) => format!("{path} holds {}", hex(&sha256(&reply.body))),
                        (404, Some(code)) if code == "NoSuchKey" => format!("{path} is absent"),
                        other => panic!("GET {path}: {other:?}"),
                    }
                }
                Self::Bucket(path) => match send(addr, "HEAD", path, b"").await.status {
                    200 => format!("{path} exists"),
                    404 => format!("{path} is absent"),
                    other => panic!("HEAD {path}: {other}"),
                },
                Self::OpenUploads(path) => {
                    let listed = must(addr, "GET", &format!("{path}?uploads"), b"", 200).await;
                    let text = listed.text();
                    let keys: BTreeSet<&str> = text
                        .split("<Key>")
                        .skip(1)
                        .filter_map(|rest| rest.split_once("</Key>").map(|(key, _)| key))
                        .collect();
                    format!("{path} has open uploads of {keys:?}")
                }
                Self::Upload(target) => {
                    let reply = send(addr, "GET", target, b"").await;
                    match reply.answer() {
                        (200, _) => format!("{target} is open with {}", reply.text()),
                        (404, Some(code)) if code == "NoSuchUpload" => {
                            format!("{target} is not open")
                        }
                        other => panic!("GET {target}: {other:?}"),
                    }
                }
                Self::Both(one, other) => {
                    format!("{}; {}", one.read(addr).await, other.read(addr).await)
                }
            }
        })
    }
}

/// How a PutObject's payload is sent: with its signed digest, as signed `aws-chunked`, or
/// `UNSIGNED-PAYLOAD`.
enum Form {
    Signed,
    Chunked,
    Unsigned,
}

/// One operation, as the request that would carry it out.
struct Leg {
    name: &'static str,
    request: Request,
    /// How much of the body is sent before the client goes silent, or closes.
    sent: usize,
    /// What the request changes when it is served; `None` for one that only reads.
    changes: Option<Holds>,
    /// The status of the request sent whole.
    served: u16,
    /// What a body cut off by its connection answers, on the base and with the bound.
    torn: (u16, &'static str),
}

/// A leg that sends half of its body.
fn leg(
    name: &'static str,
    request: Request,
    changes: Option<Holds>,
    served: u16,
    torn: (u16, &'static str),
) -> Leg {
    let sent = request.body.len() / 2;
    assert!(sent > 0 && sent < request.body.len(), "{name}: part of it");
    Leg {
        name,
        request,
        sent,
        changes,
        served,
        torn,
    }
}

/// Every operation this bound covers, on a gateway set up for each to succeed: PutObject in each
/// payload form, onto a free key and over an object, and one request of each other operation. The
/// verbs that take no body carry the terminating `aws-chunked` chunk an SDK may send for none.
async fn legs(addr: SocketAddr) -> Vec<Leg> {
    const INCOMPLETE: (u16, &str) = (400, "IncompleteBody");
    // What a single-shot PUT cut off by its connection answers today: the transport's error has
    // no S3 code of its own. Kept here so the bound is seen not to change it, not as the answer
    // it should have (#1218).
    const UNTYPED: (u16, &str) = (500, "InternalError");

    for bucket in [BUCKET, UPLOADS, "doomed"] {
        must(addr, "PUT", &format!("/{bucket}"), b"", 200).await;
    }
    let mut legs = Vec::new();

    let object = content(11, LARGE);
    for (name, key, form, over) in [
        (
            "PutObject, signed, free key",
            "signed-free",
            Form::Signed,
            false,
        ),
        (
            "PutObject, signed, over an object",
            "signed-over",
            Form::Signed,
            true,
        ),
        (
            "PutObject, aws-chunked, free key",
            "chunked-free",
            Form::Chunked,
            false,
        ),
        (
            "PutObject, aws-chunked, over an object",
            "chunked-over",
            Form::Chunked,
            true,
        ),
        (
            "PutObject, unsigned, free key",
            "unsigned-free",
            Form::Unsigned,
            false,
        ),
        (
            "PutObject, unsigned, over an object",
            "unsigned-over",
            Form::Unsigned,
            true,
        ),
    ] {
        let path = format!("/{BUCKET}/{key}");
        if over {
            must(addr, "PUT", &path, b"the object before", 200).await;
        }
        let (request, torn) = match form {
            Form::Signed => (signed(addr, "PUT", &path, &object), UNTYPED),
            Form::Chunked => (chunked(addr, "PUT", &path, &[], &object, FRAME), INCOMPLETE),
            Form::Unsigned => (single_shot(addr, "PUT", &path, UNSIGNED, &object), UNTYPED),
        };
        legs.push(leg(name, request, Some(Holds::Object(path)), 200, torn));
    }

    let victim = format!("/{BUCKET}/victim");
    must(addr, "PUT", &victim, b"a victim", 200).await;
    legs.push(leg(
        "DeleteObjects",
        signed(
            addr,
            "POST",
            &format!("/{BUCKET}?delete"),
            b"<Delete><Object><Key>victim</Key></Object></Delete>",
        ),
        Some(Holds::Object(victim)),
        200,
        (400, "MalformedXML"),
    ));

    let source = format!("/{BUCKET}/source");
    must(addr, "PUT", &source, b"the source", 200).await;
    let copy = format!("/{BUCKET}/copy");
    legs.push(leg(
        "CopyObject",
        chunked(
            addr,
            "PUT",
            &copy,
            &[("x-amz-copy-source", source.as_str())],
            b"",
            FRAME,
        ),
        Some(Holds::Object(copy)),
        200,
        INCOMPLETE,
    ));

    legs.push(leg(
        "CreateBucket",
        signed(
            addr,
            "PUT",
            "/created",
            b"<CreateBucketConfiguration><LocationConstraint>us-east-1</LocationConstraint>\
              </CreateBucketConfiguration>",
        ),
        Some(Holds::Bucket("/created".to_string())),
        200,
        INCOMPLETE,
    ));
    legs.push(leg(
        "DeleteBucket",
        chunked(addr, "DELETE", "/doomed", &[], b"", FRAME),
        Some(Holds::Bucket("/doomed".to_string())),
        204,
        INCOMPLETE,
    ));

    legs.push(leg(
        "CreateMultipartUpload",
        chunked(
            addr,
            "POST",
            &format!("/{UPLOADS}/opened?uploads"),
            &[],
            b"",
            FRAME,
        ),
        Some(Holds::OpenUploads(format!("/{UPLOADS}"))),
        200,
        INCOMPLETE,
    ));

    let aborted = format!("/{BUCKET}/aborted");
    let (upload_id, _) = open_upload(addr, &aborted).await;
    let target = format!("{aborted}?uploadId={upload_id}");
    legs.push(leg(
        "AbortMultipartUpload",
        chunked(addr, "DELETE", &target, &[], b"", FRAME),
        Some(Holds::Upload(target)),
        204,
        INCOMPLETE,
    ));

    let listed = format!("/{BUCKET}/listed");
    let (upload_id, _) = open_upload(addr, &listed).await;
    let target = format!("{listed}?uploadId={upload_id}");
    legs.push(leg(
        "ListParts",
        chunked(addr, "GET", &target, &[], b"", FRAME),
        None,
        200,
        INCOMPLETE,
    ));
    legs.push(leg(
        "ListMultipartUploads",
        chunked(addr, "GET", &format!("/{BUCKET}?uploads"), &[], b"", FRAME),
        None,
        200,
        INCOMPLETE,
    ));

    let completed = format!("/{BUCKET}/completed");
    let (upload_id, etag) = open_upload(addr, &completed).await;
    let target = format!("{completed}?uploadId={upload_id}");
    let list = format!(
        "<CompleteMultipartUpload><Part><PartNumber>1</PartNumber><ETag>\"{etag}\"</ETag></Part>\
         </CompleteMultipartUpload>"
    );
    legs.push(leg(
        "CompleteMultipartUpload",
        signed(addr, "POST", &target, list.as_bytes()),
        Some(Holds::Both(
            Box::new(Holds::Object(completed)),
            Box::new(Holds::Upload(target)),
        )),
        200,
        INCOMPLETE,
    ));
    legs
}

/// The state each leg's request would change, in the legs' order.
async fn states(addr: SocketAddr, legs: &[Leg]) -> Vec<Option<String>> {
    let mut states = Vec::with_capacity(legs.len());
    for leg in legs {
        states.push(match &leg.changes {
            Some(holds) => Some(holds.read(addr).await),
            None => None,
        });
    }
    states
}

/// Send `leg`'s head and the part of its body it sends, then nothing, keeping the connection
/// open. What is wrong with what the client then sees, or `None`: it is answered `400
/// RequestTimeout`, no sooner than the bound after its last byte, and its connection is let go.
async fn stall(addr: SocketAddr, leg: &Leg) -> Option<String> {
    let mut stream = TcpStream::connect(addr).await.expect("connect");
    stream.write_all(&leg.request.head).await.expect("head");
    let last_sent = Instant::now();
    let talk = async {
        stream
            .write_all(&leg.request.body[..leg.sent])
            .await
            .expect("part of the body");
        read_reply(&mut stream, false).await
    };
    let reply = match tokio::time::timeout(NO_ANSWER, talk).await {
        Err(_) => return Some(format!("no answer within {NO_ANSWER:?} of its last byte")),
        Ok(Err(why)) => return Some(why),
        Ok(Ok(reply)) => reply,
    };
    let waited = last_sent.elapsed();
    if reply.answer() != (400, Some("RequestTimeout".to_string())) {
        return Some(format!("{:?} after {waited:?}", reply.answer()));
    }
    if waited < IDLE {
        return Some(format!("refused {waited:?} after its last byte"));
    }
    // The answer is not all the client held: the connection goes with it.
    match tokio::time::timeout(PROMPT, stream.read_u8()).await {
        Err(_) => Some("answered, and its connection still held".to_string()),
        Ok(Ok(byte)) => Some(format!("byte {byte:#x} after the answer")),
        Ok(Err(_)) => None,
    }
}

// ---- the tests ----------------------------------------------------------------------------------

/// A signed client that sends the head and part of the body, then goes silent with its connection
/// open, is answered `400 RequestTimeout` once it has sent nothing for 30 s, on every operation
/// that reads a body, and what the request would have changed is as it was. One more PutObject
/// sends its whole framing, terminating chunk included, but fewer bytes than its
/// `Content-Length`: the object is all there, and must still not be published.
#[tokio::test]
async fn a_client_that_goes_silent_mid_body_is_answered_request_timeout() {
    let served = start().await;
    let addr = served.addr;
    let mut legs = legs(addr).await;
    for (name, key, over) in [
        (
            "PutObject, aws-chunked, short of its Content-Length",
            "short-free",
            false,
        ),
        (
            "PutObject, aws-chunked, short, over an object",
            "short-over",
            true,
        ),
    ] {
        let path = format!("/{BUCKET}/{key}");
        if over {
            must(addr, "PUT", &path, b"the object before", 200).await;
        }
        let mut request = chunked(addr, "PUT", &path, &[], &content(5, LARGE), FRAME);
        let sent = request.body.len();
        let head = String::from_utf8(request.head).expect("a text head");
        let declared = format!("content-length: {sent}\r\n\r\n");
        assert!(head.ends_with(&declared), "{head}");
        request.head = with_length(head.replace(&declared, ""), sent + 10);
        legs.push(Leg {
            name,
            request,
            sent,
            changes: Some(Holds::Object(path)),
            served: 0,
            torn: (0, ""),
        });
    }

    let before = states(addr, &legs).await;
    let wrong = join_all(legs.iter().map(|leg| stall(addr, leg))).await;
    let after = states(addr, &legs).await;

    let mut faults = Vec::new();
    for (index, leg) in legs.iter().enumerate() {
        if let Some(wrong) = &wrong[index] {
            faults.push(format!("{}: {wrong}", leg.name));
        }
        if before[index] != after[index] {
            faults.push(format!(
                "{}: changed {:?} into {:?}",
                leg.name, before[index], after[index]
            ));
        }
    }
    assert!(
        faults.is_empty(),
        "{} of {} silent clients were not refused as they must be:\n{}",
        faults.len(),
        legs.len(),
        faults.join("\n")
    );
}

/// A client that keeps sending, with gaps shorter than the bound, is not cut off by it, however
/// long the whole takes: three pieces 16 s apart are served, 32 s after the first. On PutObject,
/// single-shot and as one `aws-chunked` chunk (which the decoder hands on only once it is whole),
/// with a body smaller than one storage chunk; and on DeleteObjects, which reads its body whole
/// before it acts.
#[tokio::test]
async fn a_slow_client_that_keeps_sending_is_not_cut_off() {
    const GAP: Duration = Duration::from_secs(16);
    let served = start().await;
    let addr = served.addr;
    must(addr, "PUT", &format!("/{BUCKET}"), b"", 200).await;
    let victim = format!("/{BUCKET}/victim");
    must(addr, "PUT", &victim, b"a victim", 200).await;

    const { assert!(SMALL < CHUNK) };
    let object = content(29, SMALL);
    let single = format!("/{BUCKET}/slow-signed");
    let framed = format!("/{BUCKET}/slow-chunked");
    let requests = [
        ("PutObject, signed", signed(addr, "PUT", &single, &object)),
        (
            "PutObject, one aws-chunked chunk",
            chunked(addr, "PUT", &framed, &[], &object, SMALL),
        ),
        (
            "DeleteObjects",
            signed(
                addr,
                "POST",
                &format!("/{BUCKET}?delete"),
                b"<Delete><Object><Key>victim</Key></Object></Delete>",
            ),
        ),
    ];
    let replies = join_all(requests.iter().map(|(name, request)| async move {
        let mut stream = TcpStream::connect(addr).await.expect("connect");
        stream.write_all(&request.head).await.expect("head");
        let started = Instant::now();
        let third = request.body.len().div_ceil(3);
        for (index, piece) in request.body.chunks(third).enumerate() {
            if index > 0 {
                tokio::time::sleep(GAP).await;
            }
            // A gateway that has already refused the request may have closed the connection:
            // what it answered is read below.
            if stream.write_all(piece).await.is_err() {
                break;
            }
        }
        let reply = tokio::time::timeout(PROMPT, read_reply(&mut stream, false))
            .await
            .unwrap_or_else(|_| panic!("{name}: no answer once the body was whole"))
            .unwrap_or_else(|why| panic!("{name}: {why}"));
        (reply, started.elapsed())
    }))
    .await;

    for ((name, _), (reply, took)) in requests.iter().zip(&replies) {
        assert_eq!(
            reply.status,
            200,
            "{name}, after {took:?}: {}",
            reply.text()
        );
        assert!(*took > IDLE, "{name}: longer than the bound: {took:?}");
    }
    assert_eq!(replies[2].0.element("Key").as_deref(), Some("victim"));
    for path in [&single, &framed] {
        let stored = must(addr, "GET", path, b"", 200).await;
        assert!(stored.body == object, "{path}: the object the client sent");
    }
    must(addr, "GET", &victim, b"", 404).await;
}

/// Each request of the stalled test, sent whole to a gateway set up the same way, is served, and
/// each that changes something changes it: the state the stalled test finds unchanged is state
/// its requests change.
#[tokio::test]
async fn the_same_requests_sent_whole_are_served() {
    let served = start().await;
    let addr = served.addr;
    for leg in legs(addr).await {
        let before = match &leg.changes {
            Some(holds) => Some(holds.read(addr).await),
            None => None,
        };
        let reply = exchange(addr, &leg.request).await;
        assert_eq!(
            reply.answer(),
            (leg.served, None),
            "{}: {}",
            leg.name,
            reply.text()
        );
        if let (Some(holds), Some(before)) = (&leg.changes, before) {
            let after = holds.read(addr).await;
            assert_ne!(before, after, "{}: it changes what it asks to", leg.name);
        }
    }
}

/// A body its connection cuts off mid-way is torn, not silent: it is answered at once, each route
/// as it answered before the bound, and changes nothing. The client closes only its sending half,
/// so it can still read the answer.
#[tokio::test]
async fn a_torn_body_keeps_each_routes_answer() {
    let served = start().await;
    let addr = served.addr;
    let legs = legs(addr).await;
    let before = states(addr, &legs).await;
    for leg in &legs {
        let talk = async {
            let mut stream = TcpStream::connect(addr).await.expect("connect");
            stream.write_all(&leg.request.head).await.expect("head");
            stream
                .write_all(&leg.request.body[..leg.sent])
                .await
                .expect("part of the body");
            stream.shutdown().await.expect("close the sending half");
            read_reply(&mut stream, false).await
        };
        let reply = tokio::time::timeout(PROMPT, talk)
            .await
            .unwrap_or_else(|_| panic!("{}: no answer to a torn body", leg.name))
            .unwrap_or_else(|why| panic!("{}: {why}", leg.name));
        let (status, code) = leg.torn;
        assert_eq!(
            reply.answer(),
            (status, Some(code.to_string())),
            "{}: {}",
            leg.name,
            reply.text()
        );
    }
    assert_eq!(states(addr, &legs).await, before, "nothing changed");
}
