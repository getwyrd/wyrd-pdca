Assets/boundaries touched: telemetry availability within the gateway (L1), D-server and custodian (L4) processes (§14.2–§14.4); no trust boundary is added or widened.

No security findings. No adverse security effect identified against the target's threat model and SECURITY.md.

- `crates/telemetry/src/lib.rs:155`: the metrics bridge now holds a weak provider reference. The roles retain the owning handle while serving (`crates/server/src/cli/s3_role.rs:132`, `crates/server/src/cli/dserver_role.rs:248`, `crates/server/src/custodian.rs:357`). Audit logging remains a separate layer (`crates/server/src/logging.rs:293`), preserving the §14.1 audit/event-log asset and §14.4 repudiation defence (ADR-0011/0012). The diff introduces no untrusted-input path, credential disclosure, admission bypass, dependency or workflow change affecting §14.5 mitigations.
- `crates/telemetry/tests/meter_drop_under_dispatch_rebuild.rs:265` checks the forced dispatch-drop timing, and `:280` checks completed provider release; `crates/dst/tests/telemetry_release.rs:178` checks exactly one release under seeded simulation. No §14.6–§14.7 abuse-case assertion is removed or weakened. Frozen `gate-logs/C4-verify.log` records the deadlock regression failing pre-fix at its five-second watchdog and passing post-fix, plus the simulator test passing with `--cfg madsim` and 50 seeds.

Read-only review; no builds or tests were run. No threat-model wording update is required by this diff.
<!-- pdca:leaf-complete -->
