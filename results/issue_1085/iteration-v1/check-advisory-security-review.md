Assets: bulk fragments, metadata/namespace, commit atomicity, leases and fencing state; boundaries: gateway → metadata/coordination (L2/L4/L5), custodian → D-server reclamation (§14.1–§14.2).

No security findings. The diff strengthens retirement validation and premature-GC protection; no weakening of the target threat model's defences was identified.

- Atomic retirement evidence and restore fencing are preserved: `crates/core/src/metadata/retirement.rs:196` pins the marker and fence, `:420` installs the obligation in the removal batch, and `:306` checks segment completeness and placement before retirement. This supports §14.5 **Torn write / half-commit observable** and **Premature GC**.
- Expired-lease reclamation now waits while an obligation exists, with a bounded presence read after references and before the orphan window (`crates/custodian/src/gc.rs:521`, `:793`). Regression assertions cover restore conflicts (`crates/custodian/tests/retirement_routing.rs:1150`), fragment survival before marking and throughout grace (`:1034`), and expired leases with a held obligation (`:1780`, `:1861`), preserving the §14.5 **Premature GC** mitigation and §14.6–§14.7 abuse-case intent. Seeded DST remains explicitly deferred to #660 (`crates/core/src/metadata/retirement.rs:44`), not a new finding.

Reading review only; no builds or tests run. Frozen `gate-logs/C4-ci.log` reports all 19 routing tests passed. Diff coverage was not measured because the patch did not apply to `origin/main`, as recorded in `gate-logs/C4-diff-cov.log`.
<!-- pdca:leaf-complete -->
