Assets and boundaries: bulk fragments, metadata/commit authority, pending leases and durability audit events; custodian ↔ zonal metadata and custodian ↔ D-server deletion boundaries (§14.1–§14.2).

No security findings: this diff strengthens the premature-GC defence. Exact-value lease revocation precedes staged/reference reads (`crates/custodian/src/gc.rs:538`, `crates/custodian/src/gc.rs:2042`); an unknown commit result aborts before deletion (`crates/custodian/src/gc.rs:2094`). Reader grace, retirement protection and pending-ledger retention remain enforced (`crates/custodian/src/gc.rs:597`, `crates/custodian/src/gc.rs:637`, `crates/custodian/src/gc.rs:839`). These preserve §14.5 “Premature GC” and “Torn write / half-commit observable”. No new secret disclosure, unsafe code, dependency or trust-boundary expansion was identified.

The §14.6–§14.7 premature-GC/lease abuse cases gain deterministic race, interrupted-delete and unknown-result coverage (`crates/custodian/tests/gc_expired_lease_race.rs:443`, `crates/custodian/tests/gc_expired_lease_race.rs:537`, `crates/custodian/tests/gc_expired_lease_race.rs:588`) plus seeded DST (`crates/dst/tests/custodian.rs:8184`). Frozen logs show all 13 added tests and both new DST campaigns passing.

Validation caveat: frozen CI and coverage runs fail at `crates/dst/tests/network.rs:2122`, whose reachability assertion requires a late renewal to commit after GC has deleted fragments. Revocation now prevents that sequence. This is an existing abuse-case expectation that needs reconciliation, not evidence of weakened deletion protection (§14.5 “Premature GC”; §14.7 “Clock skew / lease expiry”). The full gate is not green; no builds or tests were run for this reading review.

<!-- pdca:leaf-complete -->
