# Build notes: issue 1180 / sound-flat-map-always-removable

"Base" is `40298bb` (getwyrd/wyrd @ main). "New" line numbers are after the patch.

## The result

Every sound flat object the store can hold can now be deleted, overwritten (leased and unleased) and
replaced by a Complete, and its fragments are then reclaimed.

An obligation that would be over 99,931 bytes now leaves out the one or two chunks it has no room for.
The batch that installs it writes those chunks' `orphan:` marks itself. For RS(6,3) that is 9 marks for
the objects tested, 18 at most.

This is the brief's first choice, a route within the budget, for all four operations and the usual
schemes. The exception in the shared committer was still needed, for very wide schemes only (see
"Where the large batch is still used").

## Decide at sign-off

1. **Very wide schemes on FoundationDB or TiKV are unproven.** One chunk of about 500 fragments fills a
   batch by itself, and two make about 1,000 marks. Proposal 0016 (`:634-645`) says a batch of that size
   can pass the 5-second limit of those stores and then fail every time. The tests run on in-memory redb,
   which has no such limit, so they prove nothing about it. RS(6,3) does not get near it.
2. **A leased overwrite can now send slightly more than 500 operations.** If its own lease guards almost
   fill the budget, the left-out chunks' marks (9 to 18 for RS(6,3)) go on top. Its own entries plus the
   obligation's four must still be within 500, or it is refused as `OverBudget`, as before.
3. **Grace starts at two moments for one such object.** For the left-out chunks it starts at the commit;
   for the rest it starts when the drain marks them, as it always has. Neither starts early.

## The hold on the base

The brief asks for this, because Plan only read the Complete fault in the code. The base does hold. With
the production change reverted, the new test prints:

```
Complete of Obligation(99967): pass 1 held ["value-past-ceiling: the advanced value is 100023 bytes, past 100000; it was not sent"]
```

That is the RS(6,3) object with 793 chunks. The advanced value is 100,023 bytes, over 100,000. The
RS(250,250) object is held the same way, at 100,024 bytes. The check that holds it is at
`crates/custodian/src/retirement.rs:1163-1178`.

The delete and the overwrites on the base:

```
Unlink of Obligation(99967) is refused: unlink refused to retire inode 7 version 1: its retirement obligation would be 99967 bytes, past the 99931-byte ceiling its drain can write a cursor back within; nothing was written, and the object needs repair before it can be removed
```

`commit_chunk_map_superseding` and `commit_chunk_map_superseding_leased` are refused in the same words.

## What changed

| Base | New | Change |
|---|---|---|
| `crates/core/src/metadata/retirement.rs:412-428` | `:399`, `:421` | `generation_obligation` refused past the ceiling. `owed_generation` replaces it and returns an `OwedGeneration`: the obligation, and the chunks to mark beside it. The chunks with the fewest fragments are left out first. |
| `retirement.rs:82-89`, `:154-158` | removed | `Unretirable::ValueOverCeiling` and its text. Nothing can produce it now, so no sound object is said to need repair for its length. |
| `retirement.rs:512-537` | `:575` | `install` adds the marks. They count toward the bytes, not the operations. |
| `crates/core/src/multipart/complete.rs:2001-2011` | `:2021`, `:1961` | `superseded` had no size check. It now uses the same `owed_generation`, and the flip writes the marks with its one clock reading. |
| `crates/core/src/staged_publication.rs:1076-1082` | `:1093`, `:1106` | The one exception to the operation budget. |
| `crates/core/src/metadata/retirement/tests.rs:47-124` | `:96-200` | The unit tests that pinned the old refusal now pin the split, its exact edge and the limit of two chunks. |

Comments and documents corrected, as the brief lists: `crates/core/src/metadata/inode.rs:221-226`,
`crates/core/src/metadata.rs:706-708`, `crates/core/src/multipart/retire.rs:672-678`, and
`docs/design/architecture/06-runtime-view.md:98`. I also corrected three places that described the old
behaviour: `docs/design/architecture/05-building-block-view.md:278`, the doc comments in
`crates/core/src/metadata/ops.rs`, and `crates/custodian/src/retirement.rs:153`. The custodian change is
a comment only.

