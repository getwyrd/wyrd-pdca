- NEEDS-HUMAN [impl] — `crates/server/tests/recovery_pages_past_scan_cap.rs:361`: The assertion claiming that recovery reads every record exactly once checks only `read.len() == 12`. Repeating one healthy key and omitting another can preserve that count, the highest id (`12`), and the last key (`inode:9`), so the remaining assertions still pass. Compare the flattened keys against the complete byte-sorted sequence of `inode_key(1..=12)` to verify identity and multiplicity, as the rubric requires. The frozen batch review reports this same gap three times; it is one finding.

No additional production-correctness or reuse/simplification/efficiency findings. Reviewed the target source and frozen gate evidence; no tests were rerun. The recorded CI, six red-to-green regressions, and existing recovery-totality tests pass.

<!-- pdca:leaf-complete -->
