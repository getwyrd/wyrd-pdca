# Result — issue 1147 / mutants-pr-skip-move-only

## 1. Spec (from brief.md)              ← Check verifies against THIS
- Defect: `mutants-pr` (`.github/workflows/mutants.yml:61-62`) runs `cargo mutants --in-diff` on every PR. On a move-only refactor every moved line counts as new code, so the job tests hundreds of mutants of unchanged code and GitHub cancels it at its 30-minute limit (`mutants.yml:64-66`). A cancelled job shows as a failed check, even though the step is `continue-on-error`. #1144 found 612 mutants and was cancelled; #1145 failed the same way. getwyrd/wyrd#1139's remaining splits will do the same. The verdict such a run would give concerns existing code under the existing suite, which the nightly `mutants-full` sweep already measures.
- Success criterion: in `.github/workflows/mutants.yml`, the `mutants-pr` job runs only when the pull request does NOT carry the label `move-only`, and the `pull_request` trigger's `types` include `labeled` and `unlabeled` alongside `opened, reopened, synchronize` (`mutants.yml:45`), so adding or removing the label re-evaluates the job. An unlabelled PR runs the job exactly as today: same steps, same command, same timeout. In particular, a label event for any label other than `move-only` must neither start `mutants-pr` nor cancel one that is running. The workflow-level `concurrency` block (`mutants.yml:53-55`, `cancel-in-progress: true`) acts before any job's `if:`, so such an event must land in its own concurrency group. A label event on a closed or merged PR must not start `mutants-pr` (check `github.event.pull_request.state == 'open'` on label events). `opened`, `reopened` and `synchronize` keep today's behaviour, and the nightly and `workflow_dispatch` runs keep their group. `mutants-full` is unchanged. The workflow's header comment (`mutants.yml:20-33`, "Two jobs, by trigger") says in one short paragraph what the label means (the PR only relocates code, which a reviewer checks with `git diff --color-moved`), and why skipping is safe (the nightly sweep still covers the code).
- Repo + branch target: getwyrd/wyrd @ main (line numbers are origin/main c4644a2)
- Scope: `.github/workflows/mutants.yml` only: the `pull_request` trigger types, the `mutants-pr` job's `if:` condition, the workflow-level `concurrency` group expression (amended in iteration 1: it may change only so that a non-`move-only` label event gets a group of its own, for example one suffixed with `github.run_id`; `cancel-in-progress` stays), and the header comment. Use the expression `github.event_name == 'pull_request' && !contains(github.event.pull_request.labels.*.name, 'move-only')`. Do not change `mutants-full`, any step, the timeout, or any other workflow. Do not touch Rust code.

## 2. Disposition claimed               ← sign-off confirms or overrides
- Outcome: likely-fix
- Confidence: medium
- Recommendation: (set by Do)

## 3. Correctness (Check — chain)
- C1 Spec: none — brief.md
- C2 Reproduction (red pre-fix): none — (no gate configured)
- C3 Change: none — patch.diff
- C4 Wyrd gate: cargo xtask ci (fmt/clippy/build/test/deny/conformance): pass — xtask ci: all checks passed
- C4 per-fix red->green: this patch's test red pre-fix, green post-fix: pass — run-verify.sh: patch touches no Wyrd crate (docs/CI only) — nothing to verify per-fix; the C4-ci gate covers it.
- C4 diff coverage: changed lines executed by the patch's tests: pass — diff coverage n/a — no production Rust lines changed
- C5 surviving mutants on the bundle diff (cargo mutants --in-diff): pass —  INFO Diff changes no Rust source files

## 4. Conformance (Check — stack)
- T1 Structure: none — (no gate configured)
- T2 Shape: none — (no gate configured)
- T3 Runtime: none — (no gate configured)
- T4 batched multi-pass rubric review (3x codex, union, triaged): fail — review-branch: 2 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/development/wyrd/wyrd-pdca/results/issue_
- T4 contribution artifacts complete (user-impact opener + tracker id in both): deferred — pr-description.md not drafted yet — the substantive T4 audit of the contribution artifacts runs at publish
- T4 tikv feature compiles (crate + server selection arms): pass —     Finished `dev` profile [unoptimized + debuginfo] target(s) in 10.89s
- T5 Judgment: none — reviewer + human sign-off
- T5 judgment: → see §5.

