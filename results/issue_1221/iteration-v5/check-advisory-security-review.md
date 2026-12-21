Assets: metadata/namespace (bucket records) and commit integrity; boundaries: Internet → S3 gateway (L1) → metadata authority.

- No security findings in this diff. The new bucket operations retain authentication before dispatch (`crates/gateway-s3/src/dispatch.rs:52`; §14.4 Gateway/Spoofing, §14.5 External-principal impersonation). CreateBucket bounds and verifies its body before calling the storage seam (`crates/gateway-s3/src/bucket.rs:280`, `crates/gateway-s3/src/bucket.rs:311`; §14.4 Gateway/Tampering and Denial of service). Creation uses an atomic `require_absent` precondition and propagates uncertain commit outcomes as errors (`crates/server/src/lib.rs:838`; §14.5 Torn write / half-commit observable).

Abuse-case coverage asserts that malformed, truncated, oversized or incorrectly signed bodies leave no bucket record (`crates/server/tests/s3_bucket_create_head.rs:1318`), and checks concurrent creation and unknown commit outcomes (`crates/server/tests/s3_bucket_create_head.rs:851`, `crates/server/tests/s3_bucket_create_head.rs:901`; §14.6–14.7). No additional missing abuse-case test or threat-model mismatch identified within scope; recorded deferrals remain settled.

Reading review only. The supplied frozen verification log reports 14 tests passing; no build or tests were run for this review.
<!-- pdca:leaf-complete -->
