No findings on either advisory lens: introduced correctness bugs or actionable reuse, simplification, and efficiency improvements.

Reviewed cursor and group handling (`crates/server/src/container_listing.rs:116`), continuation-token compatibility (`crates/gateway-s3/src/listing.rs:297`), per-record refusal handling (`crates/core/src/metadata/stored_value.rs:190`), and deadline enforcement (`crates/server/src/container_listing.rs:73`), including their regression coverage.

Validation used the read-only target and frozen gate evidence; no builds were rerun. The logs record passing CI, all 18 new HTTP tests, the unchanged 24-test S3 listing suite, and both DST listing tests.

<!-- pdca:leaf-complete -->
