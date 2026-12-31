No findings on either advisory lens. I found no patch-introduced correctness defects or actionable reuse, simplification, or efficiency issues.

Reviewed pagination and deadlines (`crates/server/src/container_listing.rs:75`, `crates/server/src/container_listing.rs:101`), continuation tokens (`crates/gateway-s3/src/listing.rs:194`), positional refusal recovery (`crates/core/src/metadata/stored_value.rs:190`), and the changed tests against the read-only target source.

Validation evidence came from the frozen gate logs: CI passed, all 20 new HTTP tests passed (17 fail without the fix), and both seeded listing tests passed. I did not rerun gates or modify target files.

<!-- pdca:leaf-complete -->
