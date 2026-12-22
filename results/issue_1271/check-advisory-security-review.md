Assets: metadata/namespace (§14.1); boundaries: gateway (L1) → metadata commit authority (§14.2), exercised through test coverage only.

- No security findings; this test-only diff has no production security effect. The counter at `crates/server/tests/s3_bucket_delete.rs:412` observes completed fence reads while preserving the underlying result. The bounded wait at `crates/server/tests/s3_bucket_delete.rs:278`, used before bucket deletion at `crates/server/tests/s3_bucket_delete.rs:2167`, establishes the absent-key ordering. The unchanged assertions at `crates/server/tests/s3_bucket_delete.rs:2196` and `crates/server/tests/s3_bucket_delete.rs:2206` still require refusal under the old bucket pin and preservation of the new bucket's object. This retains the defence and abuse-case coverage in §14.5 and §14.7, “A write racing a bucket's deletion” (ADR-0046 decisions 2 and 5). No threat-model update is needed.

Reading review only. Frozen C4-ci evidence records the affected test passing; C4-verify reports green-only. No builds or tests were run during this review.

<!-- pdca:leaf-complete -->
