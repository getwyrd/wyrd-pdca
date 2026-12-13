No findings. This diff is clean on both advisory lenses: introduced correctness bugs and actionable reuse, simplification, or efficiency issues.

The regression at `crates/custodian/tests/multipart_session_terminal.rs:1796` checks retained mark bytes, late-fragment reclamation, and committed-fragment retention using the existing rig. The documentation's mark classifications and residuals at `docs/design/proposals/draft/0016-multipart-commit-protocol.md:1428` and `docs/design/proposals/draft/0016-multipart-commit-protocol.md:1690` agree with the target implementation.

Frozen C4-ci evidence records the new test passing. C4-verify provides green-only evidence; no tests were rerun against the read-only target.

<!-- pdca:leaf-complete -->
