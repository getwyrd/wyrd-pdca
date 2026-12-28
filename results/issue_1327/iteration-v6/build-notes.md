# Build notes: issue 1327, list-fragments-beyond-one-message (iteration 6)

**Result.** A D server holding 400,000 fragments is listed whole over gRPC, in pieces that each fit one
message, with no message-size limit raised. The binding test is red on the base and green with the
patch, and `cargo xtask ci` passes in full.

**This round fixes the short listing the last review found.** If a store's root directory was replaced
between two pieces, the listing could still end as a short `Ok`. It is now an error, whatever the new
directory holds.

**One item still needs a human: the follow-up issue for listing memory does not exist.** No build round
can close it, because filing on the public tracker is not mine to do.

NEEDS-HUMAN external dependency: a tracker issue for the memory a fragment listing takes — sign-off has asked for a link to it since iteration 2, and a search of the public tracker on 2026-12-28 found none. Nothing in the build or the tests waits on it. Draft text is under "The missing issue".

(No `[[doctor.checks]]` row: this is a missing issue, not a tool or service a check could find.)

Line numbers are the patched tree on base `41503b9`.

## What this round changed

This is the iteration 5 patch with its continuity check replaced. Sign-off rejected that check, not the
paging. I read `iteration-v5/` (patch, notes, reviews) and `review-batch.md`. I did not open the contents
of `iteration-v1` to `v4` or `deferred-findings.json`.

1. **A listing is tied to one directory, not to a name in it** (`crates/chunkstore-fs/src/lib.rs:611-693`).
   Iteration 5 looked for a directory named after the cursor's chunk, and any write or older copy can
   recreate that name. Now:
   - The store keeps the root it is listing open, and compares device and inode number. Holding it open
     matters: a deleted directory's inode number can otherwise go straight to the next one made. That
     happened on this machine as soon as I stopped holding it.
   - Each directory gets a random number, the `incarnation`, which travels in the cursor. The store refuses
     a cursor whose number is not the current one.
   - It checks before **and** after each piece, so a swap in the middle of a piece is caught too.
2. **The cursor is now its own type**: position plus incarnation (`crates/traits/src/lib.rs:1410`,
   `crates/proto/proto/wyrd/v0/chunk.proto:97`). Neither field has shipped, so this breaks nobody.
3. **Every later answer repeats the cursor it was asked with**, and the client checks it
   (`chunk.proto:119`, `crates/chunkstore-grpc/src/client.rs:236`). No review raised this one. An older D
   server that took over in the middle, on empty storage, would answer "nothing, and no more", which the
   client would have read as the end.
4. **Tests for the inputs the old test avoided**
   (`crates/chunkstore-fs/tests/conformance.rs:283-430`): a write to the cursor's own chunk, an older copy,
   a full copy, a root deleted and one moved aside, a swap within a piece, a reopened store. The simulation
   can now also swap the disk before a seed-chosen piece (`crates/dst/tests/network.rs:2358`, `:2569`).
5. **The docs say what the code does**, including where the check stops (`05-…:198`, `08-…:91`,
   `14-…:156`).

## Things to know before accepting

- **A listed disk is now busy.** Because the store holds its root open, the disk cannot be unmounted
  (except lazily) from the first listing until the D server stops. I think that is right for a live D
  server, but it is a change for operators. `05-…:198` says so.
- **A D server restarted in the middle of a listing fails that listing.** The next pass starts again.
- **Files deleted by hand from under the same root count as deleted.** They are no longer held, so
  leaving them out is correct.
- **A root already gone when the listing starts still lists as empty, not as an error.** That is the
  behaviour before this patch, an existing test pins it (`crates/chunkstore-fs/src/lib.rs:848`), and the
  brief asks for it. It leaves the same harm open for a D server whose disk was never mounted: GC would
  take "holds nothing" for the truth. It may deserve its own issue.
- **A root swapped away and back again within one piece is not detected.** Closing that needs `openat`,
  which std does not offer on stable.