## 5. Advisory review (artifact-only, decorrelated)
Reviewer ran without build-notes.md. Summary:

The move-only mutation-testing bypass needs one concurrency correction to preserve nightly/manual coverage.

| Item | Verdict | Basis |
|------|---------|-------|
| C1 Spec | NEEDS-HUMAN | Reconcile the scope restriction with nightly safety — `brief.md:12` permits unique groups only for unrelated labels, but merged-PR `move-only` events also need isolation to preserve the coverage promised at `brief.md:6` and `target/.github/workflows/mutants.yml:38`. |
| C2 Reproduction (red pre-fix) | PASS | Historical red is confirmed: #1144 tested 612 mutants and was cancelled; stashing the patch also confirms that the pre-fix condition admits a labelled PR, although no fresh GitHub run was launched (`reviewer-evidence.log:11`, `reviewer-evidence.log:62`). |
| C3 Change | PASS | The patch stays within the named workflow surfaces; PR steps/timeout, the full-sweep job, and cancellation policy are unchanged (`target/.github/workflows/mutants.yml:89`, `target/.github/workflows/mutants.yml:144`, `reviewer-evidence.log:53`). |
| C4 Verification (red→green) | NEEDS-HUMAN | Confirm skip/re-enable and cancellation behavior on GitHub — its scheduler was not exercised; local expression fixtures and frozen Rust CI cannot establish live workflow green (`brief.md:16`, `reviewer-evidence.log:3`, `gate-logs/C4-verify.log:10`). |
| C5 Causal adequacy | NEEDS-HUMAN [impl] | Isolate merged-PR `move-only` label events from full sweeps — the skipped PR job still shares the nightly/manual concurrency group, undermining the replacement coverage that makes skipping safe (`target/.github/workflows/mutants.yml:69`, `target/.github/workflows/mutants.yml:71`, `reviewer-evidence.log:54`). |
| T1 Structure | PASS | The change preserves job separation and permissions, with no crate, dependency, port, or persisted-format change requiring architecture updates (`target/.github/workflows/mutants.yml:57`, `target/.github/workflows/mutants.yml:144`). |
| T2 Shape | PASS | Both workflow versions parse; the applied diff and changed-file spelling checks pass, and the full-sweep matrix remains identical (`target/.github/workflows/mutants.yml:65`, `reviewer-evidence.log:33`, `reviewer-evidence.log:53`, `reviewer-evidence.log:56`). |
| T3 Runtime | FAIL | Newly enabled merged-PR label runs collide with active full sweeps at `mutants-refs/heads/main`; workflow cancellation remains enabled despite both jobs being skipped in that label run (same defect as C5; `target/.github/workflows/mutants.yml:69`, `reviewer-evidence.log:47`, `reviewer-evidence.log:50`). |
| T4 Contribution | FAIL | The frozen batch review has one unresolved defect reported twice, independently corroborated here; contribution-artifact auditing is separately N/A until its mandatory publish rerun (`gate-logs/T4-batch-review.log:13`, `gate-logs/T4-contribution.log:10`). |
| T5 Judgment | PASS | The reviewer-attested relocation policy is explicit, no optional-capability/load-time probe is introduced, and affected-path history plus closed/unmerged changes reveal no competing or previously rejected skip policy (`target/.github/workflows/mutants.yml:35`, `reviewer-prior-art.log:55`). |
| Validation — fitness-to-purpose | NEEDS-HUMAN | Decide whether reviewer-confirmed relocation plus nightly coverage is sufficient assurance — a misapplied label would suppress mutation testing of behavioral changes; inspect the labelled PR with `git diff --color-moved` (`target/.github/workflows/mutants.yml:35`, `target/.github/workflows/mutants.yml:124`). |

