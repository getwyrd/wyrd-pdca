Assets/boundaries touched: object-data integrity as observed by the validation client (§14.1), at its external S3 client/endpoint interface (§14.2); no internal storage or control-plane boundary changes.

- No security findings. `crates/validate/src/s3/response.rs:375` rejects non-200 plain-GET successes before exposing an object body, preserving the existing framing checks and buffering limits. This hardens response validation without weakening any §14.5 mitigation or introducing new credential disclosure, unsafe code, dependencies, or transport fallback. The contract is reflected in `docs/design/architecture/05-building-block-view.md:344`; no threat-model update is needed.
- Abuse-case coverage is preserved (§14.6–§14.7). `crates/validate/tests/s3_client_get_status.rs:351` requires non-200 successes to be `Unreadable`, including when the endpoint withholds the body. `crates/validate/tests/s3_client_nonconforming_responses.rs:1638` retains exact framing-error assertions for malformed 204 responses to both ranged and conditional GETs. No missing abuse-case test was identified for this diff.

Reading review only; no build or tests run. Frozen `gate-logs/C4-verify.log` records the new regression failing without the fix and passing with it; `gate-logs/C4-ci.log` records the updated framing test passing and CI completing successfully. This advisory does not gate acceptance.

<!-- pdca:leaf-complete -->
