# Result — issue 1175 / staged-in-place-no-premark

## 1. Spec (from brief.md)              ← Check verifies against THIS
- Defect: A staged re-place that rebuilds a fragment **in place** still pre-marks that
  position. "In place" means on the server the part record already names for the fragment.
  Only the move's adoption removes that mark, so any move that ends without adopting leaves a
  mark on a position the part record still names. GC later judges the fragment by that mark's
  old stamp and reclaims it inside a reader's grace.
  - **The write.** `repair` pre-marks every destination, in place or not: `orphan:<P> = {t,
    "replace:<chunk>:<t>"}` (`crates/custodian/src/reconstruction/staged.rs:509-531`, the stamp
    at `:514`). Only the adoption deletes that mark (`:598-632`). For an in-place destination it
    skips only the vacated-position mark (`:613-616`).
  - **The leftover.** Every outcome after the pre-mark batch that does not adopt leaves the mark
    on a position the part record names:
    - the session fenced between the write and the adoption by a Complete, an Abort or the
      reaper;
    - the part record rewritten;
    - a store fault on the adoption commit, or a custodian stopped there;
    - a write the D server answered may-have-landed (`:569-583`).
  - **Nothing removes it later, after a publication, a fault or a stop.** After a Complete that
    publishes the part, a store fault on the adoption commit, a stopped custodian or a
    may-have-landed write, the next pass finds the chunk whole and drains the repair obligation
    as a duplicate finding (`staged.rs:287-295`; a chunk published in the meantime is judged by
    the same rule on the committed side, `Gathered::settle`,
    `crates/custodian/src/reconstruction.rs:991-998`). Nothing touches the mark.
  - **An Abort, a reaper fence or a re-upload does replace it.** Each installs a `retire:bytes:`
    obligation that owes the position: Abort's and the reaper's teardown `{session, all}`, and a
    re-upload's `{chunks}` for the prior part (`crates/core/src/multipart/commit.rs:1550-1552`).
    That drain reads the pre-mark as another event's mark and overwrites it with its own
    (`crates/custodian/src/retirement/marks.rs:300-310`, `:455-461`) before the record naming
    the position goes. On those outcomes the stale mark is short-lived and does not lead to the
    reclaim below. The rule still applies to them, and S1(b) checks it before the drain runs.
  - **The reclaim.** Complete publishes the part, and the records drain retires its `part:`
    records. The committed map then names the position, under a mark whose event names no
    retirement (`crates/core/src/metadata/orphan.rs:119-135`: a repoint pre-mark's nonce is not
    a token). A later Complete supersedes the object and writes no mark
    (`crates/core/src/multipart/complete.rs:1903-1915`). GC finds the stamp aged past grace and
    no retirement to wait for (`crates/custodian/src/gc.rs:693-715`, `retirement_draining`
    `:768-774`). It reclaims the fragment before the retirement drain marks it, inside the
    superseded generation's reader grace. This is C-1's forbidden outcome, reached on `main`
    with no restore and no older custodian.
  - **The committed path already keeps this rule.** "A position the placement already names is
    never marked" (`crates/custodian/src/premark.rs:34-49`; the in-place arm at `:478-484`;
    #1084, `a5f076a`, whose round 2 hit the same regression on the committed path). #1084 moved
    the staged re-place onto the shared destination choice (`premark::choose`) but left its
    in-place pre-mark as it was.
  - **Why #1083 needs it.** #1083's orphan-identity marker certifies once and is not re-checked,
    so it rests on no writer leaving a mark on a position a placement still names. #1083's
    iteration-9 review reproduced the reclaim through this writer after certification: two
    in-place rebuilds of one RS(2,1) chunk lost their adoptions, and after the supersede GC left
    1 of 3 fragments of a k=2 chunk (`results/issue_1083/iteration-v9/SUMMARY.md` §5).
