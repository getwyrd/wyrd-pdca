Assets: object bytes/fragments, metadata/namespace, commit point and write leases; boundaries: Internet → S3 gateway (L1), gateway → storage and metadata/coordination (L4/L5).

No security findings: the diff adds CopyObject without an identified weakening of the existing defences.

- Request checks remain fail-closed: `crates/gateway-s3/src/dispatch.rs:268` rejects unsigned or repeated copy headers; `crates/gateway-s3/src/copy.rs:119` rejects unreadable date conditions, and `crates/gateway-s3/src/copy.rs:324` bounds and verifies the empty request body. Regression assertions preserve the destination on refusal (`crates/server/tests/s3_copy_object.rs:869`, `crates/server/tests/s3_copy_object.rs:1120`). Rubric: §14.2 Internet/gateway boundary, §14.4 Gateway tampering, §14.5 External-principal impersonation and resource exhaustion.
- Source metadata and bytes come from one resolve (`crates/gateway-s3/src/copy.rs:145`); publication retains the ordinary PUT ceiling, bucket pin, leases and atomic commit (`crates/server/src/lib.rs:693`). Tests assert destination preservation after a partial source failure and copy survival after source-chunk reclamation (`crates/server/tests/s3_copy_object.rs:1208`, `crates/server/tests/s3_copy_object.rs:611`). Rubric: §14.5 Torn write, Premature GC, name-id reuse and bucket-deletion race; §14.6–§14.7 abuse-case coverage. The brief's explicit CopyObject DST deferral is respected.

Reading review only; no builds or tests run. Frozen C4-ci evidence records all 15 CopyObject integration tests and both existing guard tests passing. Targeted red/green and diff coverage remain unverified: their commands selected the nonexistent gateway-s3 integration target `--test copy`.
<!-- pdca:leaf-complete -->
