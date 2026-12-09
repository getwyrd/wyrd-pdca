# Adversarial review — #1175 (staged in-place rebuild leaves no mark)

**Verdict: I tried to refute the fix and could not.** The red→green proof holds when re-run. The tests go through the production path. Every mutation the brief names is caught, including the wrong-index mutant that survived round 1. The seeded DST (deterministic simulation) property is red on the pre-fix code. I found no input that breaks the fix. Nothing below is a NEEDS-HUMAN item.

## Refutation attempts

- **Red→green re-run** (`crates/custodian/tests/staged_in_place_marks.rs:1046`). I ran it in a scratch copy of `$PDCA_TARGET`. With the base `staged.rs`, 10 of 15 tests are red: all six S1 cases on the in-write hook assertion at `:1046`, all three S2 legs, and S3's mixed move. With the patch, 15 of 15 are green. This matches `gate-logs/C4-verify.log`. The red is on the production path. Every step goes through `reconcile_step` (`:784`, `:802`), and uploads, Completes and Aborts go through `upload_part`, `complete_upload` and `abort_session` (`:724`, `:252`, `:962`). Nothing is copied from production. The hook reads the stored mark directly (`:957`), so a mark cannot slip in after the read and pass by accident.
- **Wrong-index mutant from round 1** (`crates/custodian/src/reconstruction/staged.rs:210`). I replaced `placement.get(self.index) == Some(&self.dserver)` with `placement.contains(&self.dserver)`. `s3_fragments_swapping_servers_the_placement_names_are_both_pre_marked` (`staged_in_place_marks.rs:1298`) now goes red. The leg also checks its own setup: it panics if the writes don't land on the swapped servers (`:1321`). So the swap really happens and the test can't pass vacuously.
- **The brief's mutation list** (`staged.rs:565-577`). Each mutation was caught:
  - leaving the stale mark in place (`:574` → `batch`): S1(e), both runs, red;
  - writing a pre-mark only when a stale mark exists: S1(e) red;
  - deleting with no exact-bytes precondition: S4(c) (`:1447`) red;
  - skipping the batch when it has no puts or deletes: S4(b) (`:1406`) red;
  - dropping the part-record pin: the existing `a_part_record_rewritten_before_the_premark_writes_nothing` red.
- **Seeded DST coverage, the blocking finding from round 1** (`crates/dst/tests/custodian.rs:5577`, `:5586`). I built `wyrd-dst` with `--cfg madsim` against the base `staged.rs`. Both new properties go red:
  - `staged_in_place_replace_reaches_every_point_of_the_fence`: the pre-mark is left on fragment 2 after `Fenced, Adopt(Conflict)`.
  - `staged_in_place_replace_leaves_no_mark_on_a_named_position`: the in-place write lands under the move's own `replace:` mark.

  `gate-logs/C4-ci.log:5316,5339` shows both green with the patch. The property is in the regression-seed replay too (`custodian.rs`, `committed_regression_seeds_stay_green`). This is real Tier-0 coverage of the new delete arm and of the in-place adoption that no longer pins a mark.
- **Logic attack: something writes a mark at the in-place position between the batch and the adoption.** The patch removed the in-place adoption's only per-position pin, so a mark written in that window would go unnoticed. I could not find a writer that does this:
  - The other `orphan:` writers are the retirement drains (`retirement/marks.rs`, `retirement/sessions.rs:511`), GC (`gc.rs`), the gateway's unlink and superseding commits, and the post-restore pass. The gateway writes (`crates/core/src/metadata/ops.rs:177`, `:292`, `:496`) mark only the positions of a prior *committed* chunk map, and an `Open` session's part chunk is in none. I did not trace the post-restore pass (`crates/custodian/src/restore.rs:799`) all the way through. Its runbook requires writers to be stopped, and it ends by fencing every `Open` session (DST property 18). That fence rewrites the session both batches pin, and the teardown drain it installs re-marks the part's positions, as with an Abort.
  - A drain that covers this part's positions is only installed by an Abort, a reaper fence, a Complete or a re-upload. Each of those rewrites the session or the part record, and both batches pin both.
  - GC can only change a mark that already exists. The batch deleted that mark under its exact bytes, so there is nothing for GC to swap to `reclaiming`.
- **Logic attack: key collisions in mixed or swapped moves.** The `orphan:` key includes the fragment index, so an in-place key `(placement[i], C:i)` can never equal another destination's vacated key `(placement[j], C:j)` for `j ≠ i`. The adoption's `continue` at `staged.rs:660` skips nothing it should keep.
- **Logic attack: a may-have-landed in-place write landing late.** The deadline is still `stamp + W_write` from the batch's own stamp (S4(d), `:1480`, mutation-guarded). Any unreference after the batch marks the position with a later stamp, so a late landing falls inside that mark's grace. The one exception, an unreference stamped before the batch, is #1100, which is deferred in code at `staged.rs:572`. Under the rubric that deferral is settled.

## Notes (advisory, not routed)

- **Survivor: the drain-key pin on in-place destinations is untested** (`staged.rs:577`, `staged.rs:659`). Two mutants survive both `staged_in_place_marks.rs` and `staged_repair.rs`:
  - dropping `require_absent(desired:dserver:<S>)` for in-place destinations in the batch;
  - dropping it for in-place destinations in the adoption.

  This gap already exists on the base: the drain legs (`staged_repair.rs:1992`, `:2024`) only use a new destination. The patch did move the adoption's pin (`:659`), and that pin is now the only per-destination guard on an in-place adoption. The impact is small. If the drain lands mid-move, the adoption keeps the same part-record bytes but drains the obligation while the fragment sits on a draining server. An optional extra leg would record `desired:dserver:2` in the in-write hook of an in-place move and assert the adoption loses. I'm not raising this as NEEDS-HUMAN: the gap is not new, and the brief's S4 list doesn't ask for it.
- **The gate's summary overstates the red count.** `gate-logs/C4-verify.log` says "15 test(s) ran red", but its own output shows `5 passed; 10 failed` on the base. The 5 tests that pass on the base are S4(a)–(d) and the S3 swap leg, which the brief says should pass there. I confirmed each one goes red under its mutation, above. This is a wording problem in the harness, not a defect in the patch.
- **T4's clean pass is thin evidence, not counter-evidence.** All three passes reported `NO FINDINGS` with about 1.5k–2.4k reasoning tokens each (`gate-logs/T4-batch-review.log`). I didn't rely on it. The checks above stand on their own.
- **The test's Complete helper uses fixed times** (`staged_in_place_marks.rs:248-252`: `fenced_at_millis: 2_000`, `|| 3_000`), while every other clock read uses a `ManualClock` at `T0 = 10_000_000`. This copies the peer test the brief cites (`move_destination_marks.rs:884-888`). It doesn't affect S2: GC judges fragments only by mark stamps, and the drain stamps those from the rig's clock. The DST leg uses one simulated clock throughout. Not a finding.

<!-- pdca:leaf-complete -->
