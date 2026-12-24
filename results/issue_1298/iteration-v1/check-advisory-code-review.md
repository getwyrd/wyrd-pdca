No findings. The diff is clean on both advisory lenses: introduced correctness bugs and reuse, simplification, or efficiency issues.

Reviewed the affected source in `$PDCA_TARGET`, including conditional deletion and conflict handling (`crates/core/src/write.rs:921`, `crates/core/src/write.rs:986`), the shared revocation definition (`crates/core/src/metadata/pending.rs:127`, `crates/custodian/src/gc.rs:2101`), and the regression and DST assertions (`crates/custodian/tests/gc_revoked_lease_sweep.rs:361`, `crates/dst/tests/custodian.rs:9013`). Frozen gate logs confirm CI passed, all four regression tests failed without the fix and passed with it, and both new DST tests passed. Checks were not rerun.

<!-- pdca:leaf-complete -->
