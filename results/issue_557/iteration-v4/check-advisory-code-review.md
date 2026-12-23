- NEEDS-HUMAN [human] — `crates/custodian/src/gc.rs:543` revokes expired leases before reclamation, making the existing reach assertion at `crates/dst/tests/network.rs:2122` incompatible with the fix: it requires a successful late renewal after GC has already deleted a fragment. The frozen `C4-ci` log shows this assertion failing on both attempts, and `C4-diff-cov` stops there too. The brief forbids changing existing tests, so updating this assertion needs an explicit scope decision. Preserve the late-renewal coverage before revocation, and check that renewals after revocation are refused; do not weaken the reclamation ordering to recover the old schedule.

No additional introduced correctness bugs or actionable reuse, simplification, or efficiency findings found in this diff. Review used the target source and frozen gate evidence; no tests were rerun and no target files were changed.

<!-- pdca:leaf-complete -->
