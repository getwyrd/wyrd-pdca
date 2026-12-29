//! Issue #1105: a reply that arrived and that the client's HTTP parser refused is reported as
//! that, never as "no response".
//!
//! A scripted loopback endpoint reads one whole request and answers it with exact bytes, for a
//! GET, a PUT, a DELETE, a HEAD and one listing page:
//!
//! * **(a)** bytes that are not HTTP, a status line whose status is not a number, and a header
//!   line with an invalid name each give an error that is not `NoResponse`, `RequestNotBuilt` or
//!   `Timeout`, and whose whole text, as the caller prints it (for the listing page, the
//!   [`ListingError`]'s), says that the endpoint answered and why the parser refused it, and
//!   nowhere that nothing did.
//! * **(b)** a refused connection, one closed or reset before any byte of a response, and one
//!   closed part-way through a response head stay `NoResponse`, for a listing page "no answer".
//! * **(c)** an ordinary answer is read as it was: a success, and an S3 error.
//!
//! RED before #1105: every case of (a) is `NoResponse`, "no response from the endpoint". (b) and
//! (c) hold before and after.

#![forbid(unsafe_code)]

use std::ffi::OsString;
use std::future::Future;
use std::net::SocketAddr;
use std::time::Duration;

use bytes::Bytes;
use futures_util::stream;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpSocket, TcpStream};
use tokio::task::JoinSet;
use tokio::time::timeout;
use wyrd_validate::s3::{ListingError, NoResult, S3Error};
use wyrd_validate::{resolve_config, Deadlines, ErrorCode, PutSource, S3Client};

/// The test's own bound on any one call: longer than every client deadline.
const STALL: Duration = Duration::from_secs(60);

const BUCKET: &str = "validate";

fn client(endpoint: SocketAddr) -> S3Client {
    let endpoint = format!("http://{endpoint}");
    let pairs = [
        ("--endpoint", endpoint.as_str()),
        ("--region", "us-east-1"),
        ("--bucket", BUCKET),
        ("--scenario", "smoke"),
        ("--duration", "1m"),
        ("--workers", "1"),
        ("--seed", "1105"),
        ("--out", "unused"),
        ("--run-id", "s3-client-refused-reply"),
        ("--driver-placement", "loopback"),
    ];
    let args: Vec<String> = pairs
        .iter()
        .flat_map(|(flag, value)| [flag.to_string(), value.to_string()])
        .collect();
    let lookup = |name: &str| -> Option<OsString> {
        match name {
            "AWS_ACCESS_KEY_ID" => Some("AKIAIOSFODNN7EXAMPLE".into()),
            "AWS_SECRET_ACCESS_KEY" => Some("wJalrXUtnFEMI/K7MDENG/bPxRfiCYEXAMPLEKEY".into()),
            _ => None,
        }
    };
    let config = resolve_config(&args, &lookup).expect("the configuration resolves");
    let deadlines = Deadlines {
        connect: Duration::from_secs(5),
        operation: Duration::from_secs(30),
        body_idle: Duration::from_secs(10),
        body: Duration::from_secs(30),
    };
    S3Client::with_deadlines(&config, deadlines)
}

/// `f`, bounded by [`STALL`].
async fn bounded<T>(what: &str, f: impl Future<Output = T>) -> T {
    timeout(STALL, f)
        .await
        .unwrap_or_else(|_| panic!("{what}: no outcome within {STALL:?}"))
}

// --- the calls -----------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Verb {
    Get,
    Put,
    Delete,
    Head,
    ListingPage,
}

const VERBS: [Verb; 5] = [
    Verb::Get,
    Verb::Put,
    Verb::Delete,
    Verb::Head,
    Verb::ListingPage,
];

/// A call's failure: the public error's whole text as its caller prints it, and the client's
/// typed error in it (`None` for a listing page whose answer had a head).
#[derive(Debug)]
struct Failure {
    text: String,
    error: Option<S3Error>,
}

impl From<S3Error> for Failure {
    fn from(error: S3Error) -> Self {
        Self {
            text: error.to_string(),
            error: Some(error),
        }
    }
}

impl From<ListingError> for Failure {
    fn from(error: ListingError) -> Self {
        Self {
            text: error.to_string(),
            error: match error {
                ListingError::Page {
                    cause: NoResult::NoAnswer(error),
                    ..
                } => Some(error),
                _ => None,
            },
        }
    }
}

