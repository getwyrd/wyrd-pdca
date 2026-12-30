- No correctness findings in this diff. The per-fragment stop check, metadata-error-preserving drain, and complete-RPC timeout are consistent with the documented exceptions (`crates/core/src/write.rs:301`, `crates/core/src/write.rs:575`, `crates/chunkstore-grpc/src/client.rs:459`). The added regressions cover partial fan-outs, a secondary fragment failure, seeded GC overlap, and incomplete RPC responses (`crates/core/tests/buffered_metadata_fault_drains.rs:383`, `crates/core/tests/buffered_metadata_fault_drains.rs:439`, `crates/dst/tests/network.rs:2644`, `crates/server/tests/gateway_cluster.rs:416`).
- No actionable reuse, simplification, or efficiency findings. Both metadata-error exits share the drain helper, and CLI endpoint dialing shares the existing fan-out construction (`crates/core/src/write.rs:546`, `crates/core/src/write.rs:561`, `crates/server/src/cli/store.rs:159`).

Validation used the frozen gate evidence: CI passed (including the seeded scenarios and RPC timeout tests), the focused regression was red before the fix and green after it, and instrumentable diff coverage was 100%. Tests were not rerun against the read-only target.

<!-- pdca:leaf-complete -->
