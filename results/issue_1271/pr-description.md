## Summary
**User impact:** contributors see CI fail now and then on changes that have nothing to do with bucket deletion, because one S3 bucket-delete test fails at random. People using the gateway are not affected.

This PR fixes the test so that it controls the order of events it depends on. No production code changes.

## What to look at
One test file changes: `crates/server/tests/s3_bucket_delete.rs`. The test starts a bulk delete (one request that removes many keys), pauses it partway, then deletes the bucket and creates it again. It expects the keys that never existed to be reported as "nothing to delete". That is only right if the gateway has finished checking them before the bucket is deleted, and the test now waits for that.

To try it, run the test binary many times on two CPUs:

```
cargo test -p wyrd-server --test s3_bucket_delete --no-run
for i in $(seq 1 300); do taskset -c 0,1 target/debug/deps/s3_bucket_delete-<hash> -q; done
```

## Root cause
For an absent key, `Gateway::delete_pinned` reads the bucket a second time and answers `NoSuchContainer` unless it is still the creation the request first read (`crates/server/src/lib.rs`). The test held only the removal of `photos/first`, so those second reads raced its own `DELETE /photos` and `PUT /photos`, and `photos/absent-0` could correctly answer `NoSuchContainer` where the test expected `Ok(false)`.

## Fix
- The test's metadata store wrapper counts finished reads of the bucket's deletion fence, the last of the three reads that make up one read of the bucket. Returned values are unchanged.
- A new `until_fence_reads` waits for 1 + 15 of them (the read up front, then one per absent key) before the test deletes the bucket. It is bounded by the file's `DEADLINE` and fails with the count reached if time runs out or the bulk delete ends first.
- The test's doc comment now says why the absent keys answer `Ok(false)`.

## Verification
- **Claim:** the bucket is deleted only after every absent key's second read has finished.
  - **Checked:** `crates/server/tests/s3_bucket_delete.rs:410-417` counts a read after the store has returned it; `:2163-2173` waits for the count before `DELETE /photos`; `crates/core/src/metadata.rs:243-254` reads the fence last.
- **Claim:** the race is what made the test fail, and the wait closes it.
  - **Test:** `d2_a_bulk_delete_never_removes_from_a_bucket_created_again_while_it_runs`, with a temporary 300 ms delay on the absent keys' second bucket read (not part of this PR): 20 of 20 runs failed without the wait, 0 of 20 with it.
- **Claim:** the test is stable without the artificial delay.
  - **Checked:** whole test binary, 300 runs under `taskset -c 0,1`: 28 failed before the change, 0 after.
- **Claim:** no coverage is lost.
  - **Checked:** no assertion is removed or changed (`crates/server/tests/s3_bucket_delete.rs:2191-2215`), `FANOUT` is still 16, and no retry, sleep or `#[ignore]` is added.
- `cargo xtask ci` passes.

Fixes #1271
