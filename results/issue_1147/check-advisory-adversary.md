# Adversarial review — issue 1147 (mutants-pr skip on `move-only`)

**Bottom line:** I tried to refute the patched `if:` and `concurrency.group` against every row of the brief's Event table and **could not**. The patch does what the brief asks. The green gate rows prove nothing about this file. One cross-workflow problem the patch makes more likely (an existing race, not a new one) is flagged for a human decision. Line numbers refer to the patched file at `$PDCA_TARGET`.

## Refutation attempts that failed (the fix holds)

- **Event table, evaluated mechanically, not by eye.** I loaded `.github/workflows/mutants.yml:71-76` (group) and `:87-93` (`mutants-pr` `if:`) with PyYAML to get the folded strings exactly. I then ran them through a small evaluator written to GitHub's expression rules:
  - `&&` and `||` return one of their operands;
  - `==` on strings ignores case;
  - a missing property is null;
  - `contains` works over `labels.*.name`;
  - `format`.

  Result: rows 1, 2, 4, 5, 7, 8, 10 and 11–21 all match, plus variants (a mixed-case `Move-Only`, rows 15, 17 and 18 for an unmerged-closed PR, row 18 on a PR without `move-only`). That is 23 of 23. `mutants-full` (`:153`) runs only for rows 20 and 21.
- **The checker is not a tautology.** I made two changes to the patch and re-ran it:
  - Removing `&& github.event.pull_request.state == 'open'` from `:74` makes rows 11, 12 and 17 fail. Their group becomes `mutants-refs/heads/main`, which is round 2's hole 1.
  - Removing `!contains(...)` from `:89` makes rows 1, 4 and 7 fail.

  On the pre-fix base (`types: [opened, reopened, synchronize]`, `if: github.event_name == 'pull_request'`), rows 1, 4 and 7 run `mutants-pr` and rows 10–19 never trigger at all.
