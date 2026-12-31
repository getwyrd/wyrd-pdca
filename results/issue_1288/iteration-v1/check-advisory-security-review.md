Assets: metadata/namespace, commit point, pending leases, fragment integrity, event log; boundaries: gateway (L1) → metadata authority (L4), and indirectly custodian GC (§14.1–§14.2).

No security findings or adverse security effect identified in this diff.

- Publication errors and conflicts still propagate; only cleanup after confirmed publication becomes best-effort (`crates/core/src/write.rs:679`, `crates/core/src/write.rs:754`, `crates/server/src/lib.rs:479`). This preserves §14.5 “Torn write / half-commit observable” and its ADR-0015 commit authority.
- Leftover pending entries do not bypass the unchanged reference protection or reader grace (`crates/custodian/src/gc.rs:854`, `crates/custodian/src/gc.rs:908`). Existing seeded assertions protect fragments carrying expired pending entries across concurrent unlink (`crates/dst/tests/custodian.rs:2744`, `crates/dst/tests/custodian.rs:2845`), covering §14.5 “Premature GC” and §14.6–§14.7. Cleanup deferred to #1301 is not re-raised.
- The warning reports uncertain cleanup truthfully (`crates/core/src/write.rs:476`); object paths and backend errors already enter operator logs (`crates/gateway-s3/src/lib.rs:494`, `crates/gateway-s3/src/error.rs:137`). No additional disclosure boundary was identified under §14.4. The runtime description records the changed outcome and cleanup limitation (`docs/design/architecture/06-runtime-view.md:40`); no threat-model update is needed.

Reading review only. Frozen `gate-logs/C4-verify.log` records all six new tests passing and four failing without the fix; `gate-logs/C4-ci.log` records the relevant GC/DST tests passing. No builds or tests were run for this review.
<!-- pdca:leaf-complete -->
