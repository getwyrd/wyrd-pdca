## Summary

**User impact:** when Wyrd repairs or relocates a piece of stored data, it keeps
the old copy for a while so that readers still using it are not cut off. If the
note on that old copy was damaged, the old copy could be deleted too early, or
never be cleaned up and take disk space for ever. An operator doing the ordinary
thing, repairing the damaged note, was enough to cause either.

This change makes the move itself save a lasting reminder that the old copy is
still owed its waiting time, so cleanup can finish the job later, whatever
interrupted it. It closes the gap that #1313 left open.

**Read before merging:** this changes the metadata format, and older custodians
(the background maintenance process) must not be mixed with new ones. See
"Compatibility".

## What to look at

- **The new record.** When a move cannot read the old note, it writes a small
  "still owed" record in the same commit as the move. Cleanup leaves the data
  alone while the record is there.
- **One new case where a move waits.** If the store also refuses to return a
  record already standing at that position, the move is not made. It is reported
  to the operator and made by a later pass once the record is cleared.
- **A known limit.** Cleanup settles these records only while no removal of any
  object is still pending. With a steady stream of removals, an affected old
  copy may never be reclaimed. This costs disk space, not data.
- **To try it:** `cargo test -p wyrd-custodian --test vacated_mark_settlement`.

## Root cause

A move over a vacated-position mark that could not be read landed without
marking the position, or kept the unreadable mark as its only evidence. For a
refused mark, the grace was owed to a second commit that nothing durable
recorded; for an undecodable one, clearing or aging the mark erased or shortened
the grace.

## Fix

- **Record.** `vacated:<dserver>:<chunk>:<index>` is written by the adoption
  commit, carrying the mark that would have been written, stamped at the move.
  The unreadable mark itself is never rewritten.
- **Settling.** The mover tries at once; the GC pass finishes whatever is left.
  One commit, conditioned on the record and the mark as read, leaves a mark at
  least as young as the move (or a `reclaiming` one) and deletes the record.
- **Deletes.** The swap to `reclaiming` requires the record to be absent. The
  resumed-reclaim and expired-lease paths read the record by key and then the
  mark by key before deleting.
- **Order within a GC pass.** Records are settled after the ledger window is
  read, so a pass never reclaims under a mark it has just written.
- **Position reuse.** Committed and staged pre-marks delete the record.
- **GC's answer.** A pass that settles a record, holds a fragment for one, or
  leaves one waiting does not answer `Satisfied`.
- **Batch size.** A reclaim intent is now three operations, so intents per
  commit drop from 250 to 166.

## Compatibility

This is a **metadata format change, declared under ADR-0050**.

**Do not run an older custodian on a store once this one has run on it.** No
rolling upgrade, no rollback, and no older move still in flight when the new one
starts. An older custodian ignores the record and leaves it behind when it moves
the fragment back or off again. Garbage collection may then act on the record's
old timestamp: a later move's fragment can be reclaimed inside its grace, and a
position still in use can get an old mark. To go back, discard the store.

ADR-0050 decision 7 allows this before the first production release, provided
the release notes say so. **Please carry this into the release notes.**

No shipped store refuses a value yet (#1282 adds that), so today a move writes a
record only when it meets a mark that does not decode.

## Known limits

- **Pending removals.** While any `retire:bytes:` obligation is present, GC
  settles no record unless its mark is already `reclaiming`. Removals arriving
  steadily can postpone reclaim without limit. The "is reclaimed after it"
  wording in `premark.rs` and the threat model does not state this condition.
- **Threat model.** The "Premature GC" row does not mention the rule against
  older custodians; section 8.7 of the architecture document does.
- **#1314** is unchanged: under `Reclaim`, a GC pass can delete a fragment that
  a move has just placed.
- **Large moves.** A record adds to the adoption commit, which has no check
  against `MAX_BATCH_OPS`; ordinary large moves already exceed it without this
  change.
- A record that does not decode holds its fragment until an operator deals with
  it. Clearing it while the mark is also cleared or old loses the grace.
- A `reclaiming` mark cleared after GC has settled the record under it gives the
  fragment no new grace.

## Verification

- **Claim:** across the interrupted, overlapping and repaired-mark cases tested,
  the vacated fragment keeps its grace, counted from the move, and is reclaimed
  after it when no removal is pending.
- **Checked:** `crates/custodian/src/premark.rs:687-696` writes the record in
  the move's commit; `:650-656` holds the move over a refused record.
- **Checked:** `crates/custodian/src/vacated.rs:198-227` is the settling commit,
  conditioned on both the record and the mark; `:374-391` leaves a record that
  is still named or waiting on a removal.
- **Checked:** `crates/custodian/src/gc.rs:631` settles after the window is
  read; `:785`, `:880-890` and `:989-998` guard the three delete paths.
- **Test:** `crates/custodian/tests/vacated_mark_settlement.rs`, 20 tests for
  both repair and rebalance. With the production code reverted 15 fail and 5
  pass; with the change all 20 pass. The failures include early reclaim of the
  vacated fragment; others fail because the old code does not know the record.
  The 5 that pass either way guard behaviour that must not regress.
- **Test:** two seeded simulation tests in `crates/dst/tests/custodian.rs`
  (`:9947`, `:9995`) fail on the old code and pass with the change. They cover a
  pass stopping between the two commits and a GC pass overlapping them.
- **Gate:** `cargo xtask ci` passes.
- **Not run:** disk-fault and kill/reconstruct campaigns on real hardware or a
  live cluster. Mutation testing of the diff left 3 surviving mutants (an early
  exit in the mover's settle, and two telemetry emissions).

Fixes #1311
