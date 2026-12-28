No findings on either advisory lens: no introduced correctness bugs or actionable reuse, simplification, or efficiency issues found.

- `crates/core/src/write.rs:804`: streaming reuses the existing renewal check with the caller’s clock and returns before leasing or writing the next chunk on a late renewal; both chunk-dispatch sites pass that clock.
- `crates/core/tests/stream_late_renewal.rs:186` and `crates/dst/tests/network.rs:2273`: regression assertions cover the deadline boundary, typed failure, no later writes, and no publication. The fixed-seed sweep at `crates/dst/tests/network.rs:2302` requires all three race outcomes.

Validation evidence: frozen logs show CI/DST passing, the new deadline test failing without the fix by publishing an object, and both boundary tests passing with the fix. Tests were not rerun during this read-only review.

<!-- pdca:leaf-complete -->
