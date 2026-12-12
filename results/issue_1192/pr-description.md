# s3: end an aws-chunked body where its transport ends

## Summary
**User impact:** A client uploading with signed streaming (`aws-chunked`) and no trailer could get a `200 OK` for an upload that was not what it sent. Extra bytes after the end of the data were thrown away silently. An upload that promised more bytes than it sent was stored as if complete, before the missing bytes arrived, or even if they never did. Separately, when an upload was abandoned while the client went quiet, the server kept holding the request's data in memory until the client disconnected.

This PR makes the server accept a streamed upload only when the connection has delivered exactly what the framing describes, and makes it let go of the request body as soon as the write stops.

## What to look at
Start with the decoder in `crates/gateway-s3/src/streaming.rs`: `decode` and the new `expect_transport_end` helper. To try it, send a signed `STREAMING-AWS4-HMAC-SHA256-PAYLOAD` PUT over a raw socket with five bytes after the final `0;chunk-signature=…\r\n\r\n`, counted in `Content-Length`. Before: `200`. After: `400 InvalidRequest`, and a GET of the key still answers `404 NoSuchKey` (or returns the old object). With a `Content-Length` ten bytes larger than the data sent, the server now waits, then answers `400 IncompleteBody` once the client closes its sending side. The new test file runs all of this.

One behaviour change to be aware of: a torn `-TRAILER` body now answers `400 IncompleteBody` instead of `500 InternalError`. The wrap that produces it is shared by both framings. Narrowing it to the no-trailer framing is about three lines if you prefer that.

## Root cause
Two faults in the shared `aws-chunked` decoder. (1) With no trailer, the terminating zero-length chunk ended the body at once without reading on, so bytes after it were dropped and the declared `Content-Length` was never checked against the transport. The `-TRAILER` framings already refused trailing bytes. (2) `decode` spawned a reader task and dropped its handle, so the task noticed a gone consumer only when it next had a chunk to send.

## Fix
- **End rule.** After the plain terminator the decoder reads the transport to its end, through the same helper the `-TRAILER` path now uses (`expect_transport_end`). A byte past the framing is a framing error, `400 InvalidRequest`.
- **Short transport.** A source error becomes `streaming::IncompleteBody`, which keeps the original error as its `source()` so the error log's cause chain still names the root cause. `classify` in `error.rs` answers it `400 IncompleteBody`.
- **No reader task.** `decode` returns a `stream::unfold` over the decoder, so the decoded stream owns the request body and dropping it drops the body. `tokio-stream` leaves the gateway's manifest. The stream is fused, so polling it after its end returns the end again instead of panicking.
- **Deadline.** The wait after the terminator has no deadline of its own, the same as a client that stalls mid-chunk today (the front door runs with no body timeout). This is marked `deferred: #1191` in the code and the docs.
- **Docs.** `docs/design/architecture/06-runtime-view.md` gains a paragraph on where an `aws-chunked` body ends.

PutObject and the multipart body check both call the one `decode`, so both get the fix.

## Verification
- **Claim:** bytes after the terminator are refused and nothing is written.
  **Checked:** `crates/gateway-s3/src/streaming.rs:471-479` (end rule, call site) and `:612-635` (`expect_transport_end`), mirroring the existing `-TRAILER` refusal at base `:563-573`; `crates/gateway-s3/src/error.rs:259-269` (answers).
  **Test:** `bytes_after_the_terminating_chunk_are_refused_and_nothing_is_written` in `crates/server/tests/s3_aws_chunked_body_end.rs` — fails pre-fix (`200`), passes post-fix (`400 InvalidRequest`, key unwritten, prior object intact).
- **Claim:** a body shorter than its `Content-Length` is neither answered nor published while the client waits, and is `400 IncompleteBody` once the client stops sending.
  **Checked:** `crates/gateway-s3/src/streaming.rs:361-364` (source error wrapped) and `:156-165` (`IncompleteBody`, `source()` kept).
  **Test:** `a_body_short_of_its_content_length_waits_then_is_refused_incomplete` — fails pre-fix (answered inside the 1 s wait), passes post-fix.
- **Claim:** a well-formed body is still accepted promptly.
  **Test:** `a_well_formed_body_is_still_accepted_promptly` — a guard, green on both trees.
- **Claim:** the reader stops with its consumer.
  **Checked:** `crates/gateway-s3/src/streaming.rs:253-269` (`decode` spawns no task).
  **Test:** `dropping_the_decoded_stream_releases_a_source_that_sends_nothing` — fails pre-fix (source still held 1 s after the drop), passes post-fix.
- **Claim:** the decoder waits for the transport after the terminator, fails when it fails, and stays ended once ended.
  **Checked:** `crates/gateway-s3/src/streaming.rs:268` (`.fuse()`).
  **Test:** `the_decoded_stream_ends_only_when_its_transport_does`, `a_transport_that_dies_before_its_end_never_ends_the_stream_cleanly`, and a 256-seed campaign `seeded_orders_of_transport_and_consumer_keep_the_end_rule`. Against the unpatched decoder, six of the seven tests fail by assertion (the guard passes). With only `.fuse()` removed, the end-and-stay-ended test and the campaign fail with the poll-after-end panic.
- **Unchanged suites pass:** `s3_streaming_trailer`, `s3_http_wire` (`streaming_interop`), `s3_put_object_ceiling`, `s3_multipart_sessions`, and the `wyrd-gateway-s3` unit tests. `cargo xtask ci` passes.

Fixes #1192
