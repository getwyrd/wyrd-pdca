Assets: gateway availability, bulk object data, metadata/namespace and commit-point integrity (§14.1, §14.4); boundary: untrusted Internet clients → access gateway (L1), before storage/metadata operations (§14.2).

No implementation-level weakening of a defence found. The shared transport-idle bound strengthens resource-exhaustion protection while preserving authentication-before-read, body caps, integrity checks and refusal before publication/deletion. It does not time out commits or change lease/GC rules. No dependency or feature expansion appears in the diff.

- Threat-model update — `crates/gateway-s3/src/dispatch.rs:54` extends the 30-second idle-body defence to every body-reading route, but `docs/design/architecture/14-threat-model.md:113` (§14.5 **Write-path DoS / resource exhaustion**) still describes only admission quota, rate and failure-domain room; its §14.7 test map (`docs/design/architecture/14-threat-model.md:142`) omits this protection. Record the newly generalized bound and link the existing regressions at `crates/server/tests/s3_request_body_idle.rs:728`, `crates/server/tests/s3_request_body_idle.rs:769` and `crates/server/tests/s3_request_body_idle.rs:812`. Preserve the scope documented in `docs/design/architecture/06-runtime-view.md:26`: body-read inactivity only, without promising a total deadline or successful slow uploads. This is a documentation finding, not a missing test or weakened defence.

Read-only review; no builds or tests run. Frozen C4 evidence records all four new integration tests passing, both stalled-body tests failing without the fix, and the existing UploadPart abuse cases passing.

<!-- pdca:leaf-complete -->