One implementation concern remains: changing `move-only` on a merged PR can cancel a nightly/manual sweep. GitHub documents that merged-PR events use the destination branch ref. Consequently, with `github.ref = refs/heads/main`, either label action receives `mutants-refs/heads/main`, exactly like the nightly/manual run. The job-level open-state check cannot isolate workflow-level concurrency. This cancellation is inferred from the evaluated expressions and documented scheduler semantics, not presented as an observed live cancellation. See [GitHub's ref definition](https://docs.github.com/en/actions/reference/workflows-and-actions/contexts#github-context) and [concurrency cancellation rules](https://docs.github.com/en/actions/how-tos/write-workflows/choose-when-workflows-run/control-workflow-concurrency).

The correction should give closed/merged PR label events their own group while retaining the existing group for open-PR `move-only` changes and for nightly/manual runs. Add both merged label actions to the verification cases. This requires resolving the brief's narrower concurrency allowance; the two batch findings at lines 68 and 69 are this single issue, not separate defects. No tracked-issue deferral for it appears in the supplied evidence.

Independent checks support the intended open-PR behavior. The disposable target matches `patch.diff` exactly and its base matches the brief's `c4644a2`; there is no target-state caveat. I stashed the patch, evaluated the original expressions, restored it, and evaluated 18 event cases again. These use JavaScript boolean operators plus local `format`/`contains` and wildcard-projection helpers, not GitHub's evaluator or scheduler. YAML parsing, `git diff --check`, and `typos` passed. The target's original modified bytes were restored (`reviewer-evidence.log:58`).

| Applied-patch case | mutants-pr | Concurrency group |
|---|---|---|
| opened / reopened / synchronize, without `move-only` | Runs | `mutants-<PR-ref>` |
| opened / reopened / synchronize, with `move-only` | Skips | `mutants-<PR-ref>` |
| Open PR: add / remove `move-only` | Skips / runs | `mutants-<PR-ref>` |
| Open PR: add / remove another label | Skips | `mutants-<PR-ref>-<run-id>` |
| Closed, unmerged PR: change `move-only` | Skips | `mutants-<PR-ref>` |
| Merged PR: change `move-only` | Skips | `mutants-refs/heads/main` — collision |
| Merged PR: change another label | Skips | `mutants-refs/heads/main-<run-id>` |
| schedule / workflow_dispatch on main | Skips; full sweep runs | `mutants-refs/heads/main` |

The frozen gates provide evidence for their actual subjects, not live Actions behavior. Instance-scoped wrappers were assessed from their supplied logs; no independent Rust rebuild is claimed.

| Gate evidence | Assessment |
|---|---|
| C4-ci | PASS from frozen log: formatting, clippy, build, tests, dependency checks, conformance and DST complete; 239 test summaries contain no failed result (`gate-logs/C4-ci.log:5297`). |
| C4-verify | N/A for per-fix Rust red→green: explicitly skips because this is a CI-only patch (`gate-logs/C4-verify.log:10`). |
| C4-diff-cov | N/A: no production Rust lines changed (`gate-logs/C4-diff-cov.log:10`). |
| C5-mutants | N/A: no Rust source files changed (`gate-logs/C5-mutants.log:11`). |
| T4-batch-review | FAIL in frozen log: two reports of the one concurrency defect above (`gate-logs/T4-batch-review.log:13`). |
| T4-contribution | N/A: artifacts are drafted after Check; substantive auditing must rerun at publish (`gate-logs/T4-contribution.log:10`). |
| host-tikv | PASS from frozen log: both feature-enabled clippy commands finish successfully (`gate-logs/host-tikv.log:111`, `gate-logs/host-tikv.log:210`). |

The historical failure and prior-art check were independently investigated. [#1144's mutation job](https://github.com/getwyrd/wyrd/actions/runs/47524136266/job/145686731357) reports 612 mutants at 13:17:22 UTC and cancellation at 13:47:10 UTC. The affected-path commit query returned 24 commits through the specified base, including [#952](https://github.com/getwyrd/wyrd/pull/952)'s parallelism/timeout change. Changed filenames were inspected for all 25 results of the closed/unmerged PR query; the five touching this workflow (#1077, #794, #786, #781, #714) only update install-action versions. No competing or rejected move-only implementation was found (`reviewer-prior-art.log:3`, `reviewer-prior-art.log:55`).

Live verification remains owed despite `brief.md:14` declaring no external dependencies: the relevant GitHub Actions service was not exercised with this patch. Concrete sign-off steps are:

1. On the fix's open draft PR, add `move-only`; inspect the resulting **mutants** run and confirm `mutants-pr` is skipped. Remove it and confirm the job starts.
2. While that job runs, add and remove another existing label; confirm neither event starts another `mutants-pr` job nor cancels the existing run.
3. In a test repository/base containing the corrected workflow, start a manual full sweep, then add/remove `move-only` on a merged PR. Confirm the full sweep continues and no PR mutation job starts. Also check a closed, unmerged PR.
4. Review the labelled code diff with `git diff --color-moved` and confirm there are no behavioral changes; decide whether the nightly coverage is adequate for that PR.

No remote labels, workflows, PR state, or source implementation were changed by this review.

<!-- pdca:leaf-complete -->

### Advisory — adversary

# Adversarial review: issue 1147 (skip mutants-pr when a PR carries `move-only`)

**What I re-checked myself.** I ran the patched file at `$PDCA_TARGET` through `yaml.safe_load` and it parses. The diff touches only `.github/workflows/mutants.yml`.

I then ran the brief's event truth table through a small evaluator. It copies the patched `concurrency.group` (`.github/workflows/mutants.yml:66-70`) and `if:` (`mutants.yml:82-85`) and follows GitHub's expression rules: `&&` and `||` return one of their operands, and string comparisons ignore case. Results, row by row:

- `opened`, `synchronize` and `reopened` run mutants-pr in `mutants-refs/pull/N/merge`, as today.
- Adding `move-only` (`labeled`) skips the job.
- Removing `move-only` (`unlabeled`) runs it.
- Any other label gets its own `-<run_id>` group and skips.
- Label events on closed PRs skip.
- Schedule and `workflow_dispatch` run `mutants-full` in `mutants-refs/heads/main`.

One row breaks. See the first bullet.

## Findings

- NEEDS-HUMAN [impl] — `.github/workflows/mutants.yml:69` (and the comment at `:60-63`): adding or removing `move-only` on a **merged** PR cancels a running nightly or manual full sweep.
  - **Concrete case:** PR #N has been merged into `main`. Someone then adds or removes `move-only` on it, for example labelling the already-merged #1144 or #1145 for bookkeeping. This happens while the 04:00 UTC `mutants-full` sweep (`mutants.yml:54`, `:144-145`) or a manual `workflow_dispatch` sweep is running.
  - **Why it collides:** GitHub sets `github.ref` to `refs/pull/<n>/merge` only for PR events "that were not merged". On a merged PR it is the base branch, `refs/heads/main`. The suffix condition at `:69` checks only `label.name != 'move-only'`, so the run lands in `mutants-refs/heads/main`, the same group as schedule and dispatch.
  - **Effect:** `cancel-in-progress: true` (`:71`) acts before the job's `state == 'open'` guard (`:85`), so all 8 shards are cancelled.
  - **The cancellation is silent:** `report-nightly-failure.yml:53` files an issue only when `conclusion == 'failure'`, and a run cancelled by concurrency concludes `cancelled`. So the label can defeat the patch's own safety argument at `mutants.yml:38-39` ("the nightly sweep still covers the moved code").
  - **It is a regression:** before the patch, no `pull_request` event on a merged PR could reach this workflow, because `types` listed no label or close actions.
  - **Brief requirement broken:** "the nightly and workflow_dispatch runs keep their group". A stranger joining that group and cancelling the runs in it breaks this.
  - **Gate agreement:** this is the same defect as both T4-batch-review blocking findings (`gate-logs/T4-batch-review.log:13`). I confirm them rather than dismiss them.
  - **Fix (checked against the truth table):** give every label event that cannot start mutants-pr its own group. Replace line 69 with `&& (github.event.label.name != 'move-only' || github.event.pull_request.state != 'open')` and update the comment at `:60-63`. Every other row keeps today's group.
  - **Scope note:** this goes slightly past the literal wording of the amended Scope ("only so that a non-`move-only` label event gets a group of its own"). It is the same mechanism and serves the same success criterion. Record the deviation in build-notes.

- NEEDS-HUMAN [human] — `.github/workflows/mutants.yml:64-71` together with `:82-85`: the likely way #1139's splits will be opened, `gh pr create --label move-only`, starts mutants-pr and then cancels it.
  - **Why it starts:** `createPullRequest` takes no labels. `gh` creates the PR first and adds the labels in a follow-up mutation, so the `opened` payload has `labels: []` and mutants-pr starts (`:83` sees no label).
  - **Why it is cancelled:** about a second later, the `labeled move-only` run lands in the same `mutants-refs/pull/N/merge` group and cancels it.
  - **Open question:** the brief itself says "a cancelled job shows as a failed check". Whether that cancelled `mutants-pr` check stays red on the head SHA, or is hidden by the newer run's skipped check of the same name, depends on how GitHub picks the latest check run per name. Check cannot observe that, and the builder cannot change it within the brief's scope (no step changes).
  - **Why the planned verification misses it:** the brief's step ("Label that PR `move-only`, and `mutants-pr` must show as skipped") passes even if a red cancelled run sits next to the skipped one.
  - **Verification to run on the fix's own PR:**
    - (a) Add `move-only` **while mutants-pr is still running** (right after opening or a push). Confirm the merge box shows no cancelled or red `mutants-pr`.
    - (b) Remove the label so mutants-pr runs, then add an unrelated label mid-run. Confirm the running job is not cancelled. This tests the iteration-1 fix, which the brief's deferred-green steps never exercise.
  - **If (a) leaves a red check:** either the label has to be on before the first run (not possible with `gh pr create`), or the scope has to widen, for example a step that checks the labels at run time.

- Evidence note (not a refutation): the `pass` rows in `check-gates.json` for C4-verify, C4-diff-cov and C5-mutants are vacuous. Their messages are "patch touches no Wyrd crate", "no production Rust lines changed" and "Diff changes no Rust source files". C4-ci passing only shows the Rust gate is unaffected. No red→green proof exists for this patch, and the brief's Verification posture (b) says none can be produced at Check. A reviewer verdict that leans on those passes as proof the workflow logic is correct is unwarranted. The only real evidence at Check is the YAML parse and the truth table, and the truth table shows the merged-PR row failing.

## Attempted, could not refute

- **Unrelated label cancelling a running mutants-pr on an open PR:** the event gets a `-<run_id>` group (`mutants.yml:66-70`) and the job skips (`:84-85`). Holds.
- **Label event on a closed or merged PR starting mutants-pr:** the `state == 'open'` check (`:85`) blocks it. Holds. Only the concurrency side leaks (first bullet).
- **Operator precedence and falsy values in `A && B && C && format(...) || ''`:** `&&` binds tighter than `||`. When the chain short-circuits on false, `false || ''` gives `''`. The group string is well formed in every row.
- **YAML folding:** both `>-` blocks use even indentation, so each folds to a single line (confirmed with `yaml.safe_load`). The `if:` starts with `github…`, not `!`, so it needs no `${{ }}` wrapper.
- **Label case (`Move-Only`):** GitHub compares strings case-insensitively in both `contains` and `==`, so the `if:` and the group agree.
- **Unlabelled PRs behave as today:** the steps, the command and `timeout-minutes: 30` (`mutants.yml:89`, `:110-132`) are untouched, and so is `mutants-full` (`:144-145`).
- **Label persists across later pushes (by design, not refuted):** the label stays through later `synchronize` events. If a reviewer asks for a real behaviour change inside a `move-only` PR, mutants-pr stays skipped until someone removes the label. The brief chose this trust model and the job is non-gating, so I'm noting it, not raising it.

<!-- pdca:leaf-complete -->

### Advisory — code-review

- NEEDS-HUMAN [impl] — `.github/workflows/mutants.yml:69`: A `move-only` label change on a merged PR can cancel an active nightly/manual full sweep. GitHub sets `github.ref` to the branch a merged PR was merged into ([GitHub ref documentation](https://docs.github.com/en/actions/reference/workflows-and-actions/variables)). Adding or removing `move-only` therefore selects `mutants-refs/heads/main` for a PR merged into `main`: this condition gives a unique suffix only to other labels. Workflow-level `cancel-in-progress` can cancel the full sweep before the closed-PR job guard skips `mutants-pr`. Isolate closed/merged PR label events as well, preserving the existing nightly/manual group. The two entries in the frozen T4 review log describe this same defect.

No additional correctness, reuse, simplification, or efficiency findings. YAML parsing passed, all diff hunks match the target, and both job bodies remain unchanged apart from the PR job condition. GitHub runtime behavior was not exercised locally.

<!-- pdca:leaf-complete -->

### Advisory — security-review

Assets/boundaries: no runtime assets or trust boundaries changed (§14.1–14.2); CI mutation-testing assurance is affected (§14.9 CI security workflows).

- NEEDS-HUMAN [impl] — `.github/workflows/mutants.yml:69` — A `move-only` label event on an already merged PR receives no unique concurrency suffix. GitHub documents that merged PR events use the destination branch ref ([GitHub context reference](https://docs.github.com/en/actions/reference/workflows-and-actions/contexts#github-context)), so a PR merged into `main` shares `mutants-refs/heads/main` with the nightly/manual sweep. Workflow-level `cancel-in-progress: true` at line 71 can cancel that sweep even though the closed-PR guard at line 85 skips `mutants-pr` ([concurrency semantics](https://docs.github.com/en/actions/how-tos/write-workflows/choose-when-workflows-run/control-workflow-concurrency)). This weakens the existing mutation-testing assurance named in **§14.9 CI security workflows** and `SECURITY.md:16`, including the nightly fallback promised at `.github/workflows/mutants.yml:38`. Isolate closed/merged PR label events from the sweep's concurrency group. Verification case: while a manual sweep runs on `main`, add or remove `move-only` on a merged PR; the sweep must remain running. This is a static finding corroborated by the frozen `gate-logs/T4-batch-review.log`, not an observed GitHub execution.

No other security findings. The diff changes no runtime mitigation or abuse-case assertion (§14.5–14.7), dependency, action pin, credential handling, or token permission. Review was read-only; no builds or tests were run.

<!-- pdca:leaf-complete -->

## 6. NEEDS-HUMAN — items the human must clear before sign-off
- [ ] C1 Spec — Reconcile the scope restriction with nightly safety — `brief.md:12` permits unique groups only for unrelated labels, but merged-PR `move-only` events also need isolation to preserve the coverage promised at `brief.md:6` and `target/.github/workflows/mutants.yml:38`.
- [ ] C4 Verification (red→green) — Confirm skip/re-enable and cancellation behavior on GitHub — its scheduler was not exercised; local expression fixtures and frozen Rust CI cannot establish live workflow green (`brief.md:16`, `reviewer-evidence.log:3`, `gate-logs/C4-verify.log:10`).
- [ ] C5 Causal adequacy — Isolate merged-PR `move-only` label events from full sweeps — the skipped PR job still shares the nightly/manual concurrency group, undermining the replacement coverage that makes skipping safe (`target/.github/workflows/mutants.yml:69`, `target/.github/workflows/mutants.yml:71`, `reviewer-evidence.log:54`).
- [ ] Validation — fitness-to-purpose — Decide whether reviewer-confirmed relocation plus nightly coverage is sufficient assurance — a misapplied label would suppress mutation testing of behavioral changes; inspect the labelled PR with `git diff --color-moved` (`target/.github/workflows/mutants.yml:35`, `target/.github/workflows/mutants.yml:124`).
- [ ] `.github/workflows/mutants.yml:69` (and the comment at `:60-63`): adding or removing `move-only` on a **merged** PR cancels a running nightly or manual full sweep.
- [ ] `.github/workflows/mutants.yml:64-71` together with `:82-85`: the likely way #1139's splits will be opened, `gh pr create --label move-only`, starts mutants-pr and then cancels it.
- [ ] `.github/workflows/mutants.yml:69`: A `move-only` label change on a merged PR can cancel an active nightly/manual full sweep. GitHub sets `github.ref` to the branch a merged PR was merged into ([GitHub ref documentation](https://docs.github.com/en/actions/reference/workflows-and-actions/variables)). Adding or removing `move-only` therefore selects `mutants-refs/heads/main` for a PR merged into `main`: this condition gives a unique suffix only to other labels. Workflow-level `cancel-in-progress` can cancel the full sweep before the closed-PR job guard skips `mutants-pr`. Isolate closed/merged PR label events as well, preserving the existing nightly/manual group. The two entries in the frozen T4 review log describe this same defect.
- [ ] `.github/workflows/mutants.yml:69` — A `move-only` label event on an already merged PR receives no unique concurrency suffix. GitHub documents that merged PR events use the destination branch ref ([GitHub context reference](https://docs.github.com/en/actions/reference/workflows-and-actions/contexts#github-context)), so a PR merged into `main` shares `mutants-refs/heads/main` with the nightly/manual sweep. Workflow-level `cancel-in-progress: true` at line 71 can cancel that sweep even though the closed-PR guard at line 85 skips `mutants-pr` ([concurrency semantics](https://docs.github.com/en/actions/how-tos/write-workflows/choose-when-workflows-run/control-workflow-concurrency)). This weakens the existing mutation-testing assurance named in **§14.9 CI security workflows** and `SECURITY.md:16`, including the nightly fallback promised at `.github/workflows/mutants.yml:38`. Isolate closed/merged PR label events from the sweep's concurrency group. Verification case: while a manual sweep runs on `main`, add or remove `move-only` on a merged PR; the sweep must remain running. This is a static finding corroborated by the frozen `gate-logs/T4-batch-review.log`, not an observed GitHub execution.
- [ ] T4 batched multi-pass rubric review (3x codex, union, triaged) FAILED (gating) — review-branch: 2 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/development/wyrd/wyrd-pdca/results/issue_

## 7. Proven / not proven
- Proven by which oracle: gates overall = fail (stub oracles).
- Unproven / needs manual run: anything flagged in §6.

## 8. Ready-to-ship attachments
- patch.diff
- tracker-comment.md     (ALWAYS, every tracker item)
- build-notes.md         (builder rationale — for the human, not the reviewer)

## 9. Check sign-off                     ← human completes Check here
- Disposition confirmed / overridden:
- Outcome: iterated-to-Plan
- Iteration delta (if iterating): Re-plan the concurrency design. Round 2's rule (only a non-move-only label event gets its own group) leaves two holes. (1) A move-only label event on a MERGED PR runs with github.ref = the base branch, so it shares mutants-refs/heads/main with the nightly or manual sweep and cancels it. (2) gh pr create --label move-only creates the PR, then labels it in a second call, so 'opened' starts mutants-pr and the 'labeled' event cancels it, leaving a cancelled run on the PR. The brief must enumerate every combination of event (opened, synchronize, reopened, labeled, unlabeled, schedule, workflow_dispatch) x label (move-only, other, none) x PR state (open, closed, merged), and give the required outcome for each: does mutants-pr run, which group, may it cancel anything.
- By / date: Eduard Ralph / 2026-12-06

## 10. Act candidates (hints for the next Act review)
- (empty is the common case)
