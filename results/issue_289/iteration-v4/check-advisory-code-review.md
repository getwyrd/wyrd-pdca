- No introduced correctness findings in this diff. The environment bindings preserve the quoted fetch/diff arguments, expand the shard before invoking `sudo systemd-run`, and retain the uploaded-report naming convention (`.github/workflows/mutants.yml:137`, `.github/workflows/mutants.yml:229`, `.github/workflows/mutants.yml:280`).
- No actionable reuse, simplification, or efficiency findings. The new scanner retains script comments, distinguishes script values from other fields, and reports unsupported structural forms (`xtask/tests/workflow_run_expressions.rs:195`, `xtask/tests/workflow_run_expressions.rs:412`, `xtask/tests/workflow_run_expressions.rs:448`). Existing line-oriented helpers omit comments and cannot directly replace it; the brief requires a self-contained test without a YAML dependency.

Validation: inspected the read-only target and frozen gate evidence. `C4-ci` records all nine scanner tests passing; `C4-verify` records the repository test failing on all four original expressions and passing with the fix. No tests were rerun, and no GitHub runtime verification is claimed. No NEEDS-HUMAN findings.

<!-- pdca:leaf-complete -->
