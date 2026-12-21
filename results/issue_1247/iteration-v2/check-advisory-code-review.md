No findings on either lens: introduced correctness bugs, or actionable reuse, simplification, and efficiency improvements.

Reviewed the allocator and bounded seed (`crates/core/src/inode_alloc.rs:194`, `crates/core/src/inode_alloc.rs:364`), retirement-range helper (`crates/core/src/multipart/keys.rs:714`), changed callers, and regression tests. The deadline regressions check each store-call start (`crates/server/tests/inode_allocator_safety.rs:984`); the DST checks cover allocation safety, timing, and committed state after ambiguous outcomes (`crates/dst/tests/concurrency.rs:1102`, `crates/dst/tests/concurrency.rs:1323`). The explicitly deferred #1249 interleaving is not re-raised.

Validation evidence: frozen C4-verify logs show all 11 tests passing with the fix, with 10 failing on the base; C4-ci confirms the DST tests and full CI passed. No builds or tests were rerun for this read-only review.

<!-- pdca:leaf-complete -->
