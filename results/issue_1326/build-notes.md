# Build notes — issue 1326 / restored-reclaiming-mark-keeps-grace

Base: `afb103d` (`main`). Line numbers marked *base* are on that commit, the others are on the patched
tree. No NEEDS-HUMAN item: the brief's design held in the code, and nothing external was missing.

## What was wrong

A settlement record is what tells GC that a vacated fragment is owed its grace. Two places gave it up as
soon as they met a `reclaiming` mark: the arm `Vacated::Reclaiming(current) => batch.require(key, current)`
in `Debt::settling` (*base* `crates/custodian/src/vacated.rs:219`), reached from GC's `settle_all`
(*base* `:367`) and from the move's own second commit (*base* `crates/custodian/src/premark.rs:763`). GC
finishes a `reclaiming` mark with no age check (*base* `crates/custodian/src/gc.rs:868`), so the same pass
deleted the fragment.

## What changed

| Where (base line) | Change |
|---|---|
| `vacated.rs:219` | `Debt::settling` takes `grace_over`. Over a `reclaiming` mark it gives a commit only when that is true, under the mark's exact bytes as before. Otherwise it answers `Unsettled::WithinGrace` (`vacated.rs:242-243`). |
| `vacated.rs:124` | `Unreadable` is renamed `Unsettled`, since it now has a third case that is not about reading. |
| `vacated.rs:198` | New `Debt::grace_over` (`vacated.rs:211`): the record's own stamp plus the window, inclusive at the end. It is the same test `Sweep::judge` puts to a stamped mark. |
| `vacated.rs:340`, `:366-388` | `settle_all` takes the pass's `now_millis` and window. A record kept for this reason counts as waiting and is named `skip-vacated-mark` / `within-grace` on every pass. A pending removal still does not delay this case once the grace is over. |
| `gc.rs:631` | Passes `now_millis` and `ctx.grace_window_millis`. No new clock read: it is the reading the sweep ages marks on (ADR-0009). |
| `premark.rs:763-767` | The move passes `false` and leaves the record to GC. |
| `crates/core/src/metadata.rs:517` | Doc comment only: it said settling always leaves a mark as young as the move. |
| module docs, `06-runtime-view.md:44`, `:88`, `14-threat-model.md:151`, proposal 0016 `:1336` note | State the new rule. |

`crates/core/src/metadata.rs` is not on the brief's list. I touched it because its comment stated the old
rule too. No code there changed.

## Choices, and what I ruled out

- **The move never settles over a `reclaiming` mark, even if it stalls past the grace.** It does not know
  GC's window. Giving it one means a new field on two public contexts: 65 `ReconstructionContext` literals
  in 24 files and 20 `RebalanceContext` literals in 10 (`git grep` at the base), to save GC one commit.
- **The move says nothing about it.** `MarkLeft::Unsettled` would log that the bytes are kept "until a GC
  pass has marked them", which is false here: GC writes no mark. GC names the position on every pass
  instead, as it does for a mark that does not decode.
- **An age check in GC's resume arm instead of holding the record.** It does not restore the invariant. The
  settle leg runs first and has already deleted the record, the only thing carrying the right stamp; the
  mark's own stamp is whatever the other writer put there.
- **Overwriting the mark** is out of scope (`08-crosscutting-concepts.md:93`).

## Red, then green

New test, on the base, before any production change:

```
test b_the_mark_is_restored_during_the_moves_pass ... FAILED   the move settled over it: left None, right Some(b"10000000000")
test a_the_mark_is_restored_after_the_moves_pass ... FAILED    Repair Defer restored at 0, false: reclaimed 0 ms in
test c_the_restored_mark_is_cleared_again ... FAILED           Repair Defer restored at 0: reclaimed once it was cleared
test d_the_mark_is_restored_after_the_grace ... ok
```

(c) is therefore red by running, not only by reading. (d) is green before and after, as the brief says.

Simulation property with the new test code and base production (`--cfg madsim`, 50 seeds), both legs red:

```
an_unreadable_vacated_mark_never_costs_the_grace ... FAILED
  gone before GC at 1000000 (Undecodable, Restored at 32, Around { answer: 0, rival: false, stops: None, gc: Some(31), stray: false }:
  [ReadMark, Adopted, ReadMark, GcBegan, Changed, GcMetRestored, GcMetRestored, GcEnded])
  MADSIM_TEST_SEED=1798276755352199277
an_unreadable_vacated_mark_race_reaches_every_schedule ... FAILED
  GC at 1000000 (Refused, Restored at 13, ...: [ReadMark, Changed, Adopted, ReadMark, MetRestored])   left: false, right: true
```

