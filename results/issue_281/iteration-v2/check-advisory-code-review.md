No findings. This diff is clean on both advisory lenses.

- Correctness: no introduced defect found in the boundary check (`crates/chunk-format/src/codec.rs:132`), error mapping (`crates/chunk-format/src/error.rs:108`), or regression tests (`crates/chunk-format/tests/trailing_bytes.rs:42`). Exact-length fragments and header extensions remain accepted; truncation and payload-checksum errors retain their handling.
- Reuse, simplification, and efficiency: no actionable finding. The fixture consistency test uses the real generator and compares both filenames and file contents (`xtask/src/main.rs:2302`); the new invalid vector reuses the existing valid encoding (`xtask/src/vectors.rs:197`).

Validation used the frozen gate evidence; no tests were rerun. C4-verify records five passing tests with the fix and four failures without it. C4-ci records the fixture consistency test passing and all 5 valid / 7 invalid conformance vectors passing. Mutation testing remains pending in check-gates.json.

<!-- pdca:leaf-complete -->
