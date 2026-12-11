No actionable findings in this diff on either advisory lens: introduced correctness bugs or reuse, simplification, and efficiency.

Reviewed strict parameter handling, pagination and XML projection (`crates/gateway-s3/src/multipart_listing.rs:168`, `crates/gateway-s3/src/multipart_listing.rs:286`), bucket/state filtering and decode-error propagation (`crates/server/src/multipart.rs:189`), and the integration assertions (`crates/server/tests/s3_multipart_uploads_listing.rs:697`, `crates/server/tests/s3_multipart_uploads_listing.rs:948`). The prior delimiter and echoed-field findings are addressed.

Validation evidence: frozen CI and TiKV checks pass; all eight new integration tests fail by assertion without the fix and pass with it. Tests were not rerun against the read-only target. Diff coverage remains unmeasured because the coverage gate could not apply the patch to `origin/main`.

<!-- pdca:leaf-complete -->