/// Send `verb` to `endpoint`: what it reported, a success as one line of what was read.
async fn call(verb: Verb, endpoint: SocketAddr) -> Result<String, Failure> {
    let client = client(endpoint);
    let what = format!("{verb:?}");
    bounded(&what, async {
        Ok(match verb {
            Verb::Get => {
                let mut body = client.get_object("key").await?;
                let mut held = Vec::new();
                while let Some(piece) = body.next_piece().await? {
                    held.extend_from_slice(&piece);
                }
                String::from_utf8(held).expect("a text body")
            }
            Verb::Put => {
                let piece = Ok::<_, std::io::Error>(Bytes::from_static(b"hello"));
                let source = PutSource::new(5, stream::iter([piece]));
                format!("{:?}", client.put_object("key", source).await?.etag)
            }
            Verb::Delete => {
                client.delete_object("key").await?;
                "deleted".to_owned()
            }
            Verb::Head => {
                let answer = client.head_object("key").await?;
                format!("{} {}", answer.head.status, answer.outcome)
            }
            Verb::ListingPage => {
                let listing = client.list_objects_v2("list/", 2).await?;
                let keys: Vec<String> = listing.entries.into_iter().map(|e| e.key).collect();
                keys.join(" ")
            }
        })
    })
    .await
}

// --- the endpoint --------------------------------------------------------------------------

/// What the endpoint does once it has written its bytes.
#[derive(Debug, Clone, Copy)]
enum Then {
    /// Close its side, then wait for the client to close its own.
    Close,
    /// Reset the connection.
    Reset,
}

/// Read one whole request: its head, and the body its `Content-Length` declares.
async fn read_request(stream: &mut TcpStream) -> std::io::Result<()> {
    let mut head = Vec::new();
    while !head.ends_with(b"\r\n\r\n") {
        head.push(stream.read_u8().await?);
    }
    let head = String::from_utf8(head).expect("a text head");
    let declared = head
        .lines()
        .filter_map(|line| line.split_once(':'))
        .find(|(name, _)| name.eq_ignore_ascii_case("content-length"))
        .map_or(0, |(_, value)| value.trim().parse().expect("a length"));
    stream.read_exact(&mut vec![0; declared]).await?;
    Ok(())
}

/// Send `verb` to an endpoint that reads the whole request, writes `reply` and does `then`: what
/// the call reported, once the endpoint has served it.
async fn answered(verb: Verb, reply: &[u8], then: Then) -> Result<String, Failure> {
    let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind");
    let addr = listener.local_addr().expect("addr");
    let reply = reply.to_vec();
    // Aborted on drop, so a failed call leaves no endpoint behind.
    let mut endpoint = JoinSet::new();
    endpoint.spawn(async move {
        let (mut stream, _) = listener.accept().await.expect("accept");
        read_request(&mut stream).await.expect("a whole request");
        stream.write_all(&reply).await.expect("write");
        match then {
            Then::Close => {
                stream.shutdown().await.expect("shutdown");
                // Until the client hangs up, so nothing resets the reply under it.
                let _ = stream.read_u8().await;
            }
            Then::Reset => stream.set_zero_linger().expect("linger"),
        }
    });
    let outcome = call(verb, addr).await;
    bounded("the endpoint", endpoint.join_next())
        .await
        .expect("the endpoint's task")
        .expect("the endpoint served the request");
    outcome
}

// --- (a) a reply the parser refused --------------------------------------------------------

