//! Issue #972: a plain GET's object is a `200`, and no other 2xx.
//!
//! [`S3Client::get_object`] sends no `Range`, so S3 answers it with the whole object under a
//! `200`. Another 2xx is some other answer: a `206` carries a part of the object (RFC 9110
//! §15.3.7), a `204` none of it. Reporting its body as the object would report a shorter one.
//!
//! The production [`S3Client`] runs against a scripted endpoint: a loopback listener that reads
//! one whole request and answers with exact bytes.
//!
//! * **(a)** a plain GET answered `206` with 100 bytes of 3,000, `203`, `201`, `204` (with a
//!   `Content-Length: 0` and with no framing header), or a 2xx no RFC names is
//!   [`S3Error::Unreadable`] with that status, the response's request id, and a detail in the
//!   client's own words that names the status;
//! * **(b)** a `200` is the whole object, with a `Content-Length` and chunked, empty and not;
//! * **(c)** what S3 answers otherwise is untouched: a ranged GET's `206`, a DELETE's `204`, a
//!   PUT's `200`.
//!
//! RED before #972: in (a) every case is an object but the `204` with no framing header, which
//! is a body error. (b) and (c) are green before and after.

#![forbid(unsafe_code)]

use std::ffi::OsString;
use std::net::SocketAddr;
use std::time::Duration;

use bytes::Bytes;
use futures_util::stream;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::task::JoinSet;
use tokio::time::timeout;
use wyrd_validate::s3::Fetched;
use wyrd_validate::{resolve_config, Deadlines, ObjectBody, PutSource, S3Client, S3Error};

const KEY: &str = "object";
const PUT_BODY: &[u8] = b"sixteen bytes!!!";
/// The test's bound on one call, longer than every deadline of the client's.
const STALL: Duration = Duration::from_secs(60);
/// How long the endpoint waits for the client to close once it has answered.
const CLOSE_WAIT: Duration = Duration::from_secs(10);

/// `len` bytes that differ from their neighbours, so a dropped or repeated one is seen.
fn object(len: usize) -> Vec<u8> {
    (0..=250u8).cycle().take(len).collect()
}

/// One response: the status line, the request id, `headers`, then `body` as given.
fn response(status: &str, request_id: &str, headers: &[&str], body: &[u8]) -> Vec<u8> {
    let mut head = format!("HTTP/1.1 {status}\r\nx-amz-request-id: {request_id}\r\n");
    for header in headers {
        head.push_str(header);
        head.push_str("\r\n");
    }
    head.push_str("\r\n");
    let mut bytes = head.into_bytes();
    bytes.extend_from_slice(body);
    bytes
}

/// Read one request, head and declared body, and return its head.
async fn read_request(stream: &mut TcpStream) -> std::io::Result<String> {
    let mut buf = Vec::new();
    loop {
        if let Some(end) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
            let head = String::from_utf8_lossy(&buf[..end]).into_owned();
            let declared = header(&head, "content-length")
                .map_or(0, |n| n.parse().expect("a numeric request Content-Length"));
            while buf.len() < end + 4 + declared {
                read_more(stream, &mut buf).await?;
            }
            return Ok(head);
        }
        read_more(stream, &mut buf).await?;
    }
}

async fn read_more(stream: &mut TcpStream, buf: &mut Vec<u8>) -> std::io::Result<()> {
    if stream.read_buf(buf).await? == 0 {
        return Err(std::io::ErrorKind::UnexpectedEof.into());
    }
    Ok(())
}

/// The value of the request header `name`, when the request carries it.
fn header<'a>(head: &'a str, name: &str) -> Option<&'a str> {
    head.lines().skip(1).find_map(|line| {
        let (field, value) = line.split_once(':')?;
        field.eq_ignore_ascii_case(name).then(|| value.trim())
    })
}

/// An endpoint that answers one request with exact bytes. Its task is aborted on drop.
struct Endpoint {
    addr: SocketAddr,
    task: JoinSet<std::io::Result<String>>,
}

