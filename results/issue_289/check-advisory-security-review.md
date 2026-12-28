Assets/boundaries touched: CI runner and build integrity; GitHub workflow-context values → shell execution (§14.5 Supply-chain compromise; §14.9 Build / release integrity). No runtime storage or tenant boundary changes (§14.1–§14.2).

No implementation security findings or weakened defences found. The four substitutions now use quoted environment variables (`.github/workflows/mutants.yml:137`, `.github/workflows/mutants.yml:227`, `.github/workflows/mutants.yml:278`); the shard argument expands before `sudo`. The diff adds no dependencies, action pins, permissions, credential exposure, or unsafe code.

- Threat-model currency — `AGENTS.md:96` establishes a new supply-chain mitigation, enforced by `xtask/tests/workflow_run_expressions.rs:535`, but `docs/design/architecture/14-threat-model.md:116` (§14.5 Supply-chain compromise) and `docs/design/architecture/14-threat-model.md:160` (§14.7 Supply-chain) omit it. Record the prohibition on expression interpolation in workflow scripts, the environment-variable boundary, and this regression test in those living entries. This is a documentation update, not a weakened defence or missing test.

The guard turns parsing errors into failures (`xtask/tests/workflow_run_expressions.rs:555`) and includes script-expression, non-script, and unsupported-input fixtures (§14.6 Abuse-case tests). Frozen C4 logs record all four tests passing and the repository scan failing on all four original substitutions when the workflow fix is reverted. This was a reading review; no builds or tests were run, and GitHub job execution was not independently verified.

<!-- pdca:leaf-complete -->