#[tokio::test]
async fn a_reply_the_parser_refuses_is_reported_as_an_answer_on_every_verb() {
    // Each reply, and the part of it the parser's reason must name.
    let refused: [(&str, &[u8], &str); 3] = [
        ("not HTTP", b"NOT HTTP\r\n\r\n", "version"),
        (
            "a status that is not a number",
            b"HTTP/1.1 abc OK\r\ncontent-length: 0\r\n\r\n",
            "status",
        ),
        (
            "an invalid header name",
            b"HTTP/1.1 200 OK\r\nbad name: x\r\ncontent-length: 0\r\n\r\n",
            "header",
        ),
    ];
    let mut wrong = Vec::new();
    for (reply, bytes, reason) in refused {
        for verb in VERBS {
            let case = format!("{verb:?} answered with {reply}");
            let failure = match answered(verb, bytes, Then::Close).await {
                Err(failure) => failure,
                Ok(read) => {
                    wrong.push(format!("{case}: a success, {read:?}"));
                    continue;
                }
            };
            let text = failure.text.to_lowercase();
            let misclassed = matches!(
                failure.error,
                Some(
                    S3Error::NoResponse { .. }
                        | S3Error::RequestNotBuilt { .. }
                        | S3Error::Timeout { .. }
                )
            );
            if misclassed
                || !text.contains("the endpoint answered")
                || !text.contains(reason)
                || text.contains("no answer")
                || text.contains("no response")
            {
                wrong.push(format!("{case}: {failure:?}"));
            }
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

// --- (b) no whole response head ------------------------------------------------------------

/// `outcome` is `NoResponse`, and its text says so.
fn assert_no_response(outcome: Result<String, Failure>, verb: Verb, case: &str) {
    let Err(failure) = outcome else {
        panic!("{verb:?}, {case}: {outcome:?}");
    };
    assert!(
        matches!(failure.error, Some(S3Error::NoResponse { .. })),
        "{verb:?}, {case}: {failure:?}"
    );
    let claim = match verb {
        Verb::ListingPage => "listing page 1: no answer: no response from the endpoint: ",
        _ => "no response from the endpoint: ",
    };
    assert!(
        failure.text.starts_with(claim),
        "{verb:?}, {case}: {failure:?}"
    );
}

#[tokio::test]
async fn a_connection_that_gave_no_whole_response_head_is_no_response() {
    // Bound and not listening, so the kernel refuses every connection to it and no other test
    // can take the port meanwhile.
    let unheard = TcpSocket::new_v4().expect("socket");
    unheard
        .bind("127.0.0.1:0".parse().expect("an address"))
        .expect("bind");
    let nowhere = unheard.local_addr().expect("addr");
    let lost: [(&str, &[u8], Then); 4] = [
        ("closed before any byte", b"", Then::Close),
        ("reset before any byte", b"", Then::Reset),
        ("closed in the status line", b"HTTP/1.1 20", Then::Close),
        (
            "closed in a header line",
            b"HTTP/1.1 200 OK\r\ncontent-le",
            Then::Close,
        ),
    ];
    for verb in VERBS {
        assert_no_response(call(verb, nowhere).await, verb, "a refused connection");
        for (case, bytes, then) in lost {
            assert_no_response(answered(verb, bytes, then).await, verb, case);
        }
    }
}

// --- (c) an ordinary answer ----------------------------------------------------------------

/// `status`, `headers` and `body`, with the body's length declared.
fn response(status: &str, headers: &str, body: &str) -> Vec<u8> {
    format!(
        "HTTP/1.1 {status}\r\n{headers}content-length: {}\r\n\r\n{body}",
        body.len()
    )
    .into_bytes()
}

#[tokio::test]
async fn an_ordinary_answer_is_read_as_it_was() {
    let page = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\
         <ListBucketResult xmlns=\"http://s3.amazonaws.com/doc/2006-03-01/\">\
         <Name>{BUCKET}</Name><Prefix>list/</Prefix><KeyCount>1</KeyCount><MaxKeys>2</MaxKeys>\
         <IsTruncated>false</IsTruncated>\
         <Contents><Key>list/one</Key><Size>5</Size></Contents></ListBucketResult>"
    );
    let etag = "etag: \"5d41\"\r\n";
    let successes = [
        (Verb::Get, response("200 OK", etag, "hello"), "hello"),
        (
            Verb::Put,
            response("200 OK", etag, ""),
            "Some(\"\\\"5d41\\\"\")",
        ),
        (
            Verb::Delete,
            b"HTTP/1.1 204 No Content\r\n\r\n".to_vec(),
            "deleted",
        ),
        (
            Verb::Head,
            response("200 OK", etag, ""),
            "200 a success, with a 0-byte body",
        ),
        (
            Verb::ListingPage,
            response("200 OK", "content-type: application/xml\r\n", &page),
            "list/one",
        ),
    ];
    for (verb, reply, want) in successes {
        match answered(verb, &reply, Then::Close).await {
            Ok(read) => assert_eq!(read, want, "{verb:?}"),
            Err(failure) => panic!("{verb:?}: {failure:?}"),
        }
    }

    let slow_down = response(
        "503 Service Unavailable",
        "",
        "<Error><Code>SlowDown</Code><Message>later</Message></Error>",
    );
    for verb in [Verb::Get, Verb::Put, Verb::Delete] {
        let outcome = answered(verb, &slow_down, Then::Close).await;
        assert!(
            matches!(
                &outcome,
                Err(Failure {
                    error: Some(S3Error::Service { status: 503, code: ErrorCode::Code(code), .. }),
                    ..
                }) if code == "SlowDown"
            ),
            "{verb:?}: {outcome:?}"
        );
    }
}
