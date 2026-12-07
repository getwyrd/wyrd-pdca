# Adversarial review — #1099 (tombstone expiry and the publication stamp)

**Bottom line:** I tried to refute the evidence, the fix and the verdict, and could not break the fix. One scope item needs a human decision. Two notes follow it; neither needs a rebuild.

## What I re-ran (scratch copy of `$PDCA_TARGET`)

- **Green:** `cargo test -p wyrd-server --test multipart_reaper_tombstone` passes 6/6 on the patched tree.
- **Red:** with only the production files reverted and the tests kept, 5 fail. The failures are at `crates/server/tests/multipart_reaper_tombstone.rs:446`, `:543`, `:592`, `:651` and `:855`, the same lines as `gate-logs/C4-verify.log`. `g_a_local_tombstone_inside_its_window_keeps_its_record_and_answers_the_retry` passes on the base, as expected, because the base keeps every tombstone. Each red fails for the right reason: the record is still present, or the hold is never named. The test reaches production through the real `wyrd` binary and `CustodianService::run_reconstruction_until`, not through a copy of the logic.
- **Negation N1 (deployed input back to `Retain`):** I set `crates/server/src/custodian.rs:809` to `Tombstone::Retain`. Only `l_the_deployed_loop_ends_a_tombstone_past_its_window` goes red; every G and E leg stays green. This is what the brief asked for.
- **Stamp probe:** I moved the `clock()` read at `crates/core/src/multipart/complete.rs:1638` to before `publish_stamped` (`:1654`), so the stamp is read after the fence but before the segment phase. `stamp_a_segment_phase_longer_than_w_tombstone_spends_none_of_the_window` (`crates/core/tests/multipart_complete.rs:7207`) goes red, so the suite catches it. The other two stamp regressions stay green (see the second note).
- The three new DST rows did run in C4-ci (`gate-logs/C4-ci.log:5197`, `:5199`, `:5230`).

## Findings

- NEEDS-HUMAN [human] — **Scope: an edit outside the files the brief allows, and it changes #1019's operator flow.** The brief says "Nothing else in `crates/server/*`. If more is needed, raise a §6 item." The diff edits `crates/server/tests/multipart_operator_expire.rs` anyway:
  - D1/D2 used to assert the one-shot succeeds. They now assert it fails (`:544`, `:587`).
  - D10 now seeds a wall-clock stamp (`:975`, using a new `wall_now` at `:88`).

  The edits are forced and correct. Under E, a held foreign `Completed` session blocks the pass, so the one-shot exits non-zero. D10's old stamp of 1000 is now past the window, so the window would end that session, not the authorization. But the operator-facing behaviour changes: after `wyrd mpu expire X`, the one-shot that the verb prints keeps exiting non-zero while any other unexpired foreign tombstone remains. A human should accept both the scope extension and that behaviour. I can't tell whether the builder raised §6, because `build-notes.md` is withheld from me. A smaller item: `crates/server/tests/custodian_gc.rs:53` and `:1450` also change comments, while that exception allowed "ONLY the timestamp or age". The comment changes only fix stale wording.
- Note (no rebuild) — **The delayed-flip test claims more than it checks.** Its doc at `crates/core/tests/multipart_complete.rs:7264` says the stamp is "not one taken before the segment phase or before the flip was built". Its only ordering assertion, `stamp > started` at `:7289`, rules out just the request-start reading. The publication is flat and nothing moves the clock between the fence and the flip, so in my stamp probe this test stayed green. So did the DST race row, `prop_tombstone_window_race` (`crates/dst/tests/custodian.rs:8995`), which also uses one part (`:9001`). Only the segmented regression at `:7207` covers the segment-phase ordering. The suite as a whole still catches the defect, so this is a wording and coverage gap, not a bug.
- Note (no rebuild) — **Two sources for one judgment.** The reaper names its holds from `ctx.policy.tombstone` (`crates/custodian/src/reaper.rs:989`). The fleet-path terminal delete decides from `ReconstructionContext.tombstone` (`crates/custodian/src/retirement.rs:639`, used at `crates/custodian/src/retirement/sessions.rs:939`). In shipped code both come from the same `policy` (`crates/server/src/custodian.rs:809`, `crates/custodian/src/reconciliation.rs:208`), so they agree. A library caller that pairs a `Window` reconstruction context with a `Retain` reaper policy would keep a foreign `Completed` session without naming it. That case is not reachable in production.

## Attempts that did not land

- **Empty-contribution fallback** (`complete.rs:1647`): if the real-stamp build failed, an empty contribution goes to the committer. `check_contribution` refuses it as `Unfenced` (`crates/core/src/staged_publication.rs:901-903`), so an unfenced flip can never be sent. Also, nothing `FlipPlan::flip` refuses depends on the stamp, so this branch can't be reached.
- **`WIDEST_STAMP = u64::MAX` preflight:** `overwrite_modified` saturates (`crates/core/src/metadata/ops.rs:419`), so the preflight raises no new `modified` refusal. The flat root is capped at about 50 KB of a 100 KB value, so the 14 extra bytes the widest stamp encodes can't cross a ceiling.
- **Unknown-outcome rounds:** each round's `sent_flip` holds the exact bytes that round sent. So a late-landing flip from an earlier round, with a different stamp, still matches its entry in `unknown_flips`.
- **Judgment edge cases:**
  - A foreign session is checked before its stamp is read.
  - A foreign session with an expiry authorization is not held, and the terminal delete ends it.
  - An own-clock session with an authorization is not ended by the authorization; D10 still discriminates this.
  - A stamp ahead of the clock is held, and the terminal keeps it.
  - A step with no reaper (`clock_source` None) treats every session as foreign and keeps it. The deployed loop never runs such a step.
  - The only production `ReaperContext` builder (`crates/server/src/custodian.rs:520`) uses `ReaperPolicy::default()`, and so does the startup empty-fleet pass.
- **Rubric classes:** I found no clock mixing. The reaper and the terminal delete both read the step's one `LoopClock`, under the same `clock_source`. A non-zero exit on a hold is the one-shot's documented contract (`crates/server/src/cli/custodian_role.rs:270-285`).

<!-- pdca:leaf-complete -->
