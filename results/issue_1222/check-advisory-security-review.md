Assets: bucket namespace metadata and credential-protected access (§14.1); boundaries: external clients → S3 gateway (L1) → metadata/container seam (§14.2), within ADR-0046's single-owner Alpha deployment.

No findings. No weakened defence or adverse security effect identified in this diff.

- Authentication still precedes both new routes (`crates/gateway-s3/src/dispatch.rs:54`). The new abuse-case test asserts unsigned, malformed, unknown-key, wrong-secret, altered-request and stale requests return `403`, disclose no bucket document and perform no bucket-record read (`crates/server/tests/s3_bucket_list_location.rs:1568`). This preserves §14.5 External-principal impersonation and supplies §14.6 abuse-case coverage.
- The new reads retain the metadata boundary: listing uses the capped scan and rejects mismatched records (`crates/server/src/lib.rs:868`); continuation tokens are bounded before decoding (`crates/gateway-s3/src/bucket.rs:501`); XML-invalid names and backend failures produce errors. Ambiguous selectors remain refused, including on bulk delete (`crates/gateway-s3/src/routing.rs:209`, `crates/gateway-s3/src/routing.rs:346`). No weakening of §14.2 boundary validation or §14.4 gateway disclosure/tampering defences was found.

No dependency, build-script, CI-action, unsafe-code, transport, cryptographic, lease or GC changes. The single-owner scope remains consistent with ADR-0046; no diff-induced threat-model update is needed.

Reading review only; no build or tests run. Frozen `gate-logs/C4-ci.log` reports all 19 new integration tests passing, including the authentication abuse case.
<!-- pdca:leaf-complete -->