## The missing issue

The brief puts caller memory out of scope. It is recorded as an accepted risk at `14-threat-model.md:178`;
add the issue number there if you want the link in the docs. The nearest open issues do not cover it:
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
| `crates/proto/proto/wyrd/v0/chunk.proto:77-120` | `FragmentListRequest` gains `page_limit` and `after`; `FragmentListResponse` gains `next` and `after`; new `FragmentListCursor`. Additions only. |
| `crates/traits/src/lib.rs:47`, `:1399-1418`, `:1530-1580` | `FragmentPage`, `FragmentCursor` and `ChunkStore::list_fragments_page`, with a default body, so the ~75 other implementors are untouched. `FragmentId` gains `Ord`. |
| `crates/chunkstore-grpc/src/server.rs:181-235` | With `page_limit`: one piece, at most 65,536 ids. Without it (old client): the whole listing if it fits 4 MiB, else `OUT_OF_RANGE`. |
| `crates/chunkstore-grpc/src/client.rs:200-282`, `:342-390`, `:454` | Walks the pieces and checks each one. Asks again for a piece the D server shed (8 times, 9.1 s). Bounds the whole call at five minutes. |
| `crates/chunkstore-fs/src/lib.rs:465-497`, `:604-770` | One `walk` serves the whole listing and one piece. A piece opens at most `limit` chunk directories, and no more after 2 s. `// deferred: #1364` is at `:716`. |
| `crates/dst/tests/network.rs:2333-2620` | Property 10, two legs. |
| `docs/design/architecture/05-…:193`, `08-…:91`, `14-…:115,137,156,178` | How a D server is listed, the skew rule, the remaining limits, the abuse case. |

`chunkstore-grpc` now depends on `prost` and `tokio`, both already in the lock file.

Earlier findings that stay fixed: the whole-listing time budget (iteration 1), a shed piece no longer
ending the listing (iteration 3), a piece larger than asked for refused (iteration 4).

## Decisions

- **Why the number travels in the cursor.** Remembering the root only inside the store is smaller, but it
  cannot tell a D server that restarted on another disk, or two listings that overlap a swap.
- **Why it is random, not device and inode.** Those can repeat after a restart, when nothing is held open.
  The draw is the one `crates/custodian/src/orphan_identity.rs` already uses for the same purpose, so there
  is no new dependency and a simulation seed still replays.
- **A swapped root is a transient error**: listing again from the start works.
- **`next` is separate from the last id.** Emptied chunk directories stay until the next open. If a piece
  had to return an id, a long run of them would make one request open them all.
- **The old client is refused by the server**, with the code its own decoder raises today.
- **Uppercase chunk directory names are no longer listed** (`crates/chunkstore-fs/src/lib.rs:779`). No get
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
- **(c) Fixture includes the fault? Yes.** 400,000 ids encode to 9.5 MB, over twice the limit. The swap
  tests really replace the directory. Each simulation leg asserts that it reached its case.

Each new check was also switched off by itself, and its test went red:

| Switched off | What went red |
|---|---|
| The cursor's incarnation | 3 filesystem tests, and the simulation (it returned 8 ids as the whole listing) |
| The check after a piece | the swap-within-a-piece test |
| Holding the directory open | the between-pieces swap test (reused inode number) |
| The client's check of the repeated cursor | its unit test |
| The server repeating the cursor | its unit test and the 400,000-id test |

## Checks

- `engine/xtask.sh ci`: passed, including both simulation legs at 50 seeds. The two legs also pass at 200.
- `gitleaks`, over every touched file: no leaks. The TiKV feature clippy gate: passed.
- Not run: a real mount and unmount, the `#[ignore]`d Docker tiers, and the diff-coverage and mutation gates.

## Known limits

- **Speed on a cold or slow disk is unmeasured**; #1364 owns that. I did not measure speed this round.
- **The five-minute budget has no CLI flag.** The docs say so.
