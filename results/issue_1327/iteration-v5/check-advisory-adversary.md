# Adversarial review: issue 1327, iteration 5

**Result: refuted on the "complete or an error" half of C-1.** The headline fix (400,000 ids listed) holds up.

## Findings

- NEEDS-HUMAN [impl] — `crates/chunkstore-fs/src/lib.rs:647`: **a listing whose store root is replaced between two pieces can still end as a short `Ok`.** The continuity check only asks whether a directory with the cursor chunk's *name* exists. It does not ask whether this is still the same root. I ran three cases against the patched tree, and all three return `Ok` where the brief requires an error:
  - *Root removed, then a write to the cursor's chunk.* Held (1,0) (1,1) (2,0) (3,0); after the first piece the root is recreated and (1,0) is written. The second piece is `Ok { ids: [], next: None }`, so three fragments are missing.
  - *Root replaced by an older copy of the same tree, with no write at all.* The live tree held chunks 1-4 and the older copy holds 1-2. The second piece is again `Ok { ids: [], next: None }`, so chunks 3 and 4 are missing.
  - *End to end* through the real `GrpcChunkStore`, `ChunkStoreService` and `FsChunkStore`, with a test wrapper that caps pieces at 4 ids and moves the root away before the second piece. 20 fragments held, and `list_fragments()` returns `Ok` with 4. One `put_fragment` of another index of the cursor's chunk is enough, because `create_dir_all` at `crates/chunkstore-fs/src/lib.rs:330` recreates the missing root as well.

  The caller is `crates/custodian/src/gc.rs:829`, and the sweep at `gc.rs:840` then deletes marks of positions the listing left out. If the original disk comes back, those fragments have no mark and GC keeps them for good. This is the same defect as the three blocking rows in `gate-logs/T4-batch-review.log`. Those rows are correct and should not be triaged away, and the older-copy case shows that no racing write is needed.
  Possible direction (not tested): have the store keep a handle to the root it opened, and fail a listing when the path no longer names that directory. Comparing inode numbers without holding the handle is not enough, since a recreated directory can reuse one.

- NEEDS-HUMAN [impl] — `crates/chunkstore-fs/tests/conformance.rs:291`: **the regression test for this case avoids the input that breaks it.** Its "written to again" leg writes `fid(3, 0)`, while the cursor is on chunk 1 for both limits it tries. Writing `fid(1, 0)` there turns the test red on this patch. Add that leg and one where the root is swapped for an older copy that also holds the cursor's chunk.

- NEEDS-HUMAN [impl] — `docs/design/architecture/05-building-block-view.md:197`: **the architecture doc promises what the code does not do.** It says a store whose root is "removed, unmounted or replaced between two pieces" fails the listing. The cases above are counterexamples. The comments at `crates/chunkstore-fs/src/lib.rs:608` and `crates/traits/src/lib.rs:1543` make the same promise. Fixing the first finding makes them true; otherwise they must state the gap.

- NEEDS-HUMAN [human] — `docs/design/architecture/14-threat-model.md:178`: **the follow-up issue for listing memory is still not linked.** Iterations 2, 3 and 4 were each sent back partly for this. The text now says the bound "is not done yet" and names no tracker, and I found none cited elsewhere in the tree. The patch removes a cap of about 175,000 ids and leaves none, so someone has to open or name the issue, or accept the risk explicitly. The builder cannot settle this by iterating.

## Attempted and not refuted

- **Red→green.** Re-run in separate checkouts and build directories. On the base, 2 of 3 tests fail, the main one with "decoded message length too large: found 9511110 bytes, the limit is: 4194304 bytes". With the patch, 3 of 3 pass. The test uses the real client and service with default message limits. Its store is an in-memory double that uses the trait's default paging, so it does not exercise `FsChunkStore`'s own paging.
- **The filesystem store at real scale.** 200,000 real chunk directories through the real client with its 10 s timeout: every id once, 4 pieces, 1.9 s in all, slowest piece 0.54 s. This was a local NVMe disk, so it says nothing about the slow-disk limit left to #1364.
- **The new "directory is gone" error firing in normal operation.** A refused or failed write leaves its chunk directory in place, and so does deleting a chunk's last fragment. Only reopening the store removes empty ones. No false failure found.
- **Cursor and bounds logic** (`crates/chunkstore-grpc/src/client.rs:229`, `crates/chunkstore-fs/src/lib.rs:612`). Read through for a cursor inside a chunk, a chunk that exactly fills a piece, the last id of the id space, repeated or backward cursors, and a downgrade to an old D server mid-listing. Each gives a correct piece or an error.
- **A longer listing making GC's mark sweep unsafe.** Every listing is still taken after the pass's clock reading, which is what `crates/custodian/src/gc.rs:1198` relies on.
- **Production falling back to the slow default paging.** The D server hosts `FsChunkStore` directly, so its own paging is used.

Not covered: I ran no mutation sweep (`C5-mutants` is still pending) and did not re-run the seeded simulation. `gate-logs/C4-ci.log` shows both new simulation tests passing.

<!-- pdca:leaf-complete -->
