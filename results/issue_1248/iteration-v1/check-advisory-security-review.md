Assets: metadata/namespace and audit/event log; boundary: gateway (L1) → zonal metadata store (L4), per threat-model §14.1–§14.2.

No security findings or weakened defences identified in this diff.

- Recovery checks page size, forward progress, continuation identity and empty-page termination before processing rows; store errors propagate without seeding a partial floor (`crates/core/src/metadata/paging.rs:43`, `crates/core/src/metadata/ops.rs:804`). This improves recovery availability without weakening the metadata boundary (§14.2; §14.4 Denial of service).
- Paging can miss concurrent insertions, but the recovered floor remains a hint: the allocator still requires inode absence atomically when claiming an id (`crates/core/src/inode_alloc.rs:218`). Damaged records retain key-first attribution (`crates/core/src/metadata/ops.rs:844`). No regression found against §14.5 “A name's id issued again under a read or write of that name” or §14.1 audit integrity. The changed recovery behavior is documented (`docs/design/architecture/m4-first-deployment-blueprint.md:224`); no threat-model update is needed.
- The new refusal tests assert error identity, no processing of invalid-page rows, and no seeded counter (`crates/server/tests/recovery_pages_past_scan_cap.rs:524`). They supplement the existing §14.7 name-reuse coverage; no missing security abuse-case test identified for this change.

Reading review only; no builds or tests run. Frozen `gate-logs/C4-ci.log` records passing paging, recovery-totality and name-binding tests; `gate-logs/C4-verify.log` records all six new tests failing before the fix and passing afterward. This advisory does not override the separate T4 review-gate failure.
<!-- pdca:leaf-complete -->
