Issue #289 review: removing GitHub expressions from workflow shell scripts passes local verification; GitHub runtime confirmation and fitness-to-purpose remain human decisions.

| Item | Verdict | Basis |
|------|---------|-------|
| C1 Spec | PASS | The hardening invariant, four affected expressions, permitted context fields and behavior-preservation requirement are explicit and testable; `brief.md:15`, `brief.md:33`. |
| C2 Reproduction (red pre-fix) | PASS | Independently stashing the workflow fix while retaining the regression test produced exactly four original interpolation diagnostics and one failing test; `reviewer-red-green.log:20`, `reviewer-red-green.log:31`. |
| C3 Change | PASS | All four script interpolations are removed within the specified three-file scope, and the standing workflow rule is documented; `.github/workflows/mutants.yml:137`, `.github/workflows/mutants.yml:235`, `.github/workflows/mutants.yml:285`, `AGENTS.md:96`. |
| C4 Verification (red→green) | PASS | Restoring the patch produced four passing tests; independent formatting, focused Clippy and parsed workflow checks also passed, consistent with the frozen full-gate evidence; `reviewer-red-green.log:62`, `reviewer-validation.log:14`, `gate-logs/C4-ci.log:6609`. |
| C5 Causal adequacy | PASS | The change removes context substitution from shell source, addressing the stated cause without a capability probe or symptom guard; the shard argument expands before the scoped command starts; `.github/workflows/mutants.yml:139`, `.github/workflows/mutants.yml:235`. |
| T1 Structure | PASS | The regression remains independently compilable on the pre-fix tree, introduces no library dependency, and scans both workflow extensions with explicit parse failures; `xtask/tests/workflow_run_expressions.rs:14`, `xtask/tests/workflow_run_expressions.rs:535`, `xtask/tests/workflow_run_expressions.rs:555`. |
| T2 Shape | PASS | Parsed comparison confirms that triggers, filters, permissions, the feature/shard matrix and other step fields retain their base values; all three edited scripts pass Bash syntax checking; `reviewer-workflow-check.log:2`, `reviewer-workflow-check.log:5`. |
| T3 Runtime | NEEDS-HUMAN | Confirm fetch/diff, scoped shard execution and report discovery in GitHub Actions — that runtime was not exercised; local checks and the observed unpatched-base run cannot establish those outcomes, especially with continue-on-error; `brief.md:54`, `reviewer-runtime.log:15`, `.github/workflows/mutants.yml:213`. |
| T4 Contribution | PASS | Prior art was independently checked by all three affected paths against merged history and all 28 closed/unmerged PR file lists; the five workflow overlaps are version bumps, and frozen multi-pass review is clean; `reviewer-prior-art.log:1`, `reviewer-prior-art.log:4`, `gate-logs/T4-batch-review.log:13`. |
| T5 Judgment | PASS | No implementation defect was established in the specified cases: rerun tests distinguish script comments from other fields, cover nested steps, and reject unsupported structures explicitly; `xtask/tests/workflow_run_expressions.rs:582`, `xtask/tests/workflow_run_expressions.rs:641`, `xtask/tests/workflow_run_expressions.rs:697`. |
| Validation — fitness-to-purpose | NEEDS-HUMAN | Accept the hardening benefit, ownership of the deliberately limited YAML reader, and the T3 follow-up obligation — regression success alone does not establish operational or maintenance fitness; `brief.md:54`, `xtask/tests/workflow_run_expressions.rs:10`. |

No patch defect was established. The independent regression result supports the fix, the parsed workflow comparison supports its narrow scope, and the remaining uncertainty concerns execution on GitHub Actions.

Source citations resolve inside the supplied disposable `$PDCA_TARGET`; evidence-log and brief citations resolve in this review directory. The target base identifies `e343dac513e6a2908fc2078859f56b74cea8630b`, matching the brief. Stash/pop restored all three patch files byte-for-byte (`reviewer-red-green.log:50`), and the final whitespace check passed. The independent PyYAML scan found zero expressions across 73 scripts in 21 workflow files (`reviewer-workflow-check.log:6`).

The broader gates are supported by frozen logs; they were not independently rerun through the instance-scoped wrappers. Their dispositions are:

- **C4-ci — PASS, recorded evidence:** the log contains formatting, workspace Clippy/build/tests, dependency checks, conformance and DST; all 280 test-result summaries report zero failures, and the final result is successful (`gate-logs/C4-ci.log:30`, `gate-logs/C4-ci.log:5885`, `gate-logs/C4-ci.log:6609`). Independent reruns covered the changed test, formatting and focused Clippy.
- **C4-verify — PASS, independently reproduced:** the frozen four-test red→green agrees with the independent rerun (`gate-logs/C4-verify.log:40`, `reviewer-red-green.log:62`).
- **C4-diff-cov — N/A:** no production Rust lines changed; the log expressly declines a coverage measurement (`gate-logs/C4-diff-cov.log:10`).
- **C5-mutants — N/A this round:** the row is pending for the settled round; no mutation result is claimed (`check-gates.json:73`).
- **T4-batch-review — PASS, recorded evidence:** all three review passes report no findings (`gate-logs/T4-batch-review.log:10`).
- **T4-contribution — N/A:** contribution artifacts are absent by design; the substantive audit must rerun at publish (`gate-logs/T4-contribution.log:10`). This is not a missing-evidence finding.
- **host-tikv — PASS, recorded compile evidence:** both requested feature-enabled Clippy commands finish successfully; this establishes compilation, not a live TiKV test (`gate-logs/host-tikv.log:114`, `gate-logs/host-tikv.log:213`).

Prior-art investigation is complete for the affected paths. The API returned 31 workflow-history commits, seven AGENTS.md commits and no history for the new test path. All 28 closed/unmerged PRs were inspected by changed filename; the five matching patches only update install-action versions. Queries, commit titles, filenames and matching patches are preserved in `reviewer-prior-art.log:9`.

Runtime sign-off needs logs from a run containing this exact patch. The recent [mutation run](https://github.com/getwyrd/wyrd/actions/runs/52098523834) uses the unpatched base and supplies no patch verification (`reviewer-runtime.log:7`). No patch-specific run evidence was obtained. To discharge T3:

1. On the draft PR, select its exact-head mutation run using `gh run list -R getwyrd/wyrd --workflow mutants.yml --event pull_request --branch BRANCH --json databaseId,headSha,conclusion`, then inspect it with `gh run view RUN_ID -R getwyrd/wyrd --log`. In `mutants-pr`, verify successful fetch and diff against the target branch, no git error, and the following `mutants in this diff: N` line. A zero count by itself is insufficient (`brief.md:60`).
2. After merge, inspect the next scheduled mutation run with `gh run list -R getwyrd/wyrd --workflow mutants.yml --event schedule --json databaseId,headSha,conclusion` and `gh run view RUN_ID -R getwyrd/wyrd --log`. Verify that a full-sweep shard tests mutants without a shard-argument error and uploads its report (`brief.md:63`).
3. In the same run, compare downloaded shard reports with the survivors output: every downloaded report must count as present, and the incomplete-shards list must name only absent reports (`brief.md:65`). These observations remain human follow-up, not builder-fixable findings.
<!-- pdca:leaf-complete -->
