Assets: object bytes, inode/dirent/chunk-map metadata, commit point, pending leases and orphan state. Boundaries: gateway/core ↔ zonal metadata, name/tenant isolation, fragment reads and custodian reclamation.

No security findings. This diff strengthens name binding; no weakened defence or missing abuse-case coverage was identified.

- `crates/core/src/metadata/resolve.rs:909`: bounded retries restart from the name; empty roots and object-specific errors receive atomic name/root confirmation before disclosure. Failed confirmation propagates its own error. This implements §14.5 “A name's id issued again under a read or write of that name”; the updated catalog describes the implementation and remaining scope at `docs/design/architecture/14-threat-model.md:108`.
- `crates/core/src/metadata/ops.rs:565`: the overwrite adds the name precondition while retaining bucket fencing, lease checks and retirement in the same commit (`crates/core/src/metadata/ops.rs:612`, `crates/core/src/metadata/ops.rs:634`). No weakening of §14.5 Torn write / half-commit, Premature GC, or bucket-deletion fencing was found.
- The abuse cases assert isolation through segmented restarts, repeating empty roots and failed checks (`crates/server/tests/name_binding_across_id_reuse.rs:1048`, `:1308`, `:1942`). Seeded simulations assert no foreign answers or overwrites, with controls demonstrating the hazard is reached (`crates/dst/tests/concurrency.rs:723`, `:763`), supporting §14.6–§14.7.

Reading review only; no builds or tests run. Frozen C4-ci evidence records all 37 name-binding tests and the added DST tests passing.
<!-- pdca:leaf-complete -->
