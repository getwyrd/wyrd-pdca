- NEEDS-HUMAN [impl] — `crates/gateway-s3/src/bucket.rs:71`: The new bucket-name validator omits the reserved `-an` suffix identified in the frozen T4 evidence (`gate-logs/T4-batch-review.log`). Consequently, a name such as `photos-an` passes validation and can be created with `200`, despite belonging to the reserved account-regional namespace. Add the suffix rejection, keep the test-side naming rules aligned, and cover `400 InvalidBucketName` with no bucket record written.

No additional correctness or reuse/simplification/efficiency findings. The ACL/ownership finding in T4 is excluded because the brief explicitly places those headers outside this slice's scope. Validation evidence was read from the frozen gate logs; no gates were rerun.

<!-- pdca:leaf-complete -->
