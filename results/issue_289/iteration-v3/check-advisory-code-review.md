No findings on either advisory lens: introduced correctness bugs, or actionable reuse, simplification, and efficiency issues.

Reviewed the environment-variable substitutions at `.github/workflows/mutants.yml:139`, `.github/workflows/mutants.yml:237`, and `.github/workflows/mutants.yml:287`, plus the scanner and fixtures in `xtask/tests/workflow_run_expressions.rs:43`. The existing script-line helpers discard comments and are not equivalent replacements.

Validation evidence: frozen C4-ci and C4-verify logs show all nine regression tests passing and the pre-fix run identifying the four removed expressions. No gates or GitHub workflows were rerun for this advisory review.

<!-- pdca:leaf-complete -->
