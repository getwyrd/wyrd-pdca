- No introduced correctness bugs found. Readable aliases remain actionable, unreadable rows are reported individually, both classes exclude destinations, and unreadable rows withhold certification (`crates/custodian/src/desired_state.rs:196`, `crates/custodian/src/rebalance.rs:186`, `crates/custodian/src/rebalance.rs:254`). The regression tests exercise those behaviors and check audit actions, counter increments, unchanged records, and recovery (`crates/custodian/tests/unreadable_drain_record.rs:342`, `crates/custodian/tests/unreadable_drain_record.rs:476`, `crates/custodian/tests/unreadable_drain_record.rs:532`).
- No actionable reuse, simplification, or efficiency findings. The change reuses the stored-value decoder, topology exclusion, and escaped-key helper (`crates/custodian/src/desired_state.rs:201`, `crates/custodian/src/rebalance.rs:582`, `crates/custodian/src/rebalance.rs:891`).

Validation evidence: the frozen logs show CI passing, all eight regression tests failing without the fix and passing with it, and 96.4% changed-line coverage. Review was read-only against the supplied target; gates were not rerun.

<!-- pdca:leaf-complete -->
