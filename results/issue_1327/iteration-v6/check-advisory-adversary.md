# Adversarial review: issue 1327, list-fragments-beyond-one-message

Result: the size fix holds. The promise that a listing is "complete, or an error" does not: I got a
short `Ok` out of the filesystem store. All runs were in a scratch copy of `$PDCA_TARGET`.

## Refuted

- NEEDS-HUMAN [impl] — `crates/chunkstore-fs/src/lib.rs:674-675`: **a root that is swapped away and
  back within one piece gives a short listing as a complete `Ok`.** `list_piece` checks the root's
  identity before and after the walk, but `walk` finds everything by path again
  (`fs::read_dir(root)` at `:720`, `fs::read_dir(chunk_path(root, chunk))` at `:744`). Both checks
  can pass while the reads between them went to another directory.
  - *Reproduced* with the injected-clock method the patch's own test uses. The store holds
    `(1,0) (2,0) (3,0)`. The root is swapped for one with an empty chunk-2 directory before chunk 2
    is opened, and swapped back before chunk 3. The answer was
    `Ok(FragmentPage { ids: [(1,0), (3,0)], next: None })`. A listing straight afterwards returned
    all three.
  - *Effect:* the client takes `next: None` as the end, and GC may then drop the mark of the omitted
    fragment. That is the unsafe half of the brief's invariant. It also contradicts
    `docs/design/architecture/05-building-block-view.md:198` ("All the pieces of a listing read the
    same root directory").
  - *How likely:* rare. It takes two swaps inside one piece, and the held-open root already blocks a
    plain `umount`. A lazy unmount and remount, or a pair of renames, can still do it.
  - *Fix:* make the walk read through the directory handle that was checked, not through the path.
    More path checks only narrow the window. The gate reported this three times
    (`gate-logs/T4-batch-review.log`); it is one defect.

- NEEDS-HUMAN [impl] — `crates/chunkstore-fs/src/lib.rs:744`: **a swap during a piece is reported as
  a permanent fault when the new root lacks the next chunk's directory.** The `?` on `read_dir`
  returns before the identity check at `:675`.
  - *Reproduced:* swapping to an empty root between chunks 1 and 2 gives
    `No such file or directory (os error 2)`, classified `Terminal`. The store's own `root_changed()`
    is `Transient`, and `chunk.proto:101` promises `UNAVAILABLE` for replaced storage. The service
    sends this one as `INTERNAL`.
  - *Effect:* small. The listing still fails, as it should, but with the wrong class and a message
    that does not name the cause. When the walk fails, check the root's identity before returning
    the walk's error. Reading through the checked handle (above) may remove this case too.

- NEEDS-HUMAN [impl] — `crates/chunkstore-fs/tests/conformance.rs:405`: **the test for a swap within
  a piece avoids both inputs above.** It swaps once and never back, and its replacement root is built
  with "every directory the walk still has to open". Add a swap-and-restore leg, and a leg whose
  replacement lacks the next chunk directory and must be `Transient`. Both fail on this patch.

- NEEDS-HUMAN [impl] — `crates/traits/src/lib.rs:1563` with `crates/chunkstore-grpc/src/client.rs:393`:
  **`GrpcChunkStore` breaks rule 4 ("One store") of the new trait method.** It inherits the default
  body, which makes a full remote listing per page and always stamps incarnation 0. The trait's own
  doc says a store whose contents can be swapped must override it (`:1559-1562`).
  - *Reproduced:* page 1 through a real client, replace the D server's root, page 2 with the returned
    cursor. The answer was `Ok(FragmentPage { ids: [], next: None })`, so the walk ended "complete"
    with 1 of 3 fragments. The server's own incarnation check never saw the cursor.
  - *Reach:* no production code calls this method on the client today. The three custodian passes use
    `list_fragments`, which does carry the cursor. It is a trap for the next caller. Override it to
    forward the cursor and limit, or have it refuse. `FanoutChunkStore`
    (`crates/chunkstore-grpc/src/fanout.rs:78`) inherits the same default.

## Evidence notes (no action needed)

- `crates/chunkstore-grpc/tests/list_fragments_beyond_one_message.rs:149`: C4-verify's "2 red without
  the fix" is really one proof of the defect. The partial-failure test is red on the base only
  because its call-count check fails (`calls >= 2`); the base never returned a short `Ok` there. The
  brief did not require that test to be red.
- The binding test uses an in-memory store and the trait's default body, so it never runs
  `FsChunkStore` past one message. I ran that case; see below.

## Attempted and could not refute

- **Red to green:** reproduced independently. On the base, the 400,000-id test fails with "decoded
  message length too large: found 9511110 bytes, the limit is: 4194304 bytes". With the fix, all 3
  tests pass. No message-size limit is raised.
- **Real store past the limit:** 200,000 real fragment files in `FsChunkStore`, listed by
  `GrpcChunkStore` with the custodian's 10 s request timeout. All ids came back once, in order, in
  1.8 s. That was a local SSD with a warm cache, so it says nothing about a slow disk.
- **Root swapped between two pieces** (the round 5 defect): moved, deleted, recreated at the cursor's
  chunk, older copy and full copy are all refused. I found no way past it.
- **Version skew:** an old client gets the whole listing or `OUT_OF_RANGE`; an old server's first
  answer is taken as whole; an old server that takes over mid-listing is refused. I found no short
  `Ok` in either direction.
- **Endless or shed listings** (`crates/chunkstore-grpc/src/client.rs:354`, `:454`): a cursor that does
  not advance, an endless listing, and constant `RESOURCE_EXHAUSTED` all end as errors.
- **Chunk directories vanishing under a normal delete:** they are removed only when the store is
  opened, so writes and deletes during a listing do not hit the `read_dir` error above.
- **Limits left on slow disks and in caller memory:** disclosed in the docs and outside the brief
  (#1364 owns the disk limit), so not raised as findings.
- **Not re-run:** the simulation suite. `gate-logs/C4-ci.log:6598` and `:6600` show both new
  properties passing. The C5 mutants row is still pending, and I ran no sweep.

<!-- pdca:leaf-complete -->
