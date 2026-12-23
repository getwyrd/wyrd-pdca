## Summary
**User impact:** You cannot copy or move an object in the S3 gateway. `aws s3 mv` and
`aws s3 cp` from one `s3://` location to another fail with "not implemented".

This PR adds the server-side copy (S3 CopyObject), within a bucket or between two.

Two limits remain:

- **Objects of 8 MiB or more.** aws-cli copies these in parts, and `mv` and `cp` between
  `s3://` locations still fail for them. It first reads the source's tags
  (GetObjectTagging) and then uses UploadPartCopy (#1284); the gateway serves neither.
  So #1284 alone will not fix this with default settings. Raising aws-cli's
  `multipart_threshold` works around it, up to the next limit. The source is not lost:
  `mv` deletes it only after the copy succeeds.
- **Size ceiling.** A copy is held to the single-upload limit, 158 MiB at the default
  chunk size (S3 allows 5 GB). A larger source is refused as too large.

## What to look at
The new code is in `crates/gateway-s3/src/copy.rs`. A copy reads the source and writes
it again through the normal upload path. The two objects never share stored data, so
deleting one cannot damage the other. A copy that is refused or fails partway leaves the
destination as it was.

To try it against a running gateway, with a file under 8 MiB:

```
aws --endpoint-url <gateway> s3 cp file s3://alpha/src
aws --endpoint-url <gateway> s3 mv s3://alpha/src s3://beta/moved
```

Behavior worth checking:

- The headers that turn a PUT into a copy, or change the copy, must be signed. An
  unsigned or repeated one is now refused `403` on any object PUT. This includes a lone
  `x-amz-metadata-directive` on an ordinary PUT, which used to be ignored.
- A `x-amz-copy-source-if-*-since` date that cannot be read is refused `400`, even when
  an ETag condition beside it would take precedence. GET and HEAD still ignore bad
  dates.
- The issue asks for CopyObject to be `required` in the validator's capability matrix.
  It is `supported, not checked (#735)` here, because `required` needs a check inside
  the tool that copies and reads back, which is #735's work.

## Root cause
CopyObject was never built. The PUT handler refused any request carrying
`x-amz-copy-source` with `501`, so that the request's empty body would not overwrite the
destination.

## Fix
- The source is resolved once, so bytes, size, content type and conditions all come from
  the same version. Its stream goes into the ordinary streaming PUT, which supplies the
  size limit, leases, bucket-deletion protection and atomic commit.
- The response reports the modification time the commit stored, which can be later than
  the one proposed when overwriting. It is not read back afterwards, where another
  writer's object could be seen. The object interface gains
  `publish_object_streaming`, with a default body.
- Self-copy without `REPLACE`, versioned or malformed sources, other
  `x-amz-copy-source-*` headers and non-empty request bodies are refused.
- CopyObject was the last unsupported row in the capability matrix. Validator tests that
  looped over unsupported rows now use a test-local profile, and the real-binary smoke
  tests that probed a refused CopyObject are removed.
- The architecture page and proposal 0017 are updated.

## Verification
- **Claim:** copies work over real HTTP, and the destination reads back the source's
  bytes.
  **Checked:** `crates/server/tests/s3_copy_object.rs:534`, `:611` (the copy survives
  removal of the source's chunks) and `:649` (stock AWS SDK).
- **Claim:** refusals and a source that fails partway leave the destination unchanged.
  **Checked:** `crates/server/tests/s3_copy_object.rs:951`, `:1208`;
  `crates/gateway-s3/src/copy.rs:92`.
- **Claim:** unsigned copy headers and unreadable date conditions are refused.
  **Checked:** `crates/gateway-s3/src/dispatch.rs:268`,
  `crates/gateway-s3/src/copy.rs:208`; `crates/server/tests/s3_copy_object.rs:869`,
  `:1120`.
- **Claim:** the reported time is the one this copy stored.
  **Checked:** `crates/server/src/lib.rs:399`; test at `:1731`, since the wire rounds
  and caps times.
- **Test:** `crates/server/tests/s3_copy_object.rs`. Without the fix, 14 tests fail on
  the `501` answer; with it, all 15 pass. The one that passes either way checks the
  test's own response reader. Unit tests are in `crates/gateway-s3/src/tests/copy.rs`.
- **Full run:** `cargo xtask ci` passes.
- **Manual:** aws-cli 2.31.35 `s3 cp` and `s3 mv` between two keys and two buckets, on a
  5 MiB object, with matching checksums.
- **Not covered:** there is no seeded simulation test of the copy path (it adds no new
  commit path), and no run used TiKV or FoundationDB metadata.

Fixes #766