- Success criterion: A NEW test file, `crates/custodian/tests/staged_in_place_marks.rs`.
  - **Setup.** Every step goes through `reconcile_step`. A reconstruction step carries the
    reconstruction context and no reaper, as `staged_repair.rs`'s fixture does (`:633-663`). With
    no reaper the retirement leg runs after reconstruction (`reconciliation.rs:264-269`), so
    such a step also runs both drains. A GC-only step carries the GC context alone, as the
    deployed loop builds it (`crates/server/src/custodian.rs:917`), so no drain runs.
  - **Stores.** Use `RedbMetadataStore::in_memory()` and a placement-aware chunk-store double.
    Mirror `crates/custodian/tests/staged_repair.rs`'s `Fixture` for the staged part, its
    `when_a_write_is_stored` hook, and its store wrapper. Test files share no module, so copy
    what you need.
  - **Production paths.** Uploads, publications and supersedes go through production functions:
    `stage_part`/`commit_part`, `complete_upload`
    (`crates/core/src/multipart/complete.rs:1527`) and `abort_session`
    (`crates/core/src/multipart/abort.rs:302`).

  The file shows all of the following.
  - **(S1) No mark outlives an interrupted in-place rebuild.** Set up an `Open` upload's
    committed part that loses one fragment from a server that is still up, so reconstruction
    rebuilds it in place (mirror `a_fragment_lost_from_a_live_server_is_rebuilt_in_place`,
    `staged_repair.rs:2383`). The move stops after the write lands and before the adoption
    commits. One case each:
    - (a) a production Complete publishing the part lands between the write and the adoption
      (the hook of `a_session_fenced_between_the_write_and_the_adoption_strands_nothing`,
      `staged_repair.rs:943`);
    - (b) a production Abort in the same place;
    - (c) the adoption commit fails, through a store fault in the test's store wrapper;
    - (d) the step stops at the adoption, dropped while held there, as
      `move_destination_marks.rs`'s `Interrupt::Crash` does (`:2183-2193`);
    - (e) a stale mark is planted on the in-place position first, then (c) runs: one run with a
      legacy mark, one with another move's structured mark.

    In every case:
    - **before any drain runs**, the in-place position holds no `orphan:` key. Read it inside
      the `when_a_write_is_stored` hook, which is synchronous, through the test's store wrapper
      (as `staged_repair.rs:947-953` applies the fence there). The move's batch has committed and
      the write has landed,
      and in (a) and (b) the hook has not yet committed the Complete or Abort. In (e) this means
      the planted stale mark is already gone. This is the observation (b)'s red rests on (see
      Falsifiability);
    - the rebuilt fragment is on its server;
    - **no position of the chunk's placement holds this move's pre-mark or the planted stale
      mark**. In (a), (c), (d) and (e) no position holds any mark. In (b) the only marks are
      the ones Abort's teardown drain writes, naming its own obligation;
    - a step whose adoption lost does not report `Changed` (a store fault returns its error);
    - within the next steps the repair obligation drains, and no position of the placement
      gains any mark other than (b)'s teardown marks.
  - **(S2) The live gap, end to end.**
    1. Start from S1(a), and separately from S1(c) followed by a production Complete that
       publishes the part.
    2. Run reconstruction steps until the records drain has retired the part's `part:`/`psum:`
       records.
    3. Advance the clock past twice the grace window.
    4. Supersede the object with a production Complete.
    5. Run GC-only steps with the clock inside the supersede's grace: **no fragment of the
       superseded generation is reclaimed**.
    6. Run reconstruction steps, so the drain marks the superseded generation, then GC. Each
       fragment goes no earlier than the grace of its drain mark.

    Also run it with two in-place rebuilds of one chunk whose adoptions were lost one after the
    other (the #1083 iteration-9 probe).
  - **(S3) A mixed move.** A chunk missing two fragments: one is rebuilt in place, one is moved
    to a new server, and the adoption is lost. The new position holds the move's pre-mark, and GC
    reclaims what landed there after grace, as on the base. The in-place position holds no mark.
  - **(S4) What must not change.**
    - (a) A move to a new position still pre-marks it before the write, and its adoption
      consumes the mark.
    - (b) **A Complete landing before the batch of an all-in-place move** makes the batch lose,
      and nothing is written. The batch still commits the move's pins before any write, even
      when it marks nothing.
    - (c) A mark at the in-place position that changes after the move read it makes the batch
      lose, and nothing is written.
    - (d) An in-place write still carries the deadline `stamp + W_write`, fixed at the batch's
      own stamp (`staged_repair.rs:2383`'s `arrivals()` assertion).
    - The existing `staged_repair.rs` legs for new destinations, fences, GC racing the adoption
      and deadlines stay green **with their assertions unchanged**.
- Repo + branch target: getwyrd/wyrd @ main
- Scope: the staged re-place keeps, for a fragment rebuilt in place, the rule the committed
  movers keep:
  - whatever mark the position held goes before any write, conditional on that mark's exact
    bytes and on the batch's existing pins (session, part record, drain key);
  - no mark is written there, so the adoption has none to consume;
  - positions the move newly takes or vacates keep today's rule;
  - the move's batch still commits before any write and anchors the write deadline.

  Docs currency (`AGENTS.md:169-172`):
  - the module doc's sequence and its "no outcome strands a fragment" list (`staged.rs:12-46`);
  - `repair`'s doc and comments (`:454-466`, `:509-513`, `:585-595`);
  - `staged_repair.rs:2380-2382`'s doc comment ("the pre-mark goes on the fragment's own
    position"), with its assertions unchanged;
  - `docs/design/architecture/06-runtime-view.md:40`, which states the in-place rule for
    committed repair: one clause saying a staged part's re-place keeps it too.

  Out of scope:
  - **#1100** (an unreference stamped before the in-place batch and committed after it). Do
    states in `build-notes.md` whether it can reach the staged path. If it can, carry
    `deferred: #1100` as `premark.rs:51-58` does.
  - **#825** (settling aborted pre-marks).
  - **#1083's cleanup, marker and gate** (child-2).
  - **Any edit to proposal 0016** (the human's amendment); unlink and supersede routing (#1085);
    `Cargo.lock` and `deny*.toml`.

## 2. Disposition claimed               ← sign-off confirms or overrides
- Outcome: fix
- Confidence: medium
- Recommendation: (set by Do)

## 3. Correctness (Check — chain)
- C1 Spec: none — brief.md
- C2 Reproduction (red pre-fix): none — (no gate configured)
- C3 Change: none — patch.diff
- C4 Wyrd gate: cargo xtask ci (fmt/clippy/build/test/deny/conformance): pass — xtask ci: all checks passed
- C4 per-fix red->green: this patch's test red pre-fix, green post-fix: pass — run-verify.sh: PASS — red without the fix, green with it (15 test(s) ran red).
- C4 diff coverage: changed lines executed by the patch's tests: pass — diff coverage 100.0% — 12 of 12 instrumentable changed lines executed (floor 80%); 12 of 82 changed lines were instrumen
- C5 surviving mutants on the bundle diff (cargo mutants --in-diff): pass — 4 mutants tested in 2m: 3 caught, 1 unviable

## 4. Conformance (Check — stack)
- T1 Structure: none — (no gate configured)
- T2 Shape: none — (no gate configured)
- T3 Runtime: none — (no gate configured)
- T4 batched multi-pass rubric review (3x codex, union, triaged): pass — review-branch: 0 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_1175/review-
- T4 contribution artifacts complete (user-impact opener + tracker id in both): deferred — pr-description.md not drafted yet — the substantive T4 audit of the contribution artifacts runs at publish
- T4 tikv feature compiles (crate + server selection arms): pass —     Finished `dev` profile [unoptimized + debuginfo] target(s) in 13.73s
- T5 Judgment: none — reviewer + human sign-off
- T5 judgment: → see §5.

## 5. Advisory review (artifact-only, decorrelated)
Reviewer ran without build-notes.md. Summary:

Review #1175: prevent interrupted staged in-place rebuilds from leaving orphan marks that let GC reclaim published fragments inside a later reader's grace.

| Item | Verdict | Basis |
|------|---------|-------|
| C1 Spec | PASS | The C-1 violation has an executable discriminator and explicit fence, fault, crash, stale-mark, mixed-move and deadline controls; the scope excludes the separately tracked late-unreference race (`brief.md:59`, `brief.md:185`). |
| C2 Reproduction (red pre-fix) | PASS | With only the production fix stashed, the new suite compiled and produced 10 failures, including premature GC after supersede; five controls stayed green (`reviewer-red.log:213`, `reviewer-red.log:245`). |
| C3 Change | PASS | A named position cannot retain this move's reclamation evidence, while exact-value, session, part and drain-key pins still protect the pre-write commit and new destinations retain adoption protection (`crates/custodian/src/reconstruction/staged.rs:565`, `crates/custodian/src/reconstruction/staged.rs:666`). |
| C4 Verification (red→green) | PASS | Restoring the patch passed all 15 new tests and all 30 existing staged-repair tests; frozen full CI and coverage also passed, subject to the independent full-CI caveats below (`reviewer-green.log:22`, `reviewer-green.log:58`, `gate-logs/C4-ci.log:5424`, `gate-logs/C4-diff-cov.log:277`). |
| C5 Causal adequacy | PASS | The dangerous mark is prevented at its writer and stale evidence is conditionally removed; end-to-end GC tests distinguish that cause from a symptom guard, and swapped fragment indices retain their marks (`crates/custodian/tests/staged_in_place_marks.rs:1170`, `crates/custodian/tests/staged_in_place_marks.rs:1297`, `crates/custodian/src/reconstruction/staged.rs:211`). |
| T1 Structure | PASS | The fix stays within the staged mover's existing trait and batch boundaries and matches the committed mover's established invariant, without a new dependency or public seam (`crates/custodian/src/reconstruction/staged.rs:560`, `crates/custodian/src/premark.rs:478`). |
| T2 Shape | PASS | The fragment-index comparison is explicit, existing assertions retain their strength, and the living architecture explains the staged rule; fixture size supports the requested lifecycle cases (`crates/custodian/src/reconstruction/staged.rs:210`, `crates/custodian/tests/staged_repair.rs:2404`, `docs/design/architecture/06-runtime-view.md:40`). |
| T3 Runtime | PASS | The pre-write batch remains mandatory even when it writes no marks, deadlines remain anchored to its context-clock stamp, and no new task, scan or clock source enters production (`crates/custodian/src/reconstruction/staged.rs:558`, `crates/custodian/src/reconstruction/staged.rs:579`, `crates/custodian/src/reconstruction/staged.rs:610`). |
| T4 Contribution | N/A | Publication artifacts are intentionally absent at Check; their substantive contribution audit must run at publish, as the frozen deferred row states (`gate-logs/T4-contribution.log:10`). |
| T5 Judgment | NEEDS-HUMAN | Confirm the affected-path prior-art disposition against full merged and closed/rejected work — the brief records that search, but this target contains one synthetic commit and no remotes, so it cannot independently establish that disposition (`brief.md:244`, `reviewer-history.log:1`). |
| Validation — fitness-to-purpose | NEEDS-HUMAN | Decide whether the demonstrated reader-grace protection is sufficient to accept this #1083 prerequisite, including reliance on frozen full-CI evidence for the snapshot limitation below; deployment fitness remains a human decision (`brief.md:54`, `crates/custodian/tests/staged_in_place_marks.rs:1166`, `AGENTS.md:79`). |

No builder-fixable defect was found. The implementation removes the cause, the regression reproduces the actual premature reclamation, and the added Tier-0 campaign reaches the formerly missing in-place branch. The prior-art disposition and fitness decision above remain advisory human items.

The independent red leg used `git stash push -- crates/custodian/src/reconstruction/staged.rs`, retaining the new test, then `cargo test --offline --locked -p wyrd-custodian --test staged_in_place_marks`. After `git stash pop`, the same command with `--test staged_repair` added passed both suites. Builds used a cache inside this review sandbox. All five affected source blobs match the supplied patch (`reviewer-target-integrity.log:1`); source citations refer to the supplied `$PDCA_TARGET`, not another checkout.

The earlier implementation concerns are addressed:

- The swapped-server case observes both new positions' pre-marks when the writes land, preserves them after failed adoption, and verifies eventual GC (`crates/custodian/tests/staged_in_place_marks.rs:1297`).
- The simulation uses the simulated-TiKV adapter and simulated wall clock, varies stale marks and a concurrent production Complete, includes adoption failure, and follows publication through supersede and GC. Its coverage assertions require all four fence timings and an observed write whose adoption lost (`crates/dst/tests/custodian.rs:5894`, `crates/dst/tests/custodian.rs:5913`). Both new properties passed in the independent CI run, whose custodian simulation suite finished with 58 passed and one ignored under the gate's 50-seed configuration (`reviewer-ci.log:3193`, `reviewer-ci.log:3216`, `reviewer-ci.log:3221`, `xtask/src/main.rs:1816`).
- The in-place assertion message now describes the no-mark rule without weakening the assertion (`crates/custodian/tests/staged_repair.rs:2404`). The tracked #1100 and #825 deferrals remain settled; no finding is raised against them (`crates/custodian/src/reconstruction/staged.rs:572`, `crates/custodian/src/reconstruction/staged.rs:584`).

The independent `cargo xtask ci` run was **not wholly green**: it exited 1 for two reasons, neither grounded as a defect in this patch (`reviewer-ci.log:3301`).

- The unchanged gateway logging test `a_bodyless_response_is_recorded_complete_not_aborted` failed with an empty capture (`reviewer-ci.log:2618`). Running that same test executable alone passed, then running its entire 97-test suite also passed (`reviewer-gateway-recheck.log:3`, `reviewer-gateway-suite-recheck.log:101`). This is evidence of an intermittent failure, not proof of its root cause. The gateway crate does not depend on custodian, and its source is untouched.
- Advisory checking could not start because this synthetic target has no `.github/advisory-db` gitlink (`reviewer-ci.log:3303`; the independent `git ls-files -s -- .github/advisory-db` query returned no entry). This is a target-state limitation. The frozen original-worktree log shows the pinned advisory checks ran and passed (`gate-logs/C4-ci.log:4718`, `gate-logs/C4-ci.log:4739`, `gate-logs/C4-ci.log:4758`); the local run does not independently reproduce them.

The local run did execute typos, docs lint, the actual 100-page render and link audit, formatting, workspace Clippy/build, conformance, statics and the DST suite. The workspace test command stopped at the gateway failure, so this report does not call the rest of that local workspace test sweep complete. Separately, both feature-enabled TiKV Clippy commands from `host-tikv` passed locally (`reviewer-tikv.log:102`, `reviewer-tikv.log:201`). Thus the brief's named tool dependencies were exercised, with no tool alias, shim, or substitute offered as evidence (`brief.md:201`, `reviewer-ci.log:1`, `gate-logs/host-tikv.log:2`).

The remaining frozen evidence supports these narrower conclusions:

- `C4-diff-cov` reports all 12 instrumentable changed production lines executed; 70 other changed lines are unscored. This is line coverage, not exhaustive interleaving proof (`gate-logs/C4-diff-cov.log:265`, `gate-logs/C4-diff-cov.log:277`). The instance-scoped wrapper was adjudicated from its captured log.
- The three-pass batch review reports no findings (`gate-logs/T4-batch-review.log:10`). This independent review also examined the patch; it does not treat the batch result as a substitute for that examination.
- The mutation row is pending for the settled round, not a successful mutation audit. No mutation result is claimed from the withheld builder notes (`check-gates.json:66`).
- The deferred contribution audit is N/A now and remains due at publish (`gate-logs/T4-contribution.log:10`).

A Tier-1 disk-fault follow-up and observation of the Tier-2 kill/reconstruct campaign are warranted for this custodian durability change; the standing rubric makes those complementary, non-gating checks (`AGENTS.md:78`, `AGENTS.md:81`).

<!-- pdca:leaf-complete -->

### Advisory — adversary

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

### Advisory — code-review

- No introduced correctness bugs found. The same-index check, guarded mark deletion, and adoption handling preserve the existing batch pins and write deadline (`crates/custodian/src/reconstruction/staged.rs:210`, `crates/custodian/src/reconstruction/staged.rs:565`, `crates/custodian/src/reconstruction/staged.rs:660`). The swapped-position regression and seeded race assertions exercise the important distinctions (`crates/custodian/tests/staged_in_place_marks.rs:1298`, `crates/dst/tests/custodian.rs:5913`).
- No actionable reuse, simplification, or efficiency findings. The small conditional follows the committed mover's existing pattern (`crates/custodian/src/reconstruction/staged.rs:569`, `crates/custodian/src/premark.rs:478`).

Validation used the frozen gate evidence: all 15 new integration tests pass; reverting production yields 10 assertion failures and five passing controls; both new seeded simulation tests pass. No tests were rerun and no target files were modified. The documented #1100 and #825 deferrals were not re-raised.

<!-- pdca:leaf-complete -->

### Advisory — security-review

Assets: bulk fragments, metadata (part placements and orphan ledger), coordination/fencing state. Boundaries: custodian (L4), zonal metadata/coordination (L4/L5), and D servers (§14.1–§14.2).

No security findings. This diff strengthens the premature-GC defence; no weakened defence or threat-model drift was identified.

- `crates/custodian/src/reconstruction/staged.rs:560`: clearing an in-place mark retains the exact-value mark precondition, session/part pins and destination drain guard. The batch still commits before any write, including when it has no mutations. The same clock anchors the write gate and deadline at `:606`. This preserves **§14.5 Premature GC**, **Clock skew**, and **Torn write / half-commit** protections.
- `crates/custodian/src/reconstruction/staged.rs:660`: only the position already named for that fragment skips pre-mark consumption; new positions retain their exact-mark adoption check at `:666`. Unreadable or reclaiming destination marks remain inadmissible at `:469`. No new unchecked input, disclosure, dependency, or privilege surface is introduced (**§14.2 D servers / custodian; §14.5 Premature GC**).
- `crates/custodian/tests/staged_in_place_marks.rs:1170` asserts survival through supersede and reader grace; `:1298` covers swapped destinations and `:1447` covers a changed mark. `crates/dst/tests/custodian.rs:5894` adds seeded stale-mark/fencing coverage, with explicit interleaving-reachability assertions at `:5913` and GC survival assertions at `:5827` and `:5870` (**§14.6 old-version reader protection; §14.7 Premature GC**). Existing staged-repair assertions remain intact.

Read-only review; no builds or tests run. Frozen evidence records all 15 new integration tests and both new DST campaign tests passing (`gate-logs/C4-ci.log`); the pre-fix comparison records 10 failures and 5 passing controls (`gate-logs/C4-verify.log`).
<!-- pdca:leaf-complete -->

## 6. NEEDS-HUMAN — items the human must clear before sign-off
- [x] T5 Judgment — Confirm the affected-path prior-art disposition against full merged and closed/rejected work — the brief records that search, but this target contains one synthetic commit and no remotes, so it cannot independently establish that disposition (`brief.md:244`, `reviewer-history.log:1`).
- [x] Validation — fitness-to-purpose — Decide whether the demonstrated reader-grace protection is sufficient to accept this #1083 prerequisite, including reliance on frozen full-CI evidence for the snapshot limitation below; deployment fitness remains a human decision (`brief.md:54`, `crates/custodian/tests/staged_in_place_marks.rs:1166`, `AGENTS.md:79`).
- [x] settled round INTERRUPTED before its re-review and SUMMARY finished — `pdca run <id>` completes it
- [x] **The Abort test's promised base-red is masked by its own drain.** `brief.md:120` says “S1 is red in every case,” but S1(b) uses production Abort (`brief.md:74`), runs retirement in the same reconstruction step (`brief.md:51-55`), and permits only teardown marks afterward (`brief.md:83-88`). On the target, `crates/core/src/multipart/abort.rs:321-327` installs the teardown obligation; `crates/custodian/src/reconciliation.rs:188-199` runs retirement after reconstruction, including a lost adoption. The drain classifies the existing `replace:` pre-mark as another event (`crates/custodian/src/retirement/marks.rs:300-310`), queues its replacement (`:459-461`), and commits the obligation's fresh mark (`crates/custodian/src/retirement.rs:839-848`). Consequently, the specified final-state assertions can pass on the unfixed base: teardown erases the evidence under test. Either classify S1(b) as a base-green compatibility control, or require an additional observation after the write/adoption loss but before retirement overwrites the mark. Also qualify “Nothing removes it later” (`brief.md:27-30`) for the Abort/reaper outcomes listed at `brief.md:22-23`; the persistent-mark failure remains supported for the publication/fault/crash paths.

## 7. Proven / not proven
- Proven by which oracle: gates overall = pass (stub oracles).
- Unproven / needs manual run: anything flagged in §6.

## 8. Ready-to-ship attachments
- patch.diff
- tracker-comment.md     (ALWAYS, every tracker item)
- build-notes.md         (builder rationale — for the human, not the reviewer)

## 9. Check sign-off                     ← human completes Check here
- Disposition confirmed / overridden:
- Outcome: merged-wider
- Iteration delta (if iterating):
- By / date: Eduard Ralph / 2026-12-08

## 10. Act candidates (hints for the next Act review)
- Plan advisory: 1 finding(s); brief revised: yes (plan-advisory-*.md)
- (empty is the common case)
