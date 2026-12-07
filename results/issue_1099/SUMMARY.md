# Result — issue 1099 / multipart-tombstone-expiry

## 1. Spec (from brief.md)              ← Check verifies against THIS
- Defect: a `Completed` multipart session never leaves the store, and the window that should
  end it is measured from the wrong instant.
  - **No expiry.** The deployed loop hands the retirement leg `Tombstone::Retain`
    (`crates/custodian/src/reaper.rs:304-317`, passed at
    `crates/server/src/custodian.rs:628`). So every `Completed` session keeps its record and its
    admission slot forever (`crates/custodian/src/retirement/sessions.rs:924`). Admission counts
    tombstones (`0016:965-969`), so completed uploads alone eventually fill `MAX_SESSIONS`.
  - **The input cannot judge a session.** `Tombstone` is one value for the whole pass
    ("the window has passed for every `Completed` session this pass reads",
    `crates/custodian/src/retirement.rs:386-400`). It reads no session's stamp and no clock
    identity, so it cannot hold a foreign-clocked session while expiring a local one.
  - **The stamp is taken too early.** The caller supplies `completed_at_millis` before Complete
    fences and writes segments (`crates/core/src/multipart/complete.rs:1465-1475`, `:1516`,
    `:1522`), and it is persisted unchanged (`:1834`). A slow Complete therefore publishes a
    tombstone with part or all of its window already gone. An identical retry straight after
    gets `NoSuchUpload` instead of `AlreadyCompleted` (round-2 reviewer probe).
- Success criterion: a NEW test file `crates/server/tests/multipart_reaper_tombstone.rs`.
  Every leg asserts on durable store state.
  **(G) Tombstone expiry, through the one-shot** (`wyrd custodian --data-dir <dir>
  --reap-abandoned-uploads`, as a bounded subprocess):
  - A local-clock `Completed` session whose `completed_at_millis` is older than `W_tombstone`,
    with no session `retire:` obligation and an empty `sidx:` range, has its record deleted and
    `mpuctl.count` lowered by exactly one.
  - A `Completed` session inside `W_tombstone` keeps its record. Read it back and assert
    `wyrd_core::multipart::complete_answer` gives `AlreadyCompleted` for its recorded
    fingerprint (`crates/core/src/multipart.rs:5623-5640`).
  - A `Completed` session past the window that still owns `sidx:` residue has that residue
    walked first: each named position orphan-marked, and the entries deleted. Only then is its
    record deleted, with the count lowered by exactly one. Run the one-shot until it
    converges.

  **(E) The clock guard on `Completed` gates the judgment, not the teardown.** 0016 makes this
  normative (`0016:1891-1909`, X-row `:2277`).
  - A foreign-clocked `Completed` session far past `W_tombstone` keeps its `mpu:` record (byte
    for byte) and its admission slot (`mpuctl.count` unchanged), and is **held and named** on
    every one-shot: one output line carries `reaper-session-held`, the `foreign-clock` reason
    and `mpu:<id>` together. Its only exit is #1019's operator expiry.
  - **Its residue still drains.** Seed that session with **both** kinds of residue: owned
    `sidx:<id>:` entries and a session `retire:` obligation. Run the one-shot until it
    converges. Each named position is orphan-marked, the `sidx:` entries are deleted and the
    obligation is gone, while the record and the count stay as above. A reaper that skips the
    whole foreign session passes the first bullet and fails this one.

  **(L) The deployed loop expires tombstones.** Drive the deployed run loop in-process, as
  `crates/server/tests/custodian_gc.rs` does (`drive_deployed_loop` `:458-470`,
  `drive_deployed_loop_operator` `:491-517` and the fleet helpers they use, **copied** into the
  new file). A `Completed` session past `W_tombstone` with
  nothing owed is deleted, and the count drops by one. With the deployed input swapped back to
  `Retain`, this leg MUST go red. Round 3 found that swap passed every test.
