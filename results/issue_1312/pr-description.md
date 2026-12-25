## Summary

**User impact:** once a metadata store starts refusing to return oversized
values, one bad record could make uploads and deletes fail with the wrong
answer. An upload could be left "in doubt" when it had plainly failed, creating
an upload in a missing bucket would not say the bucket was missing, and a bucket
delete would fail outright instead of saying the bucket is not empty. No shipped
store refuses values yet (that is #1282, which depends on this), so nobody sees
this today.

This PR makes a value the store refuses to return give the same answer as a value
it returns but cannot be decoded. Both mean the row is damaged.

## What to look at

- The four places from the issue: part commit, staging, multipart create and
  bucket delete.
- The same fix for the later bucket checks in multipart create and complete, and
  in object PUT and DELETE. DELETE (single and bulk) is included because it has
  the same defect.
- One thing changes even without a refusing store: bucket delete now looks at
  upload sessions in key order. A store may return them in any order, so the
  answer could depend on it.
- To try it: `cargo test -p wyrd-core --test refused_value_outcomes` and
  `cargo test -p wyrd-server --lib`. Each damage case runs on a test store that
  refuses large values and on plain in-memory redb.

Two limits are left as they are:

- Staging treats a damaged attempt slot as lost, with nothing in doubt. It
  already did so for an undecodable slot, and now does for a refused one. If the
  slot were later repaired, a batch still in flight could land. The commit path
  is more cautious here; aligning the two is separate work.
- A read that takes a bucket's bytes for a commit still stops with the store's
  error on a refused value. That includes Complete's read behind its own fence
  and Create's read after an upload-id collision, where a store that returns the
  damaged value goes on to succeed.

## Root cause

These readers used a plain `get` or `scan`, so the store's refusal of an
oversized value propagated as a store fault instead of being judged as a damaged
row. `rows_under` also did not check that the refused keys were under the prefix
it had asked for, although its module contract requires that.

## Fix

- Part commit and staging read through `value_at`. A refused value is never equal
  to the bytes the attempt wrote.
- Create reads the ledger through `value_at` and judges it after the bucket.
- New `BucketPin::read_again` returns only a judgement (`Unchanged`, `Removed`,
  `Held`, `Changed`), never bytes, so a refused value cannot become a commit
  precondition. Create, Complete, PUT and DELETE use it for later bucket reads.
- Bucket delete reads sessions through `rows_under` and sorts them by key.
- `rows_under` returns the store's own error if any refused key is outside the
  prefix.
- The runtime view in the architecture docs describes the bucket-read behaviour.

## Verification

Line numbers are from this branch.

- **Claim:** a refused part-commit session read no longer ends the attempt.
  **Checked:** `crates/core/src/multipart/commit.rs:1516`.
- **Claim:** staging settles a refused slot or entry as it does a damaged one.
  **Checked:** `crates/core/src/multipart/stage.rs:1718`, `:1738`, `:2380`,
  `:2387`, `:2410`.
- **Claim:** a missing bucket is reported even when the ledger is oversized, and
  an oversized ledger otherwise stops the create with a ledger error.
  **Checked:** `crates/core/src/multipart/create.rs`, `create_session` and
  `View::read`.
- **Claim:** later bucket reads answer the same for both kinds of damage.
  **Checked:** `crates/core/src/metadata.rs:284`,
  `crates/core/src/multipart/complete.rs:1763-1778`,
  `crates/server/src/lib.rs:561`, `:1142`, `:1163`.
- **Claim:** a live upload that sorts before an oversized session gives
  `NotEmpty`; otherwise the error names the session.
  **Checked:** `crates/server/src/container_delete.rs:229-230`.
- **Claim:** a refusal naming an unrelated key is still a store fault.
  **Checked:** `crates/core/src/metadata/stored_value.rs`, `rows_under` and
  `only_a_refusal_that_names_what_was_read_is_a_value`.
- **Test:** `crates/core/tests/refused_value_outcomes.rs` (new, 22 tests). With
  the core production changes removed, 9 fail (the refusing-store case of each
  pair) and 13 pass (the plain-redb cases and guards for unchanged behaviour).
  All 22 pass with the fix.
- **Test:** new server cases in `container_delete.rs` and `lib.rs` for bucket
  delete, PUT and DELETE. Each production change they cover was removed in turn
  and a test failed.
- `cargo xtask ci` passes. Mutation testing produced no result: its unchanged
  baseline run failed before any mutant was tried.

Fixes #1312
