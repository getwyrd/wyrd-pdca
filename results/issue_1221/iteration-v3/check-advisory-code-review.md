- NEEDS-HUMAN [impl] — `crates/gateway-s3/src/bucket.rs:118`: The empty-body shortcut uses Unicode-wide `trim()`, so some nonempty bodies containing characters forbidden by XML bypass XML parsing and reach bucket creation. This contradicts the promised `400 MalformedXML` refusal and no-write behavior. Restrict the shortcut to the intended empty-body policy and validate all other input. Add a regression asserting `MalformedXML` and no bucket record. The frozen T4 finding is confirmed by this control flow.

- NEEDS-HUMAN [impl] — `crates/gateway-s3/src/bucket.rs:264`: `Ok(None)` skips the region comparison entirely, so an empty body or configuration omitting `LocationConstraint` creates successfully on a non-default regional endpoint. The S3 omission rule documented in the frozen T4 evidence defaults to `us-east-1`; this currently behaves differently from an empty `LocationConstraint`, which the parser normalizes to that region. Normalize omission before comparing with the configured region, and cover both omitted forms on a non-default endpoint with `400 IllegalLocationConstraintException` and no record written.

No additional actionable reuse, simplification, or efficiency findings.

<!-- pdca:leaf-complete -->