With the change, both are green over 50 seeds, and the coverage leg asserts `gc_met_restored`.

`cargo xtask ci`, through `engine/xtask.sh`: **`xtask ci: all checks passed`** on the final tree. A first run
failed only `render_site.py --check` and the advisory-database fetch, because my sandbox blocked their two
downloads (`cdn.jsdelivr.net`, `github.com`). The rerun allowed those hosts. It also took in two late wording
fixes to the docs; no code changed between the two runs.

How the tests were run: `engine/scripts/run-verify.sh` needs `../wyrd-verify`, which I may not write to. So
for the single-test legs I ran the same `cargo test -p <crate> --test <name>` under `timeout`. I also applied
`patch.diff` to a clean export of the base in scratch: green, then red with the production files put back.

## Refute your own test

- **(a) Genuine red? Yes.** With the production files back at the base and the test kept, (a), (b) and (c)
  fail as quoted.
- **(b) Production path? Yes.** Every pass, mover and GC, is the real `reconcile_step` over in-memory redb.
  The store wrapper only adds the other writer's commit in (b).
- **(c) Fixture includes the fault? Yes.** The damaged mark is in the store when the move runs, the
  `reclaiming` mark is really written over it, and the vacated fragment is on a server GC lists and can
  delete. Under `Reclaim` the chunk also holds an expired lease.

## The three tests that stated the old rule

- `a_record_waits_for_a_removal_except_over_a_reclaim` (`vacated.rs`): now also walks the time, one
  millisecond before the grace ends, on the tick and after it, and three stamps on the `reclaiming` mark.
- `f_a_mark_is_cleared_as_the_position_is_settled`: the `reclaiming` arm now checks that the move and every
  point of a GC pass leave the record.
- `f_the_move_settles_the_position_as_a_gc_pass_would_delete`: the pass meets the `reclaiming` mark while the
  move still has its settling commit to make, over an absent mark. That commit lands before each GC call.

Added to `vacated_mark_settlement.rs`: `f_a_reclaiming_mark_is_cleared_as_gc_settles_past_the_grace`,
`j_a_reclaiming_mark_ends_no_grace` (the refusing-store case), and `reclaiming` among the marks that change
during a GC pass.

Each check removed alone, and what turned red:

| Removed | Red |
|---|---|
| the pin on the `reclaiming` mark (`vacated.rs:219` base) | `f_a_reclaiming_mark_is_cleared_as_gc_settles_past_the_grace` |
| the resume arm's read of the record | (a), (b), (c), four legs of `vacated_mark_settlement`, one unit test |
| the resume arm's read of the mark | `f_a_mark_is_cleared…`, `f_the_move_settles…` |
| the order of those two reads (mark first) | `f_the_move_settles…` |
| the grace check in GC | (a), (b), (c), four legs, one unit test |
| the move's refusal | (b), four legs |
| the exemption from a pending removal | the unit test |
| the inclusive tick (`>` for `>=`) | (d), `f_a_reclaiming…`, the unit test |
| the end of the wait (never over) | (a), (b), (d), three legs, the unit test |

## For the PR description

- **What is left of #1325's known limit** ("a `reclaiming` mark cleared after settling gives no new grace").
  No grace is lost any more, because beside such a mark the record is settled only once the grace is over.
  What remains: if the mark is cleared after that and before GC finishes the reclaim, nothing marks the
  fragment. Under the deployed `Defer` policy GC then keeps those bytes for good: bytes kept, never lost.
- **Still open, and out of scope by the brief:** a `reclaiming` mark written by hand once the record is
  settled, and one already readable at the position when the move lands. In the second case the move records
  nothing and GC finishes the reclaim at once. The simulation reaches it, so the property exempts exactly
  that schedule (the move read the restored mark before it landed) and still requires that nothing is left.
- While such a mark stands inside the grace, GC answers `Partial`, for at most one grace window.

## Cost

The simulation's coverage leg went from about 81 s to 104 s, and `vacated_mark_settlement` from about 16 s to
26 s, on this host.
