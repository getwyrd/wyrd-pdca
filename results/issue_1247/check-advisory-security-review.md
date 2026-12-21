Assets: metadata/namespace, stored-data integrity, audit/event log; boundaries: gateway/CLI → metadata authority (L2/L4), shared retirement state → custodian (L4).

No security findings. This diff strengthens allocator defences; no weakening or threat-model mismatch was identified.

- `crates/core/src/inode_alloc.rs:218` adds atomic inode-absence protection alongside the exact-byte counter compare-and-set; `crates/core/src/inode_alloc.rs:323` checks a bounded retirement page and propagates read errors. Publication and retirement guards remain intact. Relevant rubric: **§14.5 Torn write / half-commit, Premature GC, and name-id reuse**. The explicitly deferred range-read race (#1249) is not re-raised.
- `crates/core/src/inode_alloc.rs:231` arms audit attribution before the replacing commit; `crates/core/src/inode_alloc.rs:547` preserves unknown-outcome attribution on cancellation. Logged counter bytes remain bounded and escaped (`crates/core/src/inode_alloc.rs:526`). Relevant rubric: **§14.1 audit/event-log asset; §14.4 core Tampering/Repudiation**.
- Abuse-case assertions cover cancellation (`crates/server/tests/inode_allocator_safety.rs:831`), retry limits (`crates/server/tests/inode_allocator_safety.rs:1399`), and concurrent allocation/progress writes under ambiguity (`crates/dst/tests/concurrency.rs:1511`). The adjusted lease test retains its expiry assertions (`crates/server/tests/gateway_lease_expiry.rs:181`). Relevant rubric: **§14.5 Write-path DoS; §14.6–§14.7 abuse-case verification**.

Reading review only. Frozen evidence reports all 17 allocator regressions and both allocator DST tests passing. No builds or tests were run for this review.

<!-- pdca:leaf-complete -->
