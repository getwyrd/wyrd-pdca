# Build notes — issue 1180, sound-flat-map-always-removable (iteration 2)

Target: getwyrd/wyrd @ main, base `40298bb`. "base" line numbers are that commit; "new" ones are the
patched tree.

## Result

A flat object whose retirement obligation would not fit can now be deleted, overwritten (unleased and
leased) and replaced by a multipart Complete. Every one of these is one commit within the 500-operation
budget, and the old fragments are reclaimed.

**No large batch is used anywhere**, and there is no exception in the shared committer. The biggest batch
the new test measures is 30 operations. So the sign-off question "may the removal time out on
FoundationDB or TiKV because of about 7,000 marks" no longer arises from this change. The tests ran on
in-memory redb only.

One thing needs your decision: see "Found, not fixed" below.

## What the change does

When the obligation for a flat prior would be over 99,931 bytes, the removing commit writes the prior's
chunk list out as `seg:` records and installs a segmented obligation that names them. This is the state a
removed segmented object already leaves. The custodian's drain walks it today with no code change
(`crates/custodian/src/retirement/marks.rs:1013`): it marks each record's fragments, deletes the record,
and deletes the obligation last. An older custodian drains it too, so a rolling upgrade is safe.

The group's name is the generation itself: inode and version in 16 hex digits each, at epoch 0.

- Two removals cannot share it. The obligation key in the same commit names the same pair, under
  `require_absent`, and is deleted only after the group's last record. An inode id is reissued only once
  no such obligation is left (`docs/design/architecture/m4-first-deployment-blueprint.md:241`).
- No upload can use it. A session opens at epoch 0 and writes segments only behind a fence, at epoch 1 or
  later.

So it needs no random nonce and no `seggrp:` marker.

Cost: two operations a record. For a root of exactly 100,000 bytes the unit test pins 20 records for the
shortest legacy references, 12 for legacy RS(6,3), 8 for RS(6,3) and 3 for RS(255,255).

Measured sizes in the integration test:

| Object | Removal | Operations | Bytes | `seg:` records |
|---|---|---|---|---|
| 793 chunks, obligation 99,967 | unlink / unleased / leased / Complete | 20 / 18 / 19 / 24 | 200,985 to 202,135 | 6 |
| record of 100,000 bytes | the same four | 20 / 18 / 19 / 24 | 201,031 to 202,181 | 6 |
| obligation of exactly 99,931 | the same four | 8 / 6 / 7 / 12 | 200,047 to 201,197 | 0 |
| RS(250,250) | the same four | 14 / 12 / 13 / 18 | 200,583 to 201,733 | 3 |
| a chunk named twice | the same four | 20 / 18 / 19 / 24 | 200,985 to 202,135 | 6 |
| legacy, no `placement` | unlink | 30 | 225,455 | 11 |

## The carry-forward findings

1. **Repeated chunk references made Complete fail with `DuplicateMutation`.** Gone at the cause: no mark
   rides in the flip. `f_an_object_that_names_a_chunk_twice_is_removed` runs all four removals on such an
   object.
2. **"Two chunks at most" was false for legacy records.** That claim and the code behind it are gone. The
   bound is now twenty records. `the_longest_storable_roots_cost_at_most_twenty_records` measures records
   as **stored**, exactly 100,000 bytes long, legacy spelling included. The end-to-end regression is
   `f_a_record_without_placements_as_long_as_the_store_holds_is_deleted_within_the_budget`.
3. **A route within 500 operations exists.** This is it. The committer exception is not in this patch;
   its budget code is unchanged.

## Found, not fixed: legacy records cannot be overwritten, at any length

A record stored without the `placement` field (written before placement was recorded) can be deleted but
not overwritten or replaced. The cause is older than this issue and has nothing to do with length: those
paths require the prior as this build encodes it, which adds `"placement":[]`, so the stored bytes never
match (base `crates/core/src/metadata/ops.rs:262`, `:326`, `:656`, and
`crates/core/src/staged_publication.rs:1064`).

I checked it with a throwaway probe on a **one-chunk** legacy record. The answers were the same on the base
and with the fix: unleased overwrite `Conflict`, leased overwrite `Conflict`, Complete `OperationAborted`,
unlink fine.

