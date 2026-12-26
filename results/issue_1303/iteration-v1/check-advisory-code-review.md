No findings on either advisory lens: no introduced correctness bugs or actionable reuse, simplification, or efficiency issues identified in the supplied diff.

Review limitation: `$PDCA_TARGET` does not match the patch's base. At `crates/custodian/src/desired_state.rs:166`, it still calls `meta.scan`, whereas the diff's preimage uses `rows_under`; the new test file is also absent. Review therefore used the diff, available target-source context, and frozen gate evidence; the complete patched implementation could not be independently grounded in this target. This is a review limitation, not a patch defect.

Frozen evidence confirms all seven new tests pass with the fix and fail without it, both existing drain-reader regressions pass, and `cargo xtask ci` passes. No tests were rerun and no target files were modified.

<!-- pdca:leaf-complete -->
