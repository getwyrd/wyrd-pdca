- NEEDS-HUMAN [impl] — `crates/server/tests/published_write_release_fault.rs:380`: Retain the spawned S3 server's `JoinHandle` in `World` and abort it in `Drop`. Discarding the handle detaches the indefinitely running server, so dropping `World` removes its temporary chunk directory while leaving the listener and gateway alive until runtime teardown. This violates the rubric's requirement to abort spawned helper tasks on drop. The existing fixture at `crates/server/tests/s3_key_length_limit.rs:118` provides the pattern. Both entries in the frozen T4 batch-review log describe this same issue; count it once.

No additional correctness findings or actionable reuse, simplification, or efficiency findings in this diff. Validation uses the frozen gate evidence: CI passed; the regression suite passed all seven tests with the fix and failed five without it. No gates were re-run and the target source was not modified.

<!-- pdca:leaf-complete -->
