Assets/boundaries touched: object-data and namespace-response integrity at the external S3 endpoint → validator boundary (§14.1–§14.2); shared HTTP dependency supply chain (§14.5).

No new security findings. No additional weakening identified beyond the TE+CL diagnosis explicitly deferred to #1165.

- `crates/validate/src/s3/response.rs:78` documents the lost diagnosis and its deferral. The malformed TE+CL fixture still requires a transport failure when consumed (`crates/validate/tests/s3_client_smoke_verbs.rs:4241`, helper at `:4350`); the well-formed sibling requires exact bytes. Connections remain single-request (`crates/validate/src/s3/wire.rs:137`), and buffered-body caps remain enforced (`crates/validate/src/s3/response.rs:355`, `crates/validate/src/s3/answer.rs:633`). Against §14.2 and §14.6–§14.7, no additional unchecked crossing or missing abuse-case regression was identified. Frozen C4-ci evidence records passing truncation, overrun, budget, and framing tests.
- `Cargo.lock:1701` updates only hyper and its version references, retaining a registry checksum; `Cargo.toml:106` raises its floor without adding features. No dependency, build-script, or CI-permission surface is added by the patch. Frozen C4-ci evidence records passing advisory, license, source, and dependency checks, preserving §14.5 Supply-chain compromise and §14.7 Supply-chain mitigations (ADR-0008 catalog reference; ADR-0003 and ADR-0030).

Read-only review of the target and frozen gate evidence; no build or tests run.
<!-- pdca:leaf-complete -->
