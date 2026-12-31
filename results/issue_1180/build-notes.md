# Build notes: issue 1180, sound-flat-map-always-removable (iteration 6)

Target: getwyrd/wyrd @ main, base `40298bb`. "Base" line numbers are that commit; "new" ones are the
patched tree. I started from iteration 5's patch (`iteration-v5/`, which the brief points to).

## Result

A flat object whose retirement obligation would not fit can now be deleted, overwritten (unleased and
leased) and replaced by a multipart Complete. Each removal is one commit within the 500-operation budget,
and the old fragments are then reclaimed. The exception is legacy records, item 2 below.

**No large batch is used anywhere**, and the shared committer has no exception, so the sign-off question
about large batches timing out on FoundationDB or TiKV does not arise. The tests ran on in-memory redb
only.

## For you at sign-off

1. **The prior-art row (T4) is yours to tick; no patch can clear it.** It has now sent this bundle back in
   several rounds. The reviewer works on a snapshot with no remote and never sees this file, so it will
   report "not verified" every time. The search it asks for is below.
2. **Decide on legacy records.** A record stored without the `placement` field can be deleted, but not
   overwritten or replaced, at any length. See "Found, not fixed".

## What changed since iteration 5

Wording only: comments, and one operator message. The test file the brief names is byte-identical.

The review named two comments that still gave the old rule, "the obligation mirrors the committed map it
retires". I searched the crates and the living docs for that rule in other words, so the next round does
not find another one. The reported two, and five more:

| Where (new lines) | What it said |
|---|---|
| `crates/core/src/multipart/retire.rs:323-331` | **reported:** `RetireGeneration`'s doc |
| `crates/core/src/multipart/error.rs:340-347` | **reported:** `RetireGenerationBothSources`' doc |
| `crates/core/src/multipart/error.rs:692` | that error's message: "a published map is one or the other". True, but no longer the reason. It now says "a generation is owed by one or the other" |
| `crates/core/src/multipart/retire.rs:751-753` | the sentence after the payload table: a `RetiredMap` "mirrors the two-arm committed map" |
| `crates/core/src/multipart/retire.rs:315`, `:1317-1318` | "the one map that **named** its bytes"; a group may be one the root never named |
| `crates/core/src/metadata/retirement.rs:41-49` | "by its chunk list (flat) or its segment group (segmented)", with no exception |
| `crates/core/tests/multipart_retire_obligation.rs:248`, `:347`, `:429` | three test comments with the same reason |

The conclusion they all draw, exactly one source and never both, is unchanged and still tested
(`a_generation_naming_both_sources_is_rejected`).

## Prior-art search, by path (2026-12-29)

