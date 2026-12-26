Assets: pending-lease metadata and bulk-fragment durability; boundaries: core–zonal metadata (L4) and the custodian's maintenance/delete authority (§14.1–§14.2).

No security findings. The diff strengthens the existing lease/orphan-ledger defence; no weakened mitigation or missing abuse-case test was identified.

- `crates/core/src/write.rs:1013` retains revoked entries, and `crates/core/src/write.rs:1022` conditions deletion on the exact bytes read. Conflict retries retain that condition (`crates/core/src/write.rs:971`), protecting entries revoked or renewed after the scan. The shared revocation sentinel remains zero (`crates/core/src/metadata/pending.rs:19`). These changes reinforce §14.5 Premature GC and Torn write / half-commit observable without changing GC's grace, fencing or clock policy.
- `crates/core/src/write.rs:995` preserves ordinary-lease decoding and oversized-value refusal, adds canonical-key validation, and reports skipped rows. Commits are operation-bounded and store errors propagate (`crates/core/src/write.rs:963`). This preserves the fail-safe maintenance posture supporting §14.5 Premature GC and ADR-0045 decision 3.
- `crates/custodian/tests/gc_revoked_lease_sweep.rs:415` and `crates/custodian/tests/gc_revoked_lease_sweep.rs:457` assert revoked-entry retention, renewal-race protection and eventual fragment cleanup. The seeded assertions and schedule-coverage checks at `crates/dst/tests/custodian.rs:8950` and `crates/dst/tests/custodian.rs:9001` exercise both commit orders, supporting §14.6–§14.7's GC/lease abuse cases.

Frozen C4 evidence records six regression tests failing before the fix and passing afterward, plus CI success including both added DST checks. This was a reading-only review; no builds or tests were run. The existing threat model still describes the affected assets, boundaries and mitigation.
<!-- pdca:leaf-complete -->
