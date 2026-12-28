# Build notes: issue 1327, list-fragments-beyond-one-message (iteration 4)

**Result.** A D server holding 400,000 fragments is now listed whole over gRPC, in pieces that each
fit one message, with no message-size limit raised. The binding test is red on the base and green
with the patch, and `cargo xtask ci` passes in full (docs lint, clippy, workspace tests, deny, DST at
50 seeds).

**One item needs a human: the follow-up issue for listing memory does not exist** (see "Carry-forward"
below). No further build round can close that finding.

Line numbers are the patched tree on base `41503b9` (contains `e343dac`, with 1191 and 1276 integrated).

NEEDS-HUMAN external dependency: a tracker issue for the memory a fragment listing takes — the sign-off finding from iterations 2 and 3 asks for a link to it, and none exists; filing one is not mine to do. Nothing in the build or the tests waits on it. Draft text and the doc line to change are under "Carry-forward".

(No `[[doctor.checks]]` row: this is a missing issue, not a tool or service that a check could find.)

## What changed

| Where | What |
|---|---|
| `crates/proto/proto/wyrd/v0/chunk.proto:77-106` | `FragmentListRequest` gains `optional page_limit` and `after`; `FragmentListResponse` gains `next`. Additions only. |
| `crates/traits/src/lib.rs:1399`, `:1526-1559` | `FragmentPage` and `ChunkStore::list_fragments_page`, with a correct default body, so the ~75 other implementors are untouched. `FragmentId` gains `Ord`. |
| `crates/chunkstore-grpc/src/server.rs:181-235` | With `page_limit`: one piece, at most 65,536 ids. Without it (old client): the whole listing if it fits 4 MiB, else `OUT_OF_RANGE`. |
| `crates/chunkstore-grpc/src/client.rs:200-263`, `:321-375`, `:433-449` | Walks the pieces, checks that each one ascends and advances, asks again for a shed piece, and bounds the whole call. |
| `crates/chunkstore-fs/src/lib.rs:459-487`, `:593-691` | `walk` serves both the whole listing and one piece. A piece opens at most `limit` chunk directories, and no more after 2 s. `// deferred: #1364` is at `:626`. |
| `crates/dst/tests/network.rs:2333-2588` | Property 10, two legs. |
| `docs/design/architecture/05-…:193`, `08-…:91`, `14-…:115,137,156,178` | How a D server is listed, the skew rule, the remaining limits, and the abuse case. |

`chunkstore-grpc` now depends on `prost` (to weigh the whole listing) and `tokio` (timers). Both were
already in the lock file. Under `--cfg madsim`, `tokio` is `madsim-tokio`, as in `crates/server`.

## Carry-forward, finding by finding

1. **No bound on a whole listing (iteration 1).** One `list_fragments` call has five minutes over all
   pieces and waits (`client.rs:207`, `:440`), changed with `with_listing_budget` (`:328`). Past it the
   call is an error with no ids. The abuse case is
   `a_listing_that_never_finishes_ends_at_its_budget`: a peer that always advances and never ends.
   There is no CLI flag for it; the docs say so.
2. **One shed request threw the listing away (iteration 3).** `list_piece` (`client.rs:340`) asks again
   for the same piece on `RESOURCE_EXHAUSTED`: 8 times, 100 ms doubling to 2 s, 9.1 s in all, inside the
   budget. Only that status is asked again, because the service itself never answers with it, so it means
   no work was done. Every other failure still ends the call.
