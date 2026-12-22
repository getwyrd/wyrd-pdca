Assets: bulk fragments, metadata/namespace and commit point, pending leases. Boundaries: gateway/client ↔ D servers, gateway/client ↔ metadata, and custodian GC ↔ fragment storage (§§14.1–14.2).

No weakened production defence identified in this diff. Buffered renewal checks the same lifecycle clock after metadata work, refuses late renewals, and preserves lease-conditional publication. One threat-model currency finding:

- **Record the documented reclamation exception in the threat model.** `docs/design/architecture/06-runtime-view.md:22` now states that fragments arriving after GC retires their pending entry can remain without reclamation evidence; the new assertions at `crates/dst/tests/network.rs:1933` explicitly permit those leftovers. This qualifies §14.5 “Torn write / half-commit observable,” whose mitigation says failed-write chunks remain collectable, and §14.6's interrupted-write orphan-collection assertion. Update §14.9 with this limitation and its disposition, and qualify the corresponding mitigation/test description in §§14.5–14.7. The underlying GC behavior predates this patch; the finding is the mismatch between this diff's documented/tested boundary and the threat model, not a request to change GC here.

Reading review only, using the target source and frozen gate evidence; no builds or tests run.
<!-- pdca:leaf-complete -->
