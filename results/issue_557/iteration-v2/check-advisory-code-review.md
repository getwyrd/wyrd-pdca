- NEEDS-HUMAN [human] — `crates/custodian/src/gc.rs:539` makes the existing reachability requirement at `crates/dst/tests/network.rs:2122` impossible: that assertion requires a successful late renewal after GC deletes a fragment, whereas the new revocation prevents that renewal from committing. Both frozen C4-ci attempts fail there, and C4-diff-cov stops on the same assertion. The brief explicitly prohibits editing existing tests, so a scope decision is needed to update this expectation while preserving the checks that late renewals fail the write closed.

No additional correctness bugs introduced by this diff, or actionable reuse, simplification, or efficiency findings. Reviewed the target source and frozen gate evidence; tests were not rerun. The new regression suite and both new seeded DST properties pass in the supplied logs.

<!-- pdca:leaf-complete -->
