Assets: metadata/namespace (bucket names and creation times); boundaries: Internet → S3 gateway (L1) → zonal metadata (L4), within ADR-0046's single-owner Alpha scope.

- No security findings; no adverse security effect identified. Both new read routes remain behind SigV4 verification (`crates/gateway-s3/src/dispatch.rs:52`, `crates/gateway-s3/src/dispatch.rs:103`; §14.2 gateway boundary, §14.5 External-principal impersonation). The complete-or-error metadata scan retains `SCAN_CAP` and rejects mismatched records (`crates/server/src/lib.rs:869`). Stored names are validated and XML-escaped before rendering (`crates/gateway-s3/src/bucket.rs:612`), and conflicting selectors remain refused, including on bulk delete (`crates/gateway-s3/src/routing.rs:334`; §14.4 Gateway tampering/information disclosure). The added regressions assert refusal of scan failures, unrepresentable names, and mixed selectors (`crates/server/tests/s3_bucket_list_location.rs:815`, `crates/server/tests/s3_bucket_list_location.rs:882`, `crates/server/tests/s3_bucket_list_location.rs:1162`; §14.6). No dependency, unsafe-code, transport, GC, fencing, or admission defence is changed.

Read-only review of the patch, target source/design, and frozen gate evidence; no build or test suite was run. No threat-model update is required by these changes.

<!-- pdca:leaf-complete -->
