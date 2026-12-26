# Adversarial review: issue 1311

One finding needs a decision. I could not refute the rest of the fix.

- NEEDS-HUMAN [human] — **Steady removals of other objects can stop GC from ever settling a record, so the vacated fragment is never reclaimed.** This needs no older custodian.
  - **Cause:** `settle_all` settles nothing while any `retire:bytes:` obligation is present, whatever that obligation names (`crates/custodian/src/vacated.rs:379-385`). A step runs GC before the retirement drain (`crates/custodian/src/reconciliation.rs:166`, `:213`). So one routed removal, abort or multipart supersede between two steps is enough to make GC wait again, even if each obligation drains at once.
  - **Failing case (run in scratch):** I moved a fragment over an undecodable mark, then had the operator clear the mark. One unrelated object was removed before each step, and each removal drained fully before the next. After 400 GC passes (100 graces) the fragment and its record were still there, with 400 `retirement-owed` waits. The same workload over a readable mark reclaimed the fragment after one grace.
  - **Unwarranted claims:** "the wait ends with the last of them" (`vacated.rs:329-331`) holds only if removals pause. "Is reclaimed after it" (`crates/custodian/src/premark.rs:112`) and "goes after it" (`docs/design/architecture/14-threat-model.md:151`) are unqualified. The brief's success criterion and its "bounded time" invariant are not met on such a store.
  - **Why this is your decision:** you asked for this wait in round 2 and kept the guards in round 3. But round 3 also ruled out the only state this wait protects, a record left by an older custodian. Its cost now falls only on supported stores.
  - **Options:** drop the wait; accept it, correct the three claims and file a follow-up; or, while an obligation is present, settle with the pass's own time instead of the move's. I tried the last one in scratch: the fragment went after 1.25 graces. Two tests failed, `a_record_waits_for_a_removal_except_over_a_reclaim` and `i_a_removal_meets_an_older_custodians_record`. Both stopped at assertions that the record waits or that no mark is written. That is a trial, not a safety proof.

## Attempted and not refuted

- **Red→green proof.** The patched code is green in my own build: all 20 tests in `crates/custodian/tests/vacated_mark_settlement.rs` pass. I did not re-run that file on the base; `gate-logs/C4-verify.log` shows 15 of 20 red there. The five that pass on the base are (c) and the four (d) legs. Three of the (d) legs are not vacuous: at least one goes red when a pre-mark keeps the record, when GC settles without requiring the record, and when GC settles before it reads its window. No removal I made turned the fourth, `d_a_second_move_stops_before_it_lands`, red.
- **Simulation evidence, which C4-verify does not cover.** I ran the new `crates/dst/tests/custodian.rs` over the base production code, and both properties are red. I then isolated the two new arms. For a mark replaced under the move, the move alone passes on the base, the GC-overlap arm fails (the swap lands between the two commits and the fragment is gone), and the stopped-pass arm fails. The round 2 complaint that the GC arm detects nothing of its own is closed.
- **Round 3, item 3 (safeguards no test guards).** I removed each one alone, and each removal now turns a test red:
  - `require_absent` in `Debt::owe` (`vacated.rs:184`);
  - the pin on a young mark (`vacated.rs:214`) and on a `reclaiming` mark (`vacated.rs:219`);
  - the record delete at a fragment rebuilt in place, in the committed pre-mark (`premark.rs:569`) and in the staged one (`crates/custodian/src/reconstruction/staged.rs:582`).
- **Round 3, item 1 (settling after the window).** Moving `settle_all` back before `OrphanWindow::read` (`crates/custodian/src/gc.rs:618-631`) turns `d_a_move_back_past_the_grace_overlaps_a_gc_pass` red.
- **Other guards.** I also removed or reordered these one at a time, and every change is caught:
  - the swap's `require_absent`, and the record and mark reads, and their order, in the resume and expired-lease arms;
  - both reference classes and the retirement wait in `settle_all`;
  - the three inputs to GC's answer (`gc.rs:687-696`);
  - both early holds, and the placement precondition in the mover's `settle`.
  - The `debt.stands` check (`premark.rs:779`) is caught only by the simulation, because no custodian test asserts that the false `unsettled-vacated-mark` warning is absent. C4-ci runs the simulation, so I do not ask for a change.
- **Other writers and deleters.** I read the post-restore pass (`crates/custodian/src/restore.rs:865`), the orphan-identity cleanup, the staged re-place and the fragment-less sweep. I found no order with current custodians that loses a fragment's grace, apart from #1314. A restored record exposes a displaced last copy no more than a restored readable mark already does.
- **Not checked.** `C5-mutants` is still pending. The removals above were chosen by hand and are not a full sweep.

<!-- pdca:leaf-complete -->
