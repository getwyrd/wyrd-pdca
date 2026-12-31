Assets: fragments, metadata/namespace and the commit point; boundaries: gateway/core → metadata authority, and metadata → custodian/D-server reclamation (§14.1–§14.2).

No security findings: no weakening of the threat model's defences identified in this diff.

- Atomic retirement is preserved: the obligation and its segment records are installed together under absence preconditions (`crates/core/src/metadata/retirement.rs:411`), including Complete's flip (`crates/core/src/multipart/complete.rs:1950`). Routed removals retain both batch limits (`crates/core/src/metadata/retirement.rs:592`), and the shared committer retains its limits (`crates/core/src/staged_publication.rs:605`). Relevant rubric: §14.5 Torn write / half-commit observable and Write-path DoS / resource exhaustion.
- Abuse-case assertions preserve reader grace and replacement fragments (`crates/custodian/tests/over_ceiling_flat_retirement.rs:875`), refuse damaged metadata without publication (`crates/custodian/tests/over_ceiling_flat_retirement.rs:1179`), and protect a replacement obligation from a stale drain after inode reuse (`crates/custodian/tests/over_ceiling_flat_retirement.rs:1499`). Relevant rubric: §14.5 Premature GC and §14.6–§14.7. Seeded routing DST remains explicitly deferred to #660 (`crates/core/src/metadata/retirement.rs:59`); this settled deferral is not a new finding.

Reading review only; no build or tests run. Frozen evidence records all 15 focused tests passing, with nine failing without the fix, and the CI gate passing. No dependency, unsafe-code, authentication, TLS or logging changes introduce additional exposure.
<!-- pdca:leaf-complete -->
