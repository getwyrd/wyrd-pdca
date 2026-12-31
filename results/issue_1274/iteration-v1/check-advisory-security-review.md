Assets: fragments, pending-lease metadata, commit atomicity; boundaries: core ↔ D servers, core ↔ zonal metadata, and custodian GC interaction (§14.1–§14.2).

- NEEDS-HUMAN [impl] — Missing seeded abuse-case coverage for the new metadata-error drain at `crates/core/src/write.rs:543`. The added tests at `crates/core/tests/buffered_metadata_fault_drains.rs:283` use fixed Tokio schedules without GC; the existing seeded buffered-write/GC scenario explicitly excludes error outcomes at `crates/dst/tests/network.rs:1836`. Extend that scenario with lease errors and renewal read/commit errors during delayed multi-fragment writes and concurrent GC. Assert that the failed write publishes nothing, referenced fragments survive, no new fragment calls start after the fault, and outstanding calls drain within the documented exceptions. This covers the changed concurrent path under §14.5 Torn write / half-commit observable and Premature GC, and the seeded abuse-test requirements of §14.6–§14.7 and ADR-0009.

No direct weakening of a mitigation found by source inspection. Reviewed frozen gate evidence; no builds or tests were run. This report is advisory only.
<!-- pdca:leaf-complete -->