impl Endpoint {
    async fn answering(response: Vec<u8>) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0")
            .await
            .expect("endpoint bind");
        let addr = listener.local_addr().expect("endpoint addr");
        let mut task = JoinSet::new();
        task.spawn(async move {
            let (mut stream, _) = listener.accept().await?;
            let request = read_request(&mut stream).await?;
            // A client that refuses the answer on its head may close before the rest is
            // written, or before this side is shut down; neither is the endpoint's failure.
            let _ = stream.write_all(&response).await;
            let _ = stream.shutdown().await;
            let mut sink = [0u8; 1024];
            let _ = timeout(CLOSE_WAIT, async {
                while matches!(stream.read(&mut sink).await, Ok(n) if n > 0) {}
            })
            .await;
            Ok(request)
        });
        Self { addr, task }
    }

    /// The production client, configured as the binary configures it.
    fn client(&self) -> S3Client {
        let endpoint = format!("http://{}", self.addr);
        let args: Vec<String> = [
            ("--endpoint", endpoint.as_str()),
            ("--region", "us-east-1"),
            ("--bucket", "validate"),
            ("--scenario", "smoke"),
            ("--duration", "1m"),
            ("--workers", "1"),
            ("--seed", "972"),
            ("--out", "unused"),
            ("--run-id", "s3-client-get-status"),
            ("--driver-placement", "loopback"),
        ]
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
            operation: Duration::from_secs(20),
            body_idle: Duration::from_secs(10),
            body: Duration::from_secs(20),
        };
        S3Client::with_deadlines(&config, deadlines)
    }

    /// The head of the one request it was sent.
    async fn request(mut self) -> String {
        timeout(2 * CLOSE_WAIT, self.task.join_next())
            .await
            .expect("the endpoint finished")
            .expect("the endpoint ran")
            .expect("the endpoint task did not panic")
            .expect("the endpoint read a whole request")
    }
}

/// Every byte `body` hands over, to its end.
async fn read_whole(mut body: ObjectBody) -> Result<Vec<u8>, S3Error> {
    let mut bytes = Vec::new();
    while let Some(piece) = body.next_piece().await? {
        bytes.extend_from_slice(&piece);
    }
    Ok(bytes)
}

/// A plain GET answered with `response`: the whole object, or why there is none. The request
/// is checked to be the one S3 answers with a `200`: a GET with no `Range`.
async fn plain_get(case: &str, response: Vec<u8>) -> Result<Vec<u8>, S3Error> {
    let endpoint = Endpoint::answering(response).await;
    let client = endpoint.client();
    let got = timeout(STALL, async {
        read_whole(client.get_object(KEY).await?).await
    })
    .await
    .unwrap_or_else(|_| panic!("{case}: no outcome within {STALL:?}"));
    drop(client);
    let request = endpoint.request().await;
    assert!(request.starts_with("GET "), "{case}: {request}");
    assert_eq!(header(&request, "range"), None, "{case}: {request}");
    got
}

