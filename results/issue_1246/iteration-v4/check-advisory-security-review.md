Assets: object data, metadata/namespace and commit integrity; boundaries: gateway (L1) → zonal metadata (L4), and cross-cutting namespace isolation (§14.1–§14.2).

No security findings in this diff. The patch strengthens name/object isolation without an identified weakening of existing defences.

- `crates/core/src/metadata/resolve.rs:909` validates bindings across bounded restarts, atomically confirms repeatable empty roots and record-specific errors, and propagates confirmation failures. `crates/core/src/metadata/ops.rs:563` adds the name precondition while preserving bucket fencing, lease checks and atomic retirement. These changes support §14.5 “A name's id issued again under a read or write of that name” and preserve §14.5 Torn write / half-commit and Premature GC mitigations.
- Abuse-case assertions cover foreign content/framing, segmented restarts, repeated empty roots, error attribution and failed confirmation (`crates/server/tests/name_binding_across_id_reuse.rs:760`). Seeded concurrency coverage also asserts that reads and overwrites never reach the other object, with a failing-by-id control (`crates/dst/tests/concurrency.rs:723`). This supports §14.6–§14.7; the updated catalog describes the protection and explicitly identifies uncovered paths (`docs/design/architecture/14-threat-model.md:108`).

Reading review only; no builds or tests executed. Frozen evidence records all 33 focused tests passing and the new DST checks passing. The full CI gate timed out, so its completion is unverified.
<!-- pdca:leaf-complete -->
