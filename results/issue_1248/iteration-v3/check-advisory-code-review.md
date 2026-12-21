No findings on either advisory lens.

- **Correctness:** The walk consumes terminal-page rows before stopping and preserves key-before-value accounting (`crates/core/src/metadata/ops.rs:794`). The page check rejects oversized, out-of-prefix, non-increasing, and invalid-continuation pages before processing their rows (`crates/core/src/metadata/paging.rs:55`).
- **Test fidelity:** The all-row audit assertion checks identity and multiplicity, and the final-page maximum checks that terminal rows contribute to the seeded floor (`crates/server/tests/recovery_pages_past_scan_cap.rs:326`). No actionable test defect found.
- **Reuse / simplification / efficiency:** No actionable finding within scope. The check is centralized in core (`crates/core/src/metadata/paging.rs:26`); migrating the existing custodian helper is explicitly outside this diff's scope.

Validation evidence: frozen logs record all seven new tests passing and failing with production changes reverted, the four existing recovery-totality tests passing, and `cargo xtask ci` passing. Tests were not rerun during this read-only review.

<!-- pdca:leaf-complete -->
