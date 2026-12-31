- NEEDS-HUMAN [impl] — `crates/core/src/metadata/stored_value.rs:199`: Validate admissible keys as well as oversized keys before recovering a refused read. For requested `[p:1, p:2]`, a malformed `ValueCeilingExceeded` containing oversized `p:1` and admissible `q:1` passes this check and becomes `Ok([Refused, None])`: the unrelated row disappears and `p:2` is treated as absent. This contradicts the new helper's promise to preserve refusals naming any unrequested key. Check both lists and add this case to the regression at `crates/core/src/metadata/stored_value.rs:439`. This confirms the finding in the frozen T4 review log.

No additional diff-scoped correctness, reuse, simplification, or efficiency findings. Validation used source inspection and frozen gate evidence; no tests were rerun. The recorded CI, 18 new HTTP regressions, unchanged 24-test S3 suite, and seeded listing race passed.

<!-- pdca:leaf-complete -->
