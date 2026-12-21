- No introduced correctness bugs found. Both CLI paths use one owned `ChunkIds` minter per write (`crates/server/src/cli/put_get.rs:108`, `crates/server/src/cli/store.rs:375`, `crates/server/src/lib.rs:516`). The concurrent regression checks both holds, ordered commit outcomes, exact surviving bytes, and the sole name binding (`crates/server/tests/cli_chunk_ids_leave_the_inode.rs:177`).
- No actionable reuse, simplification, or efficiency findings. The inode-derived production minter is removed; both callers share the existing implementation. The updated local-put test model uses the same random-epoch scheme (`crates/server/tests/s3_bucket_delete.rs:908`).

Validation: reviewed target source and frozen gate evidence without modifying the target or rerunning builds. `C4-verify.log` records all five regression tests assertion-red before the fix and green afterward; `C4-ci.log` records all checks passing, including the updated bucket-delete suite. Diff coverage is 83.3% (5/6 instrumentable changed lines).

<!-- pdca:leaf-complete -->