/// A case's name, its status, status line, headers and body.
type Case<'a> = (&'a str, u16, &'a str, &'a [&'a str], &'a [u8]);

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_plain_get_answered_with_a_2xx_other_than_200_is_unreadable() {
    let part = object(100);
    let whole = "Content-Length: 100";
    let cases: [Case; 7] = [
        (
            "part-of-the-object",
            206,
            "206 Partial Content",
            &["Content-Range: bytes 0-99/3000", whole],
            &part,
        ),
        (
            "transformed",
            203,
            "203 Non-Authoritative Information",
            &[whole],
            &part,
        ),
        (
            "empty-declared",
            204,
            "204 No Content",
            &["Content-Length: 0"],
            b"",
        ),
        ("empty-undeclared", 204, "204 No Content", &[], b""),
        ("created", 201, "201 Created", &[whole], &part),
        // The rule is about the status alone: chunked framing, and a status no RFC names.
        (
            "created-chunked",
            201,
            "201 Created",
            &["Transfer-Encoding: chunked"],
            b"5\r\nhello\r\n0\r\n\r\n",
        ),
        ("unnamed", 299, "299 Unnamed", &[whole], &part),
    ];
    let mut failures = Vec::new();
    for (case, status, status_line, headers, body) in cases {
        let request_id = format!("972-{case}");
        // The client's own words: the SDK's report quotes the status line and headers whatever
        // the reason, so the bare number would prove nothing.
        let named = format!("the endpoint answered HTTP {status} to a GET with no Range");
        match plain_get(case, response(status_line, &request_id, headers, body)).await {
            Err(S3Error::Unreadable {
                status: got,
                request_id: Some(id),
                detail,
            }) if got == status && id == request_id && detail.contains(&named) => {}
            Ok(bytes) => failures.push(format!(
                "{case}: HTTP {status} reported as a whole {}-byte object",
                bytes.len()
            )),
            Err(other) => failures.push(format!("{case}: HTTP {status} reported as {other:?}")),
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_plain_get_answered_200_is_the_whole_object() {
    for len in [0, 3000] {
        let want = object(len);
        let declared = format!("Content-Length: {len}");
        let mut chunked = Vec::new();
        for chunk in want.chunks(1024) {
            chunked.extend_from_slice(format!("{:x}\r\n", chunk.len()).as_bytes());
            chunked.extend_from_slice(chunk);
            chunked.extend_from_slice(b"\r\n");
        }
        chunked.extend_from_slice(b"0\r\n\r\n");
        for (framing, header, body) in [
            ("content-length", declared.as_str(), &want),
            ("chunked", "Transfer-Encoding: chunked", &chunked),
        ] {
            let case = format!("{framing}-{len}");
            let got = plain_get(&case, response("200 OK", &case, &[header], body)).await;
            assert_eq!(got.as_ref(), Ok(&want), "{case}");
        }
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_ranged_get_answered_206_is_still_its_range() {
    let part = object(100);
    let endpoint = Endpoint::answering(response(
        "206 Partial Content",
        "972-ranged",
        &["Content-Range: bytes 0-99/3000", "Content-Length: 100"],
        &part,
    ))
    .await;
    let client = endpoint.client();
    let fetched = timeout(STALL, client.get_object_range(KEY, 0, 99))
        .await
        .expect("the ranged GET ends")
        .expect("the ranged GET is answered");
    let Fetched::Object { head, body } = fetched else {
        panic!("not a 2xx: {fetched:?}");
    };
    assert_eq!(head.status, 206, "{head:?}");
    let body = body.expect("the range can be read");
    let got = timeout(STALL, read_whole(*body))
        .await
        .expect("the range ends");
    assert_eq!(got, Ok(part));
    drop(client);
    let request = endpoint.request().await;
    assert_eq!(header(&request, "range"), Some("bytes=0-99"), "{request}");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_delete_answered_204_and_a_put_answered_200_still_succeed() {
    let endpoint = Endpoint::answering(response("204 No Content", "972-delete", &[], b"")).await;
    let client = endpoint.client();
    let deleted = timeout(STALL, client.delete_object(KEY))
        .await
        .expect("the DELETE ends");
    assert_eq!(deleted, Ok(()));
    drop(client);
    assert!(endpoint.request().await.starts_with("DELETE "));

    let endpoint = Endpoint::answering(response(
        "200 OK",
        "972-put",
        &["ETag: \"0123\"", "Content-Length: 0"],
        b"",
    ))
    .await;
    let client = endpoint.client();
    let source = stream::iter([Ok::<_, std::io::Error>(Bytes::from_static(PUT_BODY))]);
    let put = timeout(
        STALL,
        client.put_object(KEY, PutSource::new(PUT_BODY.len() as u64, source)),
    )
    .await
    .expect("the PUT ends")
    .expect("the PUT is acknowledged");
    assert_eq!(put.etag.as_deref(), Some("\"0123\""));
    drop(client);
    assert!(endpoint.request().await.starts_with("PUT "));
}
