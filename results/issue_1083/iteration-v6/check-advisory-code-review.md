- NEEDS-HUMAN [impl] — **The audit-name cap also truncates the exported block counter.** At `crates/custodian/src/orphan_identity.rs:1886`, `emit_noted` runs only for the first 16 diagnostics, but it also increments `orphan_identity_blocks` (`crates/custodian/src/orphan_identity.rs:1910`). A pass encountering 40 unreadable records therefore exports only 16 increments; causes first encountered after the cap receive none. This confirms the frozen batch-review finding. Emit the metric independently of the name cap, retaining the bounded audit output. Extend the test at `crates/custodian/src/orphan_identity/tests.rs:657` to check exported counts, including a cause encountered after the cap; its current internal-map assertion misses this defect.

No additional actionable correctness, reuse, simplification, or efficiency findings. Reviewed the target source and frozen gate evidence; no tests were rerun and no target files were changed.

<!-- pdca:leaf-complete -->
