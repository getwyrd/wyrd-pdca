## Summary
**User impact:** one damaged internal record can stop a cluster from freeing disk space. After a large object is deleted or overwritten, none of its space comes back. If the cluster runs with `--gc-expired-pending`, leftover data from abandoned writes also stops being cleaned up, everywhere.

With this PR, the damaged record holds back only the one piece of data it describes. Everything else is freed as usual. The damaged record is left untouched for an operator to fix.

## What to look at
The cleanup of a removed object now steps past a position whose record cannot be read. It first notes down, next to the damaged record, that this piece still has its full waiting period ahead of it. The piece is not deleted until the operator has repaired or cleared the record.

To see the bug: delete a large object after replacing one of its `orphan:` records with `not a mark`, then run custodian passes well past the grace period. Before this change the cleanup stays held as `unreadable-mark`.

Things to know before merging:

- **New stored formats:** a `vacated-spare:` key and a "claim" value in settlement records. A custodian without this change does not see the second key and could delete a fragment it protects, so it must not run on a store that may hold one. The release notes need a line for this.
- **Smaller GC batches:** each reclaim intent now takes four operations instead of three, so one commit carries 125 instead of 166. Each pass also reads one more key range.
- **An operator's `reclaiming` mark:** if it is put in before the grace is on record, garbage collection may delete the fragment without that grace.
- **Known limit:** if a settlement record is damaged just after garbage collection has decided to reclaim the fragment, the drain can record a grace for a fragment that is then deleted at once. This needs two damaged records, an operator repair and overlapping passes. The new sentence in `14-threat-model.md` does not mention this exception.
- **Known limit:** if the drain's settlement record is damaged after the drain has moved on, and an operator clears both it and the mark, nothing is left that states the grace.

## Root cause
The retirement drain owes a grace mark (`orphan:`) at every position of a removed generation or chunk list. On meeting a mark it could not read it held the whole obligation, and GC keeps all expired-lease garbage while any such obligation exists.

## Fix
- **Drain:** at a position that no record it keeps still names, it leaves the grace as a settlement record (`vacated:`) beside the mark and carries on. The damaged mark is never written.
- **Two commits:** it first puts a claim, which stops GC licensing any new delete there. It then reads the mark again and replaces the claim with the grace only if the mark is still unreadable.
- **Damaged settlement records:** they are not rewritten (ADR-0045 decision 3). The drain uses `vacated-spare:` instead. The obligation is held, as `unreadable-settlement-records`, only when neither can be read or replaced.
- **GC and movers:** both keys block deletion. The drain's record does not wait for unrelated obligations to finish before it is settled.
- **Docs:** the architecture sections, the threat model and draft proposal 0016 are updated. One comment in `orphan_identity.rs` now names the rollback case for marks from older custodians.

A record a drain keeps (for example a session's own staged records) still holds as before.

Existing tests changed: two pinned the old hold and now expect the drain to carry on, the pinned GC batch size moves from 166 to 125, and the key table gains the new prefix.

## Verification
- **Claim:** an unreadable mark, whether it does not decode or is too large for the store to return, no longer holds the rest of a delete, overwrite or Complete, for flat and segmented objects.
  - **Checked:** `crates/custodian/src/retirement/marks.rs:471-482` sends such a position to `crates/custodian/src/retirement/unmarkable.rs:72`.
  - **Test:** `a_to_d_after_a_delete`, `a_to_d_after_an_overwrite` and `a_to_d_after_a_complete` in `crates/custodian/tests/unreadable_mark_on_an_owed_position.rs`. They also check that unrelated expired-lease garbage is reclaimed once the obligation is gone, that the damaged mark is unchanged, and that a repaired fragment gets a full grace.
- **Claim:** no grace is recorded over a fragment that GC had already decided to reclaim when the drain's claim landed, apart from the damaged-record case under known limits.
  - **Checked:** `unmarkable.rs:104-119` reads the mark again after the records. `crates/custodian/src/gc.rs:801` makes a reclaim intent require that no settlement record exists.
  - **Test:** the `r_*` cases, including a GC pass paused just before its delete while the drain runs.
- **Claim:** damaged settlement records are preserved.
  - **Test:** the `s_*` cases, including both records unreadable.
- **Claim:** an unrelated stuck obligation does not keep a repaired fragment forever.
  - **Test:** `t_another_obligation_held_for_good_keeps_no_repaired_position`.
- **Before and after:** the 17 tests in the new file pass with the change and fail without it. Some of the failures without it are only because the claim step and the new hold name do not exist yet.
- **Full gate:** `cargo xtask ci` passes.
- **Not covered:** the drain's side has deterministic tests only, no seeded simulation (deferred to #660). Nothing was run against a deployed cluster.

Fixes #1181
