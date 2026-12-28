# Build notes: issue 1327, list-fragments-beyond-one-message

Line numbers are the patched tree. The patch is a diff against the worktree's base, `41503b9`
(`main` with issue_1191 and issue_1276 folded in). It does **not** apply to plain `origin/main`: 1276 and this change both edit
`crates/dst/tests/network.rs`. 1276 has to land first, as the brief's `Conflicts with` says.

## Result

- 400,000 ids over a real loopback gRPC connection: every id comes back exactly once.
- No message-size limit is raised on either end.
- `cargo xtask ci`, run through `engine/xtask.sh`, ends with `xtask ci: all checks passed`.

## What changed

- **Wire** (`chunk.proto:77-118`): one new field, `page`, in `FragmentListRequest` and one in
  `FragmentListResponse`. No new RPC, nothing repurposed. Whether `page` is present tells each end if
  the other is old.
- **Trait** (`traits/src/lib.rs:1556`): `list_fragments_page(after, limit)` with a default body that is
  correct on any store. `limit` is `NonZeroUsize`, so a zero limit cannot be expressed. `FragmentId`
  now derives `Ord` (`:48`), the order the cursor walks.
- **Server** (`server.rs:185`): a request with `page` gets one piece of at most 4,096 ids (`:26`). A
  request without it goes down the old path unchanged.
- **Client** (`client.rs:326`): loops over the pieces. It rejects a piece that is out of order or does
  not advance, with a terminal error.
- **Filesystem store** (`chunkstore-fs/src/lib.rs:629`): its own piecewise walk. `list_fragments` now
  shares its helpers (`:589`, `:609`).
- **Docs**: `05-building-block-view.md:193` (how a D server is listed, and the limit that remains) and
  `08-crosscutting-concepts.md:89` (the version-skew rule).
- No custodian caller changed.

## Decisions worth a look

1. **The reply carries an explicit cursor, not "resume after the last id".** Reclaim leaves empty chunk
   directories behind until the next `open`. Without a bound on directories opened, one piece could
   walk a long run of them. So a piece opens at most `limit` directories, may hold no ids, and still
   has to say where to go on.
2. **4,096 ids per piece is a judgement, not a tuned value.** Measured here on a warm NVMe disk with
   400,000 chunk directories (a Python walk, one run): reading the root's names took about 0.08 s, and
   opening 16,384 chunk directories about 0.06-0.08 s. I did not measure a cold cache or a spinning
   disk. I chose a small piece because a piece that times out fails the whole listing, while a smaller
   piece only makes it slower. On a cold spinning disk 4,096 directory reads could still exceed 10 s.
   #1364 owns that limit; the marker is at `chunkstore-fs/src/lib.rs:630`.
3. **A root that vanishes part way through a walk is an error.** At the start of a listing a missing
   root still means "empty", as before. After the first piece, treating it as the end would return a
   short listing as `Ok`, which is what the brief forbids.
4. **An old server can appear in the middle of a walk** (rolled back between two pieces). Its reply has
   no `page` and is the whole listing, so the client returns it alone and drops the earlier pieces.
5. **Small behaviour change: uppercase chunk directory names are now skipped**
   (`parse_chunk_dir_name`, `chunkstore-fs/src/lib.rs:693`). Its doc already said lowercase only. The
   store never writes uppercase names and cannot read or delete through them, and the piecewise walk
   rebuilds the path from the id, so accepting one would fail every listing.
6. **An old client whose listing is too big** is still refused by its own decode limit, as today. The
   server does not check the size first.

## Ruled out

- **Raising `max_decoding_message_size`**: out of scope in the brief; it only moves the ceiling.
- **A server-streaming RPC**: it needs a new RPC plus a fallback for servers that lack it, and the
  per-request timeouts would no longer bound each piece.
- **Caching the root's names between pieces**: it would save the repeated reads. But a cache keyed by
  cursor can hand one listing an older listing's names, and so miss a chunk added in between. Doing it
  safely needs a session per listing, which means server state and expiry. Left to #1364.

## Refute your own test

- **(a) Genuine red? Yes.** I put all five production files back to the base and kept the test. The
  400,000-id leg failed with `decoded message length too large: found 9333282 bytes, the limit is:
  4194304 bytes`. The part-way-failure leg failed too, because the base makes one listing call, not
  three. The two old-client legs pass on the base, which the brief allows.
- **(b) Production path? Yes.** The real `GrpcChunkStore`, `ChunkStoreService` and tonic transport run
  over loopback. Only the store behind the service is a double, as the brief asks. `FsChunkStore`'s own
  walk is tested directly in `conformance.rs`, and over gRPC on a small store by the existing
  `list_delete.rs`.
- **(c) Fixture includes the fault? Yes.** The ids encode to 9.3 MB, over twice the limit. In the
  failure leg the store really fails, on its third piece, and the test checks two were served first.

I also broke the fix on purpose, one fault at a time: 12 faults against the unit, conformance and
binding tests, and 3 against the simulation. Every one was caught. They include a stalled cursor, a
skipped rest of a chunk, a swallowed later failure, sending a piece to an old client, joining an old
server's reply to earlier pieces, and paging by offset instead of by cursor.

## Simulation

Property 10 in `crates/dst/tests/network.rs:2330` has the two legs from the brief. Both pass on the 50
seeds of `cargo xtask dst`, and on 200 seeds run separately. The race leg cannot miss its case by
luck: adds and deletes are at most 0.8 ms apart, and the simulated network takes at least 2 ms between
two pieces. `Cluster::start_serving` now takes any number of stores, so the legs run one D server.

## Running the gate

`cargo xtask ci` needs network access to `cdn.jsdelivr.net` (the pinned Mermaid file) and `github.com`
(the RustSec database). My first run had both blocked by the sandbox and also found a clippy error in
the new simulation test, now fixed. The second run, with both hosts allowed, passed.

The ignored Tier-1 and Tier-2 container tests were not run. Per AGENTS.md this touches networked D
servers, so the next `integration-nightly` run is worth watching.
