No introduced correctness bugs or actionable reuse, simplification, or efficiency findings found.

- NEEDS-HUMAN [human] — `docs/design/specs/chunk-format/v1.md:120`, `xtask/src/vectors.rs:237`, `crates/chunk-format/src/codec.rs:132`: Confirm the brief's three compatibility choices: the new normative rejection rule; adding the invalid vector to v1 without a version bump despite the conflicting wording at `docs/design/specs/conformance/v1.md:65`; and accepting that previously stored fragments with trailing bytes become unreadable without a recovery tool in this patch. Such fragments also cease to qualify as repair sources (`crates/core/src/repair.rs:125`), and single-copy chunks cannot be reconstructed (`crates/custodian/src/reconstruction.rs:998`). This is the planned scope/sign-off decision, not an implementation defect.

Frozen evidence confirms all three regression tests fail before the fix and pass afterward, and CI passes all 5 valid and 7 invalid conformance vectors. Non-gating diff coverage is 30.8%: the missed lines are the error's Display arm and vector-generation code; the decoder check is exercised. No builds or tests were rerun against the read-only target.

<!-- pdca:leaf-complete -->
