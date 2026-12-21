Assets: multipart metadata, commit integrity, admission/epoch state, stored fragments and maintenance events; boundaries: custodian ↔ zonal metadata/coordination and GC ↔ D-server storage (§14.1–§14.2).

No security findings. This diff adds recovery for abandoned `Completing` sessions without an identified weakening of the existing defences or a missing abuse-case test. No threat-model update is required by the changed behaviour.

- Atomic fencing and fail-closed guards remain intact: `crates/custodian/src/reaper.rs:1473` uses the existing exact-session/absent-obligation batch builder; profile and foreign-clock checks precede judgment (`:632`, `:967`), and the new judgment uses one clock reading with skew checks (`:1122`). The rollback retains the attempt charge and advances the epoch (`crates/core/src/multipart/session.rs:573`). Relevant rubric: §14.5 Torn write / half-commit, Clock skew, and Write-path DoS.
- GC grace remains 60 seconds with both strict late-write bounds (`crates/custodian/src/gc.rs:335`) and compile-time checks covering both pending-lease TTLs (`crates/server/src/custodian.rs:123`). Boundary coverage (`crates/custodian/tests/gc.rs:1842`), crash coverage (`crates/dst/tests/custodian.rs:11883`), and both publication/rollback interleavings (`:12096`) assert the protected outcomes. Relevant rubric: §14.5 Premature GC and Torn write; §14.6–§14.7 abuse-case tests.
- Dependency changes add only the existing workspace `wyrd-core` as a development dependency (`crates/metadata-fdb/Cargo.toml:47`, `crates/metadata-tikv/Cargo.toml:40`); no new external package, build script or CI action is introduced (§14.5 Supply-chain compromise; ADR-0008/ADR-0030).

Reading-only review. Frozen `gate-logs/C4-ci.log` records the cited regression tests and dependency walls passing; `gate-logs/C4-verify.log` records eight tests passing with the fix and seven failing without it. No build or test was run during this review.
<!-- pdca:leaf-complete -->
