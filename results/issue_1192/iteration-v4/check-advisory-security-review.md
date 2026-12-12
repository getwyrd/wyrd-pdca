Assets: stored object bytes, metadata/namespace and the commit point (§14.1); boundaries: Internet → S3 gateway (L1) → storage write/commit path (§14.2), including gateway resource availability and dependency trust.

No security findings. This diff strengthens existing defences; no weakened mitigation or missing abuse-case test was identified.

- `crates/gateway-s3/src/streaming.rs:249` makes the consumer own the decoder and source; dropping it releases the body without a detached reader. `crates/gateway-s3/src/streaming.rs:475` requires transport EOF after the terminator and rejects extra bytes or transport failures before publication. Signature verification and allocation bounds remain intact. These strengthen §14.5 “Write-path DoS / resource exhaustion” and “Torn write / half-commit observable.” The body deadline is explicitly deferred to #1191 at `crates/gateway-s3/src/streaming.rs:49`.
- `crates/gateway-s3/src/error.rs:263` returns a generic `400 IncompleteBody`; `crates/gateway-s3/src/streaming.rs:164` preserves the transport cause for existing logging without exposing it in the response (§14.4 Gateway information disclosure). `crates/gateway-s3/Cargo.toml:39` removes the decoder's `tokio-stream` dependency; no dependency or build trust is added (§14.5 “Supply-chain compromise”).
- `crates/server/tests/s3_aws_chunked_body_end.rs:340`, `:372`, `:501`, `:667` and `:789` cover refusal without publication or overwrite, source release, panic-before-EOF and 256 seeded transport/consumer sequences (§14.6–§14.7). Existing signature, checksum and size-bound assertions remain. Frozen gate evidence records all seven new tests passing, six failing without the fix, and the existing decoder/wire suites passing. The living runtime description is updated at `docs/design/architecture/06-runtime-view.md:24`; no threat-model mismatch was identified.

Read-only review of the target and supplied evidence; no build or test suite was run.
<!-- pdca:leaf-complete -->
