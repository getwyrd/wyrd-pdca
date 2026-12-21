## Summary
**User impact:** Deleting a bucket does not work. `aws s3 rb` (and any S3
client's DeleteBucket call) fails with `400 InvalidRequest`, so a bucket,
once made, can never be removed. Simply adding a delete would also be risky:
a file uploaded while the bucket is being deleted could be left behind in a
bucket that no longer exists, and a bucket re-created under the same name
could receive writes meant for the old one.

This PR adds DeleteBucket. A delete first marks the bucket as being deleted.
From then on every write to that bucket is refused with `404 NoSuchBucket`.
Only then does the delete check that the bucket is empty and remove it. A
non-empty bucket answers `409 BucketNotEmpty` and stays usable.

## What to look at
- Try it: `PUT /photos`, then `DELETE /photos` answers `204`. `HEAD /photos`
  then answers `404`, and `PUT /photos` creates it again. With an object in
  `photos`, the delete answers `409 BucketNotEmpty` and writes keep working.
- A second delete while one is running answers `409 OperationAborted`.
- Start with the fence logic in `crates/core/src/metadata.rs` and the delete
  itself in `crates/server/src/container_delete.rs`. The tests are in
  `crates/server/tests/s3_bucket_delete.rs`.
- One delete takes over a mark older than five minutes. A delete that was
  still alive past that point loses its answer (`409`), never the bucket's
  contents.
- Aborted and completed uploads do not block a delete. They are cleaned up
  later as before, and replaying one answers `404 NoSuchBucket`.

## Root cause
`DELETE /{bucket}` was routed to a refusal, and nothing marked a bucket as
being deleted. A scan-then-remove delete would strand an object written
between the emptiness check and the removal. Once a bucket could be deleted,
its name could be created again, and the record (name and creation time
only) could come out byte-identical, so a writer pinned to the old bucket
could land in the new one.

## Fix
- **Fence:** a delete takes a fence under its own key, `bucket-deleting:{name}`.
  The fence holds a token and the time it was taken. Every later step
  (removal, release) requires the fence's exact bytes. A fence older than five
  minutes is taken over by a compare-and-set on those bytes. A younger one, or
  one stamped ahead of the clock, answers `409 OperationAborted`.
- **Writers:** `require_bucket` / `BucketPin` in `crates/core/src/metadata.rs`
  now require, in the writer's own commit, the record as read, the creation as
  read, and no fence. Object PUT and DELETE, multipart create and complete, the
  buffered put and `wyrd put` (through `write_new_object`) all go through it.
  DeleteObject keeps the creation its first attempt read across retries.
- **Creation identity:** a random token under `bucket-creation:{name}`,
  written in CreateBucket's commit and removed with the record. The record
  keeps its shape (name and creation time). Records without a token keep
  working.
- **Failed deletes:** a delete whose fence take has an unknown outcome voids it
  with a per-bucket epoch key, so a late-landing take cannot leave a fence
  behind.
- **Delete task:** runs detached, so a dropped request does not cancel it.
  The request body is read whole, bounded and checked against its signature.
- **Replays:** multipart Complete and Abort answer `404 NoSuchBucket` when the
  bucket has no record.
- **Docs and matrix:** the architecture docs and threat model describe the
  fence. The `DeleteBucket` capability row is `not_checked`, and the validator
  tests that used it as their unsupported example now use `CopyObject`. Two
  smoke tests that only applied to an unsupported `DeleteBucket` were retired.

## Verification
- **Claim:** An empty bucket deletes (`204`) and can be re-created; a non-empty
  one, or one holding an open or completing upload, answers
  `409 BucketNotEmpty` and is unchanged.
- **Checked:** `crates/core/src/metadata.rs:300-359` (fence take, removal,
  release) and `crates/server/src/container_delete.rs` on `main`.
- **Test:** `s3_bucket_delete.rs`, legs A and B.

- **Claim:** No write slips into a bucket being deleted, whether the delete or
  the writer goes first. A write that loses publishes or removes nothing.
- **Checked:** `crates/core/src/metadata.rs:195-284` (`require_bucket`,
  `BucketPin`); `crates/core/src/write.rs` (`write_new_object`, shared by both
  `wyrd put` paths); `crates/core/src/multipart/complete.rs` (flip and lost-flip
  re-read).
- **Test:** legs D1 and D2. D2 holds each writer after its reads and before
  its commit.

- **Claim:** Only one delete holds a bucket. Only an expired fence changes
  hands, and a holder that lost its fence completes no step.
- **Checked:** `crates/core/src/metadata.rs:307-326` and `:356` (each clause
  of the take, removal and release).
- **Test:** leg E, including two deletes racing for a fresh fence and for an
  expired one, and a delete that lost its fence resuming while the new holder
  holds it.

- **Claim:** A writer pinned to a deleted bucket never lands in a bucket
  re-created under the same name, even if the record's bytes are identical.
- **Checked:** `crates/server/src/lib.rs` (CreateBucket's commit writes the
  creation key).
- **Test:** leg G, plus a delete pinned to the deleted bucket never fencing
  the new one.

- **Claim:** Aborted and completed uploads outlive the bucket and are cleaned
  up; replays answer `404 NoSuchBucket`.
- **Test:** leg F runs the multipart reaper in process.

All 29 tests in `s3_bucket_delete.rs` fail before the change (by assertion,
the DELETE answers `400`) and pass after it. Four deliberate breakages each
make exactly the matching leg fail: dropping the fence from a writer's
commit, leaving the creation out of the pin, taking over a young fence, and
pinning only one of the two `wyrd put` paths. The full `cargo xtask ci` run
passes.

Known limits, tracked separately: seeded simulation testing of the fence
(#1226), an upload replayed into a re-created bucket (#1234), and clearing a
crash-orphaned fence without a client `DELETE` (#1235).

Fixes #1224