The `deferred: #660` marker (base `retirement.rs:48`, new `:64`) is kept. The one in `complete.rs` now
also covers the flip that writes marks (new `:872-874`).

## Why one or two chunks are enough

The obligation names the same chunk list as the object's own record, which fits 100,000 bytes. It can
pass its own ceiling by at most 83 bytes: the 69 reserved for the drain's position, plus 14 because its
fixed fields can be longer than the shortest record's. The shortest chunk reference, with its comma, is
48 bytes. `at_most_two_chunks_are_left_out_of_any_storable_root` (new `retirement/tests.rs:142`) builds
that worst case and measures both numbers.

## Where the large batch is still used

`erasure::supported` accepts schemes of up to 510 fragments a chunk. There one chunk's marks are a full
batch, and the obligation still cannot name every chunk, so no route within 500 operations exists.
Without the exception those objects would stay impossible to remove.

The exception is narrow:

- It covers the flip only, and only marks of the exact positions a sound flat prior's obligation has no
  room for.
- The committer works those positions out from the prior. It does not trust the caller.
- The byte budget still applies.
- Test (e) checks that other marks are still refused, over a prior of the same size too: marks of one of
  the prior's other chunks, of a foreign chunk, and of the whole prior.

The 5-second limit is stated in the comments at both places (`retirement.rs:55-62`,
`staged_publication.rs:76-88`) and in the test's header.

## Ruled out

- **Mark every fragment in one batch** (the brief's fallback). 793 chunks of 9 are 7,137 marks, about 14
  times the budget, against 9 here. It would also need a much wider exception in the committer.
- **Two obligations for one object.** The key is `retire:bytes:g:<inode>:<version>`, so one version has
  one key. A second one needs a new key form, plus support in the drain and every reader of that range.
- **Let the drain drop finished chunks from the list instead of adding a position.** It does not cover
  every case: the obligation can be up to 14 bytes longer than the object's record, so over 100,000
  before any step. An older custodian would also hold what a newer gateway installs.
- **Reserve only the position's exact length instead of 69 bytes.** For this list that saves about 9
  bytes. The gap is up to 83.
- **Refuse to publish such objects.** The brief excludes it: objects already stored must become removable.

## Refuting my own test

- **(a) Genuine red? Yes.** I reverted the production change, kept the final tests, and ran them: 8
  failed, 5 passed. The failures are the three (a) tests, (b), and the four (f) tests. The five that pass
  are (c), both (d) tests, (e), and the check on the fixture sizes. With the fix, all 13 pass. Two notes:
  - After that run I edited one comment in the test's header. No code changed.
  - The brief's (c) has two halves. The record of exactly 100,000 bytes is run inside the (a) and (b)
    tests. On the base those stop at the 99,967 object first, so the red run does not show the
    100,000-byte record failing on its own. The fixture check does show that its obligation is over
    99,954 too, so it is stuck in the same way.
- **(b) Production path? Yes.** Objects are written by `write_new_object` and removed by `unlink`,
  `commit_chunk_map_superseding`, `commit_overwrite` and `complete_upload`. The drain and GC run only
  through `reconcile_step`, and the marker is made valid by the production cleanup. The store wrapper
  only records batches. The part records of the upload are planted, as in `retirement_routing.rs`.
- **(c) Fixture includes the fault? Yes.** The writer itself commits the over-long object. Its obligation
  is 99,967 bytes, over the 99,954 at which the drain is certain to get stuck, and the test asserts that.
  For (d), the damage is written into a real object of that size.

## Checks

- `engine/xtask.sh ci`: **all checks passed** (exit 0, 3887 tests, no failures), run on
  exactly the files in `patch.diff`.
- My first full run failed two checks, both because the sandbox blocked their downloads: the mermaid
  script for the site check (`cdn.jsdelivr.net`) and the RustSec database (`github.com`). With those two
  hosts allowed, both pass.
- `gitleaks`, the repo's commit hook, run over every changed file: clean.
- `patch.diff` applies to a clean copy of the base and gives exactly the tree that was tested.

## Not covered

- Obligations that an earlier build installed over the ceiling and that are held today stay held. The
  brief puts them out of scope.
- No seeded simulation of the routed removal: `deferred: #660`.