3. **Caller memory needs a recorded disposition and an issue (iterations 2 and 3).** Disposition: out of
   scope, as the brief says. It is now recorded as a residual risk in `14-threat-model.md:178`, which says
   plainly that no issue tracks it. I searched the public tracker for "listing memory", `list_fragments`
   and `ListFragments`: #1364 is about time, #1337 about inode scans, and nothing covers this.

   To close it: file the issue, then replace "no issue tracks that yet" at `14-threat-model.md:181-182`
   with its number. Draft:

   > **custodian: a pass holds a D server's whole fragment listing in memory**
   >
   > `ChunkStore::list_fragments` returns a `Vec`, 32 bytes an id, and GC, the post-restore pass and
   > retirement by chunk id each hold a whole listing (`crates/custodian/src/gc.rs:829`,
   > `restore.rs:763`, `retirement.rs:605`). Before #1327 one gRPC message capped it at about 175,000
   > ids. Now a D server with very many fragments, or a compromised one that invents them until the
   > five-minute listing budget ends, can make it large. Needed: hand the listing to the passes piece by
   > piece (`ChunkStore::list_fragments_page` exists), or cap it with an error.

4. **Prior art (iterations 1 and 2).** The iteration 2 note records this as cleared. Nothing to build.

My role limits me to `brief.md`, so I did not open `iteration-v1..v3/`. This is a fresh build against the
findings quoted in the brief, not an edit of the last patch.

## Decisions

- **`next` is separate from the last id.** Emptied chunk directories stay until the next open. If a piece
  had to return an id, a long run of them would make one request open them all. A piece may therefore be
  empty and still advance.
- **A piece ends on time as well as on count.** A small fixed count would be safe on a slow disk, but each
  piece reads all the root's names again, so many small pieces are slow. For 1,000,000 chunks, 4,096
  directories a piece means 245 root reads; 65,536 means 16. The 2 s cut keeps the large count safe. It
  reads the store's own injected clock, and a clock that jumps only changes a piece's size.
- **The old client is refused by the server** instead of leaving it to the client's decoder. The code is
  the one that decoder raises today (`OUT_OF_RANGE`), so its error class is unchanged.
- **Uppercase chunk directory names are no longer listed** (`chunkstore-fs/src/lib.rs:698`). The function's
  doc already said lowercase only. The walk now opens the directory it computes from the id, and no get or
  delete ever reached an uppercase one.
- **Ruled out: server streaming.** It needs a second RPC, a capability probe for old servers, and one
  admission slot and one 30 s server timeout held over the entire listing.

## Measured

Release build, NVMe, ext4, **warm cache only** (dropping the cache needs root), one fragment per chunk:

| Chunks | Whole walk | In pieces | Slowest piece |
|---|---|---|---|
| 175,000 | 0.63 s | 3 pieces, 0.71 s | 0.26 s |
| 1,000,000 | 3.9 s | 16 pieces, 7.1 s | 0.49 s |

So the five-minute budget is generous on this disk. Cold cache and spinning disks are unmeasured; #1364
owns that.

## Refuting the test

- **(a) Genuine red? Yes.** The final test file, on an unpatched export of the base, fails with
  `decoded message length too large: found 9511110 bytes, the limit is: 4194304 bytes`. The part-way
  failure test is red there too, because the base never asks a second time. The old-client test is green on
  both, as the brief allows. With the patch, 3 of 3 pass, five runs in a row, on a clean export of the base
  with `patch.diff` applied.
- **(b) Production path? Yes.** The real `GrpcChunkStore` calls the real `ChunkStoreService` over loopback
  with tonic's default limits. Only the store behind it is a double, as the brief asks. The filesystem
  store's pieces are tested directly in `chunkstore-fs/tests/conformance.rs`, and the simulation runs the
  real `FsChunkStore` behind the real service and client.
- **(c) Fixture includes the fault? Yes.** 400,000 ids encode to 9.5 MB, over twice the limit. The part-way
  failure asserts that a piece had been served first. Each simulation leg asserts that it reached its case.

Two deliberate bugs, each tried and then undone: skipping the rest of a chunk when a piece ends inside it
turned both simulation legs red, and returning the pieces read so far on a failure turned the failure leg
red. The two legs also passed 3,000 seeds beyond the 50 in `cargo xtask dst`.

## Not run

The Docker tiers (`tier1_jepsen_consistency`, `tier2_*`) are `#[ignore]`d in `ci`, and I did not run them.
