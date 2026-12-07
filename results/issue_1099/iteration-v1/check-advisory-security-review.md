Assets: metadata/namespace, commit integrity, multipart admission accounting, and fragment retention; boundaries: core publication → zonal metadata (L4), fenced custodian → metadata/GC, and operator expiry.

No security findings. This diff changes security-relevant publication and expiry paths without an identified weakening of the target threat model.

- Publication retains same-store segment verification, fence checks, size limits, and one atomic flip; the timestamp is read after segment verification (`crates/core/src/staged_publication.rs:493`, `crates/core/src/staged_publication.rs:655`). These preserve §14.5 **Torn write / half-commit observable** and **Write-path DoS / resource exhaustion** mitigations.
- Tombstone expiry checks clock identity before comparing timestamps and retains foreign or excessively future-stamped sessions (`crates/custodian/src/retirement.rs:456`). Deletion still follows the owned-index walk, waits for retirement obligations, and atomically releases the admission slot under exact-record preconditions (`crates/custodian/src/retirement/sessions.rs:371`, `crates/custodian/src/retirement/sessions.rs:938`). No weakening found against §14.5 **Clock skew**, **Premature GC**, or **Split-brain custodian**.
- Abuse-case assertions cover clock identity/skew, retention during publication/reaping, and atomic terminal deletion across crashes (`crates/custodian/src/reaper/tests.rs:2466`, `crates/dst/tests/custodian.rs:8995`, `crates/dst/tests/custodian.rs:9236`). Foreign-session residue must drain while its record remains (`crates/server/tests/multipart_reaper_tombstone.rs:613`). These support §14.6–§14.7; no missing abuse-case test identified for the changed defences.

No new dependency, unsafe code, authentication/transport change, or secret-bearing output was introduced. No threat-model wording update is required by these changes.

Reading-only review. Frozen `gate-logs/C4-ci.log` reports the cited regressions and existing GC/fencing checks passing; `gate-logs/C4-verify.log` records six tests green with the fix and five failing without it. No build or test was run during this review.
<!-- pdca:leaf-complete -->
