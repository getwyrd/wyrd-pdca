# Build notes — issue 1147 / mutants-pr-skip-move-only

Target: getwyrd/wyrd @ main, base `c4644a2`. Single file touched: `.github/workflows/mutants.yml`.

## Changes (line numbers on origin/main c4644a2)

1. `mutants.yml:45` — `types: [opened, reopened, synchronize]` →
   `[opened, reopened, synchronize, labeled, unlabeled]`, so adding/removing the
   `move-only` label re-runs the workflow and re-evaluates the job condition.
2. `mutants.yml:62` — `mutants-pr` `if:` becomes the brief's exact expression:
   `github.event_name == 'pull_request' && !contains(github.event.pull_request.labels.*.name, 'move-only')`.
   Steps, command, `timeout-minutes: 30` (`:66`) untouched, so an unlabelled PR runs exactly as today.
3. Header comment — new 5-line paragraph inserted after the "Two jobs, by trigger"
   block (after `:33`, before the `NOTE:` at `:35`) saying what the label means
   (PR only relocates code; reviewer checks with `git diff --color-moved`) and why
   skipping is safe (code unchanged; nightly `mutants-full` still covers it).

Not changed: `mutants-full` (its `if: github.event_name != 'pull_request'` already
excludes all PR events, including the new labeled/unlabeled ones), `concurrency`
(`:53-55`), any step, any other workflow, no Rust.

## Observations for the human (no action taken — out of scope per brief)

- With `labeled`/`unlabeled` in `types`, *any* label change on an unlabelled PR
  re-triggers the workflow; combined with `cancel-in-progress: true` on
  `mutants-${{ github.ref }}` (`:53-55`), that cancels an in-flight `mutants-pr` run
  and starts a fresh one. Net effect is a re-run (same result), not a failure — a
  cancelled run superseded by a new one in the same concurrency group is replaced in
  the checks list. Conversely, labelling a PR `move-only` mid-run cancels the running
  job and the new run skips it — which is the desired behaviour. Filtering on
  `github.event.label.name` was rejected: the brief prescribes the exact expression,
  and such a filter would make a non-`move-only` label event skip the job on an
  unlabelled PR, leaving a "skipped" check where a real result had been.

## Verification

- No test file: per the brief's Verification posture (b), a workflow condition has
  no local harness. Ran the Check-level checks instead:
  - YAML parses: `yaml.safe_load` → `pull_request.types = [opened, reopened, synchronize, labeled, unlabeled]`,
    `jobs.mutants-pr.if` = the brief's expression, `jobs.mutants-full.if` unchanged.
  - `git diff --stat`: only `.github/workflows/mutants.yml`, +8/−2.
  - Target pre-commit (`pre-commit run --files .github/workflows/mutants.yml`):
    secret-guard + gitleaks both Passed. The repo has no YAML formatter/linter hook.
- Refute-my-own-test:
  - (a) Genuine red? Not producible locally — no GitHub Actions harness (brief says so
    explicitly). Red is observable only on GitHub: pre-change, a `move-only` PR runs
    and is cancelled (#1144, #1145).
  - (b) Production path? The only production path is GitHub evaluating this workflow
    file; nothing here substitutes for it, and no stand-in test was fabricated.
  - (c) Fixture includes the fault? Only on the fix's own PR. Human steps: open the
    PR, label it `move-only` → `mutants-pr` must show **skipped**; remove the label →
    it must **run** (and finish as today). The `pull_request` run uses the PR's own
    workflow file, so this PR is its own test.
