- No correctness findings introduced by this diff. Reviewed the bucket preconditions and retirement batches (`crates/core/src/metadata/ops.rs:62`, `crates/core/src/metadata/ops.rs:181`, `crates/core/src/metadata/ops.rs:533`), DELETE's final-retry classification (`crates/server/src/lib.rs:870`), and the HEAD and retry-boundary regression assertions (`crates/server/tests/s3_bucket_existence.rs:722`, `crates/server/tests/s3_bucket_existence.rs:1005`).
- No actionable reuse, simplification, or efficiency findings. The common bucket precondition is centralized at `crates/core/src/metadata.rs:110` and reused by multipart Complete at `crates/core/src/multipart/complete.rs:1926`.

Validation used source inspection and the frozen gate evidence: full CI passed; the new suite passed all eight tests, with seven assertion failures and one passing regression control before the fix. Gates were not rerun, and the target source was not modified.

<!-- pdca:leaf-complete -->
