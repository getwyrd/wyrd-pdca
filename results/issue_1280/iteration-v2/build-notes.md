# Build notes — issue 1280, `oversized-value-error-and-core-readers`, round 2

Line numbers are on the target branch (getwyrd/wyrd @ main, `478d125`) unless marked *new*, which
means the patched tree.

This round starts from the round-1 patch, as the carry-forward asks: the `stored_value.rs` adapter
and the converted readers are kept as they were. It applied to the moved base unchanged.

## What this round changed

| # | Carry-forward item | Change |
|---|---|---|
| 1 | Inode counter | `crates/core/src/inode_alloc.rs`. `seed_floor` (`:367`, and `witness.settle` at `:382`): the store's refusal of `meta:next_inode` is named on `wyrd.metadata.recovery.audit`, warned of as `next-inode-seed-gave-up`, left as it is, and answered `Ok(())` (new `leave_refused`, `attribute_refused`). `allocate` (`:210`, and `settle` at `:255`): returns the store's `ValueCeilingExceeded` and writes nothing over the counter. |
| 1 | Doc comments | `:14`, `:43`, `:193-195`, `:343`, `:348-356`, and a new module section, *A counter the store refuses*. They now say an allocation survives bytes that do not *parse*, and fails on a value the store refuses. |
| 2 | Bucket records, `rename` | No change, as decided. |
| 3 | 900 `orphan:` keys | The case now compares the exact key/value set, spelled `orphan:<dserver>:<chunk>:<index>` = `T0`. I moved the placement to D servers 10-18: with 0-8 the server equals the fragment index, so a mark that swapped the two would have matched. The absence checks stay. |
| 4 | Second part read in `settle`, `crates/core/src/multipart/commit.rs:1036` (*new* `:1061`) | New case `a_first_part_commit_is_not_proved_by_an_oversized_part_record`. |
| 5 | `Debug` of `ValueCeilingExceeded` | Written by hand in `crates/traits/src/lib.rs`: ceiling, count of oversized values and the first of them, count of admissible rows, cursor. A unit test checks that a sentinel value does not appear in `{:?}`, `{:#?}` or `{}`. |

Three details of item 1 a reader may ask about:

- **A new `outcome`, `left-in-place-refused-by-the-store`.** The existing `left-in-place` means "the
  next allocation repairs it". Here nothing repairs it but an operator, so the two must read
  differently. The `action` is the existing `unreadable-next-inode-counter`, so an alert on it fires.
- **A torn value the writer lost a compare-and-set over, and then finds refused, is reported
  `superseded-by-a-concurrent-writer`.** The store returned those bytes once, so a refused value is
  not them. Before, it would have said `outcome-unknown`.
- **`allocate` emits no audit event for the refusal.** Its error already names the key and the length,
  and an event per failed PUT would be many obligations for one row.

## Everything else in the patch (round 1, unchanged)

| Where | Change |
|---|---|
| `crates/traits/src/lib.rs` after `:324` | `MAX_VALUE_BYTES`, `OversizedValue`, `ValueCeilingExceeded`, beside the peer `ScanCapExceeded` (`:288-324`). |
| `crates/core/src/metadata.rs:510` | `MAX_VALUE_BYTES` re-exports the seam's constant. |
| `crates/core/src/metadata/stored_value.rs` (new) | `value_at` / `rows_under` / `page_under` merge refused keys back into key order. Any other error passes through. |
| `metadata/paging.rs:26-45` | `checked_page` holds the page contract over the merged keys. |
| `metadata/ops.rs:807` `high_water_marks`; `write.rs:918` `sweep_expired_leases` | Key raises the mark, row named; refused row goes into `skipped`. |
| `metadata/resolve.rs:244`, `:1155`, `:140`, `:624`, `:713`, `:750`, `:914`, `:935` | Segment, root and named reads (brief §3). |
| `docs/design/architecture/06-runtime-view.md:33` | How the resolver and named reads answer a refused value. The brief says `:31`; the paragraph is at `:33`. |
| `crates/core/tests/segmented_map_record.rs:551` | Read `MAX_VALUE_BYTES` out of the text of `metadata.rs`; now reads the symbol. |

## The red, captured by hand