Read literally, the success criterion ("every sound flat object the store can hold can be deleted,
overwritten and replaced") is therefore **not met for those records**. The brief's scope is the obligation
that would not fit, so I left it alone, tested only the delete for the legacy object, and worded the docs
to claim only that *length* never blocks a removal. Decision for sign-off: open a separate issue, or
accept that no such records exist in a deployment.

## The hold on the base (required quote)

Plan's reading of Complete was right. On the base the flip commits and its obligation is then held:

> Complete of Written(Obligation(99967), ReedSolomon { k: 6, m: 3 }): pass 1 held
> ["value-past-ceiling: the advanced value is 100023 bytes, past 100000; it was not sent"]

And the unlink on the base:

> unlink refused to retire inode 7 version 1: its retirement obligation would be 99967 bytes, past the
> 99931-byte ceiling its drain can write a cursor back within; nothing was written, and the object needs
> repair before it can be removed

Both overwrites are refused there in the same words.

## Refute your own test

- **(a) Genuine red? Yes.** I reverted the production diff, kept the tests and re-ran: the three (a) tests,
  (b) and the three (f) tests failed. The fixture check, (c), both (d) tests and (e) passed, as the brief
  expects. Limit: a test that covers several objects or removals stops at its first failure, so the
  100,000-byte record and the later removals in (f) were not seen failing one by one. After that run I
  changed only formatting and one header sentence in the test file.
- **(b) Production path? Yes.** Objects are written by `write_new_object`, removed by `unlink`,
  `commit_chunk_map_superseding`, `commit_overwrite` and the real Complete, and reclaimed by
  `reconcile_step`. The orphan-identity marker is made valid by running the production cleanup. The store
  is the real redb backend behind a wrapper that records batches. Two fixtures are planted because no
  current writer can produce them: the legacy record and the map that names a chunk twice.
- **(c) Fixture includes the fault? Yes.** `the_objects_here_are_past_the_ceiling_and_would_be_stuck`
  asserts the sizes: record at most 100,000 bytes, obligation over 99,954. The base run above shows that
  exact object stuck.

## Changes

| File | Base | New | What |
|---|---|---|---|
| `crates/core/src/metadata/retirement.rs` | 410-429 | 398-485 | `generation_obligation` replaced by `OwedGeneration`, `owed_generation`, `retired_group` |
| same | 82-89, 154-157, 180-182 | 95-99, 164-167, 190-191 | `ValueOverCeiling` removed; `ChunkList` added for damage only |
| same | 249-290, 313-341 | 258-293, 316-329 | `judge` and `retire` use it |
| same | 508-524 | 564-577 | `install` adds the records, still checked against both budgets |
| same | 20, 48-51 | 21-31, 59-64 | module comment; `deferred: #660` kept and extended |
| `crates/core/src/multipart/complete.rs` | 1909, 1932-1933, 2002-2012 | 1913, 1936, 1950-1952, 2008-2023 | the flip installs the same thing |
| same | 327-328, 718-720, 861-863 | 165, 328-329, 719-722, 863-867 | imports, docs table, `Stop::Unretirable` doc, deferred note |
| `crates/core/src/staged_publication.rs` | 571-573, 684-711 | 571-574, 685-727 | `segment_rows` split out of `plan` so there is one place that writes `seg:` records; no behaviour change |
| `crates/core/src/metadata.rs` | 52, 708 | 52, 708-711 | re-export; comment the brief names |
| `crates/core/src/metadata/inode.rs` | 226 | 227-232 | comment the brief names |
| `crates/core/src/multipart/retire.rs` | 676-678, 304, 726 | 680-692, 305-308, 740 | the "at most half" claim corrected; `RetiredMap` and payload docs |
| `crates/core/src/metadata/ops.rs` | 138-139, 500-502 | 138-142, 503-506 | docs |
| `crates/core/src/metadata/segmented.rs` | 116 | 117-121 | docs |
| `crates/custodian/src/retirement.rs`, `retirement/marks.rs` | 153; 18, 1105-1108 | 153-156; 19-22, 1109-1112 | comments only |
| `docs/design/architecture/06-runtime-view.md` | 98 | 98 | retirement paragraph |
| `docs/design/architecture/05-building-block-view.md` | 278 | 278 | what Complete's flip installs |
| `crates/core/src/metadata/retirement/tests.rs` | 47-130, 221-238 | 48-265, 338-351 | tests that pinned the old refusal replaced |
| `crates/custodian/tests/over_ceiling_flat_retirement.rs` | none | new file | the test the brief names |

## Alternatives ruled out

- **Leave some chunks out of the obligation and mark them in the same commit** (iteration 1). Two chunks
  of 500 fragments are already 1,000 marks, and the review measured 344 chunks left out for one legacy
  record, so it needs a committer exception.
- **Mark every fragment in one commit.** 7,137 marks for 793 chunks, past the budget by a factor of 14.
- **A random group name plus a `seggrp:` marker.** Needs a random source in writers that take none today,
  and leaves a marker the drain never deletes.
- **Refuse such records at publication.** Objects already stored would stay stuck; ruled out at Plan.

## Smaller things to know

- A flat map past the ceiling with a whole record's worth of consecutive **zero-byte** chunks is refused as
  damage, because a segment that holds no byte does not decode. No writer makes one.
- A leased overwrite can still get the `OverBudget` refusal if its own lease checks fill the batch. The
  records take up to 40 operations of that room. That refusal is sound, has its own words, and is out of
  scope in the brief.
- The obligation for one multipart part's chunks (`{chunks}`) is not measured against the ceiling for
  very wide schemes. I corrected the comment that claimed it was always at most half, and changed nothing
  else there.

## Checks

- `engine/xtask.sh ci` (the project gate, `cargo xtask ci`) on the final tree: exit 0, "all checks
  passed", the new test included.
- New integration test: 12 passed. Core `retirement` unit tests: 16 passed.
- `cargo fmt --all --check` clean. gitleaks 8.30.1, with the hook's flags, over the patch and every changed
  file: no leaks. The commit hooks themselves did not run, since I made no commit.
- `patch.diff` applied to a clean `40298bb` gives the same git tree as the worktree the gate ran on.

No undeclared external dependency was needed.
