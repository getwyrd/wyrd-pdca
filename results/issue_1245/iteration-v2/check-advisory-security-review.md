Assets: chunk fragments, inode/chunk-map metadata, pending/orphan records and commit integrity; boundaries: CLI/admin writers → storage tier and metadata authority, with custodian reclamation affected through chunk identity (§14.1–§14.2).

No security findings. The patch strengthens existing integrity protections; no weakened defence or new abuse-case test gap was identified.

- `crates/server/src/cli/put_get.rs:108` and `crates/server/src/cli/store.rs:377` use the existing `ChunkIds` minter independently of inode allocation. This removes deterministic fragment and pending/orphan identity reuse while preserving write phases and commit guards (§14.5 Torn write / half-commit observable; §14.5 Premature GC; ADR-0019 decision 2). The existing probabilistic uniqueness assumption remains.
- `crates/server/tests/cli_chunk_ids_leave_the_inode.rs:93`, `:136`, `:232` and `:280` assert byte preservation, separation from orphaned chunk IDs, and a committed first writer with a conflicting second writer (§14.6–§14.7 atomicity and premature-GC protections). Frozen `C4-verify` evidence records all five tests failing without the fix and passing with it.
- `crates/server/tests/s3_bucket_delete.rs:898` now exercises the real local CLI helper. The refusal and unchanged-metadata assertions at `:1825`, `:1950` and `:2923` remain intact (§14.5 and §14.7 A write racing a bucket's deletion; ADR-0046 decisions 2 and 5). Frozen `C4-ci` evidence records all 30 bucket-deletion tests passing.

Reading review only; no build or tests run. The advisory coverage misses identify comment-only lines at `crates/core/src/metadata/segmented_shape_invariants.rs:744` and `:745`, not a missing security assertion. No dependency, build-script or CI-action expansion appears in the diff.
<!-- pdca:leaf-complete -->
