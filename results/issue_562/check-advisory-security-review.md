Assets: fragments, metadata/pending-orphan evidence, leases and fencing tokens; boundaries: operator/admin → custodian (L4), custodian ↔ D servers, and custodian ↔ metadata/coordination (L4/L5).

No security findings. The diff improves recovery availability; no weakened defence or missing abuse-case test was identified.

- GC still requires the whole operator-configured fleet, preserves reader grace and the expired-pending policy, and stops on fencing (`crates/server/src/custodian.rs:1062`). The restore one-shot still refuses a partial fleet (`crates/server/src/cli/custodian_role.rs:489`). These preserve §14.5 Premature GC and Split-brain custodian mitigations.
- Retry waits are bounded, retain at most one unfinished dial per absent peer, and preserve each peer's identity (`crates/server/src/custodian.rs:270`, `crates/server/src/custodian.rs:308`). The regression checks bounded resolver work, independent peer recovery, and eventual reclamation (`crates/server/tests/custodian_reconnects_a_peer.rs:780`), supporting §14.4 Denial of service.
- Seeded tests exercise staggered recovery and another outage, preserve pending evidence, referenced fragments and reader grace, and reject a stale custodian term (`crates/dst/tests/custodian.rs:11726`, `crates/dst/tests/custodian.rs:11822`), covering §14.6–§14.7 Premature GC and Split-brain custodian. No threat-model wording update is required by these changes.

Reading review only; no build or tests run. Frozen `gate-logs/C4-ci.log` records both seeded tests passing; `gate-logs/C4-verify.log` records all nine subprocess tests passing on the fix, with seven failing without it.
<!-- pdca:leaf-complete -->
