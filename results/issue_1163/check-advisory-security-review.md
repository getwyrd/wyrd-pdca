Assets/boundaries touched: object-data integrity at the external S3 endpoint → validator boundary (§14.1–§14.2), and the shared HTTP dependency supply chain (§14.5).

No new security findings; no additional weakening of the threat-model defences identified beyond the diagnostic loss already deferred to #1165.

- `crates/validate/src/s3/response.rs:80` explicitly records that hyper removes `Content-Length` beside `Transfer-Encoding` and that reporting the sender's violation is deferred to #1165. This settled deferral is not re-raised. The connector still uses one connection per request (`crates/validate/src/s3/wire.rs:138`) and fails when checking trailing bytes fails (`crates/validate/src/s3/wire.rs:338`), preserving the relevant untrusted-response boundary (§14.2 Internet).
- `crates/validate/tests/s3_client_smoke_verbs.rs:4265` requires the original malformed TE+CL body to fail during consumption; the well-formed sibling must return the exact bytes. Existing truncation tests still reject missing terminal chunks and final CRLFs (`crates/validate/tests/s3_client_nonconforming_responses.rs:2030`). No missing abuse-case test attributable to this diff was identified (§14.6–§14.7).
- `Cargo.lock:1702` pins the hyper update with its registry checksum; `Cargo.toml:106` raises the version floor without adding features. The diff adds no packages, build scripts, or CI actions. Frozen C4-ci evidence records passing advisory, license, source, and unused-dependency checks (§14.5 Supply-chain compromise; §14.7 Supply-chain; ADR-0030).

Reading-only review using target source and frozen gate evidence; no builds or tests run. C4-verify is green-only; C5 records one caught mutant and one timeout, not a demonstrated security regression.
<!-- pdca:leaf-complete -->
