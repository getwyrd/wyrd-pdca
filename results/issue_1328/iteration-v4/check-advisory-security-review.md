Assets: metadata/namespace and gateway/metadata availability (§14.1); boundaries: external S3 clients → L1 gateway → zonal metadata, including container isolation (§14.2).

No security findings in this diff. The patch strengthens listing resource bounds; no weakened defence or missing abuse-case coverage was identified.

- `crates/server/src/container_listing.rs:73` and `crates/server/src/container_listing.rs:183` enforce the whole-page deadline and 1,000-name window cap. Late successful completion is rejected. `crates/server/tests/listing_page_reads_are_bounded.rs:974` and `crates/server/tests/listing_page_reads_are_bounded.rs:1023` assert errors for prolonged walks, stalled reads, and completion at or beyond the deadline, matching §14.5 “One S3 listing request…” and §14.7 “Endless object listing”.
- `crates/server/src/container_listing.rs:110`, `crates/server/src/container_listing.rs:148`, and `crates/server/src/container_listing.rs:241` preserve container-scoped scans, checked page boundaries, and errors for damaged records needed by the page. Oversized values remain refused, with regression coverage at `crates/server/tests/listing_page_reads_are_bounded.rs:811` (§14.5 “Cross-tenant read / traversal” and “One oversized metadata value…”). The listing id-reuse limitation remains explicitly deferred to #1244 at `crates/server/src/container_listing.rs:256`, as already recorded in §14.5.

Read-only review of the target source, threat model, SECURITY.md, relevant ADRs, and frozen gate evidence. No builds or tests were run. This advisory does not change the existing T4 correctness finding or gate outcome.
<!-- pdca:leaf-complete -->
