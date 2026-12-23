No findings on either advisory lens: no introduced correctness bug or actionable reuse, simplification, or efficiency issue found in this diff.

Reviewed exact-value lease revocation, bounded batches and conflict fallback, unknown commit results, reference-read ordering, partial-deletion recovery, and the new regression/DST tests against the target source.

Validation uses the frozen gate evidence: all 14 new regression tests and both new DST properties pass. CI and diff coverage remain unsuccessful because `crates/dst/tests/network.rs:2122` requires a late renewal to land after fragment deletion, a schedule the new revocation prevents. This existing gate failure is not an additional advisory finding or an acceptance verdict.

<!-- pdca:leaf-complete -->
