Assets: bulk fragments, metadata/orphan ledger, lease/grace coordination state; boundaries: D servers ↔ custodian ↔ zonal metadata/coordination (§14.1–§14.2), through documentation and test coverage only.

No diff-scoped security findings. This patch has no runtime security effect: it changes design documentation and adds a regression test without weakening a production defence or an existing assertion.

- `crates/custodian/tests/multipart_session_terminal.rs:1796` adds coverage for marks surviving repeated GC passes beyond the write deadline and grace, followed by reclamation of a late fragment and preservation of committed fragments. This supports §14.5 **Premature GC** and §14.6–§14.7; the retention mechanism remains at `crates/custodian/src/gc.rs:1044`, with reference protection at `crates/custodian/src/gc.rs:740`.
- `docs/design/proposals/draft/0016-multipart-commit-protocol.md:1665` and `docs/design/architecture/10-quality-risks-glossary.md:45` document existing acceptance-versus-publication limits and storage leaks owned by #1225. They do not introduce a new bypass of §14.5 **Torn write / half-commit**, **Premature GC**, or **Write-path DoS / resource exhaustion**. The deferred leaks are not new findings against this diff.

Read-only review; no builds or tests run. Frozen `gate-logs/C4-ci.log` records the new test, existing mark-sweep controls, and referenced-fragment protection test passing. `C4-verify` reports green-only evidence, not an independently verified red leg.

<!-- pdca:leaf-complete -->
