Assets/boundaries: tenant-object integrity as observed by the validator (§14.1); external validation client ↔ S3 endpoint (§14.2 Internet/L1); dependency supply chain (§14.5).

No security findings. No adverse security effect on the current threat model's defences was identified.

- Untrusted replies remain errors: recovery uses hyper's parser, bounds additional socket reads to 512 KiB, retains operation deadlines and abort-on-drop, and does not promote a recovered status into success (`crates/validate/src/s3/wire.rs:160`, `:253`, `:325`, `:357`; `crates/validate/src/s3.rs:186`). No weakening of the input boundary or §14.5 mitigations was found.
- Abuse-case coverage preserves refusal and stopping: malformed replies fail across verbs, recovered HTTP 200 after an interrupted PUT remains an error, and smoke stops INCONCLUSIVE while retaining unresolved keys (`crates/validate/tests/s3_client_refused_reply.rs:350`, `:443`; `crates/validate/tests/smoke_loopback.rs:2490`, `:2508`). The added read-limit test checks bounded consumption (`crates/validate/src/s3/wire.rs:706`). No missing abuse-case coverage requiring a finding under §14.6–§14.7 was identified.
- The dependency change enables existing Tokio's `io-util` feature (`crates/validate/Cargo.toml:51`); it adds no package, build script or CI action. No weakening of §14.5 Supply-chain compromise protections was found. The frozen CI log records successful dependency checks.

Reading-only review of the target, patch and frozen gate evidence. `C4-ci` records the relevant tests passing; `C4-verify` records eight passing tests with the fix and four failures without it. No build or test suite was run for this review.

<!-- pdca:leaf-complete -->
