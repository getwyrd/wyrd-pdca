# Build notes: issue 1327, list-fragments-beyond-one-message (iteration 5)

**Result.** A D server holding 400,000 fragments is listed whole over gRPC, in pieces that each fit one
message, with no message-size limit raised. The binding test is red on the base and green with the
patch, and `cargo xtask ci` passes in full.

**This round fixes the short listing the last review found.** A store root that vanished between two
pieces used to end the listing as `Ok` with only the ids read so far. It is now an error.

**One item still needs a human: the follow-up issue for listing memory does not exist.** No build round
can close it, because filing on the public tracker is not mine to do.

NEEDS-HUMAN external dependency: a tracker issue for the memory a fragment listing takes — sign-off has asked for a link to it since iteration 2, and a search of the public tracker on 2026-12-28 found none. Nothing in the build or the tests waits on it. Draft text is under "The missing issue".

(No `[[doctor.checks]]` row: this is a missing issue, not a tool or service a check could find.)

Line numbers are the patched tree on base `41503b9`.

## What this round changed

This is the iteration 4 patch, corrected. Sign-off rejected specific defects in it, not its approach. The
brief quotes one of those findings cut short, so I read `iteration-v4/` for the full text. I did not open
`iteration-v1` to `v3` or `deferred-findings.json`.

1. **A vanished root is an error** (`crates/chunkstore-fs/src/lib.rs:635-665`). A cursor always names a
   chunk directory that an earlier piece opened, and only opening a store removes such a directory
   (`reap_write_residue`). So a piece now fails if that directory is no longer under the root.
   - The review suggested "with a cursor, a missing root is an error", and noted that this misses an
     unmounted root, which stays behind as an empty directory. Looking for the cursor's directory catches
     that too, and also an unmounted root that new writes have started to fill again. It costs one
     comparison per name on a read the piece does anyway.
   - The trait now says so for every store (`crates/traits/src/lib.rs:1543`).
   - Known false alarm: a D server restarted in the middle of a listing removes its empty chunk
     directories. If the cursor's was one of them, that listing fails and the next pass starts again.
2. **A piece may not hold more ids than were asked for** (`crates/chunkstore-grpc/src/client.rs:239`). The
   review got the client to accept 170,000 ids per piece when it had asked for 65,536. A first answer with
   no `next` is exempt, because that is an old D server's whole listing.
3. **The two wrong doc statements.** `14-threat-model.md:178` now says the change removed the cap of about
   175,000 ids that one message used to put on a listing's memory. `05-building-block-view.md:202` now lists
   three limits, not two; the five-minute budget was missing.

## The missing issue

The brief puts caller memory out of scope. It is recorded as an accepted risk at `14-threat-model.md:178`.
That entry no longer says "no issue tracks that yet", since the sentence would go stale once the issue is
filed; add the number there if you want the link in the docs. The nearest open issues do not cover it:
#1364 is about listing time, #1337 about inode scans. Draft:

> **custodian: a pass holds a D server's whole fragment listing in memory**
>
> `ChunkStore::list_fragments` returns a `Vec`, 32 bytes an id, and GC, the post-restore pass and
> retirement by chunk id each hold a whole listing (`crates/custodian/src/gc.rs:829`, `restore.rs:763`,
> `retirement.rs:605`). Before #1327 one gRPC message capped it at about 175,000 ids. Now a D server with
> very many fragments, or a compromised one that invents them until the five-minute listing budget ends,
> can make it large. Needed: hand the listing to the passes piece by piece
> (`ChunkStore::list_fragments_page` exists), or cap it with an error.

I did not add a cap here. It would put back a fixed limit on how large a D server can be and still be
listed, which is what this issue removes.

## The whole patch

