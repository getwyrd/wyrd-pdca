# Result — issue 1147 / mutants-pr-skip-move-only

## 1. Spec (from brief.md)              ← Check verifies against THIS
- Defect: `mutants-pr` (`.github/workflows/mutants.yml:61-62`) runs `cargo mutants --in-diff` on every PR. On a move-only refactor every moved line counts as new code, so the job tests hundreds of mutants of unchanged code and GitHub cancels it at its 30-minute limit (`mutants.yml:64-66`). A cancelled job shows as a failed check, even though the step is `continue-on-error`. #1144 found 612 mutants and was cancelled; #1145 failed the same way. getwyrd/wyrd#1139's remaining splits will do the same. The verdict such a run would give concerns existing code under the existing suite, which the nightly `mutants-full` sweep already measures.
- Success criterion: in `.github/workflows/mutants.yml`, the `mutants-pr` job runs only when the pull request does NOT carry the label `move-only`, and the `pull_request` trigger's `types` include `labeled` and `unlabeled` alongside `opened, reopened, synchronize` (`mutants.yml:45`), so adding or removing the label re-evaluates the job. An unlabelled PR runs the job exactly as today: same steps, same command, same timeout. `mutants-full` is unchanged. The workflow's header comment (`mutants.yml:20-33`, "Two jobs, by trigger") says in one short paragraph what the label means (the PR only relocates code, which a reviewer checks with `git diff --color-moved`), and why skipping is safe (the nightly sweep still covers the code).
- Repo + branch target: getwyrd/wyrd @ main (line numbers are origin/main c4644a2)
- Scope: `.github/workflows/mutants.yml` only: the `pull_request` trigger types, the `mutants-pr` job's `if:` condition, and the header comment. Use the expression `github.event_name == 'pull_request' && !contains(github.event.pull_request.labels.*.name, 'move-only')`. Do not change `mutants-full`, the `concurrency` block, any step, the timeout, or any other workflow. Do not touch Rust code.

## 2. Disposition claimed               ← sign-off confirms or overrides
- Outcome: likely-fix
- Confidence: medium
- Recommendation: (set by Do)

## 3. Correctness (Check — chain)
- C1 Spec: none — brief.md
- C2 Reproduction (red pre-fix): none — (no gate configured)
- C3 Change: none — patch.diff
- C4 Verification (worktree mismatch): fail — issue_1147: lane wyrd.pdca-wt is busy (another Do or gate run holds it) — refusing to reconstruct under a live run; retry when it finishes.
- C5 Causal adequacy: none — reviewer + human sign-off

## 4. Conformance (Check — stack)
- T1 Structure: none — (no gate configured)
- T2 Shape: none — (no gate configured)
- T3 Runtime: none — (no gate configured)
- T4 Contribution: none — (no gate configured)
- T5 Judgment: none — reviewer + human sign-off
- T5 judgment: → see §5.

## 5. Advisory review (artifact-only, decorrelated)
Reviewer ran without build-notes.md. Summary:

Review of #1147: skip per-PR mutation testing for reviewer-certified `move-only` relocations; no patch defect found, with host-gate replay and live GitHub confirmation still owed.

