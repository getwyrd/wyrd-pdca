Assets: bulk fragments and multipart/orphan metadata; boundaries: D servers, custodian (L4), and zonal metadata/coordination (L4/L5), touched through documentation and tests only.

No security findings. The diff has no production security effect and weakens no defence identified in the target threat model.

- `docs/design/proposals/draft/0016-multipart-commit-protocol.md:1574` distinguishes write acceptance from publication and identifies retained orphan marks as the protection for late arrivals. `docs/design/architecture/10-quality-risks-glossary.md:45` records the existing storage leaks and their owner, #1225. These changes do not relax GC, fencing, deadline enforcement, or admission controls (§14.5 Premature GC; Clock skew; Write-path DoS / resource exhaustion). The deferred leaks are not new findings against this diff.
- `crates/custodian/tests/multipart_session_terminal.rs:1793` adds coverage using the existing manual-clock rig: marks remain byte-identical after repeated GC passes beyond the deadline and grace, a subsequently arriving fragment is reclaimed, and committed fragments remain. Existing assertions are preserved, including `crates/custodian/tests/gc_mark_sweep.rs:1210` for event-mark retention (§14.6 abuse-case tests; §14.7 Premature GC). No missing abuse-case test was identified for the change.

Reading-only review. Frozen `gate-logs/C4-ci.log` records the new test passing; `C4-verify` reports green-only verification. No build or test suite was run for this review.

<!-- pdca:leaf-complete -->
