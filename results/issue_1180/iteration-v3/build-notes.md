# Build notes — issue 1180, sound-flat-map-always-removable (iteration 3)

Target: getwyrd/wyrd @ main, base `40298bb`. "Base" line numbers are that commit; "new" ones are the
patched tree.

## Result

A flat object whose retirement obligation would not fit can now be deleted, overwritten (unleased and
leased) and replaced by a multipart Complete. Each removal is one commit within the 500-operation budget,
and the old fragments are then reclaimed.

**No large batch is used anywhere**, and the shared committer has no exception. The sign-off question
about 7,000 marks timing out on FoundationDB or TiKV does not arise from this change. The tests ran
on in-memory redb only.

One thing still needs your decision: see "Found, not fixed".

## How it works

When the obligation for a flat prior would be over 99,931 bytes, the removing commit writes the prior's
chunk list out as `seg:` records and installs an obligation that names their group. A removed segmented
object already leaves exactly this, so the custodian's drain handles it with no code change
(`crates/custodian/src/retirement/marks.rs:1013`): it marks each record's fragments, deletes the record,
and deletes the obligation last. An older custodian drains it too.

The cost is two operations a record, at most twenty records for any root the store can hold
(`the_longest_storable_roots_cost_at_most_twenty_records`). The biggest removal batch measured in round 2
was 30 operations. I did not measure again: the group's name is as long as before, so the sizes are the
same.

## What changed since iteration 2

The design is the same. Round 2's findings, one by one:

1. **A reused inode id could lose an obligation. The finding was right, and I reproduced it.** Round 2
   named the group by inode and version alone. After an inode id is handed out again, two different
   objects then had byte-identical obligations, so a drain still in flight for the first deleted the
   second's. The group is now named by the first 128 bits of a SHA-256 over the whole obligation that did
   not fit: inode, version and every chunk with its placement (`retirement.rs:463`, `:494`). Chunk ids are
   never minted twice, so two objects never share a name. It needs no random source and no new
   dependency (`sha2` is already in `wyrd-core`).
   Test (g) drives the race: the late drain is held at its read and at its commit, while another drain
   finishes, the production allocator hands the id out again, and a second object is written and deleted.
2. **Complete's refusal sorting had no test.** Two cases added, each checking the `Stop` variant, that
   nothing is published, and that the fence is released: a scheme the coder does not support
   (`Stop::Record`) and a long run of zero-byte chunks (`Stop::Unretirable`). The two older damage tests
   now check their `Stop` variant too.
3. **Stale docs.** Corrected `05-building-block-view.md:270`, the `RetiredMap` comment
   (`retire.rs:277`) and the group-name comment, which no longer rests on the allocator.
4. **Prior-art search (T4)** is a confirmation for a human; there is nothing to build.

## Found, not fixed: legacy records cannot be overwritten, at any length

A record stored without the `placement` field (written before placement was recorded) can be deleted but
not overwritten or replaced. The cause is older than this issue and has nothing to do with length: those
paths require the prior as this build encodes it, which adds `"placement":[]`, so the stored bytes never
match (base `crates/core/src/metadata/ops.rs:262`, `:326`, `:656`, and
`crates/core/src/staged_publication.rs:1064`). Round 2 and its reviewer both saw the same answers on the
base with very small records.

Read literally, "every sound flat object the store can hold can be deleted, overwritten and replaced" is
therefore **not met for those records**. I left it alone, tested only the delete for them, and worded the
docs to claim only that *length* never blocks a removal. It is already held for you as a deferred finding:
open a separate issue, or accept that no such records exist in a deployment.

## The hold on the base (required quote)

Plan's reading of Complete was right. On the base the flip commits and its obligation is then held:

> Complete of Written(Obligation(99967), ReedSolomon { k: 6, m: 3 }): pass 1 held
> ["value-past-ceiling: the advanced value is 100023 bytes, past 100000; it was not sent"]

And the unlink on the base (both overwrites are refused in the same words):

> unlink refused to retire inode 7 version 1: its retirement obligation would be 99967 bytes, past the
> 99931-byte ceiling its drain can write a cursor back within; nothing was written, and the object needs
> repair before it can be removed

## Refute your own test

Every test run went through `engine/xtask.sh ci`.

| Tree | Result for the new test file |
|---|---|
| Patched, final | 15 passed; the whole gate exits 0 |
| Production reverted to the base, test kept | 9 failed, 6 passed |
| Patched, but with round 2's group name and without the `Stop::Record` arm | (g) and the scheme test failed, 13 passed |

- **(a) Genuine red? Yes.** On the base the three (a) tests, (b), the four (f) tests and (g) fail. The
  fixture check, (c), the three (d) tests and (e) pass, as the brief expects. Limits:
  - A test that covers several objects or removals stops at its first failure, so the later ones in it
    were not seen failing one by one.
  - (g) fails on the base at its first unlink. The third row above is what shows it catches the race:
    "the late drain deleted the second object's obligation".
  - In that third run I had to ignore the new unit test of the group name, because a failure there stops
    the gate before the integration tests. So that unit test was not seen red.
  - After the red runs I changed only layout and one comment in the test file, then ran the gate again.
