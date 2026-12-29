# Adversarial review: issue 1105

I ran the patch in a scratch copy of `$PDCA_TARGET`, with a throwaway loopback probe (300 calls per case). Two refutations landed.

- NEEDS-HUMAN [impl] — **A PUT answered with garbage is still reported as "no response" when the endpoint hangs up without reading the whole request.** `crates/validate/src/s3/wire.rs:160` turns every error that is neither a parse error nor a cancellation into a plain I/O error, and so into `NoResponse`. When the endpoint closes early, hyper's body write fails first (`BodyWrite`, broken pipe or reset) and hyper never parses the reply.
  - **Failing case:** the listener does one `read` of up to 8192 bytes, writes `NOT HTTP\r\n\r\n` and closes. A 5-byte PUT gave "no response from the endpoint: … error writing a body to connection" in 300 of 300 calls. A 64 KiB and a 16 MiB PUT, after a 1024-byte read, also gave it in 300 of 300. With no read at all, the 5-byte PUT gave it in 56 of 300. GET with the same 8192-byte read was correct in 300 of 300.
  - **The reply had arrived.** In the scratch copy I made that arm call the patch's own `task.held()` (100 calls per case). It returned `Some(12)`, the exact length of the reply, for every `NOT HTTP` case that reached the arm. This contradicts the patch's own doc at `wire.rs:126` ("bytes that arrived are never reported as none") and the brief's invariant.
  - **Why the evidence missed it:** the scripted endpoint always drains the whole request before answering (`crates/validate/tests/s3_client_refused_reply.rs:207`), so the PUT case in (a) passes only for an endpoint that reads the body.
  - **Fix direction:** ask `held()` in this arm too, except when `is_incomplete_message()` is true, so that (b) still holds. Add a PUT case whose endpoint does not read the body. The held bytes may be a valid HTTP reply: an early `503` hit the same arm with `Some(74)`. So the text must not say they were refused as HTTP.

- NEEDS-HUMAN [impl] — **A valid HTTP reply that arrives before the request is sent is reported as not being HTTP.** `Unparsed::Unasked` (`crates/validate/src/s3/wire.rs:152-155`) covers bytes that no parser looked at, but `crates/validate/src/s3/error.rs:195-199` prefixes every `Unparsed` with "what it sent could not be read as an HTTP response".
  - **Failing case:** an endpoint that sheds load on accept, writing `HTTP/1.1 503 Service Unavailable\r\ncontent-length: 0\r\nconnection: close\r\n\r\n` and closing. GET reported "could not be read as an HTTP response: at least 74 bytes arrived before the request was sent" in 297 of 300 calls, and `HTTP 503` in the other 3, on timing alone.
  - The base was also wrong here (`NoResponse`), but the new claim is false and introduced by this patch. The client only measured that bytes came early. The unit test uses only an SSH banner, so it does not catch this.
  - **Fix direction:** word this case as what was measured, without saying the bytes are not HTTP.
  - **Related doc slip:** `crates/validate/src/s3/answer.rs:47-50` still says that a call which reached the connector and sent nothing stays `NoResponse`. `Unasked` is such a call, and it is now `Unparsed`.

Attempted and could not refute:

- **Red→green for the new test file.** Green in my copy. `gate-logs/C4-verify.log` shows all 15 cases of (a) as `NoResponse` with production reverted, while (b) and (c) pass. The test drives the public `S3Client`, not a copy of it.
- **Red→green for the smoke legs.** `C4-verify` does not run them, so I did. Both new `smoke_loopback.rs` tests pass with the patch and fail with `crates/validate/src` reverted, each with a report that says "no answer: no response from the endpoint". The six-case test stops at its first case (the guard listing) when reverted, so red is shown for that case only.
- **The `C4-diff-cov` failure (43.5%).** Not evidence against the fix: the gate measures only `s3_client_refused_reply.rs`. The missed `smoke`, `matrix` and `observe` lines belong to paths the smoke legs drive, and the `Unasked` lines to the unit test in `wire.rs`. `gate-logs/C4-ci.log` shows all three passing.
- **The wrappers named in the brief.** The listing error, the report line, the probe listing, the claim `HEAD` and GET, and the follow-up `HEAD` all keep "no answer" for other causes and drop it for a refused reply.

`C5-mutants` was deferred to the settled round, and I ran no mutation sweep.

<!-- pdca:leaf-complete -->
