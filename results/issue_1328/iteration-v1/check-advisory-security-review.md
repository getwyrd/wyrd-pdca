Assets: metadata/namespace and object-listing metadata; boundaries: Internet → S3 gateway (L1) → zonal metadata (L4), including bucket namespace confinement (§14.1–§14.2).

No security findings: no weakened defence or newly missing security abuse-case test identified in this diff. Listing resource use improves through bounded windows; work still grows with unlistable names, as the brief explicitly allows.

- Namespace confinement is preserved: `crates/server/src/container_listing.rs:55` constructs the bucket-specific prefix, and `crates/server/src/container_listing.rs:154` uses the checked-page reader, which rejects out-of-prefix rows, excessive row counts and invalid cursor progression before consumption (`crates/core/src/metadata/paging.rs:61`). Relevant rubric: §14.2 tenant isolation and §14.5 Cross-tenant read / traversal.
- Metadata damage remains an error where needed to answer the page: `crates/server/src/container_listing.rs:84` propagates record errors, and `crates/server/src/container_listing.rs:175` preserves oversized-record refusal without fetching oversized bytes. The regression at `crates/server/tests/listing_page_reads_are_bounded.rs:690` asserts `500 InternalError` for required malformed or oversized entries and records. Relevant rubric: §14.5 One oversized metadata value and §14.7 Oversized metadata value.

The inode-reuse listing gap remains explicitly deferred at `crates/server/src/container_listing.rs:169`, matching §14.5 A name's id issued again (#1244); it is not a new finding.

Read-only review using the supplied diff, brief, gate results and frozen logs. Those logs report the 11 new listing tests, unchanged S3 listing suite and seeded listing race passing. No builds or tests were run. The separate T4 review gate remains failing; this advisory does not gate acceptance.
<!-- pdca:leaf-complete -->
