Assets and boundaries: bulk chunk data / fragment integrity (§14.1); untrusted fragment bytes from the least-trusted D-server tier into storage verification, readers and maintenance (§14.2).

No security findings. The diff strengthens the existing malformed-fragment defence; no weakened mitigation, missing abuse-case test or threat-model mismatch was found.

- `crates/chunk-format/src/codec.rs:134` rejects trailing bytes after header verification and checked length arithmetic, before payload allocation or return. Existing truncation, checksum, extension and reserved-field checks remain intact. The new error contains only a fixed diagnostic (`crates/chunk-format/src/error.rs:79`); storage verification propagates it and repair excludes the fragment (`crates/chunkstore-fs/src/lib.rs:167`, `crates/core/src/repair.rs:125`). This preserves fail-closed handling under §14.5 “Malformed / malicious fragment parse” and “Silent bit rot / fragment corruption” (ADR-0019).
- `crates/chunk-format/tests/trailing_bytes.rs:35` asserts rejection of appended bytes for empty, non-empty and extended-header fragments while accepting their original forms; `crates/chunk-format/tests/trailing_bytes.rs:67` preserves truncation and checksum-error expectations. These cover the changed surface under §14.6–§14.7 “Malformed-fragment parse.” Frozen `gate-logs/C4-verify.log` records three rejection tests failing without the fix and all four tests passing with it; `gate-logs/C4-ci.log` also records the existing header/payload corruption tests passing.
- `docs/design/specs/chunk-format/v1.md:120`, `xtask/src/vectors.rs:237` and `xtask/src/vectors.rs:266` align the reader rule, invalid vector and committed-fixture consistency check with §14.5 “Multi-language client divergence” (ADR-0002). Frozen CI evidence records the consistency test and all 5 valid / 7 invalid vectors passing. No dependency, build-script or workflow changes widen the supply chain.

Read-only review of the target and frozen gate evidence; no build or tests were run for this review.

<!-- pdca:leaf-complete -->
