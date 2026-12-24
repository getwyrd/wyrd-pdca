No findings on either advisory lens.

- Correctness: no introduced defect found in the revoked-entry guard, raw-byte conditional deletes, bounded batches, or conflict fallback (`crates/core/src/write.rs:955`, `crates/core/src/write.rs:963`, `crates/core/src/write.rs:1012`). The regression tests exercise conflicts across batches and noncanonical value encodings (`crates/custodian/tests/gc_revoked_lease_sweep.rs:521`); the simulation checks retained entries and commit ordering (`crates/dst/tests/custodian.rs:8956`, `crates/dst/tests/custodian.rs:9001`).
- Reuse, simplification and efficiency: no actionable cleanup found. The revoked sentinel has one shared definition (`crates/core/src/metadata/pending.rs:19`), and the sweep uses the existing decoder and operation budget (`crates/core/src/write.rs:908`, `crates/core/src/write.rs:997`).

Validation used the frozen gate evidence: `cargo xtask ci` passed, and all six new regression tests failed on the base and passed with the patch. No builds were rerun and no target files were modified.

<!-- pdca:leaf-complete -->
