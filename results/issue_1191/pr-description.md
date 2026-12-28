## Summary
**User impact:** if an S3 client starts a request and then goes silent partway through sending it, the gateway waits for as long as the client stays connected. The client gets no answer, and the gateway keeps the connection and the memory tied to it. Only multipart part uploads gave up on such a client. Single uploads, bulk delete, copy, bucket create and delete, and the other multipart operations did not.

This change applies the part-upload limit to every S3 operation that reads a request body: after 30 seconds with nothing sent, the client gets `400 RequestTimeout` and nothing is changed.

## What to look at
The limit is on silence, not on how long the whole request takes. A slow client that keeps sending body bytes is not cut off by it.

To try it, start the gateway, send a signed PutObject that declares 100 bytes, send 10 of them and keep the connection open. Before this change no answer comes. After it, `400 RequestTimeout` arrives after about 30 seconds.

What this does **not** cover:
- A large upload that takes too long to fill its next 1 MiB storage chunk still fails, even while bytes keep arriving. That comes from the existing storage lease rule and is tracked in #1363.
- There is still no limit on waiting for the request headers or on an idle keep-alive connection.
- A single-request PutObject whose connection breaks off still answers `500 InternalError`, as before.

## Root cause
The only idle timer on a request body was inside the UploadPart handler. Every other route read the raw body stream, and the server itself sets no timeout on it.

## Fix
- UploadPart's body wrapper is renamed to `RequestBody`. `dispatch` applies it once, before choosing a route, and each route receives only that type. Its timer logic is unchanged.
- Buffering routes now tell a silent client apart from a torn or oversized body, so a stall answers `RequestTimeout` rather than `MalformedXML` or `IncompleteBody`.
- Torn bodies keep their previous answers. `torn_put` preserves the single-request PutObject's `500`.
- The runtime-view architecture page states the limit and what it does not promise. The `deferred: #1191` markers are removed.
- Log messages for a silent or torn body now say "the request body", including for UploadPart.

## Verification
- **Claim:** every route gets the limit.
  **Checked:** `crates/gateway-s3/src/dispatch.rs:54` wraps the body before routing; the limit is `crates/gateway-s3/src/multipart_body.rs:59`.
- **Claim:** a silent client gets `RequestTimeout` on buffering and streaming routes.
  **Checked:** `crates/gateway-s3/src/bulk_delete.rs:191`, `copy.rs:409`, `multipart.rs:557`, `multipart_complete.rs:240`, and `error.rs:348` for bodies passed through the `aws-chunked` decoder.
- **Claim:** all ten operations, with PutObject in each payload form, answer between 30 and 45 seconds after the last byte and change no stored metadata.
  **Test:** `crates/server/tests/s3_request_body_idle.rs:737`, which fails without the fix and passes with it.
- **Claim:** a PutObject that goes silent after its first storage chunk is leased leaves the existing object as it was.
  **Test:** `crates/server/tests/s3_request_body_idle.rs:778`, which fails without the fix and passes with it.
- **Claim:** slow senders and broken connections behave as before.
  **Test:** `crates/server/tests/s3_request_body_idle.rs:821` and `:869` pass both with and without the fix.
- **Claim:** the limit is 30 seconds, not merely somewhere in the test's window.
  **Test:** `crates/gateway-s3/src/tests.rs:490` checks it on a virtual clock.
- `cargo xtask ci` passes, and the existing UploadPart tests pass.

Fixes #1191
