No findings on either lens: no introduced correctness bugs or actionable reuse, simplification, or efficiency issues found.

- Both CLI paths reuse the existing `ChunkIds` implementation, retaining one minter for the entire write (`crates/server/src/cli/put_get.rs:113`, `crates/server/src/cli/store.rs:388`). The inode no longer determines chunk ids.
- The concurrency regression identifies create commits by batch content, holds both writers after their fragment writes, and explicitly checks W1's successful commit and byte-for-byte readback, W2's conflict, and the surviving name binding (`crates/server/tests/cli_chunk_ids_leave_the_inode.rs:293`, `crates/server/tests/cli_chunk_ids_leave_the_inode.rs:368`). No test-fidelity defect found.
- Frozen evidence: `C4-verify.log` records all four integration cases assertion-red without the fix and green with it; `C4-ci.log` also records the new local-path unit test passing (`crates/server/src/cli/tests.rs:471`). The non-gating 25% diff-coverage result remains a measurement limitation here: its server command selects only the integration test, omitting that unit test, and its three core misses point to comments (`crates/core/src/metadata/segmented_shape_invariants.rs:743`). Tests were not rerun during this read-only review.

<!-- pdca:leaf-complete -->
