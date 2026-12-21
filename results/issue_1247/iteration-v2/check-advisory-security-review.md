Assets/boundaries touched: metadata/namespace, commit integrity, fragment-retirement safety and audit records; gateway/CLI → metadata authority, with indirect effects on custodian retirement.

No security findings: no weakened defence identified in this diff.

- Allocation preserves exact-byte counter CAS and adds inode-absence and bounded retirement-range checks; store errors propagate without granting an id (`crates/core/src/inode_alloc.rs:224`, `crates/core/src/inode_alloc.rs:318`). Publication retains its lease and namespace guards. This supports §14.5 **Torn write / half-commit observable** and **Premature GC**; the explicitly deferred #1249 range race is not reopened here.
- Budget checks now precede every allocation store call, and counter-repair audit output remains bounded, escaped and explicit about unknown outcomes (`crates/core/src/inode_alloc.rs:202`, `crates/core/src/inode_alloc.rs:324`, `crates/core/src/inode_alloc.rs:479`, `crates/core/src/inode_alloc.rs:533`). No regression found against §14.5 **Write-path DoS / resource exhaustion** or §14.4 **Repudiation**.
- Abuse-case assertions cover outstanding retirement obligations, slow reads crossing expiry, and concurrent allocation under counter damage and commit ambiguity (`crates/server/tests/inode_allocator_safety.rs:243`, `crates/server/tests/inode_allocator_safety.rs:984`, `crates/dst/tests/concurrency.rs:1120`). The changed lease test retains its expiry assertions (`crates/server/tests/gateway_lease_expiry.rs:181`), consistent with §14.6–§14.7.

Read-only review. Frozen C4-verify and C4-ci logs report passing regression and DST coverage; no builds or tests were run for this advisory. No dependency, CI-action, authentication or transport changes appear in the diff.
<!-- pdca:leaf-complete -->