| Item | Verdict | Basis |
|------|---------|-------|
| C1 Spec | PASS | The acceptance boundary is explicit and falsifiable: labelled PRs skip, label changes re-evaluate, and ordinary PR/nightly execution stays intact (`brief.md:6`, `brief.md:12`; `.github/workflows/mutants.yml:51`, `.github/workflows/mutants.yml:68`). |
| C2 Reproduction (red pre-fix) | PASS | Stashing reproduces both missing configuration requirements; independently fetched #1144 logs corroborate 612 mutants followed by cancellation, without claiming a fresh hosted reproduction (`patch.diff:22`, `patch.diff:31`; `reviewer-evidence.log:5`; `reviewer-github-1144.log:334`, `reviewer-github-1144.log:337`). |
| C3 Change | PASS | The three authorised edit locations satisfy the brief, while structural comparison preserves every other workflow setting and the full-sweep job is byte-identical (`.github/workflows/mutants.yml:35`, `.github/workflows/mutants.yml:51`, `.github/workflows/mutants.yml:68`; `reviewer-evidence.log:18`). |
| C4 Verification (red→green) | NEEDS-HUMAN | Re-run the reconstruction gate when its lane is free — the frozen failure has no `log` key or captured log, so its host-state result remains unresolved despite successful independent patch application and static red→green (`check-gates.json:33`, `check-gates.json:37`; `reviewer-evidence.log:7`, `reviewer-evidence.log:17`). |
| C5 Causal adequacy | PASS | For the agreed class of semantically unchanged relocations, excluding the redundant run addresses the scheduling cause; the condition is policy selection, not a capability probe hiding an eager side effect (`.github/workflows/mutants.yml:35`, `.github/workflows/mutants.yml:68`). |
| T1 Structure | PASS | The existing PR/nightly boundary remains coherent: no path filters or diff-filter blind spots are introduced, and the eight-shard nightly matrix and package selections are unchanged (`.github/workflows/mutants.yml:49`, `.github/workflows/mutants.yml:107`, `.github/workflows/mutants.yml:128`, `.github/workflows/mutants.yml:137`). |
| T2 Shape | PASS | The workflow parses, whitespace and spelling checks pass, and the short policy paragraph explains both certification and retained nightly coverage (`.github/workflows/mutants.yml:35`; `reviewer-evidence.log:17`, `reviewer-evidence.log:20`, `reviewer-evidence.log:21`). |
| T3 Runtime | NEEDS-HUMAN | Confirm label addition skips and label removal starts `mutants-pr` on GitHub — the hosted Actions dependency was not exercised with this patch, so the positive evidence rests on static configuration checks and documented semantics (`.github/workflows/mutants.yml:51`, `.github/workflows/mutants.yml:68`; `brief.md:16`). |
| T4 Contribution | PASS | Path-based merged history and closed/unmerged file inspection found the earlier timeout fix and five rejected dependency bumps, with no competing label-skip change in those results; the earlier limits remain intact (`reviewer-prior-art.log:2`, `reviewer-prior-art.log:6`, `reviewer-prior-art.log:7`; `.github/workflows/mutants.yml:72`, `.github/workflows/mutants.yml:107`). |
| T5 Judgment | PASS | The change stays within the agreed relocation-only exception and preserves mutation feedback for ordinary PRs; broader large/stacked-PR timeout work remains tracked in #1123, with no implementation concern requiring another Do iteration (`brief.md:12`, `brief.md:18`; `.github/workflows/mutants.yml:35`, `.github/workflows/mutants.yml:68`). |
| Validation — fitness-to-purpose | NEEDS-HUMAN | Accept reviewer certification of semantic equivalence and deferring mutation feedback to the nightly sweep for these PRs — an incorrectly applied label would suppress useful pre-merge feedback (`.github/workflows/mutants.yml:35`, `.github/workflows/mutants.yml:38`). |

The local evidence supports the patch's configuration correctness; it does not establish a hosted green result. All workflow citations above resolve within `$PDCA_TARGET`, the self-contained disposable target under this review directory. Its base is `c4644a2d92a3a4058684ecf9b65172e86ca5b54b`, its initial diff matched `patch.diff` byte-for-byte, and stash/pop restored that diff exactly. There is no stale-target caveat.

