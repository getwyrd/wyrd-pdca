Assets: multipart session/admission metadata, commit atomicity and audit events; boundaries: admin/management, zonal metadata and fenced custodian maintenance (§14.1–§14.2).

No security findings in this diff. The operator expiry preserves the reviewed defences:

- `crates/server/src/cli.rs:3663` validates the single-session command before opening the store. `crates/core/src/multipart/expire.rs:324` conditions authorization on the exact session bytes, preventing resurrection after concurrent deletion; it deletes nothing and leaves admission accounting untouched (§14.5 Torn write / half-commit observable; §14.8 Single-provider operator trust).
- `crates/custodian/src/retirement/sessions.rs:1002` requires authorization and a known, different consuming clock. The terminal path at `crates/custodian/src/retirement/sessions.rs:928` preserves the teardown checks and atomic count release; reconciliation remains fenced at `crates/custodian/src/reconciliation.rs:150`. The override changes tombstone retention, not fragment reclamation grace (§14.5 Premature GC, Clock skew, Split-brain custodian).
- The negative assertions remain meaningful: outstanding teardown prevents deletion (`crates/server/tests/multipart_operator_expire.rs:667`), invalid authorization encodings are rejected (`crates/server/tests/multipart_operator_expire.rs:867`), local-clock authorization is ineffective (`crates/server/tests/multipart_operator_expire.rs:933`), and delayed authorization cannot resurrect a deleted session (`crates/dst/tests/custodian.rs:10113`). No missing abuse-case test identified for the changed defence (§14.6–§14.7).

Read-only review against the target threat model, SECURITY.md and relevant ADRs. Frozen C4 evidence reports the CLI, concurrency and DST cases passing. C5's four surviving mutants were inspected; they do not establish a security defect. No builds or tests were run for this review.
<!-- pdca:leaf-complete -->