| PRs | Total | Touching a patched path | Checked |
|---|---|---|---|
| closed without merging | 31 | **1** (#647) | this iteration, all 17 paths, through GitHub's public API |
| open | 2 | 0 | this iteration: #1399 and #1400, both dependency bumps, by title |
| merged | 565 | 126 | iteration 5, 15 of the 17 paths; not repeated (API rate limit) |

- **#647** (segmented chunk maps, closed 2026-07-30 as too big) is not an earlier attempt. Of the patched
  files it changes only `crates/core/src/metadata.rs` and `06-runtime-view.md`. Iteration 5 read its diff:
  no line about `RETIRE_VALUE_CEILING`, `generation_obligation` or `retire:bytes:g`.
- **#1179** (`938b4b3`) is the merged change that built the routing this patch changes. Git history for
  `RETIRE_VALUE_CEILING` and `ValueOverCeiling` shows no other attempt at this.
- **The timeline of #1180** has a milestone, labels and one comment. No PR refers to it.

This confirms the brief's conclusion. It covers pull requests, not branches pushed without one. To repeat
the part that matters:

```
gh pr list -R getwyrd/wyrd --state closed --limit 700 --json number,mergedAt,title -q '.[]|select(.mergedAt==null)'
gh pr view <n> -R getwyrd/wyrd --json files -q '.files[].path'
```

## How it works

When the obligation for a flat prior would be over 99,931 bytes, the removing commit writes the prior's
chunk list out as `seg:` records and installs an obligation that names their group. A removed segmented
object already leaves exactly this, so the custodian's drain handles it with no code change: it marks each
record's fragments, deletes the record, and deletes the obligation last. An older custodian drains it too.

The cost is two operations a record, at most twenty records for any root the store can hold
(`the_longest_storable_roots_cost_at_most_twenty_records`).

The group is named by the first 128 bits of a SHA-256 over the whole obligation that did not fit
(`crates/core/src/metadata/retirement.rs:464`, `:495`), not by inode and version alone. Otherwise, after an
inode id is reused, a late drain of the first object could delete the second object's obligation. Test (g)
drives that race.

## Found, not fixed

**1. Legacy records cannot be overwritten, at any length.** The cause is older than this issue and has
nothing to do with length: those paths require the prior as this build encodes it, which adds
`"placement":[]`, so the stored bytes never match (base `crates/core/src/metadata/ops.rs:326`, `:656`, and
`crates/core/src/staged_publication.rs:1064`). The placement backfill has the same condition
(`crates/custodian/src/backfill.rs:268`), so by the adversary's run in iteration 4 it does not repair them
either.

Read literally, "every sound flat object the store can hold can be deleted, overwritten and replaced" is
therefore **not met for those records**. The tests here cover only their delete. It is already held for you
as a deferred finding: open a separate issue, or accept that no such records exist in a deployment.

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
  - (g) fails on the base at its first unlink, before the race. So I ran it once more with the group named
    by inode and version only. It is then the only one of the 15 that fails: "the late drain deleted the
    second object's obligation".
  - `f_a_long_run_of_chunks_of_no_bytes…` fails on the base because of the refusal's wording; the base
    refuses that unlink too.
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
| `crates/core/src/metadata/retirement.rs` | 410-428 | 400-500 | `generation_obligation` replaced by `OwedGeneration`, `owed_generation`, `retired_group` |
| same | 82-89, 154-157, 180-182 | 97-101, 166-169, 192-193 | `ValueOverCeiling` removed; `ChunkList` added for damage only |
| same | 249-290, 313-341 | 260-295, 318-331 | `judge` and `retire` use it |
| same | 508-524 | 580-593 | `install` adds the records, still checked against both budgets |
| same | 20, 30-37, 48-51 | 21-31, 41-49, 60-66 | module comment (**30-37 this iteration**); `deferred: #660` kept and extended |
| `crates/core/src/multipart/complete.rs` | 1909, 1932-1933, 2002-2010 | 1913, 1936, 1950-1952, 2008-2022 | the flip installs the same thing |
| same | 327-328, 718-720, 861-863 | 165, 328-329, 719-722, 863-867 | imports, docs table, `Stop::Unretirable` doc, deferred note |
| `crates/core/src/multipart/error.rs` | 340-346, 691 | 340-347, 692 | **this iteration:** doc and message of `RetireGenerationBothSources` |
| `crates/core/src/multipart/retire.rs` | 673-678 | 680-698 | the "at most half" claim the brief names |
| same | 277-282, 304, 594-597, 726 | 277-283, 306-309, 600-604, 746 | `RetiredMap`, `RetireCursor` and payload docs |
| same | 310, 318-325, 731-733, 1297-1298 | 315, 323-331, 751-753, 1317-1318 | **this iteration:** the reason a generation has one source |
| `crates/core/src/staged_publication.rs` | 571-573, 684-711 | 571-574, 685-727 | `segment_rows` split out of `plan`, so one place writes `seg:` records; no behaviour change |
| `crates/core/src/metadata.rs` | 52, 708 | 52, 708-711 | re-export; comment the brief names |
| `crates/core/src/metadata/inode.rs` | 226 | 227-232 | comment the brief names |
| `crates/core/src/metadata/ops.rs` | 138-139, 500-502 | 138-142, 503-506 | docs |
| `crates/core/src/metadata/segmented.rs` | 116 | 117-121 | docs |
| `crates/custodian/src/retirement.rs` | 151-153 | 151-160 | comment |
| `crates/custodian/src/retirement/marks.rs` | 18, 1105-1108 | 19-22, 1109-1112 | comments only |
| `docs/design/architecture/05-building-block-view.md` | 270, 278 | 270, 278 | what a generation is owed by; what Complete's flip installs |
| `docs/design/architecture/06-runtime-view.md` | 94, 98 | 94, 98 | retirement paragraphs |
| `crates/core/src/metadata/retirement/tests.rs` | 47-132, 221-238 | 48-273, 362-375 | tests that pinned the old refusal replaced |
| `crates/core/tests/multipart_complete.rs` | 4116-4140, 4190-4223 | 4116-4163, 4213-4250 | one more damaged target; each case carries its own check |
| `crates/core/tests/multipart_retire_obligation.rs` | 248-249, 347, 428-432 | 248-249, 347-348, 429-433 | **this iteration:** comments only |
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
- `scripts/mutants-in-diff`: 25 mutants, 13 caught, 12 that do not compile, none missed.
- `patch.diff` is the diff of the worktree the gate ran on, and applies to a clean `40298bb`.
- `cargo fmt --check` and `typos` clean; gitleaks over every changed file, with the hook's flags: no leaks.
  The commit hooks themselves did not run, since I made no commit.
- Not run: the `host-tikv` compile check. It passed in iteration 5's gates, and no code has changed since
  except the text of one message.

No undeclared external dependency was needed.
