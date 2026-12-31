Assets: metadata/namespace, commit integrity, fragment retention and reclamation; boundaries: gateway/core → metadata commit authority, and custodian → D-server deletion authority (§14.1–14.2).

No security findings. The diff changes retirement bookkeeping without an identified weakening of the reviewed defences.

- Atomicity and limits remain intact: the obligation and its segment records are installed together under absence preconditions (`crates/core/src/metadata/retirement.rs:411`), with marker/restore-fence pins and both batch budgets retained (`crates/core/src/metadata/retirement.rs:592`). Complete installs the same evidence in its publication batch (`crates/core/src/multipart/complete.rs:1950`). Relevant protections: §14.5 Torn write / half-commit observable, Premature GC, and Write-path DoS / resource exhaustion.
- Validation remains fail-closed: placement validation precedes routing (`crates/core/src/metadata/retirement.rs:328`); unsupported schemes are rejected before conversion (`crates/core/src/metadata/retirement.rs:455`); segment construction retains encoded-size and count bounds (`crates/core/src/staged_publication.rs:735`). Relevant protections: §14.5 Premature GC and Oversized metadata value.
- Abuse-case assertions cover retention until reader grace expires, preservation of the replacement's fragments, and rejection of a stale drain across inode reuse (`crates/custodian/tests/over_ceiling_flat_retirement.rs:893`, `crates/custodian/tests/over_ceiling_flat_retirement.rs:1499`; §14.6–14.7 Premature GC / atomicity). The existing seeded-DST deferral to #660 remains explicit and is not re-raised.

Reading review only; no builds or tests run. Frozen evidence reports all 15 new integration tests passing and the existing GC and restore-fence regressions passing. No dependency, CI-action, authentication, transport, or secret-handling changes appear in the diff.
<!-- pdca:leaf-complete -->