- **(b) Production path? Yes.** Objects are written by `write_new_object`, removed by `unlink`,
  `commit_chunk_map_superseding`, `commit_overwrite` and the real Complete, and reclaimed by
  `reconcile_step`. The marker is made valid by running the production cleanup, and the id is reused
  through `inode_alloc::allocate`. The store is the real redb backend behind a wrapper that records
  batches and can delay one call. Planted fixtures are the ones no writer produces: the legacy record, the
  map that names a chunk twice, the damaged records, and the lowered inode counter.
- **(c) Fixture includes the fault? Yes.** `the_objects_here_are_past_the_ceiling_and_would_be_stuck`
  asserts the sizes, and the base run shows that exact object stuck. In (g) the test checks that the late
  batch really was sent, conditioned on the first object's obligation.

## Changes

| File | Base | New | What |
|---|---|---|---|
| `crates/core/src/metadata/retirement.rs` | 410-428 | 399-499 | `generation_obligation` replaced by `OwedGeneration`, `owed_generation`, `retired_group` |
| same | 82-89, 154-157, 180-182 | 96-100, 165-168, 191-192 | `ValueOverCeiling` removed; `ChunkList` added for damage only |
| same | 249-290, 313-341 | 259-294, 317-330 | `judge` and `retire` use it |
| same | 508-524 | 579-592 | `install` adds the records, still checked against both budgets |
| same | 20, 48-51 | 21-31, 59-65 | module comment; `deferred: #660` kept and extended |
| `crates/core/src/multipart/complete.rs` | 1909, 1932-1933, 2002-2010 | 1913, 1936, 1950-1952, 2008-2022 | the flip installs the same thing |
| same | 327-328, 718-720, 861-863 | 165, 328-329, 719-722, 863-867 | imports, docs table, `Stop::Unretirable` doc, deferred note |
| `crates/core/src/staged_publication.rs` | 571-573, 684-711 | 571-574, 685-727 | `segment_rows` split out of `plan`, so one place writes `seg:` records; no behaviour change |
| `crates/core/src/metadata.rs` | 52, 708 | 52, 708-711 | re-export; comment the brief names |
| `crates/core/src/metadata/inode.rs` | 226 | 227-232 | comment the brief names |
| `crates/core/src/multipart/retire.rs` | 676-678, 277-282, 304, 726 | 681-693, 277-283, 306-309, 741 | the "at most half" claim corrected; `RetiredMap` and payload docs |
| `crates/core/src/metadata/ops.rs` | 138-139, 500-502 | 138-142, 503-506 | docs |
| `crates/core/src/metadata/segmented.rs` | 116 | 117-121 | docs |
| `crates/custodian/src/retirement.rs`, `retirement/marks.rs` | 153; 18, 1105-1108 | 153-156; 19-22, 1109-1112 | comments only |
| `docs/design/architecture/05-building-block-view.md` | 270, 278 | 270, 278 | what a generation is owed by; what Complete's flip installs |
| `docs/design/architecture/06-runtime-view.md` | 98 | 98 | retirement paragraph |
| `crates/core/src/metadata/retirement/tests.rs` | 47-132, 221-238 | 48-273, 362-375 | tests that pinned the old refusal replaced |
| `crates/custodian/tests/over_ceiling_flat_retirement.rs` | none | new file | the test the brief names |

## Alternatives ruled out

- **Name the group by its first chunk's id.** Also unique, and needs no hash. But it separates two objects
  by one chunk only, while the digest separates them wherever the full obligation would.
- **A random group name plus a `seggrp:` marker.** Needs a random source in three writers that take none
  today, and leaves a marker the drain never deletes.
- **Leave some chunks out of the obligation and mark them in the same commit** (iteration 1). Two chunks
  of 500 fragments are already 1,000 marks, and the review measured 344 chunks left out for one legacy
  record, so it needs a committer exception.
- **Mark every fragment in one commit.** 7,137 marks for 793 chunks, past the budget by a factor of 14.
- **Refuse such records at publication.** Objects already stored would stay stuck; ruled out at Plan.

## Smaller things to know

- A flat map past the ceiling with a whole record's worth of consecutive **zero-byte** chunks is refused as
  damage, because a segment that holds no byte does not decode. No writer makes one. On the base the
  unlink and the overwrites refused such an object too, but a Complete published over it.
- A leased overwrite can still get the `OverBudget` refusal if its own lease checks fill the batch. The
  records take up to 40 operations of that room. That refusal is sound, has its own words, and is out of
  scope in the brief.
- The obligation for one multipart part's chunks (`{chunks}`) is not measured against the ceiling for very
  wide schemes. I corrected the comment that claimed it was always at most half, and changed nothing else
  there.

## Checks

- `engine/xtask.sh ci` on the final tree: exit 0, "xtask ci: all checks passed".
- `patch.diff` applied to a clean `40298bb` gives the same git tree as the worktree the gate ran on.
- gitleaks over every changed file, with the hook's flags: no leaks. The commit hooks themselves did not
  run, since I made no commit.
- `C4-verify` (`run-verify.sh`) was not run: it needs its own worktree, which I may not write to. The red
  and green runs above cover the same ground.

No undeclared external dependency was needed.
