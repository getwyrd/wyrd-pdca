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
