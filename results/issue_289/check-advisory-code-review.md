No findings on either advisory lens: no introduced correctness bugs or actionable reuse, simplification, or efficiency issues identified in this diff.

Reviewed the environment-variable substitutions at `.github/workflows/mutants.yml:137`, `.github/workflows/mutants.yml:225`, and `.github/workflows/mutants.yml:278`; the scanner, traversal, and regression fixtures at `xtask/tests/workflow_run_expressions.rs:48`, `xtask/tests/workflow_run_expressions.rs:478`, and `xtask/tests/workflow_run_expressions.rs:582`; and the convention at `AGENTS.md:96`.

Validation evidence: the frozen C4-ci log reports all checks passed. C4-verify records four passing tests with the fix and a failing repository scan identifying all four original expressions without it. Gates were not rerun; target source was not modified.

<!-- pdca:leaf-complete -->
