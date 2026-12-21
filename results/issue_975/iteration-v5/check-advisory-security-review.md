Assets: bulk fragments, multipart/orphan metadata and lease timing; boundaries: D servers, custodian, and zonal metadata/coordination (§14.1–§14.2), through documentation and regression coverage only.

No runtime security effect or weakened defence found. The added test checks retained marks, eventual reclamation of the late fragment, and preservation of committed fragments (`crates/custodian/tests/multipart_session_terminal.rs:1814`, `crates/custodian/tests/multipart_session_terminal.rs:1834`; §14.5 Premature GC, §14.6–§14.7). Frozen `gate-logs/C4-ci.log` records this test and the existing GC sweep tests passing; no builds or tests were run for this review.

- Threat-model wording update: `docs/design/architecture/10-quality-risks-glossary.md:45` now records indefinitely retained marks and unmarked late fragments under #1225, but `docs/design/architecture/14-threat-model.md:102` (§14.5 Torn write / half-commit) still describes failed-write chunks as collectable, and `docs/design/architecture/14-threat-model.md:128` (§14.6) unconditionally says their orphans are collected. Qualify those collection claims and cross-reference the documented residuals in §14.8/§14.9. This finding concerns model currency; deferred reclamation remains owned by #1225.

<!-- pdca:leaf-complete -->
