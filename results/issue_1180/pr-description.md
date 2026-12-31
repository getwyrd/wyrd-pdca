## Summary
**User impact:** some very large files can be uploaded but then never deleted or
overwritten. The error says the object needs repair, although nothing is wrong
with it. Replacing such a file with a multipart upload appears to work, but the
old data can stay on disk for good.

This change lets these files be deleted and replaced like any other, and their
old data is then reclaimed. One kind of old record is still only partly covered
(see Limits).

Reported in [#1180](https://github.com/getwyrd/wyrd/issues/1180).

## What to look at
When a file is removed, the store writes down which pieces of data to clean up
later. For a file with a very long list of pieces, that note could be too big to
store. The list is now split across several smaller records, the same way the
store already handles files whose list was split from the start.

- The decision: `owed_generation` in
  `crates/core/src/metadata/retirement.rs`. DELETE, both overwrites and
  multipart Complete all go through it.
- To reproduce: write an RS(6,3) object with chunk size 6 and 793 chunks, make
  the orphan-identity marker valid, then delete it. Before this change the delete
  is refused.
- The new tests: `cargo test -p wyrd-custodian --test over_ceiling_flat_retirement`.

## Root cause
A retirement obligation is limited to `RETIRE_VALUE_CEILING` (99,931 bytes), to
leave room for the drain to write its position back, while an inode record may be
100,000 bytes. A flat object in between was refused by DELETE and overwrite,
while Complete installed the obligation unchecked, and the drain then held it as
`value-past-ceiling`.

## Fix
- When the flat obligation would be past the ceiling, the chunk list is written
  as `seg:` records and the obligation names their group. These commit
  atomically with the removal, each under `require_absent`, within the normal
  operation and byte budgets. The custodian's drain code is unchanged (only
  comments there).
- The group name is a digest of the oversized obligation, not just inode id and
  version. This stops a late drain from deleting a later object's obligation
  after an inode id is reused.
- Segment record building is split out of the publication planner
  (`segment_rows`) so one place writes `seg:` records.
- The "needs repair" refusal for size is gone. A new `ChunkList` refusal covers
  only damage: a long run of zero-byte chunks, which no writer produces. DELETE
  and overwrite already refused such an object; Complete now refuses it too.

## Limits
- Flat records stored without the `placement` field can be deleted, but still
  cannot be overwritten or replaced by a Complete, at any length. This predates
  the change: those paths compare the stored bytes with a re-encoded copy.
- Oversized obligations already installed and stuck from earlier builds are not
  repaired.
- A multipart part's `{chunks}` obligation is still not measured against the
  ceiling, and could get stuck under a much wider scheme than the default.
- The tests run on in-memory redb, not on a live TiKV or FoundationDB.

## Verification
- **Claim:** a flat object past the obligation ceiling can be deleted,
  overwritten (unleased and leased) and replaced by a Complete, and its old
  fragments are reclaimed only after the grace period. The exception is the old
  records under Limits.
- **Checked:** `crates/core/src/metadata/retirement.rs:437-480` chooses between
  the chunk list and the segment group; `:410-418` installs the records;
  `:585-599` checks both batch budgets.
  `crates/core/src/multipart/complete.rs:1950-1952` installs the same records in
  the Complete flip.
- **Test:** `crates/custodian/tests/over_ceiling_flat_retirement.rs` (new, 15
  tests). 9 fail without the fix and all pass with it. Without it, DELETE and
  overwrite are refused at 99,967 bytes, and Complete's obligation is held at
  100,023 bytes.
- **Also covered there:** the exact ceiling (`:1164`), damaged objects still
  refused (`:1238-1275`), batch budgets for other publications (`:1346`), and a
  late drain after inode reuse (`:1499`).
- `cargo xtask ci` passes.

Fixes #1180
