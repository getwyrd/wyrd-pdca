No additional in-scope findings in either lens: introduced correctness bugs or weak tests; reuse, simplification, or efficiency.

The adoption-to-settlement gap at `crates/custodian/src/premark.rs:605` remains explicitly documented at `crates/custodian/src/premark.rs:117`. Iteration 2 of `brief.md` excludes closing it from this round; the three frozen T4 batch-review findings repeat that same gap, so it is not re-raised here.

Validation evidence: frozen CI and red/green verification passed; diff coverage was 96.6%. The frozen CI log confirms the new malformed-placement, pre-mark preservation, refused-session conflict, owned-entry deletion race, and seeded DST regressions ran successfully. No tests were rerun and no target files were modified.

<!-- pdca:leaf-complete -->
