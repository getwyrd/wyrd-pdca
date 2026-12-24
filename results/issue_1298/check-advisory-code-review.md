No findings on either advisory lens: no introduced correctness bugs or actionable reuse, simplification, or efficiency issues identified in this diff.

Reviewed the shared revocation definition (`crates/core/src/metadata/pending.rs:19`), conditional deletion and bounded conflict retries (`crates/core/src/write.rs:949`), and the regression and simulation assertions (`crates/custodian/tests/gc_revoked_lease_sweep.rs:426`, `crates/custodian/tests/gc_revoked_lease_sweep.rs:533`, `crates/custodian/tests/gc_revoked_lease_sweep.rs:616`, `crates/dst/tests/custodian.rs:8870`).

Validation used the frozen gate evidence; no builds were rerun. It records seven regression tests failing on the base and passing with the patch, passing CI including both added DST legs, and execution of all 41 instrumentable changed production lines.

<!-- pdca:leaf-complete -->
