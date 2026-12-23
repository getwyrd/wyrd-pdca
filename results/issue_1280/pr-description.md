## Summary

**User impact:** once a metadata store starts refusing values that are too
large, one bad record would stop the gateway from starting, stop the clean-up
of expired uploads, and stop background passes over large objects, even though
all the other data is healthy. No shipped store refuses such values yet, so
nobody sees this today.

This change gives that refusal its own error type, so Wyrd can tell "this one
record is too large to read" from "the store is failing", and carries on with
the healthy records. It prepares the readers for #1282.

## What to look at

- The rule: a record the store refuses is handled like a damaged record in the
  same place, or counted as present where a reader only asks whether it exists.
- Where an operation needs the record's exact contents, it still fails with the
  store's error. This covers some bucket operations, renames and the inode
  counter (the number used to hand out ids for new objects).
- With an oversized inode counter the gateway starts and serves stored data,
  but everything that needs a new id fails until an operator repairs it.
- One change a client could see once a store refuses: bulk delete no longer
  fails as a whole when the bucket's own record is refused. Each key fails
  instead, and nothing is deleted either way.
- To try it, run
  `cargo test -p wyrd-core --test oversized_value_readers`. It runs each case
  on a test store that refuses large values and on plain redb.

## Root cause

There was no type for "this value is over the ceiling", and the readers in
`wyrd-core` passed every read error straight up with `?`. An error caused by one
row therefore ended the whole walk or operation, where an undecodable value
under the same key is contained and named.

## Fix

- `wyrd-traits`: adds `MAX_VALUE_BYTES` (100,000) and `ValueCeilingExceeded`.
  The error carries the oversized keys and lengths and, for scans, the other
  rows of the same read and the next page cursor. Its `Debug` output does not
  print row values. `wyrd_core::metadata::MAX_VALUE_BYTES` is now a re-export.
- `wyrd-core`: one adapter (`metadata/stored_value.rs`) turns a refusal into a
  per-row result. Startup recovery, the lease sweep, segment and root reads,
  repair queueing, inode allocation checks, retirement gates and the multipart
  paths use it.
- `wyrd-server`: presence-only checks count a refused row as present, and a
  refused delete fence is not this delete's fence.
- Docs: the runtime view and the first-deployment blueprint say how a refused
  value is answered.

No `MetadataStore` signature changes, no persisted field, and no store raises
the error in this PR.

Left for #1282 or a follow-up:

- Five readers still answer differently for a refused value than for a damaged
  one: the first session read after a part commit answers `Conflict`
  (`multipart/commit.rs`), the own slot and entry reads after a staging batch
  that did not land (`multipart/stage.rs`), the admission ledger read
  (`multipart/create.rs`), the upload scan in bucket deletion
  (`container_delete.rs`) and the public `lost` helper as the reaper calls it
  (`multipart/abort.rs`).
- Some reads that stop in both cases now report a store fault where a damaged
  record would be reported as such.
- Two existing tests store oversized values and read them back, so they will
  fail once redb refuses: one in `metadata/placement_move.rs` and one in
  `metadata-redb/tests/redb_v4_compat.rs`.

## Verification

Line numbers under `main` are at 478d125. Test line numbers are in this branch.

- **Claim:** an oversized inode row still raises the recovered id floor and is
  named, and healthy rows around it are handled.
  **Checked:** `crates/core/src/metadata/ops.rs:808` (`high_water_marks` on
  `main`).
  **Test:** `crates/core/tests/oversized_value_readers.rs:875`.
- **Claim:** the lease sweep lists an oversized `pending:` row as skipped and
  still reclaims the other expired leases.
  **Checked:** `crates/core/src/write.rs:918-954` on `main`, where the scan
  error ended the sweep.
  **Test:** `crates/core/tests/oversized_value_readers.rs:916`.
- **Claim:** an oversized segment under a live root is
  `SegmentValueOverCeiling`; under a root that moved on, the read restarts.
  **Checked:** `crates/core/src/metadata/resolve.rs:244-296` and `:1155-1169`
  on `main`.
  **Test:** `crates/core/tests/oversized_value_readers.rs:944`.
- **Claim:** an oversized root met on a re-read is reported as an undecodable
  root.
  **Checked:** `crates/core/src/metadata/resolve.rs:140` and `:624` on `main`.
  **Test:** `crates/core/tests/oversized_value_readers.rs:1007`.
- **Claim:** an oversized inode counter does not stop startup, and allocation
  writes nothing over it.
  **Checked:** `crates/core/src/inode_alloc.rs:210` and `:370-375` on `main`.
  **Test:** `crates/core/tests/oversized_value_readers.rs:1148` and `:1208`.
- **Red then green:** the new type is needed to compile the test, so the red
  run applied only the type and constant plus the test: 40 passed, 32 failed,
  all failures on the refusing store. With the full change, 72 pass.
- **Against a refusing redb:** with redb temporarily made to refuse (not part of
  this PR), the same 72 tests pass unchanged. The `wyrd-core`, `wyrd-server`
  and `wyrd-metadata-redb` suites fail only the two fixtures listed above, and
  `wyrd-custodian` passes.
- `cargo xtask ci` passes.

Fixes #1280
