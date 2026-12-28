- No introduced correctness findings: the environment-variable substitutions preserve the fetch/diff arguments, expand the shard argument before `sudo`, and retain the report filename convention (`.github/workflows/mutants.yml:139`, `.github/workflows/mutants.yml:235`, `.github/workflows/mutants.yml:285`). The scanner distinguishes script values from sibling fields and reports unsupported input as an error (`xtask/tests/workflow_run_expressions.rs:460`, `xtask/tests/workflow_run_expressions.rs:515`).
- No actionable reuse, simplification, or efficiency findings. The existing script-line helpers discard comments and cannot directly supply this guard's required semantics; keeping the scanner self-contained also satisfies the brief's red-leg compilation constraint (`xtask/tests/workflow_run_expressions.rs:362`, `xtask/tests/workflow_run_expressions.rs:542`).

Validation: inspected the target source and frozen gate logs. C4-ci ran all four new tests successfully; C4-verify passed after the fix and reported all four original expressions before it. No builds or GitHub Actions runs were performed during this advisory review.

<!-- pdca:leaf-complete -->
