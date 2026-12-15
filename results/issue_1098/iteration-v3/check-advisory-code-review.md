No introduced correctness bugs found. One optional reuse/simplification finding:

- `crates/custodian/src/reaper.rs:1559` — The new `lost_any` duplicates the existing multi-obligation conflict classifier at `crates/core/src/multipart/abort.rs:559`. Consider exposing the core helper with a `MetadataStore + ?Sized` parameter and reusing it here, keeping the ordering and `Moved`/`Taken`/`Unexplained` rules in one place. This is a maintenance suggestion, not a correctness defect or acceptance gate.

Validation used the frozen gate evidence; no tests were rerun and the target source was not modified.
<!-- pdca:leaf-complete -->
