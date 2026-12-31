# Build notes — issue 1180, sound-flat-map-always-removable (iteration 4)

Target: getwyrd/wyrd @ main, base `40298bb`. "Base" line numbers are that commit; "new" ones are the
patched tree.

## Result

A flat object whose retirement obligation would not fit can now be deleted, overwritten (unleased and
leased) and replaced by a multipart Complete. Each removal is one commit within the 500-operation budget,
and the old fragments are then reclaimed.

**No large batch is used anywhere**, and the shared committer has no exception. The sign-off question
about 7,000 marks timing out on FoundationDB or TiKV does not arise from this change. The tests ran
on in-memory redb only.

Two things need your decision: see "Found, not fixed".

## What changed since iteration 3

Comments and one doc sentence. No line of code and no test changed: the test file is byte-identical to
iteration 3's.

1. **The false comment (`crates/custodian/src/retirement.rs:151`).** The review was right. The comment
   said every obligation this build installs leaves room for the drain's position. One does not: a
   multipart part's `{chunks}` list, which nothing measures (`crates/core/src/multipart/commit.rs:1209`,
   `crates/core/src/multipart/retire.rs:1245`). The comment now names that exception.
2. **The same claim stood in three more places, now corrected too:**
   - `crates/core/src/multipart/retire.rs:682-697`. Iteration 3 wrote "each installer ... is held to it"
     here, and its own third bullet contradicted that.
   - `crates/core/src/multipart/retire.rs:599-603`, the `RetireCursor` doc (older than this issue).
   - `docs/design/architecture/06-runtime-view.md:94`: "one written by this build always fits" (also older).
3. **Prior-art search (T4).** I ran it against the public GitHub API on 2026-12-29:
   - `RETIRE_VALUE_CEILING` in PRs: #1179 and #1066, both merged.
   - `1180` in PRs: none.
   - `retirement obligation` in PRs: 20 results, all merged.
   - Closed, unmerged PRs matching `retirement`: only #647, segmented chunk maps. It was closed on
     2026-07-30 because it "needs to be made smaller" (a typo in the original corrected), and its file list has no retirement
     module. It is not an earlier attempt at this defect.
   - Open PRs: #1399 and #1400, both dependency bumps.

   This agrees with the brief. It is a search by words and by open PR, not a review of every closed PR's
   files.

## How it works

When the obligation for a flat prior would be over 99,931 bytes, the removing commit writes the prior's
chunk list out as `seg:` records and installs an obligation that names their group. A removed segmented
object already leaves exactly this, so the custodian's drain handles it with no code change: it marks each
record's fragments, deletes the record, and deletes the obligation last. An older custodian drains it too.

The cost is two operations a record, at most twenty records for any root the store can hold
(`the_longest_storable_roots_cost_at_most_twenty_records`).

The group is named by the first 128 bits of a SHA-256 over the whole obligation that did not fit
(`crates/core/src/metadata/retirement.rs:463`, `:494`), not by inode and version alone. Otherwise, after an
inode id is reused, a late drain of the first object could delete the second object's obligation. Test (g)
drives that race.

## Found, not fixed

**1. Legacy records cannot be overwritten, at any length.** A record stored without the `placement` field
can be deleted but not overwritten or replaced. The cause is older than this issue and has nothing to do
with length: those paths require the prior as this build encodes it, which adds `"placement":[]`, so the
stored bytes never match (base `crates/core/src/metadata/ops.rs:326`, `:656`, and
`crates/core/src/staged_publication.rs:1064`).

Read literally, "every sound flat object the store can hold can be deleted, overwritten and replaced" is
therefore **not met for those records**. I tested only the delete for them. It is already held for you as a
deferred finding: open a separate issue, or accept that no such records exist in a deployment.

**2. A part's `{chunks}` obligation can still get stuck under a very wide scheme.** 156 chunks of
RS(20,5) with 20-digit server ids give 99,961 bytes, and 100,007 with the shortest position added. That is
arithmetic, not a run. The server passes a cap of 158 chunks a part whatever the scheme
(`crates/server/src/multipart.rs:661`), and the check that would lower it (`knob_clamps_hold`) is called
only by tests. The default RS(6,3) is safe: at most about half the ceiling. The brief's scope is flat
generations, so I documented it and did not fix it. It needs its own issue; none exists that I know of, so
the comments name none.

