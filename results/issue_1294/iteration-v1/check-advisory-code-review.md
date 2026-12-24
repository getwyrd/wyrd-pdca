- NEEDS-HUMAN [impl] — `crates/server/tests/s3_write_conditions.rs:100`: Retain the spawned server's `JoinHandle` in `Served` and abort it in `Drop`. Discarding the handle detaches the task, so dropping the fixture removes its chunk-store directory while the server remains runnable until the per-test Tokio runtime shuts down, including on assertion failures. This violates the standing abort-on-drop convention. The three entries in the frozen batch-review log describe this same issue, counted here once.

No additional production correctness bugs or actionable reuse, simplification, or efficiency findings in this diff. Reviewed the target source and frozen gate evidence; no build was rerun. The recorded CI and red/green checks pass (seven tests pass with the fix; six fail without it, while the control passes).

<!-- pdca:leaf-complete -->
