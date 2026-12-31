- No introduced correctness findings. The obligation and its segment records are installed atomically with absence checks (`crates/core/src/metadata/retirement.rs:411`); Complete uses the same installation path (`crates/core/src/multipart/complete.rs:1950`). The stale-drain regression checks retirement after inode reuse (`crates/custodian/tests/over_ceiling_flat_retirement.rs:1499`).
- No reuse, simplification, or efficiency findings. The patch shares the existing segment encoder (`crates/core/src/staged_publication.rs:700`) and uses the existing segment drain (`crates/custodian/src/retirement/marks.rs:1013`), retaining operation and byte limits (`crates/core/src/metadata/retirement.rs:592`).

Validation evidence: frozen logs report CI passing, all 15 regression tests passing with nine failing before the fix, and 100% coverage of instrumentable changed lines. No tests were rerun; the target remained read-only.

<!-- pdca:leaf-complete -->
