# Adversarial review: issue 1281, round 3

**I could not refute the fix.** One item needs a human decision. It is the gap the brief already
excluded from this round, and it is the only reason the gating T4 row is red.

All runs were on a scratch copy of the target. Paths are the patched tree.

## Needs a decision

- NEEDS-HUMAN [human] — `crates/custodian/src/premark.rs:605`, `:617`: decide how to settle the gap
  between the adoption commit and `settle`. All three blocking rows of `T4-batch-review` are this one
  finding, and the brief forbids fixing it this round ("Not in this round"). It has no tracking issue
  and no `deferred: #N` marker, so another build can neither fix it nor settle it for review.
  - **Failing case:** the move reads a refused mark, another writer replaces it with an expired one,
    the adoption lands, and a GC pass runs before `settle`. GC can then delete the vacated fragment
    inside its grace. A crash in the same window leaves the old mark, or none, for good. I did not
    re-run this case. `premark.rs:117-122` and `06-runtime-view.md` both describe it honestly.
  - **Reach looks small:** I found no shipped writer that replaces or clears a refused mark at a
    position a move is vacating. GC, the retirement drain and the restore pass leave such a mark
    alone. The unconditional marks an overwrite or delete writes
    (`crates/core/src/metadata/retirement.rs:448`) go with a root change, which makes the adoption
    lose. What remains is an operator repairing the mark by hand, or a caller of the public
    `mark_orphaned` (`crates/custodian/src/gc.rs:477`), which has no caller in the shipped source.
  - **Options:** accept the gap and open an issue whose number goes at `premark.rs:605`, or ask for
    the durable record that would close it.

## Attempts to refute that failed

- **Red→green proof.** The new test file passes on my copy, 123 of 123. The frozen red run is real:
  63 tests fail without the fix, and they drive the crate's public entry points, not a copy.
- **Missed readers.** I made each of the 48 converted reads in `crates/custodian/src` return the
  store's refusal again, one at a time. At least one test failed every time. I also listed the core
  helpers the custodian passes its store to. `lost` was the only one still returning a refusal as an
  error, and `crates/custodian/src/reaper.rs:1591-1594` now handles it.
- **Round-2 bug 1, malformed placement** (`premark.rs`, `names`). Going back to the liberal
  `fragments()` fails `a_vacated_marks_second_write_never_trusts_a_malformed_placement`.
- **Round-2 bug 2, another move's pre-mark** (`premark.rs`, `settle`). Removing the "at least as
  young" guard fails `a_vacated_mark_as_young_as_the_move_is_left_to_its_writer` and both seeded
  simulation legs.
- **Round-2 bug 3, the reaper's lost fence** (`reaper.rs:1592`). Removing the new arm fails
  `the_reaper_loses_an_upload_damaged_under_its_fence` on the refusing store.
- **Round-1 test gap** (`crates/custodian/src/retirement/sessions.rs`, `pins_session = true` in
  `delete`). Removing it now fails `an_unread_owned_entry_outlives_a_session_that_changed`.
- **Simulation legs that might pass without testing anything**
  (`crates/dst/tests/custodian.rs:8765` onward). The four new legs pass at 50 seeds. Skipping
  `settle` fails both vacated-mark legs. Dropping its pin on the placement record fails the leg that
  walks every schedule, though not the seeded one.
- **Breaking inputs for `settle`, by reading.** I tried a deleted root, a later flat or segmented
  generation, a segment record the drain removed, a fragment moved back and then superseded, and a GC
  swap to `reclaiming` before or after the second write. None gave a wrong mark beyond the gap above.

## Corrections to the evidence, no action needed

- `C4-verify` says "123 test(s) ran red". In its log 63 failed and 60 passed. Of those 60, 59 are the
  plain-redb legs the brief expects to be green both ways.
- The other one is
  `a_committed_move_passes_a_segment_damaged_under_it::on_a_store_that_refuses_it`
  (`crates/custodian/tests/oversized_value_readers.rs:2069`). It was already green before this patch,
  so it guards against regression but is not evidence for this change.
- `C5-mutants` is still pending. My mutations were chosen by hand and do not replace that sweep.

<!-- pdca:leaf-complete -->
