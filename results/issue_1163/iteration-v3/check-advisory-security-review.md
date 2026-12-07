Assets/boundaries touched: object-response integrity at the external S3 peer → validator boundary (§14.1 bulk data; §14.2 Internet/relying applications), and the shared HTTP dependency supply chain (§14.3; §14.5 Supply-chain compromise).

No new security findings. Beyond the explicitly settled TE+CL diagnostic deferral (#1165), no weakening of the modeled defences was identified.

- `crates/validate/src/s3/response.rs:80` documents the lost TE+CL diagnosis and its deferral; it is not reopened here. At the external-input boundary (§14.2), the malformed dual-header fixture still must fail when consumed (`crates/validate/tests/s3_client_smoke_verbs.rs:4265`, with the transport-error assertion at `:4374`). Connections still carry only one request (`crates/validate/src/s3/wire.rs:138`), and buffered-body limits remain enforced on received bytes (`crates/validate/src/s3/response.rs:357`). No additional missing abuse-case test was identified under §14.6–§14.7.
- `Cargo.toml:106` and `Cargo.lock:1702` update the existing hyper dependency and its checksum without adding dependencies or enabling features. The §14.5/§14.7 supply-chain controls remain intact: frozen `gate-logs/C4-ci.log` records passing advisory, license, source and dependency checks, plus all 28 nonconforming-response and 55 smoke-verb tests.

Reading review only; no build or tests were run, and the target was not modified.
<!-- pdca:leaf-complete -->