| Where | What |
|---|---|
| `crates/proto/proto/wyrd/v0/chunk.proto:77-106` | `FragmentListRequest` gains `page_limit` and `after`; `FragmentListResponse` gains `next`. Additions only. |
| `crates/traits/src/lib.rs:47`, `:1399`, `:1526-1563` | `FragmentPage` and `ChunkStore::list_fragments_page`, with a correct default body, so the ~75 other implementors are untouched. `FragmentId` gains `Ord`. |
| `crates/chunkstore-grpc/src/server.rs:181-235` | With `page_limit`: one piece, at most 65,536 ids. Without it (old client): the whole listing if it fits 4 MiB, else `OUT_OF_RANGE`. |
| `crates/chunkstore-grpc/src/client.rs:200-271`, `:333-384`, `:441-457` | Walks the pieces and checks each one. Asks again for a piece the D server shed (8 times, 9.1 s). Bounds the whole call at five minutes. |
| `crates/chunkstore-fs/src/lib.rs:459-487`, `:596-707` | One `walk` serves the whole listing and one piece. A piece opens at most `limit` chunk directories, and no more after 2 s. `// deferred: #1364` is at `:631`. |
| `crates/dst/tests/network.rs:2333-2588` | Property 10, two legs. |
| `docs/design/architecture/05-…:193`, `08-…:91`, `14-…:115,137,156,178` | How a D server is listed, the skew rule, the remaining limits, the abuse case. |

`chunkstore-grpc` now depends on `prost` and `tokio`, both already in the lock file.

Earlier findings that stay fixed: a whole-listing time budget (iteration 1), and a shed piece no longer
ending the listing (iteration 3).

## Decisions

- **`next` is separate from the last id.** Emptied chunk directories stay until the next open. If a piece
  had to return an id, a long run of them would make one request open them all.
- **A piece ends on time as well as on count.** Each piece reads all the root's names again, so many small
  pieces are slow: for 1,000,000 chunks, 4,096 directories a piece means 245 root reads, 65,536 means 16.
  The 2 s cut keeps the large count safe on a slow disk.
- **The old client is refused by the server**, with the code its own decoder raises today.
- **Uppercase chunk directory names are no longer listed** (`crates/chunkstore-fs/src/lib.rs:714`). No get
  or delete ever reached one.
- **Ruled out: server streaming.** It needs a second RPC, a capability probe for old servers, and one
  admission slot and one 30 s server timeout held over the entire listing.

## Refuting the test

- **(a) Genuine red? Yes.** On an unpatched export of the base, the final test file fails with `decoded
  message length too large: found 9511110 bytes, the limit is: 4194304 bytes`. The part-way failure test is
  red there too, but only because the base never asks a second time. The old-client test is green on both,
  as the brief allows. With `patch.diff` applied to that export, 3 of 3 pass.
- **(b) Production path? Yes.** The real `GrpcChunkStore` calls the real `ChunkStoreService` over loopback
  with tonic's default limits. Only the store behind it is a double, as the brief asks. The simulation runs
  the real `FsChunkStore`.
- **(c) Fixture includes the fault? Yes.** 400,000 ids encode to 9.5 MB, over twice the limit. Each
  simulation leg asserts that it reached its case.

The two new checks were tested the same way, by switching each one off:

- **Vanished root:** `a_root_that_goes_away_between_two_pieces_is_an_error_not_the_end`
  (`crates/chunkstore-fs/tests/conformance.rs:272`) was red before the fix and goes red again without it.
  I also replayed the review's own case over real gRPC (100 fragments, 4 per piece, root renamed after the
  first piece): `Ok` with 4 ids without the check, an error with it. That replay is not shipped.
- **Too many ids:** `a_piece_that_is_not_what_was_asked_for_is_refused` (`client.rs:677`) goes red.

## Checks

- `engine/xtask.sh ci`: passed, including both simulation legs at 50 seeds. While it ran I reworded three
  doc phrases, then re-ran `typos`, the docs lint, the site link check and `cargo fmt --check`: all clean.
- `gitleaks`, the target's commit hook, over every touched file: no leaks.
- The TiKV feature clippy gate: passed.
- Not run: the `#[ignore]`d Docker tiers, and the diff-coverage and mutation gates.

## Known limits

- **Speed on a cold or slow disk is unmeasured**; #1364 owns that. Iteration 4 measured a warm NVMe disk
  only: 1,000,000 chunks in 16 pieces, 7.1 s in all, slowest piece 0.49 s. I did not repeat it.
- **A root that is already gone when the listing starts still lists as empty, not as an error.** That is
  the behaviour before this patch, it has its own test (`crates/chunkstore-fs/src/lib.rs:783`), and the
  brief asks for it. It leaves the same harm open for a D server whose disk was never mounted: GC would
  take "holds nothing" for the truth. It may deserve its own issue.
- **The five-minute budget has no CLI flag.** The docs say so.
