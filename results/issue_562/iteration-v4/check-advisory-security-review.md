Assets: D-server fragments, metadata/pending-orphan records, leases and fencing tokens; boundaries: operator configuration → custodian, custodian ↔ D servers, custodian ↔ metadata/coordination (L4/L5) (§14.1–§14.2).

No security findings. The diff restores recovery after startup outages without an identified weakening of the modelled defences.

- Retries retain the configured identity, bound each dial, and probe recovered peers before using them (`crates/server/src/custodian.rs:258`, `crates/server/src/custodian.rs:883`). GC still requires the whole operator fleet and stops on fencing (`crates/server/src/custodian.rs:1033`, `crates/server/src/custodian.rs:1058`): §14.4 Denial of service; §14.5 Premature GC and Split-brain custodian.
- The added seeded regressions preserve pending evidence during partial-fleet recovery, protect reader grace and referenced fragments, and reject a stale custodian term (`crates/dst/tests/custodian.rs:11658`, `crates/dst/tests/custodian.rs:11703`, `crates/dst/tests/custodian.rs:11775`, `crates/dst/tests/custodian.rs:11851`). These cover the affected §14.6–§14.7 GC/fencing defences; the frozen CI log records both new campaigns passing.

Reading review only; no builds or tests run. This advisory does not override the separate T4 test-fidelity finding recorded in the frozen gates.
<!-- pdca:leaf-complete -->
