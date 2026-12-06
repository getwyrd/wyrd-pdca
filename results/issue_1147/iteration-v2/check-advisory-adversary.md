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