- **Independent checks:** `git stash push` restored the base; the exact condition and trigger-list assertions both failed there. `git apply --check` succeeded. After `git stash pop`, both assertions passed, PyYAML parsed the workflow, and a separate string-preserving YAML comparison found no other semantic changes. `git diff --check` and `typos .github/workflows/mutants.yml` exited 0. Evidence: `reviewer-evidence.log:3`, `reviewer-evidence.log:5`, `reviewer-evidence.log:17`.
- **Historical red:** [PR #1144's mutation job](https://github.com/getwyrd/wyrd/actions/runs/47524136266/job/145686731357) reports 612 mutants at 13:17:22 UTC and cancellation at 13:47:10 UTC. This independently corroborates the symptom; the log says cancellation, rather than explicitly identifying the job timer as its cause. The full fetched log is `reviewer-github-1144.log`, separate from frozen gate evidence.
- **Host evidence:** the only configured failing row is a refusal to reconstruct a busy shared lane (`check-gates.json:37`). It provides neither a command/log header nor a `log` key; `gate-logs/` is absent. This is a host caveat, not a C4 patch-defect FAIL. The local disposable target applied and validated successfully, but that cannot rewrite the frozen gate result. No rows have result `deferred`. No `INTEGRATION.md` was found in the target (`reviewer-evidence.log:24`).
- **Prior art:** the commit-history API filtered by `.github/workflows/mutants.yml` returned 24 commits through the supplied base, including [the merged #952 timeout change](https://github.com/getwyrd/wyrd/commit/7fb3778611a5c0951964314e460a0b740cedb880). An exact-path text search was supplemented by changed-file inspection for all 25 results of the closed/unmerged PR query, because text search does not search changed filenames. The five path matches (#1077, #794, #786, #781, #714) only change install-action versions/pins. Queries, intersections and inspected patches are recorded in `reviewer-prior-art.log:1`.

The remaining hosted check has concrete steps. On the draft PR carrying this patch, use GitHub's Labels control to add `move-only`; open the newly triggered `mutants` run and confirm `mutants-pr` is **skipped**. Remove the label; open the next run and confirm `mutants-pr` **starts**, retaining the existing command and 30-minute limit. Record both run URLs. The repository label's existence was independently confirmed (`reviewer-prior-art.log:10`). These steps require new label events, not merely rerunning an old event payload. GitHub documents the [label activity triggers](https://docs.github.com/en/actions/reference/workflows-and-actions/events-that-trigger-workflows#pull_request) and the [array membership expression](https://docs.github.com/en/actions/reference/workflows-and-actions/expressions#contains); those references support the code reading, not an assertion that the hosted check ran.

For fitness sign-off, the maintainer must accept the documented requirement to inspect candidate relocations with `git diff --color-moved` and establish semantic equivalence before applying the label. That policy decision is separate from verifying the two hosted job outcomes. No GitHub state was changed during this advisory review.

<!-- pdca:leaf-complete -->

### Advisory — adversary

# Adversarial review — issue 1147 / mutants-pr-skip-move-only

Verdict: **I could not refute the core fix.** With `move-only` on the PR, the expression at `.github/workflows/mutants.yml:68` evaluates false and `mutants-pr` is skipped. Without the label, the job's steps, command and timeout are byte-unchanged. The findings below are side effects of widening the trigger at `mutants.yml:51`, plus provisional-evidence notes. None of them shows the patch failing to do what the brief asks.

- NEEDS-HUMAN [human] — **The C4 red is a harness fault, not evidence about the fix.** The `worktree-mismatch` row in `check-gates.json` says "lane wyrd.pdca-wt is busy … refusing to reconstruct", and this round has no `gate-logs/` directory. I rebuilt the worktree myself. At `$PDCA_TARGET` (base `c4644a2`), `git diff` is byte-identical to `patch.diff`. It touches only `.github/workflows/mutants.yml` (+8/−2). The YAML parses with `yaml.safe_load`. `types` is `[opened, reopened, synchronize, labeled, unlabeled]` (`mutants.yml:51`), and `if:` is exactly the brief's expression (`mutants.yml:68`). These are unchanged: `mutants-full` `if:` (`mutants.yml:128`), `concurrency` (`mutants.yml:59-61`), the timeout (`mutants.yml:72`) and every step. Re-run C4 once the lane is free before treating `overall: fail` as meaningful.

- NEEDS-HUMAN [human] — **Red→green can't be observed at Check (posture b), so this verdict is provisional. The planned GitHub check also skips the path that matters most.** The brief's sign-off test (label the fix PR → skipped; unlabel → runs) only exercises `labeled`/`unlabeled` payloads. #1139's splits are decided on `opened`, and on every later `synchronize` such as a review-fix push, with the label already in `github.event.pull_request.labels` (`mutants.yml:68`). The fix PR's own label toggle never covers that path. Add one step to sign-off: with `move-only` on, push one more commit and confirm `mutants-pr` still shows *skipped*. (Unlabelled, the fix PR has no `.rs` in its diff, so `--in-diff` finds no mutants. "It must run" therefore only shows as *not skipped*. That is enough.)

- NEEDS-HUMAN [human] — **Label changes now restart `mutants-pr` on unlabelled PRs, which contradicts the brief's "runs the job exactly as today".** `mutants.yml:51` fires the workflow on *every* `labeled`/`unlabeled`, not just `move-only`. The workflow-level `concurrency` (`mutants.yml:59-61`: `group: mutants-${{ github.ref }}`, `cancel-in-progress: true`) cancels the in-progress run as soon as the new run is queued, before any job `if:` is evaluated. Concrete case: an unlabelled PR has about 150 mutants (about 20 min, per `mutants.yml:70-71`). A maintainer adds `area:metadata` at minute 18. Run 1 is cancelled and run 2 starts from zero, so results land around minute 38 and runner minutes roughly double. Every further label edit repeats this. Dependabot PRs (`.github/dependabot.yml:10,53,60`) probably also get extra runs from their default labels; these are cheap because they have no `.rs` diff. This cannot be fixed inside `if:`. Narrowing to `github.event.label.name == 'move-only'` would be *worse*: the unrelated-label run would still cancel run 1 and then skip, leaving no completed `mutants-pr` for that SHA behind a green-looking "skipped". The builder's choice is the right one within scope. Avoiding the restart needs job-level concurrency or a group keyed on the event action, and the brief rules out touching `concurrency`. Decide whether to accept this or file a follow-up next to #1123.

- NEEDS-HUMAN [human] — **Labelling a closed or merged PR now starts `mutants-pr`.** `pull_request`/`labeled` fires whatever the PR's state, and `mutants.yml:68` doesn't check `github.event.pull_request.state`. Concrete case: add any non-`move-only` label to the merged #1144. The job checks out the PR's last test-merge SHA, or fails at checkout if GitHub has dropped `refs/pull/1144/merge`. It then diffs that against *current* `origin/main` (`mutants.yml:99-100`). The `+` side of that diff is the pre-image of every PR merged since, so the job mutation-tests other PRs' code and can hit the 30-min cancel. That is a failed check that says nothing about the PR it reports on, which is the brief's own invariant. The fix is one clause (`&& github.event.pull_request.state == 'open'`), but the brief says "Use the expression …" verbatim, so the change needs human approval. Impact is low (a check on a closed PR, wasted minutes). I could not observe the exact failure mode here.

- **Not raised as NEEDS-HUMAN (accepted design, noted for sign-off):** the label is trusted, not verified. "Skipping is safe" (`mutants.yml:37-38`) holds only while the label stays accurate. A labelled split that later picks up a behaviour-changing review fix stays skipped on `synchronize`. The nightly safety net doesn't flag anything either: `mutants-full` is `continue-on-error` (`mutants.yml:157`), and `report-nightly-failure.yml:52-54` only files an issue when a *scheduled* run concludes with `failure`. A surviving mutant in the new logic therefore shows up only if someone opens the nightly artifacts. Optional wording for the comment at `mutants.yml:35-39`: "remove the label if a later push changes behaviour".

- **Attacked without success:**
  - **Expression semantics.** `contains()` over the `labels.*.name` object filter is a list-membership test and case-insensitive. `!` binds to the `contains()` call. The `!` sits mid-scalar, so YAML does not read it as a tag.
  - **Payload freshness.** `synchronize` and `opened` payloads carry the PR's current labels. `labeled` and `unlabeled` payloads carry the labels after the change.
  - **`mutants-full`.** Schedule and dispatch events have no PR labels, and the `if:` at `mutants.yml:128` is untouched.
  - **Merge gating.** `.github/required-checks.txt` does not list `mutants-pr`, so its skipped state can't block or unblock a merge.
  - **Bot-applied labels.** `triage-priority.yml` labels issues only, using `GITHUB_TOKEN`, which doesn't trigger workflows. No bot label can start a skip or restart loop.
  - **Rubric "Workflow edits" class.** No path filter, matrix or diff-filter letter was touched.
  - **`report-nightly-failure.yml:52-54`.** It filters on `event == 'schedule'`, so the extra PR runs can't file issues.
  - **Docs currency.** A CI label isn't a port, API, RPC, CLI flag or persisted field. `AGENTS.md:72-74` still describes the job accurately.

<!-- pdca:leaf-complete -->

### Advisory — code-review

- No correctness bugs or actionable reuse, simplification, or efficiency findings in this diff. The label documentation, event types, and job condition are consistent (`.github/workflows/mutants.yml:35`, `.github/workflows/mutants.yml:51`, `.github/workflows/mutants.yml:68`); the PR steps, timeout, concurrency, and nightly job are unchanged.

Validation: the target workflow parses as YAML. The frozen `check-gates.json` reports a worktree-reconstruction failure because the lane was busy; no gate logs were supplied. This advisory does not establish gate success or GitHub runtime behavior. The label-add/remove observation remains deferred to GitHub as specified in the brief.

<!-- pdca:leaf-complete -->

### Advisory — security-review

Assets and boundaries: none from §14.1–§14.2; only CI mutation-testing scheduling (§14.9).

- No security findings; no security effect identified in this diff. `.github/workflows/mutants.yml:35` documents reviewer verification of code relocation, `.github/workflows/mutants.yml:51` adds label-event re-evaluation, and `.github/workflows/mutants.yml:68` skips the experimental, non-gating PR mutation job for `move-only`. The nightly/manual sweep remains enabled at `.github/workflows/mutants.yml:127`. Required checks and the §14.6–§14.7 abuse-case tests are unchanged. The diff introduces no dependencies, executable interpolation of label text, permission changes, or action-pin changes affecting §14.5 Supply-chain compromise or §14.9 Build / release integrity (ADR-0030). No missing abuse-case test or threat-model update is warranted.

Reading review only; no build or tests run. `check-gates.json` reports a worktree-reconstruction failure because the lane was busy, with no gate-log reference; passing verification is not established by that evidence. The changed hunks were grounded directly on the target source.

<!-- pdca:leaf-complete -->

## 6. NEEDS-HUMAN — items the human must clear before sign-off
- [ ] C4 Verification (red→green) — Re-run the reconstruction gate when its lane is free — the frozen failure has no `log` key or captured log, so its host-state result remains unresolved despite successful independent patch application and static red→green (`check-gates.json:33`, `check-gates.json:37`; `reviewer-evidence.log:7`, `reviewer-evidence.log:17`).
- [ ] T3 Runtime — Confirm label addition skips and label removal starts `mutants-pr` on GitHub — the hosted Actions dependency was not exercised with this patch, so the positive evidence rests on static configuration checks and documented semantics (`.github/workflows/mutants.yml:51`, `.github/workflows/mutants.yml:68`; `brief.md:16`).
- [ ] Validation — fitness-to-purpose — Accept reviewer certification of semantic equivalence and deferring mutation feedback to the nightly sweep for these PRs — an incorrectly applied label would suppress useful pre-merge feedback (`.github/workflows/mutants.yml:35`, `.github/workflows/mutants.yml:38`).
- [ ] **The C4 red is a harness fault, not evidence about the fix.** The `worktree-mismatch` row in `check-gates.json` says "lane wyrd.pdca-wt is busy … refusing to reconstruct", and this round has no `gate-logs/` directory. I rebuilt the worktree myself. At `$PDCA_TARGET` (base `c4644a2`), `git diff` is byte-identical to `patch.diff`. It touches only `.github/workflows/mutants.yml` (+8/−2). The YAML parses with `yaml.safe_load`. `types` is `[opened, reopened, synchronize, labeled, unlabeled]` (`mutants.yml:51`), and `if:` is exactly the brief's expression (`mutants.yml:68`). These are unchanged: `mutants-full` `if:` (`mutants.yml:128`), `concurrency` (`mutants.yml:59-61`), the timeout (`mutants.yml:72`) and every step. Re-run C4 once the lane is free before treating `overall: fail` as meaningful.
- [ ] **Red→green can't be observed at Check (posture b), so this verdict is provisional. The planned GitHub check also skips the path that matters most.** The brief's sign-off test (label the fix PR → skipped; unlabel → runs) only exercises `labeled`/`unlabeled` payloads. #1139's splits are decided on `opened`, and on every later `synchronize` such as a review-fix push, with the label already in `github.event.pull_request.labels` (`mutants.yml:68`). The fix PR's own label toggle never covers that path. Add one step to sign-off: with `move-only` on, push one more commit and confirm `mutants-pr` still shows *skipped*. (Unlabelled, the fix PR has no `.rs` in its diff, so `--in-diff` finds no mutants. "It must run" therefore only shows as *not skipped*. That is enough.)
- [ ] **Label changes now restart `mutants-pr` on unlabelled PRs, which contradicts the brief's "runs the job exactly as today".** `mutants.yml:51` fires the workflow on *every* `labeled`/`unlabeled`, not just `move-only`. The workflow-level `concurrency` (`mutants.yml:59-61`: `group: mutants-${{ github.ref }}`, `cancel-in-progress: true`) cancels the in-progress run as soon as the new run is queued, before any job `if:` is evaluated. Concrete case: an unlabelled PR has about 150 mutants (about 20 min, per `mutants.yml:70-71`). A maintainer adds `area:metadata` at minute 18. Run 1 is cancelled and run 2 starts from zero, so results land around minute 38 and runner minutes roughly double. Every further label edit repeats this. Dependabot PRs (`.github/dependabot.yml:10,53,60`) probably also get extra runs from their default labels; these are cheap because they have no `.rs` diff. This cannot be fixed inside `if:`. Narrowing to `github.event.label.name == 'move-only'` would be *worse*: the unrelated-label run would still cancel run 1 and then skip, leaving no completed `mutants-pr` for that SHA behind a green-looking "skipped". The builder's choice is the right one within scope. Avoiding the restart needs job-level concurrency or a group keyed on the event action, and the brief rules out touching `concurrency`. Decide whether to accept this or file a follow-up next to #1123.
- [ ] **Labelling a closed or merged PR now starts `mutants-pr`.** `pull_request`/`labeled` fires whatever the PR's state, and `mutants.yml:68` doesn't check `github.event.pull_request.state`. Concrete case: add any non-`move-only` label to the merged #1144. The job checks out the PR's last test-merge SHA, or fails at checkout if GitHub has dropped `refs/pull/1144/merge`. It then diffs that against *current* `origin/main` (`mutants.yml:99-100`). The `+` side of that diff is the pre-image of every PR merged since, so the job mutation-tests other PRs' code and can hit the 30-min cancel. That is a failed check that says nothing about the PR it reports on, which is the brief's own invariant. The fix is one clause (`&& github.event.pull_request.state == 'open'`), but the brief says "Use the expression …" verbatim, so the change needs human approval. Impact is low (a check on a closed PR, wasted minutes). I could not observe the exact failure mode here.
- [ ] C4 Verification (worktree mismatch) FAILED (gating) — issue_1147: lane wyrd.pdca-wt is busy (another Do or gate run holds it) — refusing to reconstruct under a live run; retry when it finishes.

## 7. Proven / not proven
- Proven by which oracle: gates overall = fail (stub oracles).
- Unproven / needs manual run: anything flagged in §6.

## 8. Ready-to-ship attachments
- patch.diff
- tracker-comment.md     (ALWAYS, every tracker item)
- build-notes.md         (builder rationale — for the human, not the reviewer)

## 9. Check sign-off                     ← human completes Check here
- Disposition confirmed / overridden:
- Outcome: iterated-to-Do
- Iteration delta (if iterating): Two real findings, plus one harness fault. (1) Any label event now re-triggers the workflow on unlabelled PRs, and the workflow-level concurrency (cancel-in-progress) then cancels a running mutants-pr. (2) Labelling a closed or merged PR starts mutants-pr. Fix both, per the amended Scope and Success criterion in the brief. C4's lane-busy failure was a harness fault (concurrent runs), not about the patch.
- By / date: Eduard Ralph / 2026-12-06

## 10. Act candidates (hints for the next Act review)
- (empty is the common case)
