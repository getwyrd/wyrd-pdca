# Build notes: issue 1327, list-fragments-beyond-one-message (iteration 7)

**Result.** The three defects from the iteration 6 sign-off are fixed. For each I wrote the test first
and saw it fail on the iteration 6 code for the reason you reproduced. The success criterion still holds:
a D server with 400,000 fragments is listed whole, with no message limit raised. The binding test is red
on the base and green with the patch, and `cargo xtask ci` passes in full.

The design is unchanged, as asked. I started from `iteration-v6/patch.diff` and read that round's notes
and reviews.

Line numbers are the patched tree on base `41503b9`.

## The three fixes

1. **A root swapped away and back within a piece no longer hides anything.**
   The store now reads each piece through the directory it holds open, not through the path
   (`crates/chunkstore-fs/src/lib.rs:668`, `:733`). The answer is complete, because the other directory is
   never read. Test: `crates/chunkstore-fs/tests/conformance.rs:456`. It opens chunk 1 or chunk 2 during
   the swap, with and without a directory of that name in the other root.

2. **A swap that makes the reading itself fail is now the transient `root_changed()` error.**
   The root is checked before the walk's own error is returned (`lib.rs:701-706`). Test:
   `conformance.rs:490`, six cases: old root moved or deleted, new root absent, empty, or with the
   pending chunk directories. If the root did *not* change, the real error still comes through
   (`conformance.rs:522`).

3. **Paging through the gRPC client stays on one store.**
   `GrpcChunkStore::list_fragments_page` (`crates/chunkstore-grpc/src/client.rs:487`) sends the cursor and
   limit to the D server and reuses the client's piece logic: retry when shed, checks on each piece, time
   budget. Test over a real connection: `client.rs:928`. `FanoutChunkStore` refuses the call
   (`crates/chunkstore-grpc/src/fanout.rs:120`). Nothing in the tree serves a fan-out as a D server, so no
   existing path is affected.

The docs now match: "One store" and two new points after it (`docs/design/architecture/05-building-block-view.md:198-200`),
and the "Endless or short fragment listing" row (`14-threat-model.md:156`).

## Why `/proc/self/fd` and not `rustix`

`rustix` is in `Cargo.lock`, but only for tests, through `tempfile`. `cargo tree -p wyrd-server -e normal`
does not contain it. Using it would add three crates to the shipped binary (`rustix`, `linux-raw-sys`,
`bitflags`), and a new shipped dependency needs the ADR-0003 audit and your decision. `/proc/self/fd`
needs only std, and the walk itself stays as it was.

**The price: listing now needs Linux with `/proc` mounted.** Without it a listing is an error, never a
short answer. Reads, writes and deletes are not affected. The architecture docs mention no other
platform, but if you want listing to work on macOS or BSD, `rustix` is the way. The change would be
contained in `ListedRoot::path` and the two `read_dir` calls in `walk`.

## Things to know before accepting

- **An old D server and the new page call.** An older D server can only send everything at once. If that is
  more than the page may hold, the call is an error, since that D server cannot say whether the next page
  still comes from the same contents. The whole listing, which the custodian uses, still works with it.
- **Unchanged from iteration 6:**
  - a listed disk cannot be unmounted, except lazily, until the D server stops;
  - a D server restarted in the middle of a listing fails that listing;
  - a root that is already gone when a listing starts still lists as empty. That is the old behaviour and
    an existing test pins it, but GC would believe it. It may deserve its own issue.
- **The tracker issue for listing memory is still yours to file.** Draft text is in
  `iteration-v6/build-notes.md`, "The missing issue". I added no cap on ids. The risk is recorded at
  `14-threat-model.md:178`.

## Refuting the test

- **(a) Genuine red? Yes.** On an unpatched export of the base, the 400,000-id test fails with `decoded
  message length too large: found 9511110 bytes, the limit is: 4194304 bytes`. The part-way-failure test is
  red there too, but only because the base never asks a second time. The old-client test is green on both,
  as the brief allows. With `patch.diff` applied to a clean export, all three pass.
- **(b) Production path? Yes.** The real client and service talk over loopback with tonic's default limits;
  only the store is a double, as the brief asks. The three new fixes are tested on the real `FsChunkStore`,
  and the third with the real client and service as well.
- **(c) Fixture includes the fault? Yes.** 400,000 ids encode to 9.5 MB, over twice the limit. The swap
  tests really rename, delete and restore directories in the middle of a piece, and assert that every step
  ran.

What the new tests said on the iteration 6 code:

| Test | Failure |
|---|---|
| swapped away and back | `Ok` with chunks 2 and 3 of 1, 2, 3, and `next: None` |
| swapped, new root lacks the chunk | `No such file or directory (os error 2)` |
| two page calls around a swap | second page `Ok`, empty, `next: None` |
| fan-out asked for a page | `Ok`, incarnation 0 |

I also switched off each new check by itself in a scratch copy (root check after the walk, its place
before the walk's error, the cursor and the limit sent by the client, the page's time budget, the handling
of an old D server's answer). Each time the matching test went red.

## Checks

- `engine/xtask.sh ci`: passed, including both simulation legs at 50 seeds, `typos` and the docs lint.
- The `host-tikv` clippy command: passed. `gitleaks` over every touched file: no leaks.

**Not verified: a real mount.** The tests swap the root by rename and delete. The sandbox does not allow
mounts, so I could not check that the held directory still reads as before after another disk is mounted
over the root, or after a lazy unmount. To check it on a Linux host:

```sh
mkdir -p /tmp/r && unshare -Urm bash -c 'mount -t tmpfs a /tmp/r; mkdir /tmp/r/one; exec 7</tmp/r
  mount -t tmpfs b /tmp/r; ls /proc/self/fd/7/; umount /tmp/r; umount -l /tmp/r; ls /proc/self/fd/7/'
```

Both `ls` should print `one`.

Also not run: the `#[ignore]`d Docker tiers, and the diff-coverage and mutation gates. Listing speed on a
cold or slow disk is still unmeasured; #1364 owns that.

## The whole patch

| Where | What |
|---|---|
| `crates/proto/proto/wyrd/v0/chunk.proto:77-120` | Request gains `page_limit` and `after`; response gains `next` and `after`; new `FragmentListCursor`. Additions only. |
| `crates/traits/src/lib.rs:1399-1418`, `:1538-1585` | `FragmentPage`, `FragmentCursor`, and `ChunkStore::list_fragments_page` with a default body. `FragmentId` gains `Ord`. |
| `crates/chunkstore-fs/src/lib.rs:466-496`, `:602-805` | One `walk` serves the whole listing and one piece. `// deferred: #1364` is at `:749`. |
| `crates/chunkstore-grpc/src/server.rs:181-235` | With `page_limit`, one piece of at most 65,536 ids. Without it (old client), everything, or `OUT_OF_RANGE` when it does not fit. |
| `crates/chunkstore-grpc/src/client.rs:202-280`, `:342-411`, `:475-508` | Walks and checks the pieces, retries a shed one, and ends a listing after five minutes. |
| `crates/chunkstore-grpc/src/fanout.rs:116-131` | Refuses to be listed in pieces. |
| `crates/dst/tests/network.rs:2333-2620` | Property 10, two legs. Unchanged this round. |
| `docs/design/architecture/05-…:193-212`, `08-…:91`, `14-…:115,137,156,178` | How a D server is listed, the version skew rule, the limits that remain. |

`chunkstore-grpc` depends on `prost` and `tokio` directly, as in iteration 6. Both were already in the
lock file.
