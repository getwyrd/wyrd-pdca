Assets/boundaries: metadata/namespace and recovery audit events (§14.1); gateway (L1) ↔ zonal metadata (L4) (§14.2).

No findings. No weakened defence or adverse security effect identified in this diff.

- Recovery requests bounded pages and validates their size, prefix, strict key order and continuation before processing rows; backend errors propagate unchanged (`crates/core/src/metadata/ops.rs:800`, `crates/core/src/metadata/paging.rs:33`). This preserves metadata integrity and improves startup availability (§14.4 Tampering / Denial of service).
- Non-snapshot paging can understate the floor, but allocation still requires the inode key absent at commit (`crates/core/src/inode_alloc.rs:218`); recovery still derives the maximum from keys before decoding values (`crates/core/src/metadata/ops.rs:815`). No weakening of §14.5 “A name’s id issued again under a read or write of that name” was found. The paging caveat is documented (`docs/design/architecture/m4-first-deployment-blueprint.md:225`).
- Abuse-case assertions cover malformed pages, unchanged store-error identity, no floor seeded after failure, and attribution of every damaged row including the terminal page (`crates/server/tests/recovery_pages_past_scan_cap.rs:326`, `crates/server/tests/recovery_pages_past_scan_cap.rs:344`). Existing ID-reuse assertions still forbid foreign reads and overwrites (`crates/dst/tests/concurrency.rs:741`; §14.6–§14.7). No missing abuse-case test identified for this diff.

Reading review only. Frozen gate evidence records all seven new tests passing, failing before the fix, and existing recovery, allocator and ID-reuse regressions passing. No builds or tests were run during this review.
<!-- pdca:leaf-complete -->
