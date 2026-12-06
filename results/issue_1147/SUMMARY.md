# Result — issue 1147 / mutants-pr-skip-move-only

## 1. Spec (from brief.md)              ← Check verifies against THIS
- Defect: `mutants-pr` (`.github/workflows/mutants.yml:61-62` on origin/main c4644a2) runs `cargo mutants --in-diff` on every PR. On a move-only refactor every moved line counts as new code, so the job tests hundreds of mutants of unchanged code and GitHub cancels it at its 30-minute limit (`mutants.yml:64-66`). A cancelled job shows as a failed check, even though the step is `continue-on-error` (`mutants.yml:88`). #1144 found 612 mutants and was cancelled; #1145 failed the same way (both verified as timeouts, not the OOM-style cancel of `mutants.yml:35-41`; see **Evidence**); #1148 and #1149 (the other #1139 splits) carry the label `move-only`, which today changes nothing. The result such a run would give is about existing code under the existing suite, and the nightly `mutants-full` sweep already measures that.
- Success criterion: `.github/workflows/mutants.yml` behaves as the **Event table** below says, in every row: whether `mutants-pr` runs or is skipped, which concurrency group the run lands in, and what that run may cancel. Concretely: (1) the `pull_request` trigger `types` (`mutants.yml:45`) are `opened, reopened, synchronize, labeled, unlabeled`; (2) `mutants-pr` runs only on a `pull_request` event whose PR does not carry `move-only`, and on a label event only when the label is `move-only` and the PR is open (an `unlabeled move-only` on an open PR); (3) the workflow-level concurrency group (`mutants.yml:53-55`) stays `mutants-${{ github.ref }}`, with `cancel-in-progress: true`, for every run EXCEPT a label event that is not "`move-only` on an open PR". Each of those excepted runs gets the group **`mutants-label-<github.run_id>`** (group **U**, defined in the Event table notation), so it never cancels anything and is never cancelled. Specifically, a label event on a closed or merged PR never lands in `mutants-refs/heads/<base>` (hole 1), and U never equals the group of a sweep dispatched on any branch, including one named like `main-<run_id>`; (4) `mutants-full` (`mutants.yml:119-186`), every step of `mutants-pr` (`mutants.yml:67-117`) and its `timeout-minutes: 30` are byte-unchanged; (5) the header comment (`mutants.yml:20-41`) gains one short paragraph saying what the label means (the PR only relocates code, which a reviewer checks with `git diff --color-moved`), why skipping is safe (the nightly sweep still covers the moved code), and that it is a claim the author must remove if a later push changes behaviour. The concurrency block gets a comment explaining the exception in (3) and why it exists: the group cancels before any job's `if:` is evaluated, and a merged PR's events carry the base branch as `github.ref`.
- Repo + branch target: getwyrd/wyrd @ main (line numbers are origin/main c4644a2)
- Scope: `.github/workflows/mutants.yml` only: the `pull_request` trigger types (`:45`), the `concurrency.group` expression (`:54`; `cancel-in-progress: true` stays), the `mutants-pr` job's `if:` (`:62`), and comments (header `:20-41`, plus short comments at the changed blocks). Built to the Event table and to the recommendation in the Open decision below (option A). / out of scope: any `mutants-pr` step, its timeout or permissions; `mutants-full` and its `if:`; any other workflow; `permissions:`; the PDCA harness (publisher/branch naming); Rust code; #1123's other timeout causes (large or stacked PRs that really change code).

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
- T4 batched multi-pass rubric review (3x codex, union, triaged): pass — review-branch: 0 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/development/wyrd/wyrd-pdca/results/issue_
- T4 contribution artifacts complete (user-impact opener + tracker id in both): deferred — pr-description.md not drafted yet — the substantive T4 audit of the contribution artifacts runs at publish
- T4 tikv feature compiles (crate + server selection arms): pass —     Finished `dev` profile [unoptimized + debuginfo] target(s) in 11.13s
- T5 Judgment: none — reviewer + human sign-off
- T5 judgment: → see §5.

## 5. Advisory review (artifact-only, decorrelated)
Reviewer ran without build-notes.md. Summary:

Review #1147: skip per-PR mutation testing for `move-only` refactors without letting unrelated or closed-PR label events cancel useful runs; no implementation defect found, with live GitHub validation still owed.

