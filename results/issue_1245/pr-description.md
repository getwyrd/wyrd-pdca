## Summary
**User impact:** Storing a file with the `wyrd put` command could silently destroy a different file that was stored earlier. If the tool's internal ID counter was lost or out of date, a new upload could reuse an ID already in use. The earlier file, which had been reported as safely stored, would then read back as the wrong bytes or fail to read at all. Re-uploading a file you had just deleted could also lose the new copy, because cleanup of the old copy could remove it.

This PR makes both `put` paths (local disk and cluster) build their storage IDs without using the file's ID at all, so a repeated file ID can no longer touch another file's data. This is how the gateway already works.

This came from a reported issue; the tracker has no link pattern configured here, so it is referenced by the closing line below.

## What to look at
The core change is two lines: each `put` now creates its own random-based ID generator instead of deriving IDs from the file ID. The rest is deleting the old generator and fixing comments that described it.

To try it, run the new test file: `cargo test -p wyrd-server --test cli_chunk_ids_leave_the_inode`. By hand: put file `a`, delete the `meta:next_inode` counter, put file `b`, then read `a`. Before this change `a` came back wrong. Now it comes back intact.

## Root cause
Both CLI `put` paths minted chunk ids as `(inode_id << 64) | seq` (`chunk_id_minter`, `crates/server/src/cli/store.rs:301-308`, called at `crates/server/src/cli/put_get.rs:108` and `store.rs:396`). `write_new_object` writes fragments before the create commit (`crates/core/src/write.rs:401-402`). A write handed a reused inode id therefore wrote over a live object's fragment files before its own commit lost with `Conflict`. A write handed a deleted object's id re-minted the ids `unlink` had just queued as orphans (`crates/core/src/metadata/ops.rs:162`).

## Fix
- `put_get.rs:108` and `store.rs:375` (patched line numbers): the minter is now `crate::ChunkIds::new().minter()`, one per write. `ChunkIds` draws a random epoch with the top bit set (`crates/server/src/lib.rs:501-506`, `:525-526`), the same scheme the gateway uses (`lib.rs:494-513`).
- New `ChunkIds::minter` in `lib.rs` (about line 515), which returns `move || self.mint()`.
- Deleted `chunk_id_minter`, its unit test (`crates/server/src/cli/tests.rs:459-472`) and its mutants exclusion (`.cargo/mutants.toml`).
- Corrected the docs that described inode-derived ids: `lib.rs:480-488`, `:522`; `ops.rs:684-687`; `store.rs:163-179`, `:295-320`, `:360-362`; `segmented_shape_invariants.rs:745`; `crates/server/tests/gateway_cluster.rs:22`.
- `crates/server/tests/s3_bucket_delete.rs:902-913`: its model of the local `put` minted inode-derived ids. It now mints from a random epoch like production.

No new stored key or record kind, and the write phases are not reordered. ADR-0019's uniqueness between minters is still probabilistic. This PR only removes the reuse that came from the inode.

## Verification
- **Claim:** A reused, stale or deleted inode id cannot make a write mint a chunk id that a committed object, a pending lease or the orphan list still names.
- **Checked:** `put_get.rs:99-128` and `store.rs:372-396` on `main` — both call sites now mint through `ChunkIds`. `git grep chunk_id_minter` is empty.
- **Test:** `crates/server/tests/cli_chunk_ids_leave_the_inode.rs` (new) — fails pre-fix (5 of 5 on assertions), passes post-fix:
  - (A) absent counter: `a` reads back byte for byte after `b` is put.
  - (B) stale counter: the same, with the counter set to `a`'s id.
  - (C) deleted id handed out again: the same key and bytes are put again under `a`'s old id. The new object commits and shares no chunk id with the old one.
  - (D) two writers share an id across the fragment-write window: W1 commits and reads back `P`, and W2 gets `Conflict` and leaves no entry.
  - (L) the local-disk `wyrd put` path, run through `wyrd_server::cli::run`: `a` reads back after the counter is deleted.
- **Also run:** `cargo fmt --check`, `cargo clippy -p wyrd-server --all-targets -D warnings` and `typos` are clean.

Fixes #1245
