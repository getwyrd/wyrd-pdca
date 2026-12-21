No actionable findings in this diff on either advisory lens: introduced correctness bugs (including ineffective tests), or reuse, simplification and efficiency.

Reviewed the shared named lookup and restart/error handling (`crates/core/src/metadata/resolve.rs:899`), pinned overwrite preparation and commit (`crates/core/src/metadata/ops.rs:551`), gateway integration, ownership assertions and seeded concurrency coverage. All 13 patched files match the supplied target source.

Validation used the frozen evidence: required CI passed; all 37 focused tests passed with the patch, while 31 failed and 6 passed with production changes reverted; instrumentable diff coverage was 98.2%. No tests were rerun and no target files were changed.

<!-- pdca:leaf-complete -->
