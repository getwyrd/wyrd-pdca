Assets and boundaries touched: CI execution integrity and job credentials; workflow-context values crossing into runner shell execution (§14.5 Supply-chain compromise; §14.9 Build / release integrity). No storage-runtime assets or §14.2 boundaries change.

No weakened defence found. The patch strengthens script-injection protection: context values enter through `env:` and remain quoted shell arguments (`.github/workflows/mutants.yml:137`, `.github/workflows/mutants.yml:227`, `.github/workflows/mutants.yml:278`). The shard expands before `sudo`. Permissions, action pins, dependencies and existing resource limits are unchanged.

- Threat-model currency — `AGENTS.md:96` introduces a repository-wide mitigation, enforced by `xtask/tests/workflow_run_expressions.rs:495` with abuse-case fixtures at `xtask/tests/workflow_run_expressions.rs:542` and unsupported-input rejection at `xtask/tests/workflow_run_expressions.rs:641`. Record this new workflow-context-to-shell defence and its tests in **§14.5 Supply-chain compromise** (`docs/design/architecture/14-threat-model.md:116`) and **§14.7 Threat → test map** (`docs/design/architecture/14-threat-model.md:160`); both currently omit it. This is a documentation finding, not a weakened defence or missing test.

Frozen `gate-logs/C4-verify.log` records all four tests passing with the fix and the repository guard rejecting all four original interpolations without it; `gate-logs/C4-ci.log` also records the four tests passing. Review was read-only; no build or tests were run. No NEEDS-HUMAN findings.

<!-- pdca:leaf-complete -->
