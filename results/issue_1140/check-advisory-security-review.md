Assets: object data, metadata/namespace, external access credentials, and request audit records; boundaries: Internet → gateway (L1) and gateway → storage/namespace operations (§14.1–§14.2).

No security effect found in this diff. No findings requiring adjudication.

- The module split preserves authentication before body consumption (`crates/gateway-s3/src/dispatch.rs:49`), bounded bulk-delete buffering (`crates/gateway-s3/src/bulk_delete.rs:77`), and body-integrity verification before deletion (`crates/gateway-s3/src/bulk_delete.rs:177`). Comparing the target with patch preimages found unchanged production logic; differences are module/import wiring, crate-local visibility, documentation links, and formatting. No weakening of §14.5 External-principal impersonation or Write-path DoS / resource exhaustion was found. The crate-wide unsafe prohibition remains at `crates/gateway-s3/src/lib.rs:59`; no dependency or build configuration changes occur.
- Logging fields and explicit logging targets survive relocation (`crates/gateway-s3/src/access_log.rs:131`, `crates/gateway-s3/src/error.rs:127`). No additional disclosure or loss of request evidence was introduced (§14.4 Gateway Information disclosure / Repudiation). The move changes no modeled boundary or mitigation requiring a threat-model update.
- Existing rejection assertions remain intact: stale signatures (`crates/gateway-s3/src/sigv4/tests.rs:154`), forged trailer signatures (`crates/gateway-s3/src/streaming/tests.rs:420`), cumulative trailer limits (`crates/gateway-s3/src/streaming/tests.rs:585`), and unsupported routes reaching no write (`crates/gateway-s3/src/tests/routing.rs:760`). The relocation introduces no abuse-case coverage gap (§14.6–§14.7).

Read-only review; no builds or tests run. Frozen `gate-logs/C4-ci.log` records all 97 gateway unit tests passing, including relocated rejection tests. `C4-verify` failed by selecting nonexistent integration-test targets (`responses`/`routing`); that invocation failure does not show these unit tests were lost. Diff coverage was unavailable and mutation testing was deferred for the move-only refactor.

<!-- pdca:leaf-complete -->