| Item | Verdict | Basis |
|------|---------|-------|
| C1 Spec | PASS | The agreed event table makes skip/run behavior and cancellation boundaries falsifiable; option A already settles the creation-time cancellation tradeoff (brief.md:30, brief.md:61; target/.github/workflows/mutants.yml:54). |
| C2 Reproduction (red pre-fix) | PASS | Stashing the patch reproduced 24 mismatches in 35 concrete cases, including mutation jobs running on labeled refactors and missing label triggers (reviewer-rerun.log:10, reviewer-rerun.log:46; target/.github/workflows/mutants.yml:89). |
| C3 Change | PASS | The change stays within the agreed workflow-only scope; all job execution steps, timeout, and the full sweep remain byte-identical to the base (reviewer-rerun.log:1; target/.github/workflows/mutants.yml:94, target/.github/workflows/mutants.yml:152). |
| C4 Verification (red→green) | NEEDS-HUMAN | Confirm V2–V5 on GitHub and accept frozen CI evidence for the disposable-index limitation — scheduler behavior remains unexercised despite 35/35 expression cases, and the local full gate cannot reproduce the submodule pin (reviewer-rerun.log:99; reviewer-ci-tail.log:86; brief.md:18; target/.github/workflows/mutants.yml:70). |
| C5 Causal adequacy | PASS | Excluding author-declared relocations addresses the agreed source of redundant mutation work while retaining nightly coverage; this is event selection, not a capability probe hiding an eager-load defect (target/.github/workflows/mutants.yml:35, target/.github/workflows/mutants.yml:89, target/.github/workflows/mutants.yml:153). |
| T1 Structure | PASS | Workflow-level isolation covers cancellation before job selection; no new permissions, dependencies, or execution seam enter the repository (target/.github/workflows/mutants.yml:59, target/.github/workflows/mutants.yml:70). |
| T2 Shape | PASS | The three changed control sites and their comments express the scoped policy; parsing, whitespace, and spelling checks pass, and the existing job bodies are preserved (target/.github/workflows/mutants.yml:35, target/.github/workflows/mutants.yml:71, target/.github/workflows/mutants.yml:87; reviewer-rerun.log:102). |
| T3 Runtime | PASS | Evaluated group strings isolate exempt label events from PR and sweep groups, including dispatch on `main-123`; all other workflow group namespaces were checked, while live scheduling remains the C4 obligation (target/.github/workflows/mutants.yml:75; reviewer-rerun.log:74, reviewer-rerun.log:92). |
| T4 Contribution | N/A | Contribution artifacts are intentionally drafted later; their substantive audit must rerun at publish, so the deferred row is neither verified nor an unresolved defect (gate-logs/T4-contribution.log:10). |
| T5 Judgment | PASS | Affected-path history and closed/rejected PR file lists reveal no prior rejected equivalent; the agreed trusted-label policy and option A remain settled, with no scope expansion (reviewer-prior-art.json:2, reviewer-prior-art.json:149, reviewer-prior-art.json:402; brief.md:61; target/.github/workflows/mutants.yml:39). |
| Validation — fitness-to-purpose | NEEDS-HUMAN | Confirm V1's user-visible check rollup meets the intended outcome — a locally skipped condition does not prove that the creation-time cancelled check is superseded; use the brief's agreed fallback if it remains visible (brief.md:18, brief.md:66; target/.github/workflows/mutants.yml:35). |

The independent red→green result supports the implementation, but does not discharge the GitHub control-plane dependency. The disposable target matched both blob IDs in `patch.diff` (`2857b3f` → `9d58c50`); the workflow itself is current; the disposable Git-index limitation is recorded below. I stashed the workflow, evaluated the base, popped the stash, and evaluated the restored workflow using GitHub's `@actions/expressions` 0.3.62 library with expressions extracted from parsed YAML. The base failed 24/35 cases; the patch passed 35/35. These cover every applicable brief row, expanded closed/merged and label-presence combinations, mixed-case labels, and branch/tag namespace collisions. Rows 3, 6, and 9 are N/A because the specified events cannot occur. `reviewer-rerun.log:63` records the green cases; `pdca-reviewer-1147-tools/rerun.py` reproduces both legs. The final workflow hash is unchanged and the stash is empty.

The evaluator checks operand-returning Boolean operators, case-insensitive label comparisons, and missing schedule/dispatch payload properties using the library rather than a translation into another language. The separate `mutants-label-` and `mutants-refs/` prefixes cannot collide under case-insensitive group matching. These conclusions use GitHub's [expression rules](https://docs.github.com/en/actions/reference/workflows-and-actions/expressions), [context definitions](https://docs.github.com/en/actions/reference/workflows-and-actions/contexts), and [concurrency semantics](https://docs.github.com/en/actions/how-tos/write-workflows/choose-when-workflows-run/control-workflow-concurrency). They are expression-level evidence, not an observed Actions run.

