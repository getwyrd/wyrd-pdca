No findings on either advisory lens: no introduced correctness bugs or actionable reuse, simplification, or efficiency issues found.

The module declarations and re-exports (`crates/core/src/metadata.rs:26`, `crates/core/src/metadata.rs:34`) preserve the existing public paths. Comparison against the patch's original source found unchanged production bodies and literals, with module plumbing and scoped visibility changes. All 46 relocated tests remain registered (`crates/core/src/metadata.rs:228`), retain their names and assertions, and appear as passing in the frozen C4-ci output.

Validation limitation: the frozen evidence records successful workspace clippy/build and core tests, but C4-ci timed out after 7,200 seconds during server request-capacity tests. Full CI completion remains unverified; this is not evidence of a defect introduced by the split.

<!-- pdca:leaf-complete -->
