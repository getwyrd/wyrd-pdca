Assets and boundaries: dependency admission in CI, indirectly protecting §14.1 assets; no runtime trust-boundary changes (§14.2).

- No security findings. `deny.toml:83` and `deny-all-features.toml:58` strengthen the advisory wall by explicitly covering unmaintained dependencies across each audited graph. The diff changes no waivers, dependencies, features, build scripts, or CI permissions (§14.5 Supply-chain compromise; §14.7 Supply-chain).
- `xtask/tests/fdb_harness.rs:1233` checks the active advisory-table setting; the loop at `xtask/tests/fdb_harness.rs:1326` applies it to both configs and both advisory classes. Synthetic assertions at `xtask/tests/fdb_harness.rs:1348` reject absent, commented, narrower-scope, and misplaced settings. No weakened defence or missing abuse-case coverage identified for this diff (§14.6–§14.7). The threat model still describes the mitigation accurately.

Frozen `gate-logs/C4-ci.log` records both advisory walls and the extended test passing. `gate-logs/C4-verify.log` provides green-only evidence, not an isolated pre-fix failure. This was a reading review; no builds or tests were run.

<!-- pdca:leaf-complete -->
