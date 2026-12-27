Assets: metadata/namespace and stored-fragment integrity (§14.1); boundaries: L4 metadata reads into core consumers and the custodian's maintenance/delete authority (§14.2).

- No security findings. The diff strengthens §14.5's oversized-metadata defence: values are checked before copying into returned rows (`crates/traits/src/lib.rs:667`, `crates/metadata-redb/src/lib.rs:213`). Oversized rows still count toward scan/page bounds and continuation cursors (`crates/traits/src/lib.rs:729`, `crates/traits/src/lib.rs:749`), preserving complete enumeration. Error formatting excludes stored values (`crates/traits/src/lib.rs:375`; §14.4 Information disclosure).
- The abuse-case assertions remain meaningful (§14.6–§14.7 Oversized metadata value / Premature GC): shared conformance checks refusal and complete continuation (`crates/metadata-conformance/src/lib.rs:1782`); custodian tests retain the fleet-wide fail-closed assertion (`crates/custodian/tests/oversized_value_readers.rs:1197`) and full reader-grace assertion (`crates/custodian/tests/vacated_mark_settlement.rs:689`). Updated fixture inspection still compares refused records byte-for-byte (`crates/custodian/tests/vacated_mark_settlement.rs:666`).

The threat model records the new mitigation, its transient-read/page-byte exclusions, and its test map (`docs/design/architecture/14-threat-model.md:114`, `docs/design/architecture/14-threat-model.md:153`). No threat-model update is missing for this change.

Read-only review; no builds or tests run. Frozen C4-ci and C4-verify evidence supports the conformance, GC and redb regression checks. Native TiKV compilation is not treated as live-backend runtime evidence.
<!-- pdca:leaf-complete -->
