## Summary
**User impact:** you could upload a file to a bucket that had never been created, and the upload reported success. A mistyped bucket name silently stored data in the wrong place. Downloads from a missing bucket said the file was missing rather than the bucket, and deletes reported success.

This PR makes every single-object request, and bulk delete, answer "no such bucket" (`404 NoSuchBucket`) when the bucket does not exist, and write or remove nothing.

Reported in [#1223](https://github.com/getwyrd/wyrd/issues/1223).

**Depends on #1231 (CreateBucket and HeadBucket) and #1232 (ListBuckets and GetBucketLocation).** It was built and tested on top of both.

## What to look at
Behaviour changes a client or operator will notice:

- Clients must create a bucket before uploading to it.
- Objects already stored under a name with no bucket record are not served until that bucket is created. Development clusters need to backfill the records or reset (ADR-0046).
- The CLI put and the in-process `Gateway::put_object` still write without a bucket. If such a key starts with something that is not a legal bucket name (for example `ab/k`, too short), it can no longer be deleted over S3, because that bucket cannot be created.
- A bucket name that decodes to contain `/` (`/b%2Fa/k`) is now refused with `400 InvalidBucketName`. The object is still reachable as `/b/a/k`.

To try it, start the S3 gateway with no buckets and send `PUT /no-bucket/k`. It used to answer `200` and now answers `404 NoSuchBucket`. Then create `photos` (`PUT /photos`) and repeat the upload there; it works as before.

Most of the changed files are tests and mechanical call-site updates. The behaviour is in `crates/server/src/lib.rs`, the shared precondition in `crates/core/src/metadata.rs`, and the routing in `crates/gateway-s3/src/dispatch.rs`.

## Root cause
Only some bucket-level and multipart operations read the `bucket:{name}` record. The object reads never looked at it, and the commits behind PUT and DELETE carried no precondition on it.

## Fix
- The bucket precondition that multipart Create already used moves to `wyrd_core::metadata::require_bucket`. Object create, overwrite and delete commits, multipart Create and multipart Complete now all go through it, so the deletion fence planned in #1224 has one place to go.
- `Gateway` takes the bucket from the key's first path segment, so `ObjectGateway` gains no bucket parameter. GET and HEAD read the record first. PUT reads it before the body and commits under its exact bytes. DELETE does the same on every retry, including when the bucket disappears before the last one.
- A new `GatewayError::NoSuchContainer` maps to `404 NoSuchBucket`.
- Bulk delete checks the bucket once, then each key's delete commits under its own precondition.
- Existing tests now create their bucket first. A few still seed the record directly, mostly where the store is filled before the gateway exists or the bucket name (`b`) is too short for CreateBucket.
- The consistency-run client gains `create_bucket`, used by all three consistency test setups.

Not included: DeleteBucket and its deletion fence (#1224), and seeded simulation tests of the new precondition (#1226). No production path removes a bucket record yet, so the commit-time check guards against what #1224 will add.

## Verification
- **Claim:** a missing bucket is reported as missing and nothing is written or removed.
- **Checked:** `crates/server/src/lib.rs:397-410` (record lookup), `:532` (PUT, before the body), `:583`, `:679`, `:791` (GET, ranged GET, HEAD), `:840` (DELETE); `crates/gateway-s3/src/bulk_delete.rs:252` (bulk delete).
- **Claim:** the check is part of each commit, not only a read before it.
- **Checked:** `crates/core/src/metadata.rs:110` (the precondition); `crates/core/src/metadata/ops.rs:62`, `:181`, `:533` (create, delete, overwrite); `crates/server/src/lib.rs:384` and `:870` (a lost commit is told apart from a racing writer).
- **Claim:** multipart behaviour is unchanged.
- **Checked:** `crates/core/src/multipart/create.rs:687` and `complete.rs:1926` call the shared helper with the same bytes as before.
- **Test:** `crates/server/tests/s3_bucket_existence.rs`, 9 tests over signed HTTP. Without the fix, 7 fail on assertions and 2 pass (they guard existing-bucket behaviour). With it, all 9 pass. The race cases remove the bucket record just before the commit.
- **Full checks:** `cargo xtask ci` passed (3,224 tests, 0 failures).
- **Live FoundationDB:** `cargo xtask consistency-run` on a three-process cluster with a network partition passed, with every operation in the register (120), directory (120) and delete (480) pools acknowledged. Check those counts if you rerun it: the runner can report PASS even when every write fails, which predates this PR.

Fixes #1223