The frozen gates support only the checks their output actually records:

- **C4-ci — PASS:** the captured run executes spelling/docs checks, guards, formatting, clippy, build, tests, dependency scans, conformance, and DST, ending with `xtask ci: all checks passed` (gate-logs/C4-ci.log:11, gate-logs/C4-ci.log:4586, gate-logs/C4-ci.log:4640, gate-logs/C4-ci.log:5297). Existing advisory-allowance warnings do not indicate a workflow defect (gate-logs/C4-ci.log:4598).
- **C4-verify, C4-diff-cov, C5-mutants — N/A for this surface:** their successful exits report no changed crate/production Rust/mutation subject; none establishes workflow behavior (gate-logs/C4-verify.log:10, gate-logs/C4-diff-cov.log:10, gate-logs/C5-mutants.log:11).
- **T4-batch-review — PASS as recorded:** all three review passes report no findings; the log supplies status, not an additional executable workflow test (gate-logs/T4-batch-review.log:10).
- **T4-contribution — N/A:** publish owns the substantive rerun because `pr-description.md` is not drafted yet (gate-logs/T4-contribution.log:10).
- **host-tikv — PASS, independently rerun:** both feature-enabled clippy invocations finish successfully in the supplied target as well as the frozen run (reviewer-tikv.log:105, reviewer-tikv.log:206; gate-logs/host-tikv.log:111, gate-logs/host-tikv.log:210).

The independent full-CI rerun was not green: `cargo xtask ci --help` executed the complete CI command (the trailing flag was ignored) and reported a workspace-test failure plus a missing advisory-database gitlink (reviewer-ci-tail.log:86). Both `git ls-files --stage -- .github/advisory-db` and `git ls-tree HEAD -- .github/advisory-db` return no entry in this synthetic target, although `.gitmodules` declares it. The unchanged pin check requires that index entry (target/xtask/src/main.rs:2012), and the unchanged test asserts it (target/xtask/tests/advisory_db.rs:65). A separately captured workspace-test rerun identifies exactly that test and missing entry as the failure (reviewer-workspace-tests.log:3591); the missing entry is already absent in HEAD, before this patch. This is a disposable-checkout caveat, not a workflow-patch defect; the frozen gate shows the real pin was fetched and the full gate passed (gate-logs/C4-ci.log:4593, gate-logs/C4-ci.log:5297).

The instance-root wrappers were not assumed to exist in the target. Every named frozen log was readable. No `INTEGRATION.md` exists in the supplied target; the supplied rubric and target `AGENTS.md` were applied. For workflow-specific rubric coverage, there are no path filters to narrow these events, no feature-matrix or diff-filter changes, and the complete nightly matrix and job bodies remain unchanged.

