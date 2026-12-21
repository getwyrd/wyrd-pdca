Assets: metadata/namespace and commit-point integrity (§14.1); boundaries: Internet → S3 gateway (L1) → metadata/commit authority (§14.2).

No security findings. No weakening of the modelled defences or adverse security effect was identified in this diff.

Authentication still precedes routing (`crates/gateway-s3/src/dispatch.rs:50`; §14.5 External-principal impersonation). CreateBucket validates names and query keys, refuses Object Lock, and bounds and verifies the body before writing (`crates/gateway-s3/src/bucket.rs:216`, `crates/gateway-s3/src/bucket.rs:258`; §14.4 Gateway/Tampering and Denial of service). Creation preserves the atomic `require_absent` fence and propagates uncertain outcomes (`crates/server/src/lib.rs:838`; §14.5 Torn write / half-commit observable).

Abuse cases assert that damaged, incomplete or oversized bodies create no record (`crates/server/tests/s3_bucket_create_head.rs:1235`; §14.6). Concurrent creation and uncertain commits are also covered (`crates/server/tests/s3_bucket_create_head.rs:848`, `crates/server/tests/s3_bucket_create_head.rs:898`; §14.7 Torn write / atomicity). Existing deferrals #1191 and #1226 remain settled.

Reading-only review; no builds or tests run. Frozen C4 evidence reports all 12 new integration tests passing. The two frozen T4 XML/region conformance findings establish no additional security-defence weakening.
<!-- pdca:leaf-complete -->
