# Adversarial review: issue 974

**Result: I tried to refute the fix, the red→green evidence and the new wording, and could not. No NEEDS-HUMAN findings.**

I re-ran everything in a throwaway copy of the target, which I have since removed. The target itself was not changed.

## Refutation attempts that failed

- **Red→green is real.** With only the new row at `crates/core/src/multipart/stage.rs:329` removed, `stage_part_refuses_a_zero_chunk_bound_before_any_effect` and `reserve_slot_refuses_a_zero_chunk_bound_before_any_effect` fail and the bound-of-1 test passes, as `gate-logs/C4-verify.log` says. With the fix, all 3 pass, and so do all 91 in `multipart_upload_part_stage.rs`. The tests call the public `stage_part` and `reserve_slot` over in-memory redb, with a session made by the real Create, so no parallel copy of the check is under test.
- **"Before any effect" is really tested.** The red leg stops at the outcome assertion, so it does not show that the counters work. I moved `request.check()` in `stage_part` to after the session read: `stage_part_refuses_a_zero_chunk_bound_before_any_effect` (`crates/core/tests/multipart_stage_zero_chunk_bound.rs`) then fails. I did not try the same move in `reserve_slot`.
- **The boundary is exact.** Changing `== 0` to `<= 1` at `crates/core/src/multipart/stage.rs:329` fails `a_chunk_bound_of_one_still_stages_and_reserves`.
- **No caller breaks.** The only production `StageRequest` passes the constant `MAX_PART_CHUNKS` (`crates/server/src/multipart.rs:661`), and `xtask ci` is green, so no existing test relies on 0 being accepted.
- **The two pinning tests are not vacuous.** Adding a session read before the slot-read adoption fails only E′3. Adopting the chunk despite the refusal at `crates/core/src/multipart/stage.rs:2438` fails only E′4. Before this patch, no test in the two suites I ran (part stage and part commit) caught either change.
- **The new doc and comment match the code.** I checked `crates/core/src/multipart/stage.rs:1495-1506` and `:2431-2437` against `renewing`, `run`, `intent` and `write_fragments`. The round-1 error is gone: the doc now says a renewal can run until staging returns, and that there is no final check. The claim that the residue stays for the reaper also holds through the part commit, which writes nothing for a fenced session (`crates/core/src/multipart/commit.rs:65`).

## Notes, no action asked

- The comment at `crates/core/src/multipart/stage.rs:2431-2437` names three paths that adopt without looking at the session, but only the slot-read path is pinned. Adding a session read to the `Committed` path or to the entry-read path leaves the part stage, part commit and new test files green. The brief asked for exactly the two tests delivered, so this is a limit of the evidence and not a missed criterion.
- E′4 pins the answer, not the second entry read its doc comment describes. With that re-read block deleted, E′4 still passes. The existing `e_a_held_intent_landing_before_the_session_moves_is_adopted` does fail, so the behaviour is covered.
- No deployed path can send `max_part_chunks = 0` today, so the PR description, not drafted yet, should present (a) as hardening of the core API and not as a user-visible failure.
- `C5-mutants` is still pending in `check-gates.json`. The hand mutations above cover the one production row this patch adds; they do not replace that sweep.

<!-- pdca:leaf-complete -->
