# Build notes: issue 1180, sound-flat-map-always-removable (iteration 5)

Target: getwyrd/wyrd @ main, base `40298bb`. "Base" line numbers are that commit; "new" ones are the
patched tree. I started from iteration 4's patch (`iteration-v4/`, which the brief points to) and read it
again in full.

## Result

A flat object whose retirement obligation would not fit can now be deleted, overwritten (unleased and
leased) and replaced by a multipart Complete. Each removal is one commit within the 500-operation budget,
and the old fragments are then reclaimed.

**No large batch is used anywhere**, and the shared committer has no exception, so the sign-off question
about large batches timing out on FoundationDB or TiKV does not arise. The tests ran on in-memory redb
only.

## For you at sign-off

1. **The prior-art row (T4) is yours to tick; no patch can clear it.** The reviewer works on a snapshot
   with no remote and never sees this file, so it will report "not verified" every round. The search it
   asks for is below, with commands you can run.
2. **Decide on legacy records.** A record stored without the `placement` field can be deleted, but not
   overwritten or replaced, at any length. See "Found, not fixed".

## Prior-art search, by path (2026-12-29)

Iteration 4 searched by words. This time I fetched the head of **every** pull request and compared the
files each one changes with the 15 paths this patch touches.

| PRs | Total | Touching a patched path |
|---|---|---|
| merged | 565 | 126 |
| closed without merging | 30 | **1** (#647) |
| open | 2 | 0 |

- **#647** (segmented chunk maps, closed 2026-07-30 as too big) is not an earlier attempt. Of the patched
  files it changes only `crates/core/src/metadata.rs` and `06-runtime-view.md`, and its diff adds no line
  about `RETIRE_VALUE_CEILING`, `generation_obligation` or `retire:bytes:g`.
- **#1179** is the only merged PR that built the routing this patch changes. The others in those files are
  the multipart work it rests on, and the oversized-value guards (#1293, #1313, #1316).
- **The timeline of #1180** has labels, a milestone and one comment. No PR refers to it.

This confirms the brief's conclusion. It covers pull requests, not branches pushed without one. To repeat
the part that matters:

```
git fetch https://github.com/getwyrd/wyrd.git '+refs/pull/*/head:refs/pr/*'
gh pr list -R getwyrd/wyrd --state closed --limit 700 --json number,mergedAt,title -q '.[]|select(.mergedAt==null)'
git diff --name-only $(git merge-base origin/main refs/pr/<n>) refs/pr/<n>
```

## What changed since iteration 4

No production code changed, and the new test file is byte-identical.

1. **A living-doc sentence was too strong** (`docs/design/architecture/06-runtime-view.md:98`). It said the
   length of a flat object's record never keeps the object from being overwritten. The adversary found one
   case: a leased overwrite that itself publishes 484 chunks is refused `OverBudget` once the old list has
   to be written out. The sentence now names that case and says the records cost at most forty operations.
2. **A gap in `wyrd-core`'s own tests.** With the `Unretirable::Obligation` arm deleted from `superseded`
   (`crates/core/src/multipart/complete.rs:2019`), all of `wyrd-core`'s tests still passed; only the
   custodian test noticed. The mutation gate runs only the mutated crate's tests, so it would have reported
   a miss. I added one case to the existing test
   `a_damaged_part_or_target_behind_the_fence_stops_after_one_release`
   (`crates/core/tests/multipart_complete.rs:4170`). The project's mutation script now reports 12 caught,
   12 that do not compile, none missed.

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

**1. Legacy records cannot be overwritten, at any length.** The cause is older than this issue and has
nothing to do with length: those paths require the prior as this build encodes it, which adds
`"placement":[]`, so the stored bytes never match (base `crates/core/src/metadata/ops.rs:326`, `:656`, and
`crates/core/src/staged_publication.rs:1065`). The placement backfill has the same condition
(`crates/custodian/src/backfill.rs:268`), so by the adversary's run in iteration 4 it does not repair them
either.

Read literally, "every sound flat object the store can hold can be deleted, overwritten and replaced" is
therefore **not met for those records**. I tested only the delete for them. It is already held for you as a
deferred finding: open a separate issue, or accept that no such records exist in a deployment.

**2. A part's `{chunks}` obligation can still get stuck under a very wide scheme.** 156 chunks of
RS(20,5) with 20-digit server ids give 99,961 bytes, and 100,007 with the shortest position added. That is
arithmetic from iteration 4, not a run. The server passes a cap of 158 chunks a part whatever the scheme
(`crates/server/src/multipart.rs:661`). The default RS(6,3) is safe: at most about half the ceiling. The
brief's scope is flat generations, so I documented it and did not fix it. It needs its own issue.

## The hold on the base (required quote)

Plan's reading of Complete was right. On the base the flip commits and its obligation is then held. From
this iteration's red run:

> Complete of Written(Obligation(99967), ReedSolomon { k: 6, m: 3 }): pass 1 held
> ["value-past-ceiling: the advanced value is 100023 bytes, past 100000; it was not sent"]

And the unlink on the base (both overwrites are refused in the same words):

> unlink refused to retire inode 7 version 1: its retirement obligation would be 99967 bytes, past the
> 99931-byte ceiling its drain can write a cursor back within; nothing was written, and the object needs
> repair before it can be removed

## Refute your own test

`engine/scripts/run-verify.sh`, on scratch clones: "PASS — red without the fix, green with it (15 test(s)
ran, 9 red without the fix)".

- **(a) Genuine red? Yes.** On the base the three (a) tests, (b), the four (f) tests and (g) fail. The
  fixture check, (c), the three (d) tests and (e) pass, as the brief expects. Limits:
  - A test that covers several objects or removals stops at its first failure, so the later ones in it
    were not seen failing one by one.
  - (g) fails on the base at its first unlink, so that run does not show it catching the race. Two earlier
    runs did, by putting the inode-and-version group name back: mine in iteration 3 and the adversary's in
    iteration 4. I did not repeat it, because the code and the test are the same.
  - The case added to `multipart_complete.rs` guards an answer that is right on the base too, so it is
    not red there. What shows it binds is the mutant above.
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
| `crates/core/src/multipart/retire.rs` | 673-678 | 679-697 | the "at most half" claim the brief names |
| same | 277-282, 304, 594-597, 726 | 277-283, 306-309, 599-603, 745 | `RetiredMap`, `RetireCursor` and payload docs |
| `crates/core/src/metadata/ops.rs` | 138-139, 500-502 | 138-142, 503-506 | docs |
| `crates/core/src/metadata/segmented.rs` | 116 | 117-121 | docs |
| `crates/custodian/src/retirement.rs` | 151-153 | 151-160 | comment |
| `crates/custodian/src/retirement/marks.rs` | 18, 1105-1108 | 19-22, 1109-1112 | comments only |
| `docs/design/architecture/05-building-block-view.md` | 270, 278 | 270, 278 | what a generation is owed by; what Complete's flip installs |
| `docs/design/architecture/06-runtime-view.md` | 94, 98 | 94, 98 | retirement paragraphs; **98 corrected this iteration** |
| `crates/core/src/metadata/retirement/tests.rs` | 47-132, 221-238 | 48-273, 362-375 | tests that pinned the old refusal replaced |
| `crates/core/tests/multipart_complete.rs` | 4116-4140, 4190-4223 | 4116-4163, 4213-4250 | **this iteration:** one more damaged target; each case now carries its own check |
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
- **Measure a part's `{chunks}` list too, in this patch.** Out of the brief's scope, and the obvious fix (a
  cap by scheme in the upload path) changes which parts are accepted.

## Smaller things to know

- A flat map past the ceiling with a whole record's worth of consecutive **zero-byte** chunks is refused as
  damage, because a segment that holds no byte does not decode. No writer makes one. On the base the
  unlink and the overwrites refused such an object too, but a Complete published over it.
- A leased overwrite can still get the `OverBudget` refusal if its own lease checks fill the batch. That
  refusal is sound, has its own words, and is out of scope in the brief.

## Checks, all on the final tree

- `engine/xtask.sh ci`: exit 0, "xtask ci: all checks passed".
- `engine/scripts/run-verify.sh`: PASS, as quoted above.
- `scripts/mutants-in-diff`: 24 mutants, 12 caught, 12 that do not compile, none missed.
- `patch.diff` applied to a clean `40298bb` gives the same git tree (`1431fb93`) as the worktree the gate
  ran on.
- `cargo fmt` run; gitleaks over every changed file, with the hook's flags: no leaks. The commit hooks
  themselves did not run, since I made no commit.
- Not run: the `host-tikv` compile check. It passed in iteration 4, and no production code changed since.

No undeclared external dependency was needed.
