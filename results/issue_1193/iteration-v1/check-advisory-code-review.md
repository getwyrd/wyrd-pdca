- NEEDS-HUMAN [impl] — `crates/gateway-s3/src/multipart_listing.rs:171`: `delimiter` uses `values().any(...)` instead of the shared `single()` check, so repeated empty delimiters (including encoded aliases) are accepted and can return `200`, contrary to the new parser and runtime documentation's `400 InvalidArgument` rule for repeated parameters. Validate its cardinality with `single()` before checking its value, and add regression coverage for repeated empty delimiters. The three frozen T4 findings describe this same defect; this is one finding.

No additional correctness, reuse, simplification, or efficiency findings in this diff. Reviewed the target source read-only and used frozen gate evidence: CI and six-test red/green verification passed; diff coverage was not measured because the patch did not apply on `origin/main`. No gates were rerun.

<!-- pdca:leaf-complete -->