C4-verify's red leg cannot compile (the type is new), as the brief expects. So I put every
`crates/core/src` file back to `HEAD`, kept only the `wyrd-traits` change and the constant
re-export, and ran the test file: **25 passed, 21 failed**. All 23 plain-redb legs pass. On the
refusing store:

```
a_create_mints_again_past_an_oversized_record                               FAILED
a_create_settles_its_doubt_on_an_oversized_record                           FAILED
a_first_part_commit_is_not_proved_by_an_oversized_part_record               FAILED
an_abort_finds_an_oversized_obligation_in_its_way                           FAILED
an_allocation_over_an_oversized_inode_counter_writes_nothing                ok
an_oversized_bucket_fence_still_stands                                      FAILED
an_oversized_inode_counter_lets_the_gateway_start                           FAILED
an_oversized_inode_sets_the_floor_and_is_named                              FAILED
an_oversized_queued_repair_is_still_queued                                  FAILED
an_oversized_root_on_a_re_read_by_id_is_undecodable                         FAILED
an_oversized_root_under_a_name_that_holds_is_reported                       ok
an_oversized_root_under_a_name_that_moved_restarts_the_read                 FAILED
an_oversized_segment_is_over_the_ceiling                                    FAILED
an_oversized_segment_of_a_retired_generation_restarts_the_resolve           FAILED
an_unlink_under_an_oversized_gate_record_marks_inline                       FAILED
an_upload_goes_around_oversized_presence_records                            FAILED
an_upload_stops_on_another_parts_oversized_summary                          FAILED
a_part_commit_is_proved_by_its_slot_past_an_oversized_part_record           FAILED
a_seed_that_loses_to_an_oversized_inode_counter_lets_the_gateway_start      FAILED
a_startup_walk_resumes_past_an_oversized_row_at_a_page_boundary             FAILED
a_value_oversized_only_at_the_confirming_read_restarts_the_read             FAILED
the_allocator_passes_an_id_an_oversized_row_occupies                        FAILED
the_lease_sweep_skips_an_oversized_entry_and_reclaims_the_rest              FAILED
```

Messages for (a)-(d) and the counter:

```
one damaged row never fails the walk: ValueCeilingExceeded { ceiling: 100000, oversized: 1, first: Some(("inode:10", 100001)), admissible: 2, next: None }
the sweep stopped instead of skipping one entry: metadata read met 1 value(s) over the 100000-byte value ceiling and returned none of them (first: pending:2, 100001 bytes)
not a chunk-map fault of the object: metadata read met 1 value(s) over the 100000-byte value ceiling and returned none of them (first: seg:0123456789abcdef0123456789abcdef:7:000000, 100001 bytes)
not a chunk-map fault of the object: metadata read met 1 value(s) over the 100000-byte value ceiling and returned none of them (first: inode:5, 100001 bytes)
one damaged row never stops the gateway from starting: ValueCeilingExceeded { ceiling: 100000, oversized: 1, first: Some(("meta:next_inode", 100001)), admissible: 0, next: None }
```

Two refusing-store cases are green without the fix, by design: `main` already returns the store's
error there, and they stop a later change from doing something worse. Each goes red when its rule is
broken (the allocator one below; the named-root one was shown in round 1).

With the patch: 46 passed, 0 failed.

## Refuting the test

- **(a) Genuine red? Yes.** The run above, and each new handler reverted on its own:

  | Reverted or broken | Goes red |
  |---|---|
  | second part read in `settle` back to a plain `get` | the new first-upload case, and only it |
  | first part read in `settle` | that case and the re-upload one |
  | `seed_floor`'s loop read escapes | both seed cases |
  | `seed_floor`'s give-up re-read escapes | the seed that loses every compare-and-set |
  | a refused read says nothing of a held torn value (loop read; re-read) | the same case, each |
  | refused counter not attributed | both seed cases |
  | `allocate` writes the counter with no compare-and-set (then succeeds; then reports the refusal) | the allocation case, each |
  | `leave_refused` answers `Ok` to any error | the unit test in `inode_alloc.rs` |
  | inline mark keyed by the fragment index, or stamped 1 ms late | the unlink case, both stores (each still writes 900 keys, so the old count would have passed) |
  | `Debug` derived again | the sentinel test |

