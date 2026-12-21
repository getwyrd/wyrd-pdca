- NEEDS-HUMAN [impl] — `crates/metadata-conformance/src/lib.rs:1654`: The new `seed_of` intra-doc link names no item. The crate inherits `broken_intra_doc_links = "deny"`, so documenting private items (`cargo doc -p wyrd-metadata-conformance --no-deps --document-private-items`) fails on this link. Replace it with plain text referring to the returned seeding batch. Confirmed against the target source and the frozen `T4-batch-review` finding.

No additional correctness or reuse/simplification/efficiency findings in this diff. Validation relied on source inspection and frozen gate evidence; builds were not rerun.

<!-- pdca:leaf-complete -->
