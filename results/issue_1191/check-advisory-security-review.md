Assets/boundaries: bulk chunk data, metadata/namespace and the commit point (§14.1); Internet → S3 gateway L1 → storage publication (§14.2), including gateway connection and buffer availability.

No weakened defence identified. The shared 30-second body-idle bound strengthens resource-exhaustion protection while preserving authentication before body reads, size and integrity checks, and refusal before publication or deletion. The diff adds no dependencies, features, unsafe code or sensitive disclosures.

- Threat-model currency — `docs/design/architecture/14-threat-model.md:113` (§14.5 **Write-path DoS / resource exhaustion**) still lists only admission quota, rate and failure-domain room; §14.7 has no mapping for the expanded silent-client defence. The patch applies that defence across body-reading routes at `crates/gateway-s3/src/dispatch.rs:54` and adds regression coverage at `crates/server/tests/s3_request_body_idle.rs:737`. Update the catalog and test map to describe the shared idle bound, its fail-closed outcome and its scope: body-read inactivity, excluding request headers, idle keep-alive connections and total transfer time. This is a documentation finding; the abuse-case tests exist.

Read-only verification: the frozen `gate-logs/C4-verify.log` records all four new tests passing and both stalled-request tests failing with production changes reverted. `gate-logs/C4-ci.log` records the existing UploadPart regressions and the new exact-duration unit test passing. No build or tests were run for this review.

<!-- pdca:leaf-complete -->
