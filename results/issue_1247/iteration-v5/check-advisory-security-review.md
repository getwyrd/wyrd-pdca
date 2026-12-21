Assets: metadata/namespace, commit integrity, fragment-retirement safety, audit/event log; boundaries: gateway/CLI → metadata authority, and metadata shared with custodian retirement processing (§14.1–§14.2).

No security findings. The diff strengthens allocator safety, availability and repair attribution; no weakened defence was identified.

- `crates/core/src/inode_alloc.rs:218` requires inode absence alongside the counter CAS; `crates/core/src/inode_alloc.rs:324` checks a bounded, inode-specific retirement range. Create-time fencing remains intact at `crates/core/src/metadata/ops.rs:63`. The range-read race explicitly deferred to #1249 at `crates/core/src/inode_alloc.rs:320` is not re-raised. Threat model: §14.5 Torn write / half-commit observable, Premature GC, and name/id reuse.
- `crates/core/src/inode_alloc.rs:207`, `:227` and `:311` enforce the same monotonic retry budget before additional store work; errors propagate without issuing an id. Slow counter, inode and retirement reads are covered at `crates/server/tests/inode_allocator_safety.rs:1399`. Threat model: §14.5 Write-path DoS / resource exhaustion; §14.6.
- `crates/core/src/inode_alloc.rs:231` arms repair attribution before committing; `:547` preserves unknown-outcome attribution on cancellation, while `:526` retains bounded, escaped logging. Cancellation regressions cover allocation and seeding at `crates/server/tests/inode_allocator_safety.rs:831` and `:854`. Threat model: §14.1 audit/event-log asset; §14.4 core Tampering/Repudiation; §14.6.

Read-only review; no builds or tests run. Frozen C4 evidence reports all 17 allocator tests passing, plus the seeded allocator and name-binding concurrency tests. The changed lease-expiry test retains its expiry assertions (`crates/server/tests/gateway_lease_expiry.rs:181`; §14.6–§14.7). No dependency, CI-action, authentication or transport changes occur in this diff.
<!-- pdca:leaf-complete -->
