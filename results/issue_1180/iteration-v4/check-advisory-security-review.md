Assets: metadata/namespace, commit point, and bulk fragments; boundaries: core → metadata commit authority and custodian → D-server reclamation (§14.1–§14.2).

No security findings: this diff changes retirement handling without an identified weakening of a defence.

- Atomicity and resource limits remain intact: the obligation and its segment records are installed together under absence preconditions (`crates/core/src/metadata/retirement.rs:411`), with routing-marker/restore-fence pins and full batch-budget checks (`crates/core/src/metadata/retirement.rs:592`). Complete includes the same evidence in its atomic flip (`crates/core/src/multipart/complete.rs:1950`), still subject to both budgets (`crates/core/src/staged_publication.rs:1083`). These preserve §14.5 Torn write / half-commit observable and Write-path DoS / resource exhaustion.
- The abuse-case assertions check that every old fragment survives grace and every replacement fragment remains (`crates/custodian/tests/over_ceiling_flat_retirement.rs:875`), damaged metadata publishes nothing (`:1179`), and a stale drain cannot remove a later object's retirement evidence (`:1499`). These support §14.5 Premature GC and §14.6–§14.7. Seeded routed-removal DST remains explicitly deferred to #660 (`crates/core/src/metadata/retirement.rs:59`), as the brief permits.

Reviewed target source and frozen evidence only; no build or tests run. The frozen verification log records all 15 integration tests passing and nine failing without the fix. No new dependency, unsafe code, disclosure path, or threat-model contradiction was identified.
<!-- pdca:leaf-complete -->
