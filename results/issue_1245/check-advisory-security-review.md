Assets: bulk fragments, metadata/chunk maps, commit integrity and pending/orphan records; boundaries: CLI/admin write composition → metadata and D-server storage, with custodian GC implications (§14.1–§14.2).

No security findings. The diff strengthens protection against deterministic chunk-ID reuse; no weakened defence was identified.

- `crates/server/src/cli/put_get.rs:108` and `crates/server/src/cli/store.rs:375` use the existing `ChunkIds` scheme, independent of the allocated inode (ADR-0019 decision 2). The intent → fragments → commit ordering and lease/namespace preconditions remain intact (`crates/core/src/write.rs:398`, `crates/core/src/metadata/ops.rs:59`). This supports §14.5 Torn write / half-commit and Premature GC without changing the existing probabilistic uniqueness assumption.
- `crates/server/tests/cli_chunk_ids_leave_the_inode.rs:72`, `:93`, `:167` and `:199` cover absent/stale counters, reuse after deletion with the same key and bytes, overlapping writers, and the local CLI. Assertions require distinct retired/new chunk IDs, preservation of acknowledged bytes, and the losing writer's rejection (§14.6–§14.7). Frozen `gate-logs/C4-verify.log` records all five tests failing before the fix and passing afterward.
- The updated local-writer fixture retains the bucket-fence refusal assertions at `crates/server/tests/s3_bucket_delete.rs:1853` and `:1978` (§14.5 A write racing a bucket's deletion; §14.7). Frozen `gate-logs/C4-ci.log` records all 30 bucket-deletion tests passing. No dependency, build-script, CI-action, authentication or input-validation surface is added.

Read-only review of the target and frozen evidence; no builds or tests were run.
<!-- pdca:leaf-complete -->
