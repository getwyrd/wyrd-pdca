## Summary
**User impact:** a pull request that only moves code, such as splitting one large
file into several, shows a red `mutants-pr` check that has nothing to do with the PR.
The job treats every moved line as new code, tests hundreds of mutants of code that
did not change, runs into its 30-minute limit and is cancelled, and a cancelled job
shows as a failed check. #1144 (612 mutants) and #1145 both failed this way. The
`move-only` label already exists for such PRs but today changes nothing.

This PR makes the `move-only` label skip the per-PR mutation job. Removing the label
runs it again. Unlabelled PRs are unaffected, and the nightly full sweep still
mutation-tests the moved code.

This was reported in issue #1147 (follow-up to the timeouts tracked in #1123).

## What to look at
- One file changes: the mutation-testing workflow. Three settings change: which PR
  events start it, the job's run condition, and how runs are grouped for cancellation.
  The rest is comments.
- The grouping change is the part worth a careful read. GitHub cancels an older run in
  the same group **before** it checks whether any job should run. So the new label
  events must not share a group with a real mutation run unless they are meant to
  replace it.
- How to try it: label a draft PR `move-only` and `mutants-pr` shows as skipped.
  Remove the label and it runs. Add an unrelated label while it runs and the running
  job is not cancelled.

## Root cause
`mutants-pr` runs `cargo mutants --in-diff` on every PR and nothing turned it off for
a pure move, so a large relocation always ran into the 30-minute job limit. The
workflow could not react to the `move-only` label anyway: it was not triggered by
label events, and its single `mutants-<ref>` concurrency group meant any new run
would cancel whatever was in that group.

## Fix
All changes are in `.github/workflows/mutants.yml` (line numbers on `main` @ c4644a2):
- **Triggers** (`:45`): `pull_request` types gain `labeled` and `unlabeled`.
- **Job condition** (`:62`): `mutants-pr` runs only on a `pull_request` event whose PR
  does not carry `move-only`. On a label event it runs only when `move-only` is
  *removed* from an *open* PR. No other label event starts it, including any label
  event on a closed or merged PR.
- **Concurrency group** (`:53-55`): unchanged (`mutants-<github.ref>`,
  `cancel-in-progress: true`) for every run except a label event that is not
  "`move-only` on an open PR". That run gets the group `mutants-label-<run_id>`, so it
  cancels nothing and is never cancelled. This prevents two problems. An unrelated
  label would cancel a running `mutants-pr`. A label added to a merged PR runs with
  the base branch as `github.ref`, so it would land in `mutants-refs/heads/main` and
  cancel the nightly or manual sweep. Every other group in the file begins
  `mutants-refs/`, and no other workflow's group begins `mutants-`, so
  `mutants-label-…` cannot match any of them. That rules out the
  `mutants-refs/heads/main-<run_id>` shape, which would match a sweep dispatched on a
  branch named `main-<run_id>`.
- **Comments**: a header paragraph says what the label means (the PR only relocates
  code; check with `git diff --color-moved`), why skipping is safe (the nightly sweep
  still covers the code), and that it is the author's claim, to be removed if a later
  push changes behaviour. Short comments at the trigger, group and `if:` explain each
  change.
- **Unchanged**: every `mutants-pr` step, its `timeout-minutes: 30`, and the whole
  `mutants-full` job.

Known side effects, accepted by design:
- Opening a PR with `gh pr create --label move-only` (or the web UI) applies the label
  in a second call a few seconds later. The run started by "opened" is therefore
  cancelled during setup and replaced by a skipped one. GitHub's APIs cannot apply a
  label when they create a PR.
- Every other label event creates a short run whose jobs are all skipped.
- `mutants-pr` is not a required check (`.github/required-checks.txt`), so neither of
  these can block a merge.

## Verification
- **Claim:** a PR carrying `move-only` skips `mutants-pr`, and an unlabelled PR runs it
  exactly as today. Removing the label from an open PR runs it again.
  **Checked:** the patched `if:` (`.github/workflows/mutants.yml:84-93` after the change;
  `:62` on `main`) was evaluated under GitHub's expression rules (case-insensitive
  string comparison, `&&`/`||` returning an operand, a missing property is null) for
  every combination of event (opened / synchronize / reopened / labeled / unlabeled /
  schedule / dispatch), label (`move-only`, other, none, case variants) and PR state
  (open / closed / merged): 31 cases, all as specified.
- **Claim:** no label event can cancel a running `mutants-pr` or the nightly/manual
  sweep, except adding `move-only` to an open PR, which is meant to cancel it.
  **Checked:** the patched `concurrency.group` (`:62-77` after; `:53-55` on `main`)
  evaluated for the same 31 cases. Exempt label runs give `mutants-label-<run_id>`. All
  other runs give the same string as today. The case of a merged-PR label with run id
  123 against a sweep dispatched on branch `main-123` gives two different groups. A grep
  of `group:` across `.github/workflows/*.yml` on `main` found no other group beginning
  `mutants-`.
- **Claim:** nothing else in the workflow changed.
  **Checked:** `main`'s `mutants.yml:63-187` and the patched `:94-217` are byte-identical,
  and so are lines 1-34. The patched file parses as YAML. `typos`, `gitleaks` and
  `git diff --check` are clean.
- **Red on `main`:** the same evaluation against `main`'s file fails 23 of 31 cases. A
  `move-only` PR still runs the job, and label events never trigger the workflow.
- **Test:** none. A workflow condition has no unit test in this repo, and no local
  harness runs GitHub Actions. Live confirmation happens on this PR before it is
  marked ready:
  1. Open it with the `move-only` label. The checks rollup shows `mutants-pr` as
     *skipped*. The run cancelled when the PR was opened is visible only in the Actions
     history. If the cancelled run still shows in the rollup, the agreed follow-up is to
     read the labels at run time instead, in a separate issue.
  2. With the label on, push a commit. `mutants-pr` is skipped.
  3. Remove the label. `mutants-pr` runs. This PR changes no Rust, so it finds no
     mutants and finishes quickly.
  4. While that run's `mutants-pr` is still in progress, add an unrelated label. A new
     run appears with every job skipped, and the running job is not cancelled. The label
     event's timestamp must fall between the job's start and end; if the job finished
     first, the trial is inconclusive, so repeat it.
  5. After merge, start a manual sweep on `main`, then label this merged PR `move-only`.
     The sweep is not cancelled.

Fixes #1147
