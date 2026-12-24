No findings. The diff is clean under both advisory lenses: introduced correctness bugs and actionable reuse, simplification, or efficiency issues.

Reviewed the shared revocation constant (`crates/core/src/metadata/pending.rs:14`, `crates/custodian/src/gc.rs:134`), conditional deletion and bounded conflict fallback (`crates/core/src/write.rs:962`), regression tests (`crates/custodian/tests/gc_revoked_lease_sweep.rs:260`), and seeded race coverage (`crates/dst/tests/custodian.rs:8768`) against the read-only target source.

Frozen gate evidence confirms all five regression tests fail on the base and pass with the patch, both added DST tests pass, and CI passes. No tests were rerun for this advisory review.

<!-- pdca:leaf-complete -->
