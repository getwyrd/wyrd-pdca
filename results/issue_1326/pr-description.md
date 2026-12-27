## Summary
**User impact:** after the system moves a piece of stored data (to repair or
rebalance it), the old copy should stay for a grace period so that reads already
under way can finish. If the old copy's cleanup note was damaged, and someone or
something then put back a note saying "being reclaimed", the old copy could be
deleted at once, under a reader that still needed it.

With this change the old copy keeps its full grace period, counted from the move,
and is cleaned up afterwards. This holds when the "being reclaimed" note appears
while the move's own record of the owed grace still exists.

## What to look at
The crux: the record that says "this old copy is still owed its grace" is no
longer thrown away just because a "being reclaimed" note sits beside it. It is
kept until the grace is over.

To reproduce: damage the cleanup mark at a fragment's position, run a
reconstruction or rebalance, replace the damaged mark with a `reclaiming` one,
and run garbage collection straight away. Before this change the old fragment is
deleted on that pass. Now it survives until the grace ends.

Known limits:
- **The same repair made before the move is not covered.** If the `reclaiming`
  mark is already readable when the move lands, the move writes no settlement
  record and GC finishes the reclaim at once, so the old copy gets no grace.
- A `reclaiming` mark written by hand after the record is settled, or at a
  position that never had one, is not covered either.
- If the restored mark is cleared after the grace is over but before GC finishes
  the reclaim, nothing marks the fragment. Under `ExpiredPendingPolicy::Defer`
  those bytes are then kept for good (leaked, not lost).
- While such a mark stands inside the grace, GC answers `Partial`, for at most
  one grace window.

## Root cause
Settling a `vacated:` record over a `reclaiming` mark left the mark and deleted
the record immediately, both in GC and in the move's second commit. GC resumes a
`reclaiming` mark with no age check, and the record was the only thing holding
the fragment and carrying the time the grace started.

## Fix
- `Debt::settling` commits over a `reclaiming` mark only once the grace is over,
  judged from the record's own stamp, and still pinned to the mark's exact bytes.
  Until then it answers `Unsettled::WithinGrace` (`Unreadable`, renamed).
- GC's `settle_all` takes the pass's time and grace window. A record kept for
  this reason counts as waiting and is logged as `within-grace`. After the grace,
  a pending removal does not delay it, since each would otherwise wait on the
  other.
- The move itself never settles over a `reclaiming` mark: it does not know GC's
  grace window, so it leaves the record to GC.
- Docs that stated the old rule are updated (module docs, runtime view, threat
  model, proposal 0016's "as landed" note, the key's doc comment in `core`).
- Existing tests that asserted the old rule now check it past the grace.

## Verification
- **Claim:** a vacated fragment keeps its whole grace when a `reclaiming` mark
  appears before its record is settled, and is reclaimed after the grace.
- **Checked:** `crates/custodian/src/vacated.rs:211` (when the grace is over),
  `:242-243` (the two `reclaiming` arms), `:371` onward (`settle_all`);
  `crates/custodian/src/gc.rs:633-638` (GC passes its time and window);
  `crates/custodian/src/premark.rs:768` (the move leaves it to GC).
- **Test:** `crates/custodian/tests/restored_reclaiming_mark.rs`, for both movers
  and both expired-pending policies:
  - mark restored after the move (`:378`), during it (`:403`), and restored then
    cleared again (`:419`): fail before the change, pass after;
  - mark restored after the grace (`:444`): passes before and after, and guards
    against holding the fragment for ever.
- **Store that refuses the damaged value:**
  `crates/custodian/tests/vacated_mark_settlement.rs:1785`; the pin on the
  `reclaiming` mark past the grace is at `:1239`.
- **Simulation:** `crates/dst/tests/custodian.rs:14356` and `:14362` now include
  the restored mark. Both fail on the old production code and pass with the
  change over 50 seeds (`--cfg madsim`).
- **Full gate:** `cargo xtask ci` passes.

Fixes #1326
