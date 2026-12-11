Assets: bulk object data, metadata/namespace and the commit point; boundaries: Internet → S3 gateway (L1) → storage publication, including gateway resource availability.

No security findings. This diff strengthens existing defenses; no weakened mitigation, new disclosure, or threat-model mismatch was identified.

The decoder owns its source and requires transport EOF after valid framing (`crates/gateway-s3/src/streaming.rs:249`, `crates/gateway-s3/src/streaming.rs:475`, `crates/gateway-s3/src/streaming.rs:623`). Errors propagate before publication; chunk signatures, decoded-length checks, allocation bounds and trailer verification remain enforced. This supports §14.5 “Torn write / half-commit observable” and “Write-path DoS / resource exhaustion.” The request-body deadline remains explicitly deferred to #1191 (`crates/gateway-s3/src/streaming.rs:474`), not a new finding.

Transport failures receive a fixed client-facing message while preserving their existing diagnostic cause chain (`crates/gateway-s3/src/error.rs:263`; §14.4 Gateway information disclosure). Removing `tokio-stream` adds no supply-chain exposure (`Cargo.lock:5038`; §14.5 Supply-chain compromise).

Abuse cases assert rejection without creating or replacing objects, and a 256-seed campaign exercises transport completion, extra bytes, faults and consumer drop (`crates/server/tests/s3_aws_chunked_body_end.rs:340`, `crates/server/tests/s3_aws_chunked_body_end.rs:372`, `crates/server/tests/s3_aws_chunked_body_end.rs:789`; §14.6–§14.7). The runtime documentation records the strengthened behavior (`docs/design/architecture/06-runtime-view.md:24`).

Reading-only review. Frozen gate evidence reports seven new tests passing, six failing on the base, and the existing decoder, trailer, wire and ceiling regressions passing. No builds or tests were run for this review.
<!-- pdca:leaf-complete -->
