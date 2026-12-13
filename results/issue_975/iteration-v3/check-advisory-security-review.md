Assets: bulk fragments, metadata/orphan ledger, lease/fencing state; boundaries: custodian (L4), zonal metadata/coordination (L4/L5), and D servers — documentation and tests only.

- Threat-model wording update — `docs/design/architecture/10-quality-risks-glossary.md:45` now records indefinitely retained marks and unmarked late fragments, owned by #1225. Cross-reference this multipart exception in §14.8–14.9 and qualify §14.5 “Torn write / half-commit observable” and §14.6's interrupted-write collection claim (`docs/design/architecture/14-threat-model.md:102`, `docs/design/architecture/14-threat-model.md:128`). Those statements still promise failed-write collectability without the exception this diff documents. This is documentation alignment; the deferred reclamation implementation remains #1225's scope.

No runtime security effect or weakened defence found. The added regression at `crates/custodian/tests/multipart_session_terminal.rs:1796` checks mark retention beyond the deadline, eventual deletion of the covered late fragment, and preservation of committed fragments, supporting §14.5 Premature GC and §14.6–14.7. Existing abuse-case assertions remain intact; no dependencies or production code change.

Read-only review. Frozen C4-ci evidence reports the new test passing and all checks passed; C4-verify is green-only. No builds or tests were run for this review. No NEEDS-HUMAN findings.
<!-- pdca:leaf-complete -->
