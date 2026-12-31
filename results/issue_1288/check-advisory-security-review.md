Assets: fragment integrity, metadata/namespace, commit point, pending leases and event diagnostics; boundaries: client–L1 gateway–L4 metadata, custodian reclamation, and operator logging.

No security findings: no weakened defence or adverse security effect attributable to this diff was identified.

- **Commit authority preserved** — `crates/core/src/write.rs:701`, `crates/core/src/write.rs:774` and `crates/server/src/lib.rs:480` suppress only cleanup errors after `Committed`. Publishing errors, unknown outcomes and conflicts still propagate; `crates/server/tests/published_write_release_fault.rs:861` and `:913` assert that distinction. This preserves **§14.5 Torn write / half-commit observable** and its **§14.6–14.7** abuse-case obligation.
- **GC protections unchanged** — `crates/core/src/write.rs:488` attempts the same pending-entry removal; failure leaves the already-existing post-commit state. Reference protection and reader grace remain at `crates/custodian/src/gc.rs:862` and `:908`. The seeded test at `crates/dst/tests/custodian.rs:2845` still asserts referenced and within-grace fragments survive, including stale pending leases. Existing cleanup deferral #1301 and GC-race deferral #1314 remain outside this diff. Relevant rubric: **§14.5 Premature GC**, **§14.7 Premature GC**.
- **No new disclosure boundary identified** — the warning at `crates/core/src/write.rs:493` records an object name and cleanup diagnostics through the existing operator logging channel. Request paths and backend cause chains already use that channel (`crates/gateway-s3/src/lib.rs:494`, `crates/gateway-s3/src/error.rs:137`); cleanup diagnostics are not added to client responses. Relevant rubric: **§14.4 Information disclosure**, **§14.8 Single-provider operator trust**.

Read-only review. Frozen gate evidence reports all seven new regression tests passing and the existing DST atomicity/GC tests passing. No builds or tests were run for this review. No dependency, CI-action, unsafe-code or trust-boundary changes were introduced.

<!-- pdca:leaf-complete -->
