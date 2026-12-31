Assets: metadata/namespace, commit point, pending leases, fragment integrity and event log. Boundaries: client → L1 gateway → L4 metadata; custodian → D servers indirectly through retained pending entries.

No security findings. No adverse security effect identified in this diff.

- `crates/core/src/write.rs:692`, `crates/core/src/write.rs:765`, `crates/server/src/lib.rs:479`: cleanup errors are suppressed only after `Committed`. Publication errors, conflicts, lease checks and namespace preconditions remain intact; the patch does not weaken **§14.5 Torn write / half-commit observable** (ADR-0015). `crates/server/tests/published_write_release_fault.rs:778` explicitly preserves publication-error/conflict handling and the prior object's bytes.
- `crates/core/src/write.rs:484`: failed cleanup leaves the same ledger state as the existing failure/crash path. GC authority, grace and clock rules are unchanged (**§14.5 Premature GC; Clock skew**). Cleanup is explicitly deferred to #1301; the documented #1314 race is pre-existing. The unchanged abuse assertions still reject hybrid publication (`crates/dst/tests/commit_ambiguity.rs:162`) and referenced-fragment reclamation (`crates/custodian/tests/gc.rs:348`), as required by **§14.6–§14.7**.
- `crates/core/src/write.rs:486`: the warning records object identity, attempted removals and the store error through existing provider-side diagnostics. S3 already records the request path (`crates/gateway-s3/src/lib.rs:494`) and backend errors. No new credential/content exposure or recipient boundary was identified (**§14.4 Information disclosure; §14.8 Single-provider operator trust**).

Reading review only; no builds or tests run. Frozen C4 evidence reports all seven new tests passing and five failing without the fix. No dependencies, features, CI actions or unsafe code are added.
<!-- pdca:leaf-complete -->
