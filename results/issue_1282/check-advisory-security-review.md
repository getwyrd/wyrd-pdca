Assets: metadata/namespace, commit integrity, fragment retention, audit events; boundaries: external client → gateway (L1) → metadata (L2/L4), and metadata → custodian (L4).

No security findings. This diff strengthens the oversized-metadata defence; no weakening of an existing mitigation was identified.

- The shared admission check rejects oversized values before copying, and scan/page accounting includes refused rows while preserving healthy rows and continuation (`crates/traits/src/lib.rs:667`, `crates/traits/src/lib.rs:729`, `crates/traits/src/lib.rs:749`). Error formatting omits stored values (`crates/traits/src/lib.rs:375`). This supports §14.5 “One oversized metadata value” and §14.4 Information disclosure.
- Publication refuses unreadable inode records before committing; named overwrites retain their binding check, and backfill reports blocked work instead of certifying it (`crates/core/src/metadata/inode.rs:227`, `crates/core/src/metadata/ops.rs:603`, `crates/custodian/src/backfill.rs:255`, `crates/custodian/src/backfill.rs:296`). These preserve §14.5 Torn write / half-commit, name-id reuse, and Premature GC protections (ADR-0015, ADR-0011).
- The S3 regression asserts refused publication leaves the existing object readable and the bucket listable (`crates/server/tests/s3_object_metadata.rs:384`). Changed GC fixtures still verify exact stored bytes through conditional comparisons (`crates/custodian/tests/vacated_mark_settlement.rs:659`). The threat model records the new mitigation and coverage (`docs/design/architecture/14-threat-model.md:114`, `docs/design/architecture/14-threat-model.md:153`), consistent with §14.6–§14.7.

Reading review only: target source and frozen gate evidence were inspected; no builds or tests were run. The supplied logs report passing conformance, oversized-reader, publication and GC-grace regressions. Endpoint-gated live backend tests are not treated as executed merely because their gate is green.
<!-- pdca:leaf-complete -->
