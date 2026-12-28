Assets/boundaries touched: CI execution integrity; workflow-context data → runner shell (supply-chain surface, §14.5 and §14.9). No storage-runtime assets or boundaries change.

No weakened defence found. The four substitutions use quoted environment-variable expansions (`.github/workflows/mutants.yml:139`, `:140`, `:237`, `:287`). The new guard reports parsing errors as failures (`xtask/tests/workflow_run_expressions.rs:492`), and its fixtures cover script comments, quoted/flow forms, and expression-derived structural keys. No dependencies, action pins, permissions, or runtime security checks change.

- Threat-model documentation — `AGENTS.md:96` introduces the repository-wide no-expression-in-script rule, enforced by `xtask/tests/workflow_run_expressions.rs:470`, but the model does not record this new mitigation or its regression tests. Update **§14.5 Supply-chain compromise** (`docs/design/architecture/14-threat-model.md:116`) and **§14.7 Supply-chain** (`docs/design/architecture/14-threat-model.md:160`) to include the environment-variable boundary and the workflow guard. This is a documentation finding only.

Evidence: frozen `C4-verify` output records all nine tests passing with the fix and the repository scan rejecting all four original interpolations without it; frozen `C4-ci` also records the nine tests passing. Review was read-only; no build or tests were run. GitHub job execution was not established by this evidence.

<!-- pdca:leaf-complete -->
