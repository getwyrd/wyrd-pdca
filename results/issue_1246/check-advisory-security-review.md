Assets: object bytes and response metadata, namespace bindings/chunk maps, atomic publication and fragment-retirement safety. Boundaries: gateway (L1) → namespace/metadata (L2/L4), object isolation (§14.1–§14.2).

No security findings. This diff strengthens name-binding protection; no weakened defence or missing abuse-case test was identified within scope.

- Named reads validate the binding before returning a generation, restart from the name, and fail closed when validation fails. Empty roots and object-specific errors receive an atomic name/root check (`crates/core/src/metadata/resolve.rs:728`, `crates/core/src/metadata/resolve.rs:909`). This implements §14.5 “A name's id issued again under a read or write of that name.”
- Named overwrites add the dirent precondition while preserving bucket fences, lease guards, root comparison and retirement in the publication batch (`crates/core/src/metadata/ops.rs:565`, `crates/core/src/metadata/ops.rs:610`). No weakening found against §14.5 Torn write / half-commit, Premature GC, or bucket-deletion races.
- The regression tests cover reuse, repeated empty roots, segmented restarts and error isolation; seeded concurrency tests assert that foreign reads and overwrites remain zero (`crates/server/tests/name_binding_across_id_reuse.rs:1050`, `crates/server/tests/name_binding_across_id_reuse.rs:1357`, `crates/server/tests/name_binding_across_id_reuse.rs:1991`, `crates/dst/tests/concurrency.rs:738`). The updated §14.7 test map matches this coverage.

Read-only review. Frozen evidence reports 39 passing focused regressions and passing CI/DST checks; no builds or tests were run for this review.
<!-- pdca:leaf-complete -->