- **(b) Production path? Yes.** Every case calls the public `wyrd-core` function. Only the store,
  the clocks and the D servers are test code.
- **(c) Fixture includes the fault? Yes.** The 100,001-byte value is really stored in redb on both
  legs, and rows are seeded and checked on the inner redb, so a refusal cannot hide a wrong write.
  The counter cases compare the whole store, not only the counter.

No shipped store raises the error yet, so production behaviour does not change with this patch.

## Audit (brief §5)

I listed the store reads in `crates/core/src` and `crates/server/src` again on the new base. No reader
was added since round 1; only line numbers moved.

### Converted: these did not stop on an unreadable value, and now do not stop on a refused one

| Reader | On a refused value |
|---|---|
| `metadata/ops.rs:807` `high_water_marks` | key raises the mark, row named, walk goes on |
| `write.rs:922` `sweep_expired_leases` | listed in `skipped`, the rest reclaimed |
| `metadata/resolve.rs:244` `read_group_range`, `:1155` `repoint_chunk` | `SegmentValueOverCeiling`, or a restart / `Conflict` if the root moved on |
| `metadata/resolve.rs:140` `root_dropped`, `:624` `resolve_current_chunk_map` | `RootRecordUndecodable` |
| `metadata/resolve.rs:713`, `:750`, `:914`, `:935` named reads | restart / `Moved`, or the store's error unchanged |
| `repair.rs:153` `queued_repairs` | queued: the key is the whole obligation |
| `inode_alloc.rs:314`, `:324` `is_free` | the id is taken |
| **`inode_alloc.rs:367`, `:507` `seed_floor`** (this round) | counter named and left in place, gateway starts |
| `metadata/retirement.rs:204`, `:210` `RoutingGate::read` | gate shut, as for a record that does not decode |
| `metadata.rs:246` `BucketPin::read_name`, the fence | the fence stands |
| `multipart/stage.rs:1122` drain scan, `:1314` slot scan | the server is draining; the slot is taken |
| `multipart/commit.rs:1155` `staged_elsewhere` | this part's own summary is still not read; another part's is `Stop::Record`, as before |
| `multipart/commit.rs:1009`, `:1036` `settle`, the `part:` reads | damage judged after the lap's other reads |
| `multipart/abort.rs:606` `lost`, the obligation | `Lost::Taken` |
| `multipart/create.rs:614`, `:668`, `:669` | not this create's record: a collision, mint again |

### Fail closed by human decision (sign-off of round 1)

| Reader | Undecodable value | Refused value |
|---|---|---|
| `inode_alloc.rs:210` `allocate` | replaced under a compare-and-set | the store's error; every create fails until an operator repairs the counter |
| `metadata.rs:244`, `:245`, `:260`, `:263` `BucketPin` | works: the bytes are never decoded | the store's error, for that bucket |
| `metadata/ops.rs:88` `rename` | works, same reason | the store's error, for that rename |

### Stops on both: now reported as a store fault instead of a damaged record

Left as they are: the carry-forward sends these to a follow-up issue that must land before #1282.

| Reader | Damaged record today | Refused value | Also different |
|---|---|---|---|
| `staged_publication.rs:1131` `read_group` | `SegmentMismatch` or `StrandedRow`, so `Stop::Publication` | `Stop::Store` | |
| `multipart/complete.rs:1253` `read_part_set` | `Stop::Record` | `Stop::Store` | |
| `complete.rs:1844` `part:` | `Stop::Record` | `Stop::Store` | |
| `complete.rs:1967`, `:1975` target dirent and inode | `Stop::Target` | `Stop::Store` | |
| `complete.rs:947`, `:1008`, `:1018`, `:1420`, `:1717`, `:1731` session | `Stop::Record` | `Stop::Store` | after its fence landed, `FenceState` is `Unknown` where a damaged record gives `Gone` |
| `multipart/commit.rs:834`, `:935` (`owns`) obligation key | `Stop::ObligationKeyTaken` | `Stop::Store` | |
| `commit.rs:855`, `:935` (`gone_in_doubt`) slot after the session is gone | `SessionRecordMissing` | `Stop::Store` | |
| `commit.rs:1024`, `:1026`, `:1053`, `:1287`, `:1290`, `:1365-1366`, `:1469-1476`, `:1679` | `Stop::Record` | `Stop::Store` | a batch in doubt stays in doubt either way |
| `multipart/stage.rs:1115`, `:1373`, `:1447`, `:1794` session, own slot | `Stop::Record` | `Stop::Store` | |
| `stage.rs:1704`, `:1724`, `:2362` own slot after a batch that did not land | `Stop::SlotLost`; if the session also moved, its refusal | `Stop::Store` | the client gets a store error where it would get e.g. `NoSuchUpload` |
| `stage.rs:2350`, `:2373`, `:2394` own `sidx:` entry | `Stop::ChunkIdTaken` / `EntryLost` | `Stop::Store` | |
| `multipart/abort.rs:496`, `:547`, `:602`, `:609` session | `Stop::Record` | `Stop::Store` | a fence of unknown outcome stays in doubt; `lost` returns `Err` where it returned `Moved(bytes)`, which the custodian reaper sees too |
| `multipart/expire.rs:284`, `:344` session | `ExpireStop::Record` | `ExpireStop::Store` | same as abort |
| `multipart/create.rs:670` `mpuctl` ledger | `CreateError::Ledger` | `CreateError::Store` | |

