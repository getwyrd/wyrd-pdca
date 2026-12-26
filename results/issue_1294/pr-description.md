## Summary
**User impact:** an S3 client that asks Wyrd to write or delete an object only under a condition has that condition silently ignored. A "create this only if it does not exist" upload replaces the existing object and reports success, and a delete meant for one version of an object removes whatever is there.

This PR makes Wyrd refuse such requests with a "not implemented" error that names the header, and change nothing. It does not add support for the conditions; that is tracked in #1300.

**Behaviour change:** clients that send these headers today will get an error where they used to get success, including when the condition would have held.

## What to look at
- Uploads, multipart completions and deletes that carry a condition are now refused. Copies already were, and their answer is unchanged.
- To try it: upload `one` to a key, then upload `two` to the same key with `If-None-Match: *`. Before this change the second request succeeds and the object reads `two`. After it, the request is refused and the object still reads `one`.
- Delete also refuses its two S3-specific conditions, `x-amz-if-match-last-modified-time` and `x-amz-if-match-size`. #1300 does not name these two.
- Known limitation: on a large upload (seen from 3 MiB up with the stock AWS Rust SDK), the client usually gets the `501` status but loses the error code and message, and may retry. The object is still not changed. This comes from answering before the body is read, and other early refusals such as an over-long key already behave this way.

## Root cause
The object PUT and DeleteObject handlers never looked at condition headers, and CompleteMultipartUpload did not check them before publishing. Only CopyObject and bulk DeleteObjects refused conditions.

## Fix
- A new module, `crates/gateway-s3/src/write_condition.rs`, defines the condition headers and the `501 NotImplemented` answer. CopyObject now uses the same list of common headers.
- Object PUT, CompleteMultipartUpload and DeleteObject refuse a request carrying one, before the body is read and before anything is stored or removed. A refused Complete leaves its upload open.
- Only the header's presence counts. Empty, malformed, repeated and unsigned values are refused too.
- A conditional Complete is refused ahead of the two multipart availability checks, so it answers `501` where it might otherwise answer `503`.
- `501` rather than `412`, because `412` says the condition was checked and failed.
- The architecture document states the rule.

## Verification
Line numbers are in the tree with this change applied. Tests are in `crates/server/tests/s3_write_conditions.rs` and run against a real loopback HTTP listener with signed requests.

- **Claim:** a conditional PUT is refused and stores nothing.
  **Checked:** `crates/gateway-s3/src/dispatch.rs:331`.
  **Test:** `:449` (object and stored chunks unchanged), `:481` (unreadable and repeated values), `:512` (answered with no body sent), `:537` (stock `aws-sdk-s3`, small body).
- **Claim:** a conditional Complete is refused and the upload stays usable.
  **Checked:** `crates/gateway-s3/src/multipart.rs:306`.
  **Test:** `:578` (body sent) and `:584` (body withheld); both then list the upload and complete it.
- **Claim:** a conditional DeleteObject removes nothing.
  **Checked:** `crates/gateway-s3/src/dispatch.rs:450`.
  **Test:** `:629`, and `:481` for unreadable and repeated values.
- **Claim:** CopyObject answers as before.
  **Checked:** `crates/gateway-s3/src/copy.rs:107`; the existing CopyObject tests pass.
- **Claim:** writes without a condition are still served.
  **Test:** `:650`.
- **Red to green:** without the production change, 7 of the 8 new tests fail. The eighth is the no-condition control at `:650`. With the change, all 8 pass.
- `cargo xtask ci` passes.
- Not covered by a test: the ordering of a conditional Complete ahead of the two multipart availability checks.

Fixes #1294
