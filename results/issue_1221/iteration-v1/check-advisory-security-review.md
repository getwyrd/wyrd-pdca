Assets: metadata/namespace and commit integrity; boundaries: Internet → S3 gateway (L1) → metadata store (L4).

- NEEDS-HUMAN [impl] — Missing CreateBucket body-admission abuse coverage (`crates/gateway-s3/src/bucket.rs:194`, `crates/server/tests/s3_bucket_create_head.rs:593`; threat model §14.4 Gateway/Tampering and §14.6 Abuse-case tests). The new tests send correctly signed, completely framed bodies; their malformed-XML cases do not assert that failed payload verification, transport truncation or the 4,096-byte cap prevents bucket creation. Existing shared-helper coverage exercises multipart Create/Abort only (`crates/server/tests/s3_multipart_sessions.rs:1599`). Add CreateBucket regression cases asserting refusal and an absent bucket record for each of those body failures. The implementation currently checks before committing, but these tests would catch that ordering or the new route’s verification being bypassed.

No concrete weakening of the implementation’s defences was identified. Review was read-only, using target source and frozen gate evidence; no builds or tests were run.
<!-- pdca:leaf-complete -->
