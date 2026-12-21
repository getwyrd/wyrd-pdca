No findings on either advisory lens: no introduced correctness defects or actionable reuse, simplification, or efficiency issues found.

- Both CLI paths reuse `ChunkIds` (`crates/server/src/cli/put_get.rs:108`, `crates/server/src/cli/store.rs:375`); the closure owns its minter (`crates/server/src/lib.rs:516`).
- The regressions cover deleted-ID reuse with the same key and payload (`crates/server/tests/cli_chunk_ids_leave_the_inode.rs:104`) and explicitly ordered concurrent commits, byte preservation, and exclusive name binding (`crates/server/tests/cli_chunk_ids_leave_the_inode.rs:178`).

Validation assessed from frozen gate evidence; no builds rerun. `C4-verify` records five assertion failures with production reverted and five passes with the patch. CI and TiKV checks pass.

<!-- pdca:leaf-complete -->
