Assets: metadata/namespace, commit integrity, fragment durability and admission capacity; boundaries: zonal metadata/coordination, the fenced custodian and operator maintenance plane (§14.1–14.2).

No security findings in this diff. It changes security-relevant lifecycle handling, but no weakening of the target threat model's defences was identified.

- Tombstone expiry checks clock identity before reading the stamp, retains implausibly future-stamped records, and uses a strict expiry comparison (`crates/custodian/src/retirement.rs:470`). Terminal deletion still waits for residue and obligations to drain and atomically conditions the session deletion and admission decrement on their prior records (`crates/custodian/src/retirement/sessions.rs:371`, `crates/custodian/src/retirement/sessions.rs:938`). These preserve §14.5 Clock skew, Premature GC and Write-path DoS mitigations.
- Publication keeps segment verification and the final commit on one store, reads the timestamp after segment verification, and rechecks fencing and batch limits before sending the flip (`crates/core/src/staged_publication.rs:495`, `crates/core/src/staged_publication.rs:654`). No atomicity defence is removed (§14.5 Torn write / half-commit observable).
- The added tests assert retention across clock boundaries, preservation during the retry window, and atomic recovery after terminal-delete crashes (`crates/custodian/src/reaper/tests.rs:2501`, `crates/dst/tests/custodian.rs:8995`, `crates/dst/tests/custodian.rs:9314`). Foreign-session residue draining is also asserted (`crates/server/tests/multipart_reaper_tombstone.rs:613`). No missing abuse-case test was identified for the changed defences (§14.6–14.7).

Read-only review of the patch, target sources, SECURITY.md, threat model and relevant ADRs. Frozen C4-ci evidence records the cited tests passing; C4-verify records six tests green with the fix and five failing with production changes reverted. No builds or tests were run for this review.

<!-- pdca:leaf-complete -->
