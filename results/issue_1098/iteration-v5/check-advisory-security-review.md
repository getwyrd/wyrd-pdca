Assets: fragment bytes, multipart metadata/admission state, commit integrity and maintenance events; boundaries: zonal metadata/coordination, custodian maintenance authority and GC deletion of D-server fragments (§14.1–§14.2).

No security findings in this diff. No weakened defence, missing abuse-case coverage or necessary threat-model update identified.

- The new exits retain foreign-clock and skew guards, exact-session CAS, absent-obligation preconditions and atomic retirement obligations (`crates/custodian/src/reaper.rs:984`, `crates/custodian/src/reaper.rs:1125`, `crates/custodian/src/reaper.rs:1476`). These preserve §14.5 “Torn write / half-commit observable” and “Clock skew extends a lease or breaks GC timing”.
- The deployed orphan grace remains 60 seconds, with strict late-write bounds and checks against both pending-lease TTLs (`crates/custodian/src/gc.rs:335`, `crates/server/src/custodian.rs:123`). Boundary coverage asserts no reclamation one tick early (`crates/custodian/tests/gc.rs:1956`), supporting §14.5 Premature GC.
- Crash/restart coverage exercises both exits, and the publication race asserts that a stale flip loses while a winning publication retains its segments (`crates/dst/tests/custodian.rs:11883`, `crates/dst/tests/custodian.rs:12096`; §14.6–§14.7). The dependency additions are existing workspace crates used only for tests (`crates/metadata-fdb/Cargo.toml:47`, `crates/metadata-tikv/Cargo.toml:40`; §14.5 Supply-chain compromise).

Reading review only. The supplied C4-ci log records the relevant tests passing; C4-verify records all eight integration tests passing with the fix. No builds or tests were run for this review.
<!-- pdca:leaf-complete -->
