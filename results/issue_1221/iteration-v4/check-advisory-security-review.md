Assets: namespace metadata (bucket records) and commit integrity; boundaries: Internet → S3 gateway (L1) → metadata commit authority.

No diff-scoped security findings. The new bucket operations expand the authenticated API without an identified weakening of the modeled defences within this issue's stated Alpha scope.

- Authentication still precedes routing (`crates/gateway-s3/src/dispatch.rs:50`). Creation validates the name and query, refuses Object Lock, and verifies the capped body before calling the storage seam (`crates/gateway-s3/src/bucket.rs:230`, `crates/gateway-s3/src/bucket.rs:272`). The abuse cases assert that digest/signature failures, broken framing and oversized bodies create no record (`crates/server/tests/s3_bucket_create_head.rs:1318`). These preserve §14.4 Gateway/Spoofing and Tampering and §14.6 abuse-case expectations.
- Creation retains an atomic `require_absent` precondition and propagates uncertain commit outcomes (`crates/server/src/lib.rs:825`). Forced-overlap and backend-failure tests preserve the single-winner and fail-closed assertions (`crates/server/tests/s3_bucket_create_head.rs:851`, `crates/server/tests/s3_bucket_create_head.rs:901`), consistent with §14.5 Torn write / half-commit observable and ADR-0046 decisions 2 and 4.

The recorded body-deadline (#1191) and seeded-DST (#1226) deferrals are not re-raised. The frozen T4 ACL/ownership-header findings concern behavior explicitly excluded from this #511 child’s scope; they are not added as in-scope security findings.

Reviewed target source and supplied frozen gate evidence only; no builds or tests were run. This advisory does not override the recorded gate results.

<!-- pdca:leaf-complete -->
