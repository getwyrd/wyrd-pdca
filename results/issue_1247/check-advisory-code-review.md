- Correctness: no introduced bugs found in the diff. Reviewed allocation guards and budget handling (`crates/core/src/inode_alloc.rs:196`), bounded seeding (`crates/core/src/inode_alloc.rs:357`), cancellation-safe audit attribution (`crates/core/src/inode_alloc.rs:481`), and the concurrent progress-write assertions (`crates/dst/tests/concurrency.rs:1079`).
- Reuse, simplification and efficiency: no actionable findings. The CLI delegates to the shared core implementation (`crates/server/src/cli/store.rs:80`); retirement detection uses the shared key builder and a one-entry page (`crates/core/src/inode_alloc.rs:324`).

Validation used the supplied frozen gate evidence: CI and both allocator DST tests passed; the binding suite passed all 17 tests with the fix and failed 16 without it; diff coverage reported 96.5% of instrumentable changed lines. No tests were rerun for this advisory review. The documented retirement race deferred to #1249 is not re-raised.

<!-- pdca:leaf-complete -->
