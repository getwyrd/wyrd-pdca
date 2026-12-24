- NEEDS-HUMAN [impl] — `crates/core/src/write.rs:989`: The newly documented key-order guarantee (`crates/core/src/write.rs:927`) is not enforced. `rows_under` preserves scan order (`crates/core/src/metadata/stored_value.rs:129`), and `MetadataStore::scan` explicitly leaves ordering unspecified (`crates/traits/src/lib.rs:1442`). A conforming scan returning `pending:2` before `pending:1` makes the sweep report `[2, 1]`. The new tests use ordered stores, so they miss this. Either sort expired leases by raw key before batching and test an unordered scan, or remove the unnecessary ordering promise. This is one defect, reported twice in the frozen T4 review.

No additional introduced correctness bugs or worthwhile reuse, simplification, or efficiency findings identified. Reviewed the target source and frozen gate evidence; did not rerun gates or modify target files.

<!-- pdca:leaf-complete -->