The prior-art check was by affected path, not merely by title. The [path-filtered history](https://api.github.com/repos/getwyrd/wyrd/commits?sha=c4644a2d92a3a4058684ecf9b65172e86ca5b54b&path=.github%2Fworkflows%2Fmutants.yml&per_page=100) returned 24 commits, including the prior timeout/parallelism adjustment. The closed/unmerged search returned 25 candidates with `incomplete_results: false`; I fetched every candidate's changed filenames. Only #1077, #794, #786, #781, and #714 touched this path, and their file patches only update install-action versions. Queries, file lists, and those patches are preserved in `reviewer-prior-art.json`. This does not re-open the earlier rounds' accepted tradeoffs.

The remaining human work is concrete and is already specified by the brief; this artifact-only review did not publish a branch, change labels, or dispatch production workflows. Even though `brief.md:16` lists no external dependencies, the scheduler and check-rollup service are unexercised dependencies for the live acceptance criteria. Run the following on the fix's draft PR, retaining run IDs, job conclusions, and event timestamps:

1. **V1 / fitness:** at publication use `gh pr create -R getwyrd/wyrd --draft --base main --head <head> --label move-only`. Inspect `gh pr checks <PR> -R getwyrd/wyrd` and the PR's Checks/merge-box UI after the opened and labeled runs settle. Confirm the latest `mutants-pr` is skipped and the cancelled opened run does not leave the rollup red. If it does, record the brief's agreed acceptance/follow-up disposition; do not broaden this patch.
2. **V2:** push the next review commit while `move-only` remains attached. Use `gh run list -R getwyrd/wyrd --workflow mutants.yml --branch <head> --event pull_request --json databaseId,status,createdAt`, then `gh run view <run-id> -R getwyrd/wyrd --json jobs`. The synchronize run's `mutants-pr` must be skipped.
3. **V3:** run `gh pr edit <PR> -R getwyrd/wyrd --remove-label move-only`. Record the new run ID and confirm its `mutants-pr` starts using the commands above.
4. **V4:** while that job is confirmed `in_progress`, add an existing unrelated label with `gh pr edit <PR> -R getwyrd/wyrd --add-label <unrelated-label>`. The new run must skip all jobs, and the recorded V3 job must finish without cancellation. Retrieve `gh api repos/getwyrd/wyrd/issues/<PR>/events --paginate`; the label event's `created_at` must fall between that job's `startedAt` and `completedAt`. Otherwise repeat V3–V4; a non-overlapping trial is inconclusive.
5. **V5, after human-controlled merge:** start `gh workflow run mutants.yml -R getwyrd/wyrd --ref main`, record the sweep ID and confirm it is running, then add `move-only` to the merged PR with `gh pr edit <PR> -R getwyrd/wyrd --add-label move-only`. Confirm the label run skips its jobs and the recorded sweep is not cancelled; retain timestamps showing the overlap.

<!-- pdca:leaf-complete -->

### Advisory — adversary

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

### Advisory — code-review

- No findings on either lens: no introduced correctness bugs or actionable reuse, simplification, or efficiency issues in `.github/workflows/mutants.yml:54`, `.github/workflows/mutants.yml:71`, or `.github/workflows/mutants.yml:87`. The trigger, job guard, and concurrency groups match the brief's realizable event cases, including closed/merged PRs and branch-name collision cases.

Validation: YAML parses; local expression evaluation covered case-insensitive labels and absent non-PR fields. The supplied diff matches the target, and both job bodies remain byte-unchanged. Frozen gates pass; Rust-specific checks are inapplicable to this diff. Live GitHub rollup/cancellation checks remain deferred as specified in the brief.

<!-- pdca:leaf-complete -->

### Advisory — security-review

Assets and boundaries: none of the runtime assets or trust boundaries in §14.1–14.2; only CI mutation-testing scheduling (§14.9).

No security findings. This diff has no runtime security effect and introduces no unaccepted weakening of a threat-model defence.

- `.github/workflows/mutants.yml:35` and `.github/workflows/mutants.yml:87`: the trusted `move-only` label skips only the experimental per-PR mutation job, as explicitly accepted in the brief. The comment requires removing the label after behavioural changes. The nightly sweep remains enabled at `.github/workflows/mutants.yml:152`; the abuse-case assertions and their regular test execution are unchanged (§14.6–14.7; §14.9 CI security workflows).
- `.github/workflows/mutants.yml:71`: unrelated label events and all closed/merged-PR label events use `mutants-label-<run_id>`, separate from `mutants-refs/...`. They cannot cancel the nightly/manual sweep through the shared base ref, including the brief's branch-name collision case. The new label triggers at `.github/workflows/mutants.yml:54` introduce no shell interpolation or privileged execution (§14.9 CI security workflows).
- `.github/workflows/mutants.yml:60` and `.github/workflows/mutants.yml:99`: read-only permissions, SHA-pinned actions, and disabled checkout credential persistence remain intact. No dependency, build step, required check, or supply-chain gate changes (§14.5 Supply-chain compromise; §14.7 Supply-chain; §14.9 Build / release integrity; ADR-0030). No threat-model update or additional security abuse-case test is warranted by this diff.

Reading review only. Frozen gate evidence reports the dependency walls passing; per-fix verification, diff coverage, and mutation checks have no applicable Rust changes. Those results do not prove GitHub event/concurrency behaviour; live verification remains as specified in the brief. No builds or tests were run for this review.
<!-- pdca:leaf-complete -->

## 6. NEEDS-HUMAN — items the human must clear before sign-off
- [x] C4 Verification (red→green) — Confirm V2–V5 on GitHub and accept frozen CI evidence for the disposable-index limitation — scheduler behavior remains unexercised despite 35/35 expression cases, and the local full gate cannot reproduce the submodule pin (reviewer-rerun.log:99; reviewer-ci-tail.log:86; brief.md:18; target/.github/workflows/mutants.yml:70).
- [x] Validation — fitness-to-purpose — Confirm V1's user-visible check rollup meets the intended outcome — a locally skipped condition does not prove that the creation-time cancelled check is superseded; use the brief's agreed fallback if it remains visible (brief.md:18, brief.md:66; target/.github/workflows/mutants.yml:35).
- [x] **The extra `mutants` runs can crowd out the nightly-failure reporter (an existing race the patch makes more likely; low severity; outside this bundle's scope).**
- [x] **No gate reads this file, and the green rows overclaim.**
- [x] **The timeout diagnosis and tracker requirements are not independently supported by the supplied record.** `notes.json` and `sources/` are absent. `brief.md:5` attributes #1144/#1145's cancellations to the 30-minute limit, `brief.md:8` invokes the issue's “Done when” without quoting it, and `brief.md:18` relies on an unavailable prior patch. The target confirms the diff-based invocation and timeout (`$PDCA_TARGET/.github/workflows/mutants.yml:94`, `:101`, `:66`), but also documents a distinct cancellation cause explicitly described as “NOT a TIMEOUT” (`:35–41`). That does not disprove this diagnosis; it prevents establishing it from cancellation alone. Revise the brief to carry the relevant tracker quotes, timeout evidence and prior-review constraints, distinguishing verified observations from assumptions.
- [x] **The proposed “unique” concurrency-group example can collide with a sweep.** `brief.md:25` suggests `mutants-<github.ref>-<run_id>` and promises it “never equals any other run's group”; `brief.md:18` endorses that same shape. For a merged-PR label event with ref `refs/heads/main` and run ID `123`, it yields `mutants-refs/heads/main-123`. A manual sweep dispatched on the valid branch `main-123` gets exactly that group under row 21 (`brief.md:49`) and the preserved target rule (`$PDCA_TARGET/.github/workflows/mutants.yml:54–55`). This is a counterexample to the promised isolation, not evidence that such a collision has already occurred. Specify a separate namespace for exempt label runs, such as `mutants-label-<run_id>`, and include this collision case in the review criteria instead of endorsing the suffix-only shape.
- [x] **V4 can pass without exercising the cancellation behavior it is supposed to verify.** `brief.md:17` says V3's no-Rust-diff run “passes quickly,” then V4 adds an unrelated label and checks that no run was cancelled. Nothing requires the V3 run still to be active, although row 14 specifically promises that “a running mutants-pr continues” (`brief.md:42`). A bad group assignment could therefore pass this live check when there is nothing left to cancel. Require recording an in-progress `mutants-pr` run ID before applying the unrelated label, then checking that the same run continues or finishes uncancelled; classify a trial where it finishes before the label event as inconclusive.

## 7. Proven / not proven
- Proven by which oracle: gates overall = pass (stub oracles).
- Unproven / needs manual run: anything flagged in §6.

## 8. Ready-to-ship attachments
- patch.diff
- tracker-comment.md     (ALWAYS, every tracker item)
- build-notes.md         (builder rationale — for the human, not the reviewer)

## 9. Check sign-off                     ← human completes Check here
- Disposition confirmed / overridden: accepted. §6 cleared:
  (1) C4 verification, (2) fitness for purpose and (4) "no gate reads this file": accepted as checked locally. No local gate parses mutants.yml. The evidence is the row-by-row evaluation of the brief's 21-row Event table against the patched `if:` and concurrency group, written by Do and repeated independently by the adversary. Live behaviour is deferred to the human's checks V1–V5 on the fix's own PR, before merge (V1–V4) and after it (V5). If V1 shows the creation-time cancelled run staying visible, option E is the agreed follow-up.
  (3) Reporter race: real, low severity, already present today, and outside this bundle's scope. Filed as getwyrd/wyrd#1161.
  (5)–(7) are the plan-reviewer's findings on the round-2 brief. The revised brief resolves them: it quotes the tracker and the "exceeded 30m0s" annotations (brief.md:6), uses the separate `mutants-label-<run_id>` namespace with the collision case excluded (brief.md:26, and in the patch), and requires V4 to record a run that is still in progress, marking the trial inconclusive otherwise (brief.md:18).
- Outcome: merged-wider
- Iteration delta (if iterating):
- By / date: Eduard Ralph / 2026-12-06

## 10. Act candidates (hints for the next Act review)
- Plan advisory: 3 finding(s); brief revised: yes (plan-advisory-*.md)
- (empty is the common case)