- **Group collisions (the brief's `main-123` case).**
  - Row 12 with run id 123 gives `mutants-label-123`.
  - A dispatch on `main-123` gives `mutants-refs/heads/main-123`.
  - A dispatch on a branch named `label-123` gives `mutants-refs/heads/label-123`.

  None of them collide. I grepped every `group:` in `.github/workflows/`: the prefixes are `ci-`, `elle-register-verdict-`, `fdb-…`, `integration-nightly-`, `report-nightly-failure-`, `tier1-/tier2-…`, `issue-triage-` and `issue-priority-`. None begins with `mutants-`, so the "never cancels anything, never cancelled" claim (`:68-69`) holds. `github.run_id` is a string in the `github` context, so `format` cannot turn it into exponent notation. A re-run keeps its run id but runs after the original attempt has finished, so it collides with nothing.
- **Other attacks with no finding:**
  - The YAML parses, and both block scalars fold to a single line, so no stray text sits outside the `${{ }}`.
  - The `if:` does not start with `!`.
  - `github.event.label.name` appears only in comparisons, never in a `run:` step, so it cannot inject anything.
  - `mutants-full` and every `mutants-pr` step are byte-identical to the base; the diff touches only the `types`, `group` and `if:` lines plus comments.
  - The package list matches between the PR job and the full sweep (`:133-140`, `:202-209`), so "the nightly sweep still covers the moved code" (`:38-39`) is true.
  - Dependabot's and bots' label events now land in group U instead of cancelling a running `mutants-pr`, which is better than before.

## Findings

- NEEDS-HUMAN [human] — **The extra `mutants` runs can crowd out the nightly-failure reporter (an existing race the patch makes more likely; low severity; outside this bundle's scope).**
  - **The setup.** `.github/workflows/report-nightly-failure.yml:28-32` listens for every completed `mutants` run, with no branch or event filter. It puts each listener run in one group, `report-nightly-failure-mutants` (`:45`), with `cancel-in-progress: false` (`:46`). It discards PR runs only in its job `if:` (`:54`).
  - **The race.** GitHub keeps at most one *pending* run per group, and a newly queued run cancels the pending one. That cancel happens when the run is queued, before any job `if:` is checked — the same mechanism this patch's own comment describes (`mutants.yml:64-65`).
  - **The concrete failing case.**
    1. The scheduled sweep fails, and its reporter run S goes pending behind an in-progress reporter run A.
    2. A burst of label events (for example `gh pr edit --add-label a,b,c`, on any open or merged PR) makes `mutants` runs that skip every job and finish within seconds. Each one queues a reporter run B.
    3. B cancels S, and B's own job is skipped because its event is `pull_request`.
    4. The nightly failure is never filed.
  - **What the patch changes.** Before the patch only opened, reopened and synchronize runs fed this group. Now every label event on any PR does too, and those runs finish almost at once, which is the back-to-back pattern the race needs.
  - **Uncertainty.** This is assumed from GitHub's concurrency docs, not tested live. The three runs have to line up within seconds, so the per-night odds are small, and a failure that keeps happening would still be filed the next night.
  - **Decision for a human.** Editing another workflow is out of scope (brief Scope), so the human should decide whether to file a follow-up. One possible fix is to key the reporter's group on `workflow_run.event == 'schedule'` so PR-driven runs get a unique group. This is the same class of bug the patch fixes, one workflow downstream.
- NEEDS-HUMAN [human] — **No gate reads this file, and the green rows overclaim.**
  - **What the gate rows say.** `check-gates.json` C4-verify says the change is "docs/CI only … the C4-ci gate covers it" (`gate-logs/C4-verify.log:10`). C4-diff-cov and C5-mutants report "no Rust" (`C4-diff-cov.log`, `C5-mutants.log:11`). The T4 batch review returned three passes with no findings, each with about 290–390 reasoning tokens (`T4-batch-review.log`).
  - **What C4-ci actually checks.** Nothing in `cargo xtask ci` parses or checks `mutants.yml`. The only xtask reference is the reporter's watched-list string `"mutants"` at `xtask/tests/consistency_ci_job.rs:424`. So "C4-ci covers it" is not true for this patch.
  - **The real evidence.** It is the Event-table evaluation, which I reproduced independently, plus the human checks V1–V5 the brief defers to GitHub. Until those run, the verdict depends on these assumptions:
    - the `labeled` payload's `pull_request.labels` already includes the new label (rows 10 and 13);
    - `unlabeled` already excludes it (row 16);
    - closed and merged PRs still send label events (rows 11, 12, 15, 17, 19).
  - **Why it matters later.** This bundle failed twice on exactly this expression, and nothing would catch a later edit that brings back rows 12/17. The repo already has a pattern of xtask tests that read workflow YAML (`xtask/tests/fdb_harness.rs:962`, `xtask/tests/consistency_ci_job.rs:39-40`). A text pin on `mutants-label-` and the `state == 'open'` guard is cheap. Rust code is out of this bundle's scope, so whether to add one is a follow-up decision.
- *(Note, not for decision)* The header says "if a later push changes behaviour, remove the label and mutants-pr runs again" (`mutants.yml:39-40`). That is literally true, but on a real move-only diff it brings back the original failure. The un-labelled run gets the same `--in-diff` over every moved line, so a PR like #1144 times out at 30 minutes again (#1123). The brief mandated this wording (criterion 5). Better advice would be to split the behaviour change into its own PR. This is a wording change, not a logic defect.
- *(Note, not for decision)* Option A (the human picked it on 2026-12-06) depends on GitHub creating the `opened` run before the `labeled` run. If they were ever created in the opposite order, the `opened` run would be the survivor and would hit the original timeout. A single V1 trial cannot rule that out. There is a manual recovery: remove `move-only` (row 16, which cancels the doomed run), then add it again (row 10). I am not re-raising the choice of option, which is settled.

<!-- pdca:leaf-complete -->
