Assets: bulk fragments, metadata/namespace, commit integrity and fencing state; boundaries: metadata/coordination (L4/L5) and the custodian's D-server delete authority (§14.1–§14.2).

No security findings. This diff changes reclamation safeguards; I found no weakening of the threat model's defences.

- Commit atomicity and restore fencing are preserved: the routed obligation shares the removal batch, requires absence, and pins both the marker and restore-fence bytes (`crates/core/src/metadata/retirement.rs:196`, `crates/core/src/metadata/retirement.rs:461`). Missing segments and malformed placements refuse retirement before publication or removal (`crates/core/src/metadata/retirement.rs:309`, `crates/core/src/multipart/complete.rs:1979`). These support §14.5 Torn write / half-commit and Premature GC.
- Reader-safe grace is preserved: GC reads retirement presence after references and before orphan marks, holds unmarked expired-lease fragments while retirement is owed, and retains the existing mark/grace checks (`crates/custodian/src/gc.rs:521`, `crates/custodian/src/gc.rs:759`, `crates/custodian/src/gc.rs:793`; §14.5 Premature GC). The new assertions check retained fragments before and inside grace, restore-race refusal, unchanged metadata on malformed input, and reclamation resuming after drainage (`crates/custodian/tests/retirement_routing.rs:1034`, `crates/custodian/tests/retirement_routing.rs:1150`, `crates/custodian/tests/retirement_routing.rs:1546`, `crates/custodian/tests/retirement_routing.rs:1780`; §14.6–§14.7).

Reading-only review. Frozen C4 evidence reports all 19 retirement-routing tests passing and existing referenced-fragment/grace tests passing; no builds or tests were run here. Seeded DST remains explicitly deferred to #660 (`crates/core/src/metadata/retirement.rs:44`), so that settled deferral is not re-raised. This advisory does not override the separate gate results.

<!-- pdca:leaf-complete -->
