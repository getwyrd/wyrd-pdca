Assets: metadata/namespace and commit integrity; boundaries: Internet → S3 gateway (L1) → metadata store (§14.1–§14.2).

No security findings within this diff's scope. The patch expands the authenticated bucket API surface; no weakening of the modelled defences was identified.

- Authentication still precedes routing (`crates/gateway-s3/src/dispatch.rs:50`), and CreateBucket validates its query, name, options and bounded, verified body before calling the storage seam (`crates/gateway-s3/src/bucket.rs:198`, `crates/gateway-s3/src/bucket.rs:240`, `crates/gateway-s3/src/multipart.rs:550`). This preserves the relevant checks against §14.4 Gateway/Tampering and §14.5 External-principal impersonation / resource exhaustion.
- Bucket creation uses one atomic `require_absent` commit, preserves existing records and propagates store errors (`crates/server/src/lib.rs:825`, `crates/server/src/lib.rs:838`; §14.5 Torn write / half-commit observable; ADR-0046 decisions 2 and 4). The forced-overlap regression checks one winner and the stored winner's bytes (`crates/server/tests/s3_bucket_create_head.rs:800`; §14.6–§14.7).
- The new body-admission regression asserts refusal and no record for digest mismatch, truncated or malformed framing, invalid chunk signatures and an oversized body, with an exactly-at-cap positive control (`crates/server/tests/s3_bucket_create_head.rs:1098`; §14.4 Gateway/Tampering and §14.6 Abuse-case tests).

The explicit body-deadline deferral to #1191 (`crates/gateway-s3/src/bucket.rs:236`) and seeded-DST deferral to #1226 (`crates/server/src/lib.rs:837`) remain settled under the review protocol. No dependency, feature, build-script or CI-action changes widen the supply chain.

Reading-only review of the target and supplied frozen gate evidence; no builds or tests were run.
<!-- pdca:leaf-complete -->
