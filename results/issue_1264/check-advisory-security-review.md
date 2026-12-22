Assets and boundaries: process-internal telemetry in the gateway (L1), D-server and custodian (L4) roles (§14.2); the audit/event-log asset (§14.1) was checked and remains unchanged. No trust boundary changes.

No security findings. No adverse security effect or weakened defence identified in this diff.

- `crates/telemetry/src/lib.rs:114`, `crates/telemetry/src/lib.rs:166`: provider ownership moves from dispatches to telemetry handles. The roles retain those handles while serving (`crates/server/src/cli/s3_role.rs:132`, `crates/server/src/cli/dserver_role.rs:248`, `crates/server/src/custodian.rs:357`). Audit logging remains independently composed at `crates/server/src/logging.rs:287`; the change does not weaken the audit asset or repudiation defence (§14.1, §14.4). No input-validation, admission, fencing, transport, tenant-isolation or dependency changes affect §14.5 mitigations.
- `crates/telemetry/tests/meter_drop_under_dispatch_rebuild.rs:265` checks the forced dispatcher-drop timing and `crates/telemetry/tests/meter_drop_under_dispatch_rebuild.rs:280` checks completed provider release; `crates/dst/tests/custodian.rs:1449` requires release by the last telemetry owner. Existing §14.6–§14.7 abuse-case assertions are unchanged. Frozen `gate-logs/C4-verify.log` records the regression failing before the fix and passing afterward; `gate-logs/C4-ci.log` records the seeded ownership test passing. The changed lifetime contract is documented at `docs/design/architecture/08-crosscutting-concepts.md:55`; no §14 threat-model update is needed.

Read-only review of the target and frozen gate evidence; no build or tests run.
<!-- pdca:leaf-complete -->
