No findings. This diff is clean on both requested lenses: introduced correctness bugs and actionable reuse, simplification, or efficiency issues.

Reviewed the per-fragment stop check and metadata-error drain (`crates/core/src/write.rs:281`, `crates/core/src/write.rs:575`), complete fragment-RPC timeout (`crates/chunkstore-grpc/src/client.rs:459`), CLI composition (`crates/server/src/cli/store.rs:242`), and regression assertions (`crates/core/tests/buffered_metadata_fault_drains.rs:383`, `crates/dst/tests/network.rs:2160`, `crates/server/tests/gateway_cluster.rs:365`) against the read-only target.

Validation used the frozen gate evidence: CI passed, all six core regression tests passed with two failing when the production fix was reverted, and the timeout and seeded DST tests passed. No builds were rerun and no target files were modified.

<!-- pdca:leaf-complete -->
