Assets: metadata/namespace, commit point, pending leases, fragments, and operational logs; boundaries: gateway (L1) → zonal metadata (L4), custodian/GC (indirect), and operator diagnostics (§14.1–§14.2).

No security findings. No adverse security effect or weakened defence identified in this diff.

- `crates/core/src/write.rs:701`, `crates/core/src/write.rs:774`, and `crates/server/src/lib.rs:480`: cleanup errors become non-fatal only after `Committed`. Publishing errors and conflicts still propagate; publication preconditions remain intact. The new tests preserve this distinction, including an applied publishing commit returning `CommitUnknownResult` (`crates/server/tests/published_write_release_fault.rs:861`, `crates/server/tests/published_write_release_fault.rs:913`). This preserves §14.5 **Torn write / half-commit observable** (ADR-0015).
- `crates/core/src/write.rs:488`: the helper calls the existing release operation; it changes no GC eligibility, lease expiry, fencing, or grace rule. Existing assertions still protect referenced and within-grace fragments (`crates/dst/tests/custodian.rs:1094`, `crates/dst/tests/custodian.rs:1118`), addressing §14.5 **Premature GC** and §14.6–§14.7 (ADR-0011). Cleanup #1301 and the existing GC race #1314 remain explicitly tracked (`docs/design/architecture/06-runtime-view.md:38`); they are not new findings here.
- `crates/core/src/write.rs:493`: the warning records the object name, attempted removals, and metadata error causes on the operator logging surface, consistent with existing request/error diagnostics (`crates/gateway-s3/src/lib.rs:494`, `crates/gateway-s3/src/error.rs:137`). No new credential, key-material, or object-body disclosure was identified (§14.4 **Information disclosure**). No dependency, build-script, or CI-action changes occur (§14.5 **Supply-chain compromise**).

Reading review only. Frozen `C4-ci` and `C4-verify` evidence reports the seven added tests passing, existing atomicity/GC checks passing, and five added tests failing without the fix. No build or test was run during this review.

<!-- pdca:leaf-complete -->
