Assets: bulk fragments, metadata/namespace, commit atomicity, restore-fence state and audit events. Boundaries: custodian (L4) maintenance authority over zonal metadata/coordination (L4/L5) and D-server deletion.

- **No security findings identified.** The patch strengthens **§14.5 Premature GC**: live-reference protection retains precedence (`crates/custodian/src/gc.rs:685`), and marked reclamation requires a valid, current-generation marker plus a full grace window (`crates/custodian/src/orphan_identity.rs:558`). Cleanup deletes require the mark, supporting records and lap bytes (`crates/custodian/src/orphan_identity.rs:1882`); certification also requires the restore fence (`crates/custodian/src/orphan_identity.rs:759`). No new fail-open path was found.
- **Abuse-case assertions remain meaningful (§14.6–§14.7).** Existing GC properties run with the gate open and retain their reference/grace assertions (`crates/dst/tests/custodian.rs:994`). New cases assert protection across supersedes during certification and repeated restores (`crates/custodian/tests/orphan_identity_cleanup.rs:3373`, `crates/custodian/tests/orphan_identity_cleanup.rs:5505`). The settled #1085 and #660 deferrals are not reopened.

Reading-only review; no builds or tests run. Frozen evidence reports CI passing and all 76 new integration tests passing, with 74 failing when production changes were reverted. Diff coverage remains unmeasured: its separate run failed V1/V2's three cases. No coverage percentage is claimed.

<!-- pdca:leaf-complete -->
