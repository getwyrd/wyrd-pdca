## Summary
**User impact:** an upload or copy could report that it failed although the object had been stored. A client that believes the error may send the same write again, and overwrite something newer that was written in the meantime.

This PR makes the write report success once the object is confirmed as saved, even if the cleanup step that follows fails. The failed cleanup is logged as a warning.

This fixes the wrong answer only. The leftover bookkeeping records are not cleaned up here; that is tracked in #1301. In a default deployment nothing removes them.

## What to look at
The main change is one new helper that runs the cleanup step and logs its error instead of returning it. The three places that used to return that error now call it. This covers PUT (buffered and streaming), CopyObject and `wyrd put`.

To reproduce: wrap the metadata store so that a commit which only deletes `pending:` keys returns an error, then PUT an object. Before this change the PUT answers the error, yet a GET returns the object.

Limits worth knowing before you decide:
- If the store cannot say whether the publishing commit itself landed, the write still answers an error, even when the object is there.
- The write still waits for the cleanup step to answer, with no limit of its own. A stalled store can outlast a client's timeout, as it could before.
- A leftover record can matter if the custodian runs with `--gc-expired-pending`: a cleanup pass that overlaps a move of one of the object's fragments can delete the moved fragment (#1314). A crash between the two commits already leaves the same kind of record.

## Root cause
A write publishes its object in one commit, then deletes its `pending:` ledger entries in a second one. An error from the second commit was passed on with `?` as the answer to the whole write.

## Fix
- `write::release_published` (`crates/core/src/write.rs`) runs `release`. On error it logs one warning with the object name, the number of entries it tried to remove, and the error with its causes. It returns nothing, so a caller cannot pass the failure on.
- `write_new_object`, `write_new_object_placed` and the gateway's shared commit step call it. `write::release` still returns the store's error.
- An empty object has no entries, so it skips the step.
- The architecture docs (building block view, runtime view, write-path diagram) and the affected code comments are updated to match.

## Verification
- **Claim:** once the publishing commit answers `Committed`, the write answers success whatever the cleanup answers.
- **Checked:** `crates/core/src/write.rs:483-501` (the helper), `:703` and `:776` (the two whole-write functions), `crates/server/src/lib.rs:483` (gateway PUT and CopyObject).
- **Test:** `crates/server/tests/published_write_release_fault.rs` covers a cleanup that fails, one with an unknown outcome that was not applied, and one with an unknown outcome that was applied. Without the fix 5 of its 7 tests fail; with it all 7 pass.
- **Claim:** a publishing commit that fails, loses or is unknown still answers as before.
- **Test:** the two `e_…` tests in the same file, which pass both before and after.
- **Claim:** leftover entries do not stop a later read, overwrite or delete.
- **Test:** `d_the_entries_left_behind_stop_neither_a_read_an_overwrite_nor_a_delete`.
- **Gate:** `cargo xtask ci` passes. The mutation run did not produce a result: the unmodified test run exceeded its time limit before any mutant was tried.

Fixes #1288
