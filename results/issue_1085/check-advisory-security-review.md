Assets and boundaries touched: fragment integrity/availability; namespace and chunk-map metadata; the commit point; leases and restore fencing; metadata/coordination (L4/L5) and the custodian's delete authority over D servers (§14.1–§14.2).

No security findings. This diff changes reclamation safety, but no weakened defence was identified.

- Atomic removal and retirement remain one commit, with exact marker/fence preconditions and a final transaction-budget check (`crates/core/src/metadata/ops.rs:168`, `crates/core/src/metadata/retirement.rs:224`, `crates/core/src/metadata/retirement.rs:515`). This preserves §14.5 **Torn write / half-commit observable** and **Premature GC** protections.
- Missing segments and malformed placements refuse retirement before removal, including multipart Complete (`crates/core/src/metadata/retirement.rs:366`, `crates/core/src/metadata/retirement.rs:392`, `crates/core/src/multipart/complete.rs:1979`). The new expired-lease hold checks retirement presence between the reference-set and orphan-window reads and propagates read errors (`crates/custodian/src/gc.rs:527`, `crates/custodian/src/gc.rs:799`, `crates/custodian/src/gc.rs:1988`), strengthening §14.5 **Premature GC** protection.
- The tests assert fragment survival before marking and during grace, restore-race rollback, and both GC read-order interleavings (`crates/custodian/tests/retirement_routing.rs:1137`, `crates/custodian/tests/retirement_routing.rs:1253`, `crates/custodian/tests/retirement_routing.rs:2203`, `crates/custodian/tests/retirement_routing.rs:2238`; §14.6–§14.7 **Premature GC / atomicity**). Seeded DST remains explicitly deferred to #660, not a new finding.

Reading-only review; no builds or tests run. Frozen C4 evidence reports full CI passing and all 25 retirement-routing tests passing, with 20 failing on the reverted production code. Diff coverage was not measured because the patch did not apply to the gate's origin/main base.
<!-- pdca:leaf-complete -->
