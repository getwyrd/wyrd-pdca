Assets/boundaries: stored object data, bucket/object namespace and S3 access credentials (§14.1); external validator ↔ L1 gateway and operator-selected run scope (§14.2).

No security findings: no weakening of the target threat model's defences identified in this diff.

- Ownership remains bounded under the brief's accepted exclusive-prefix and probe-bucket assumptions: guards precede writes, delete targets come from the run's own writes, and keys are forgotten only after a checked absence response (`crates/validate/src/smoke.rs:287`, `:368`, `:625`, `:961`; §14.1 data/namespace integrity, §14.2 gateway boundary).
- Untrusted responses remain bounded and cannot turn an incomplete or malformed answer into PASS; ETags are judged before reuse (`crates/validate/src/smoke/observe.rs:65`, `:207`, `:312`; `crates/validate/src/smoke.rs:683`). Regression assertions cover oversized bodies, malformed framing, false deletion acknowledgements and malformed ETags (`crates/validate/tests/smoke_loopback.rs:1969`, `:2093`, `:2872`, `:2922`, `:3506`; §14.2 external boundary, §14.6–§14.7 abuse-case verification).

No dependency, feature, build-script or CI-action changes widen the supply chain (§14.5 Supply-chain compromise; ADR-0008/ADR-0030). No threat-model wording update identified.

Reading review only. Frozen `gate-logs/C4-verify.log` records 45 loopback tests passing with the fix and failing with production reverted; no builds or tests were run for this review.
<!-- pdca:leaf-complete -->
