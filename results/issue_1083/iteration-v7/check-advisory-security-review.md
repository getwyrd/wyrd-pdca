Assets: bulk fragments, metadata/orphan ledger, restore-fencing state and audit telemetry. Boundaries: custodian (L4), metadata/coordination (L4/L5), and D-server deletion authority.

No diff-scoped security findings. The patch strengthens the premature-GC defence.

- `crates/custodian/src/gc.rs:701` and `crates/custodian/src/orphan_identity.rs:496`: marked reclamation fails closed without a valid, current-generation marker and its additional grace period. Conditional mark deletion and certification retain exact-byte guards, including the lap incarnation (`crates/custodian/src/orphan_identity.rs:636`, `:696`, `:1736`). These reinforce **§14.5 Premature GC** and preserve atomic metadata updates under **§14.5 Torn write / half-commit observable**.
- `crates/custodian/tests/orphan_identity_cleanup.rs:1112`, `:2493`, `:3749`, `:3967` and `crates/custodian/src/orphan_identity/tests.rs:1557`: assertions cover reader grace, racing unreference, restore invalidation, repeated-clock lap replacement and blocks carried across windows (**§14.6–§14.7 Premature GC**). Frozen CI evidence records the new integration suite's 60 tests passing. Seeded cleanup DST remains explicitly deferred to #660; expired-pending protection remains deferred to #1085, so neither is re-raised.
- `crates/custodian/Cargo.toml:35`: the dependency change promotes already-used workspace dependencies; it introduces no new package, feature, build script or CI action (**§14.5 Supply-chain compromise**).

Reading-only review of the supplied diff, brief, frozen gate evidence and target source; no build or test suite was run.
<!-- pdca:leaf-complete -->
