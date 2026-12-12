- NEEDS-HUMAN [impl] — `crates/server/tests/s3_aws_chunked_body_end.rs:480`, `:524`, `:629`: the new reader abort/join lifecycle (`crates/gateway-s3/src/streaming.rs:304`, `:317`) is covered only by ordinary Tokio tests with fixed timings. The diff adds no seeded Tier-0 coverage required by the rubric for new concurrent paths. Add a seeded regression exercising consumer drop while the reader is pending or backpressured, and reader completion/failure ordering; assert source release and that task failure cannot become a clean stream end. This is one coverage gap, reported twice in the frozen T4 batch-review log.

No additional production correctness defects or actionable reuse, simplification, or efficiency findings found. Reviewed the target source and frozen gate evidence; tests were not rerun. The request-body deadline remains explicitly deferred to #1191.

<!-- pdca:leaf-complete -->