### Stops on both through `?`: no change

`read.rs:41`, `:55`; `metadata/ops.rs:170`, `:175` (`unlink`); `metadata/pending.rs:235`, `:274`;
`metadata/resolve.rs:693` (`NamePin::read`). In `wyrd-server`: `lib.rs:1250`, `:1297`;
`multipart.rs:583` (the restore gate fails closed on both), `:711`, `:761`, `:836`;
`container_delete.rs:130`, `:212`.

### `wyrd-server` reads that never decode the value: for the same follow-up issue

They work today whatever the bytes are, and will fail once a store refuses. Out of scope this round.
Presence only: `lib.rs:527` (every object read in the bucket), `:1199`, `:1234`, `:1285`;
`multipart.rs:821`; `container_delete.rs:158`, `:207`. Compared with this delete's own fence:
`container_delete.rs:296`. Exact bytes required by a commit: `container_delete.rs:129`.

## Noticed, not changed

Both are in files this patch does not touch, and both become relevant only when a store refuses:

- `crates/server/src/cli/store.rs:86-90` says an unreadable counter "is replaced". For a refused one
  it is left in place.
- `docs/design/architecture/m4-first-deployment-blueprint.md:238-245` describes the counter's
  self-repair for an "absent, lowered or unparsable" one. That is still true. An operator will also
  want to read that a refused one lets the gateway start with creates failing; it belongs with the
  sibling that makes stores refuse.

## Alternatives ruled out

- **Repair the counter with a write that has no compare-and-set.** Ruled out by the human decision,
  and the allocation case goes red on it.
- **Reuse the `left-in-place` outcome.** Saves one constant (3 lines), but tells the operator that the
  next allocation repairs the counter, which is false here.
- **Match the error in each reader** instead of the adapter: the merge of two lists in key order is
  28 lines (`with_refused`), needed by eight readers.
- **`StoredValue` in `wyrd-traits`.** Only `wyrd-core` uses it. If the custodian sibling wants it, one
  `pub` and a move.

## Checks run

- `cargo xtask ci` through `engine/xtask.sh`, on the final tree: "all checks passed", exit 0. It
  includes the formatter, clippy, the docs and spelling checks, the workspace tests and the DST tests.
- I ran it with `cdn.jsdelivr.net` and `github.com` allowed, because round 1 found it needs them. I
  did not test without them.
- Left behind: my scratch directory `$PDCA_SCRATCH/pdca-builder-1280-red` (build caches and logs). The
  session's permission rules refused the command to remove it.
- The single-file red and green runs and the reverts above used `timeout … cargo test -p <crate>`
  directly, because the wrapper only runs whole gates. The last one (the 1 ms stamp) ran in a scratch
  copy of the tree.
- `patch.diff` was applied to a clean export of `HEAD` and gives this tree byte for byte.
- Self-review against the `AGENTS.md` rubric: no silent skip (every refused row is named, counted or
  blocks); no new clock read; no new global state in production code; no persisted field, port, RPC
  or flag added; `#![forbid(unsafe_code)]` in the new test file.
