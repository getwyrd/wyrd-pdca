- NEEDS-HUMAN [impl] — `crates/core/src/write.rs:421`: Update the living architecture for the new public `lease_and_write` operation and the buffered PUT lifecycle it now implements. All three buffered entry points now interleave per-chunk intent/data and renew outstanding leases, but this diff changes no architecture document; `docs/design/architecture/06-runtime-view.md:20` still describes staging without this renewal lifecycle. The rubric requires an architecture update alongside API-operation changes. Document the shared renewal rule, sequential chunk writes, and stop-on-lapsed-lease behavior in §6.1.

No introduced correctness bugs or actionable reuse/simplification/efficiency findings identified. Validation relied on the frozen gate evidence; tests were not rerun against the read-only target.

<!-- pdca:leaf-complete -->