- Repo + branch target: getwyrd/wyrd @ main
- Scope: 
  - the `W_tombstone` judgment, per session and on the reaper context's clock, replacing
    `Retain` as the deployed tombstone input;
  - the knob `W_tombstone`: **2 minutes**, decided at the round-1 sign-off, kept below `W_open`.
    Its doc says when the window starts and gives the throughput ceiling, corrected for the
    loop interval and the drain before the delete;
  - the publication stamp taken as decided above;
  - the store binding;
  - a foreign-clocked or ahead-stamped `Completed` session held and named;
  - the matching text in `05`, `06` and `08` of `docs/design/architecture/`.

  **Out of scope:**
  - the `Completing` arms, `G_orphan` and the calibration (#1098);
  - the operator expiry verb and the foreign-clock alarm (#1019);
  - #1016's deployed shapes, beyond the two narrow exceptions;
  - #670's S3 verb;
  - the `orphan:` mark guard (#1061/#1062) and X56, two drainers (#660);
  - ADRs, specs, and any edit to 0016.

## 2. Disposition claimed               ← sign-off confirms or overrides
- Outcome: likely-fix
- Confidence: medium
- Recommendation: (set by Do)

## 3. Correctness (Check — chain)
- C1 Spec: none — brief.md
- C2 Reproduction (red pre-fix): none — (no gate configured)
- C3 Change: none — patch.diff
- C4 Wyrd gate: cargo xtask ci (fmt/clippy/build/test/deny/conformance): pass — xtask ci: all checks passed
- C4 per-fix red->green: this patch's test red pre-fix, green post-fix: pass — run-verify.sh: PASS — red without the fix, green with it (6 test(s) ran red).
- C4 diff coverage: changed lines executed by the patch's tests: pass — diff coverage 98.3% — 174 of 177 instrumentable changed lines executed (floor 80%); 177 of 645 changed lines were instru
- C5 surviving mutants on the bundle diff (cargo mutants --in-diff): fail — 40 mutants tested in 5m: 1 missed, 29 caught, 10 unviable

## 4. Conformance (Check — stack)
- T1 Structure: none — (no gate configured)
- T2 Shape: none — (no gate configured)
- T3 Runtime: none — (no gate configured)
- T4 batched multi-pass rubric review (3x codex, union, triaged): pass — review-branch: 0 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_1099/review-
- T4 contribution artifacts complete (user-impact opener + tracker id in both): deferred — pr-description.md not drafted yet — the substantive T4 audit of the contribution artifacts runs at publish
- T4 tikv feature compiles (crate + server selection arms): pass —     Finished `dev` profile [unoptimized + debuginfo] target(s) in 13.65s
- T5 Judgment: none — reviewer + human sign-off
- T5 judgment: → see §5.

## 5. Advisory review (artifact-only, decorrelated)
Reviewer ran without build-notes.md. Summary:

Review #1099 — completed multipart uploads must expire after their publication-based retry window without abandoning residue or judging foreign clocks; independent checks pass, with scope and deployment-fitness decisions remaining.

| Item | Verdict | Basis |
|------|---------|-------|
| C1 Spec | PASS | Expiry, retry retention, foreign-clock teardown and publication timing have falsifiable acceptance criteria, including the explicitly accepted flip-latency cost (brief.md:24; brief.md:167; crates/custodian/src/retirement.rs:456). |
| C2 Reproduction (red pre-fix) | PASS | The new test file compiles against the base: five expected assertion failures reproduce missing expiry/foreign holds, while the retention guard passes (reviewer-red.log:419; crates/server/tests/multipart_reaper_tombstone.rs:446). |
| C3 Change | NEEDS-HUMAN | Approve the operator-expiry test scope extension — adapting its fixtures and hold assertions preserves existing behavior under the new default, but exceeds the brief's explicit server-file boundary (brief.md:154; crates/server/tests/multipart_operator_expire.rs:539; crates/server/tests/multipart_operator_expire.rs:973). |
| C4 Verification (red→green) | PASS | Restoring the patch makes all six discriminator tests pass; independent publication, operator-expiry, clock-boundary and 50-seed crash/race checks also pass (reviewer-green.log:30; reviewer-publication.log:96; reviewer-reaper-unit.log:83; reviewer-dst-50.log:9). |
| C5 Causal adequacy | PASS | Reading the stamp after segment durability removes premature aging, and expiry judges each session's clock; the frozen gate's sole survivor is caught by the supplied operator test (crates/core/src/staged_publication.rs:509; crates/custodian/src/retirement.rs:470; reviewer-mutant-final.log:3). |
| T1 Structure | PASS | Segment verification and publication remain bound to one store; clock ownership stays explicit through the existing context and caller seams (crates/core/src/staged_publication.rs:495; crates/core/src/multipart/complete.rs:1527; crates/custodian/src/retirement.rs:456). |
| T2 Shape | PASS | Existing Retain/Elapsed meanings remain compatible, and formatting, spelling, documentation lint and rendering pass; the living architecture describes the changed API and expiry behavior (crates/custodian/src/retirement.rs:465; docs/design/architecture/05-building-block-view.md:254; reviewer-docs-render.log:3). |
| T3 Runtime | PASS | No await intervenes between the final stamp and flip send; batch budgets and bounded publication retries remain enforced, and the response reuses the actual stamped construction (crates/core/src/staged_publication.rs:509; crates/core/src/staged_publication.rs:1068; crates/core/src/multipart/complete.rs:1641; crates/core/src/multipart/complete.rs:1745). |
| T4 Contribution | N/A | Commit/PR artifacts are intentionally absent at Check; their substantive audit is required at publish, so this deferred gate is neither a failure nor a human blocker (gate-logs/T4-contribution.log:10); prior-art and other contribution evidence are assessed below. |
| T5 Judgment | PASS | Durable assertions distinguish retained records, every residue position and exact slot release; crash coverage checks both landed and unlanded deletion without continuing I/O after the crash (crates/server/tests/multipart_reaper_tombstone.rs:663; crates/dst/tests/custodian.rs:9236; crates/dst/tests/custodian.rs:9314). |
| Validation — fitness-to-purpose | NEEDS-HUMAN | Confirm suitability for the target deployment's commit latency and admission load — the accepted stamp-based window loses flip latency, and retained uploads consume the limited admission budget; protocol tests do not establish workload suitability (crates/custodian/src/reaper.rs:225; crates/custodian/src/reaper.rs:240). |

No builder-fixable implementation defect was established. The carry-forward redundant post-send `FlipPlan::flip` construction is gone: completion bytes and the response are retained from the construction used for the actual send, while preflight checks remain (crates/core/src/multipart/complete.rs:1609; crates/core/src/multipart/complete.rs:1641). The C5 symptom-guard trigger does not apply: late stamping removes the premature-read cause; clock guards enforce the specified ownership boundary rather than probe an optional capability.

All repository source citations resolve inside `$PDCA_TARGET`, the supplied disposable copy. Its base compiled successfully, and all 22 patched files matched `patch.diff`'s post-image hashes after restoration. The review left the supplied source unchanged and no stash pending. Brief and evidence-log citations resolve in the review directory.

Independent verification established the following:

- **Red→green:** stashed tracked changes while retaining the added discriminator, then ran `cargo test --offline --locked -p wyrd-server --test multipart_reaper_tombstone`. The base failed five assertions, not compilation. After `git stash pop`, the same six tests and all nine `multipart_operator_expire` tests passed (reviewer-red.log:412; reviewer-green.log:18; reviewer-green.log:30).
- **Publication and clocks:** all 88 `multipart_complete`, 10 `multipart_complete_value_ceiling`, 21 `segmented_publication`, and 43 reaper unit tests passed. This includes the slow-segment, delayed-successful-flip and unknown-outcome stamp regressions (reviewer-publication.log:96; reviewer-publication.log:112; reviewer-publication.log:139; reviewer-stamps.log:95; reviewer-reaper-unit.log:83).
- **Crash/race fidelity:** `RUSTFLAGS='--cfg madsim' MADSIM_TEST_NUM=50 cargo test --offline --locked -p wyrd-dst --test custodian reaper_tombstone_` passed all three new campaign rows (reviewer-dst-50.log:4). These exercise the production Complete/reaper paths and both sides of terminal deletion, rather than a count-only success criterion.
- **External tools:** `typos`, `cargo fmt --all -- --check`, documentation lint and `render_site.py --check` all exited zero. Rendering produced 100 pages and passed its link audit (reviewer-docs-lint.log:1; reviewer-docs-render.log:2). Both dependencies named in brief.md:158 were exercised.
- **Reported survivor:** the frozen C5 gate reports one missed mutant, 29 caught and 10 unviable (gate-logs/C5-mutants.log:13). Independently running that exact guard mutation with the server operator-expiry test included gave a green nine-test baseline and three assertion failures under mutation, including the assertion that the authorized session is no longer named held (reviewer-mutant-final.log:2; crates/server/tests/multipart_operator_expire.rs:588). The frozen row remains a recorded failed run, but its survivor does not demonstrate a test gap in this supplied patch.

The remaining gate assessments rely on their frozen output, not on rerunning the instance-scoped wrappers. C4-ci records the full workspace checks passing, including deny, conformance and simulation (gate-logs/C4-ci.log:4655; gate-logs/C4-ci.log:5319). Diff coverage records 174/177 instrumentable changed lines executed, with 468 changed lines unscored; it does not establish coverage of every changed line (gate-logs/C4-diff-cov.log:1921; gate-logs/C4-diff-cov.log:1937). The TiKV gate records successful feature compilation, not a live-service test (gate-logs/host-tikv.log:2; gate-logs/host-tikv.log:210). The batched review records three clean passes (gate-logs/T4-batch-review.log:10). No required log was missing. Existing Tier-1 disk-fault and Tier-2 kill/reconstruct campaigns are appropriate durability follow-up; this review claims the simulation and redb evidence above.

Prior-art checking **PASS**: queried merged `main` history separately for all 22 affected paths, then checked exact changed-file sets for all 26 closed/unmerged search candidates; every response fit one page (reviewer-prior-art.json:1; reviewer-prior-art.json:1153). The overlapping rejected work was [PR #647, closed because it needed splitting](https://github.com/getwyrd/wyrd/pull/647#issuecomment-5137104571), and [PR #336, withdrawn as a duplicate of ADR-0035](https://github.com/getwyrd/wyrd/pull/336#issuecomment-4826535816). Neither rejected this tombstone behavior. The merged path history contains the prerequisite terminal delete, reaper and operator expiry, with no prior implementation of this window found.

The scope decision concerns tests, not an operator-verb implementation change. The new foreign hold changes one-shot outcomes, and a wall-clock fixture stamped at epoch 1000 is now legitimately expired; the adjusted expectations preserve those tests' original intent. Their assertions also catch the reported mutant. Record an explicit exception to brief.md:154 rather than discard that coverage. Fitness sign-off should assess the already documented latency/load trade-off, without reopening the chosen two-minute protocol window.

<!-- pdca:leaf-complete -->

### Advisory — adversary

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

### Advisory — code-review

No findings on either advisory lens: no introduced correctness bugs or actionable reuse, simplification, or efficiency issues identified in this diff.

Reviewed the patch against the read-only target source and frozen gate evidence, including publication-stamp recovery, tombstone boundaries and clock guards, residue draining, deployed-loop expiry, and seeded DST crash coverage. Tests were not rerun.

<!-- pdca:leaf-complete -->

### Advisory — security-review

Assets: metadata/namespace, commit integrity, fragment durability and admission capacity; boundaries: zonal metadata/coordination, the fenced custodian and operator maintenance plane (§14.1–14.2).

No security findings in this diff. It changes security-relevant lifecycle handling, but no weakening of the target threat model's defences was identified.

- Tombstone expiry checks clock identity before reading the stamp, retains implausibly future-stamped records, and uses a strict expiry comparison (`crates/custodian/src/retirement.rs:470`). Terminal deletion still waits for residue and obligations to drain and atomically conditions the session deletion and admission decrement on their prior records (`crates/custodian/src/retirement/sessions.rs:371`, `crates/custodian/src/retirement/sessions.rs:938`). These preserve §14.5 Clock skew, Premature GC and Write-path DoS mitigations.
- Publication keeps segment verification and the final commit on one store, reads the timestamp after segment verification, and rechecks fencing and batch limits before sending the flip (`crates/core/src/staged_publication.rs:495`, `crates/core/src/staged_publication.rs:654`). No atomicity defence is removed (§14.5 Torn write / half-commit observable).
- The added tests assert retention across clock boundaries, preservation during the retry window, and atomic recovery after terminal-delete crashes (`crates/custodian/src/reaper/tests.rs:2501`, `crates/dst/tests/custodian.rs:8995`, `crates/dst/tests/custodian.rs:9314`). Foreign-session residue draining is also asserted (`crates/server/tests/multipart_reaper_tombstone.rs:613`). No missing abuse-case test was identified for the changed defences (§14.6–14.7).

Read-only review of the patch, target sources, SECURITY.md, threat model and relevant ADRs. Frozen C4-ci evidence records the cited tests passing; C4-verify records six tests green with the fix and five failing with production changes reverted. No builds or tests were run for this review.

<!-- pdca:leaf-complete -->

## 6. NEEDS-HUMAN — items the human must clear before sign-off
- [x] C3 Change — Approve the operator-expiry test scope extension — adapting its fixtures and hold assertions preserves existing behavior under the new default, but exceeds the brief's explicit server-file boundary (brief.md:154; crates/server/tests/multipart_operator_expire.rs:539; crates/server/tests/multipart_operator_expire.rs:973).
- [x] Validation — fitness-to-purpose — Confirm suitability for the target deployment's commit latency and admission load — the accepted stamp-based window loses flip latency, and retained uploads consume the limited admission budget; protocol tests do not establish workload suitability (crates/custodian/src/reaper.rs:225; crates/custodian/src/reaper.rs:240).
- [x] **Scope: an edit outside the files the brief allows, and it changes #1019's operator flow.** The brief says "Nothing else in `crates/server/*`. If more is needed, raise a §6 item." The diff edits `crates/server/tests/multipart_operator_expire.rs` anyway:
- [x] settled round INTERRUPTED before its re-review and SUMMARY finished — `pdca run <id>` completes it
- [x] **The accepted commit-latency cost rests on an unsupported bound.** `brief.md:120-125` says the flip's latency consumes the retry window but is bounded to 5 seconds by the transaction envelope. The target's `crates/traits/src/lib.rs:1326-1345` describes inherited backend limits and termination, not a universal five-second call deadline. TiKV's default operation deadline is **50 seconds** and is configurable (`crates/metadata-tikv/src/lib.rs:168-181`); its commit awaits that deadline (`:1359-1365`). redb explicitly adds no timeout (`crates/metadata-redb/src/lib.rs:23-34`). Sampling immediately before send therefore does not establish the stated maximum loss from the 120-second window. Revise the accepted cost and delayed-success criterion (`brief.md:131-132`) to cover the actual send-to-publication delay, or declare the enforced latency guarantee this reasoning requires. The delayed-flip test should assert the agreed retry behavior, not only where the stamp was sampled.
- [x] **E can pass while the clock guard strands teardown work.** `brief.md:45-48` requires retaining and naming a foreign-clocked tombstone; G's residue case (`:40-43`) does not require foreign-clock residue. An implementation that logs and skips the entire foreign session satisfies those observations. Yet the cited plan of record explicitly requires foreign `Completed` sessions to continue draining both `sidx:` and `retire:` (`docs/design/proposals/draft/0016-multipart-commit-protocol.md:2277`, also `:2200-2215`). Add a foreign-clocked tombstone with both kinds of residue to the acceptance criteria: marks and drains must progress while its session record and admission slot remain. Require a whole-session-skip negation to fail that evidence.
- [x] **The server scope excludes a required wiring change.** On the brief's own assumed base, `brief.md:17-18` identifies the deployed `Tombstone::Retain` input in `crates/server/src/custodian.rs`; `:54-55`, `:154` and `:167-168` require replacing that input and proving the deployed behavior changes. But `:102-105` permits changing **ONLY the stale comment** in that file and excludes everything else. This is a substantive scope contradiction even after the prerequisites land. Explicitly authorize the necessary deployed input/context wiring alongside the comment, with a narrow boundary that preserves the unrelated fleet behavior.
- [x] **The declared target resolves, but the assumed implementation base does not match it.** `getwyrd/wyrd` and `origin/main` resolve to the inspected target, which has neither `crates/custodian/src/reaper.rs` nor `retirement.rs` / `retirement/sessions.rs`; its module declarations confirm their absence (`crates/custodian/src/lib.rs:23-31`). The cited deployed tombstone input is instead a GC comment here (`crates/server/src/custodian.rs:628`), and the prescribed `crates/server/tests/multipart_reaper.rs` helper source is absent. `dependency-state.json:2-5` confirms #1015 exists and is COMPLETE, but does not establish that its code was folded into this target; the brief itself says its PR is open (`brief.md:75`). Thus the claimed base/repro (`:56-63`, `:184-189`) cannot demonstrate the stated retained-tombstone defect here. Specify the required integrated base and enforce the fold/order precondition, including #1098 and the other predecessors asserted at `:78-81`, before treating G/E/L as meaningful red evidence. Do must not silently acquire the missing prerequisite implementations as extra scope.
- [x] C3 Change — Authorize the additional operator-expiry test changes on this newer base — their updated hold expectations and fresh timestamp are justified by the behavior, but exceed the explicit server-file boundary (`brief.md:154`, `crates/server/tests/multipart_operator_expire.rs:544`, `crates/server/tests/multipart_operator_expire.rs:981`).
- [x] The patch edits a server test file outside the brief's server allow-list. The brief says "Nothing else in `crates/server/*`. If more is needed, raise a §6 item", and the only grants are `custodian_gc.rs` and `src/custodian.rs`. Yet `crates/server/tests/multipart_operator_expire.rs` changes #1019's accepted tests. D1 and D2 now expect the one-shot to fail (`:544`, `:587`, `!status.success()`) where they used to expect success. D10 now stamps its session with the wall clock (`:975`). The behaviour change is the intended result of leg E: a foreign `Completed` tombstone is now held, so every `--reap-abandoned-uploads` exits 1 until someone runs `wyrd mpu expire`. Operators of the already-landed expire verb will see it. I can't see whether Do raised this as a §6 item. A human should confirm both the exit-code change and the edit to #1019's tests. One related staleness: the brief says #1019 depends on this child, but #1019's expire verb and tests are already on the base.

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
- By / date: Eduard Ralph / 2026-12-07

## 10. Act candidates (hints for the next Act review)
- Plan advisory: 4 finding(s); brief revised: yes (plan-advisory-*.md)
- (empty is the common case)
