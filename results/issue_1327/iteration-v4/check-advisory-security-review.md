Assets: bulk fragments and GC orphan metadata; boundaries: least-trusted D server ↔ custodian over gRPC, filesystem names → fragment identifiers, and dependency supply chain (§14.1–§14.2).

No security findings: no weakening of a defence or missing abuse-case regression identified in this diff against the target's threat model.

- Cursor validation, bounded admission retries, and the whole-listing timeout preserve complete-or-error behavior (`crates/chunkstore-grpc/src/client.rs:228`, `crates/chunkstore-grpc/src/client.rs:340`, `crates/chunkstore-grpc/src/client.rs:440`). The advancing-but-endless and continuously shedding peer regression asserts a budget error, not partial success (`crates/chunkstore-grpc/src/client.rs:754`; §14.5 endless fragment listing, §14.6–§14.7).
- The service validates cursors, rejects zero limits, caps page sizes, and answers legacy requests wholly or with an error (`crates/chunkstore-grpc/src/server.rs:181`). Seeded tests assert that continuously held fragments survive concurrent listing exactly once and that a later-page failure returns an error (`crates/dst/tests/network.rs:2478`, `crates/dst/tests/network.rs:2546`; §14.5 Premature GC, §14.6–§14.7).
- Dependency additions reuse existing locked packages; the diff introduces no new package versions, build scripts, or CI actions (`crates/chunkstore-grpc/Cargo.toml:21`; §14.5 Supply-chain compromise, ADR-0008/ADR-0030).

Whole-listing memory growth is explicitly accepted in §14.8 (`docs/design/architecture/14-threat-model.md:178`). Repeated root scans are deferred to #1364 (`crates/chunkstore-fs/src/lib.rs:626`); neither is re-raised here.

Read-only review. Frozen `gate-logs/C4-ci.log` records passing relevant unit/DST tests and dependency checks; `gate-logs/C4-verify.log` records the binding tests green and the large-listing regression red without the fix. No build or test suite was run for this review.

<!-- pdca:leaf-complete -->
