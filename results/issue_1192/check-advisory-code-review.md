No findings on either advisory lens: no introduced correctness bug or actionable reuse, simplification, or efficiency issue found in this diff.

Reviewed stream ownership and fused completion (`crates/gateway-s3/src/streaming.rs:253`), preserved transport-error causes (`crates/gateway-s3/src/streaming.rs:164`, `crates/gateway-s3/src/streaming.rs:364`), shared transport-end validation (`crates/gateway-s3/src/streaming.rs:626`), and HTTP classification (`crates/gateway-s3/src/error.rs:263`). The new wire and decoder tests exercise rejection without publication, pending transport, consumer drop, error propagation, repeated completion polls, and seeded event orders (`crates/server/tests/s3_aws_chunked_body_end.rs:341`, `crates/server/tests/s3_aws_chunked_body_end.rs:809`).

Validation used the frozen gate logs: all seven new tests pass; six fail by assertion on the base, with the well-formed guard passing. Existing decoder, trailer, HTTP-wire, and PUT-ceiling suites pass. All 13 diff hunks match the read-only target. Tests were not rerun during this review.

<!-- pdca:leaf-complete -->
