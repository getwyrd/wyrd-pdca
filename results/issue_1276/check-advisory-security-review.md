Assets: fragments, pending leases, metadata/namespace and commit point (§14.1). Boundaries: gateway writes to metadata and D servers; custodian GC authority over fragments (§14.2).

- No security findings. `crates/core/src/write.rs:805` supplies the write's own clock to the existing post-renewal expiry check; both full chunks (`crates/core/src/write.rs:887`) and partial tails (`crates/core/src/write.rs:898`) use it. A late renewal stops the upload before another chunk is leased or written. This strengthens the existing defence without relaxing lease preconditions or publication guards (§14.5 Premature GC; §14.5 Torn write / half-commit; ADR-0009, ADR-0011, ADR-0015).
- The touched abuse cases remain asserted: `crates/core/tests/stream_late_renewal.rs:208` checks the typed refusal, no publication and no later fragment or lease; `crates/core/tests/stream_late_renewal.rs:309` includes the partial-tail case. `crates/dst/tests/network.rs:2274` checks late-renewal refusal and dispatch cessation, while `crates/dst/tests/network.rs:2303` requires the fixed-seed sweep to reach on-time commits, applied late renewals and GC-first refusals (§14.6–§14.7 lease expiry / Premature GC).

No additional disclosure, unchecked-input, supply-chain or threat-model currency finding identified. Read-only review; no builds or tests run. Frozen C4-verify evidence records both deadline cases failing without the fix and all four cases passing with it; C4-ci records the existing lease regressions and new DST cases passing.

<!-- pdca:leaf-complete -->
