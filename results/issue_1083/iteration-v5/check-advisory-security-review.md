Assets: bulk fragments, metadata/chunk maps/orphan ledger, and restore-fence state (§14.1); boundaries: fenced custodian delete authority ↔ metadata/coordination and D servers (§14.2).

No security findings. This diff strengthens the premature-GC defence; no weakened defence was identified within its scope.

- The gate rejects absent, malformed or wrong-generation certification and holds stamped and reclaiming marks until the certification's grace expires (`crates/custodian/src/orphan_identity.rs:495`, `crates/custodian/src/gc.rs:711`). This strengthens §14.5 **Premature GC** while retaining the existing reference checks.
- Cleanup reads reference classes in source-before-destination order, refuses drops on incomplete readings, conditions drops on exact metadata bytes and lap identity, and fences certification against the restore generation (`crates/custodian/src/orphan_identity.rs:656`, `crates/custodian/src/orphan_identity.rs:682`, `crates/custodian/src/orphan_identity.rs:695`, `crates/custodian/src/orphan_identity.rs:1726`). These preserve the §14.5 **Premature GC** and **Torn write / half-commit** mitigations.
- Abuse-case assertions cover closed-gate retention, reader grace, concurrent unreference, and restore invalidation, including repeated restores (`crates/custodian/tests/orphan_identity_cleanup.rs:1213`, `crates/custodian/tests/orphan_identity_cleanup.rs:1780`, `crates/custodian/tests/orphan_identity_cleanup.rs:2184`, `crates/custodian/tests/orphan_identity_cleanup.rs:2974`; §14.6–§14.7 **Premature GC**). Existing GC assertions remain intact; their fixtures open the gate explicitly.

Reading review only; no builds or tests executed. Frozen gate evidence reports CI passing and all 47 new integration tests passing, with 46 failing without the fix. The settled expired-lease (#1085) and seeded-DST (#660) deferrals are not re-raised.
<!-- pdca:leaf-complete -->