## The hold on the base (required quote)

Plan's reading of Complete was right. On the base the flip commits and its obligation is then held:

> Complete of Written(Obligation(99967), ReedSolomon { k: 6, m: 3 }): pass 1 held
> ["value-past-ceiling: the advanced value is 100023 bytes, past 100000; it was not sent"]

And the unlink on the base (both overwrites are refused in the same words):

> unlink refused to retire inode 7 version 1: its retirement obligation would be 99967 bytes, past the
> 99931-byte ceiling its drain can write a cursor back within; nothing was written, and the object needs
> repair before it can be removed

## Refute your own test

Both runs are from this iteration, through `engine/xtask.sh ci`.

| Tree | Result for the new test file |
|---|---|
| Patched, final | 15 passed; the whole gate exits 0 |
| `crates/core` and `crates/custodian/src` reverted, test kept | 9 failed, 6 passed |

- **(a) Genuine red? Yes.** On the base the three (a) tests, (b), the four (f) tests and (g) fail. The
  fixture check, (c), the three (d) tests and (e) pass, as the brief expects. Limits:
  - A test that covers several objects or removals stops at its first failure, so the later ones in it
    were not seen failing one by one.
  - (g) fails on the base at its first unlink, so that run does not show it catching the race. Iteration 3
    showed that by putting the old group name back: "the late drain deleted the second object's
    obligation". I did not repeat it, because the code and the test are the same.
- **(b) Production path? Yes.** Objects are written by `write_new_object`, removed by `unlink`,
  `commit_chunk_map_superseding`, `commit_overwrite` and the real Complete, and reclaimed by
  `reconcile_step`. The marker is made valid by running the production cleanup, and the id is reused
  through `inode_alloc::allocate`. The store is the real redb backend behind a wrapper that records
  batches and can delay one call. Planted fixtures are the ones no writer produces: the legacy record, the
  map that names a chunk twice, the damaged records, and the lowered inode counter.
- **(c) Fixture includes the fault? Yes.** `the_objects_here_are_past_the_ceiling_and_would_be_stuck`
  asserts the sizes, and the base run shows that exact object stuck.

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
| `crates/core/src/multipart/retire.rs` | 673-678 | 679-697 | the "at most half" claim the brief names; **the exception (this iteration)** |
| same | 594-597 | 599-603 | `RetireCursor` doc: **the exception (this iteration)** |
| same | 277-282, 304, 726 | 277-283, 306-309, 745 | `RetiredMap` and payload docs |
| `crates/core/src/metadata/ops.rs` | 138-139, 500-502 | 138-142, 503-506 | docs |
| `crates/core/src/metadata/segmented.rs` | 116 | 117-121 | docs |
| `crates/custodian/src/retirement.rs` | 151-153 | 151-160 | comment: **the finding of this iteration** |
| `crates/custodian/src/retirement/marks.rs` | 18, 1105-1108 | 19-22, 1109-1112 | comments only |
| `docs/design/architecture/05-building-block-view.md` | 270, 278 | 270, 278 | what a generation is owed by; what Complete's flip installs |
| `docs/design/architecture/06-runtime-view.md` | 98 | 98 | retirement paragraph |
| same | 94 | 94 | **the exception (this iteration)** |
| `crates/core/src/metadata/retirement/tests.rs` | 47-132, 221-238 | 48-273, 362-375 | tests that pinned the old refusal replaced |
| `crates/custodian/tests/over_ceiling_flat_retirement.rs` | none | new file | the test the brief names |

## Alternatives ruled out

- **Measure the `{chunks}` list too, in this patch.** It would make the old comment true. But the brief
  limits the scope to flat generations, and the obvious fix (a cap by scheme in the upload path) changes
  which parts are accepted.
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

## Checks

- `engine/xtask.sh ci` on the final tree: exit 0, "xtask ci: all checks passed".
- `patch.diff` applied to a clean `40298bb` gives the same git tree (`8785538d`) as the worktree the gate
  ran on.
- gitleaks over every changed file, with the hook's flags: no leaks. The commit hooks themselves did not
  run, since I made no commit.
- `C4-verify` (`run-verify.sh`) was not run: it needs its own worktree, which I may not write to. The red
  and green runs above cover the same ground.

No undeclared external dependency was needed.
