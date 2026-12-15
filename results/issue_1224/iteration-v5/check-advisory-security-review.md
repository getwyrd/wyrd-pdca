Assets: metadata/namespace, bucket creation identities and deletion fences, upload sessions, and commit integrity; boundaries: Internet → S3 gateway (L1) → metadata authority (§14.1–§14.2).

- Threat-model currency — `crates/core/src/metadata.rs:195` adds creation-identity and deletion-fence preconditions, and `crates/server/src/container_delete.rs:239` invalidates uncertain fence acquisitions before cleanup. These extend the namespace-integrity mitigation beyond the generic atomicity entry in §14.5 “Torn write / half-commit observable” (`docs/design/architecture/14-threat-model.md:102`). Add the bucket-deletion/write race, stale-owner and delayed-acquisition protections, owned by ADR-0046, to the catalog and §14.7 test map (`docs/design/architecture/14-threat-model.md:148`). Reference the new `s3_bucket_delete` regressions, including `crates/server/tests/s3_bucket_delete.rs:2362`, and preserve the agreed seeded-DST deferral to #1226.

No implementation-level security weakening identified. Authentication, bounded body verification, commit-time fencing, fail-closed error handling, and multipart restore gating remain intact; no dependency or CI trust expansion appears in this diff. Explicitly deferred work is not raised again.

Reading review only. Frozen `gate-logs/C4-ci.log` reports all 24 new bucket-deletion tests passing; no build or tests were run for this review.

<!-- pdca:leaf-complete -->
