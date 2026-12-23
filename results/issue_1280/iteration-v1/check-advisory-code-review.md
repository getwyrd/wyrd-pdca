- NEEDS-HUMAN [impl] — `crates/core/tests/oversized_value_readers.rs:895`: The new oversized-gate unlink test asserts only that 900 `orphan:` keys exist. It still passes if those marks name the wrong chunks, fragment indices, or D servers, or carry incorrect timestamps, so it does not establish that every removed fragment has its correct retirement mark. Compare the complete key/value set for chunks 1–100, fragment indices 0–8 and their placements, with each value equal to the decimal encoding of `T0`. The existing exact-set assertion at `crates/core/src/metadata/retirement/tests.rs:698` provides a reusable pattern. This confirms the finding in the frozen T4 batch-review log.

No additional introduced correctness bugs or actionable reuse, simplification, or efficiency findings identified. Validation relied on the supplied frozen gate evidence: CI and all 38 reader tests passed; no builds were rerun.

<!-- pdca:leaf-complete -->
