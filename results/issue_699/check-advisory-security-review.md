Assets: metadata/chunk maps, commit point, bulk fragments, and coordination/fencing state (§14.1); boundaries: custodian ↔ zonal metadata/coordination and D servers (§14.2), exercised through tests and comments only.

No security findings. This diff has no production security effect and requires no threat-model update.

- `crates/custodian/src/backfill.rs:119`, `crates/custodian/src/rebalance.rs:346`, and `crates/custodian/tests/segmented_map_repoint.rs:30`: comment-only changes describe existing generation-conditioned writes and point to additional coverage. They change no commit, reclamation, fencing, validation, or logging behavior (§14.5 Torn write / half-commit observable; Premature GC; Split-brain custodian).
- `crates/dst/tests/custodian.rs:250` preserves the existing placement-write predicate. The added assertions require the resolved root and exact placement record (`:8233`), reject a stale move landing after replacement (`:8394`), require a losing pass to remain blocked (`:8440`), and verify destination-fragment integrity (`:8489`). The schedule sweep requires actual restart and conflict outcomes for both passes (`:8533`); existing abuse-case assertions remain intact (§14.5 Torn write / half-commit observable; Silent bit rot / fragment corruption; §14.6–§14.7).

Read-only review; no builds or tests run. Frozen C4-ci evidence records both new campaigns and committed regression seeds passing. C4-verify is green-only; diff coverage is unmeasured. No dependencies, features, build scripts, or CI workflows change.
<!-- pdca:leaf-complete -->
