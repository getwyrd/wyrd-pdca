# Build notes: issue 1280, `oversized-value-error-and-core-readers`, round 4

Line numbers are on the target branch (getwyrd/wyrd @ main, `478d125`) unless marked *new*, which
means the patched tree. "Refused" means the store answered `ValueCeilingExceeded` for that row.
"Damaged" means bytes that do not decode.

This round is the round-3 patch, applied unchanged, plus the three items of the iteration-3
carry-forward. The difference from round 3 is in three files: `multipart/abort.rs`,
`multipart/commit.rs` and the test file.

## For the human at sign-off

### NEEDS-HUMAN for #1282: five readers that will answer differently

The carry-forward asks for these to be listed, not converted. Round 3's audit filed the first four
under "stops on both", which was wrong: on a damaged value they do not simply stop. I ran the first
four on both test stores in a scratch copy. The fifth is from reading the code.

| # | Reader | Damaged value | Refused value | Seen by |
|---|---|---|---|---|
| 1 | `multipart/commit.rs:1474`, the first session read after a part commit answered `Conflict` | passed over, so the part can still commit | the attempt stops with a store error and keeps its slot | session oversized at that read, repaired right after: `Committed` against `Stopped(Store)` |
| 2 | `multipart/stage.rs:1704`, `:1724`, `:2362`, `:2373`, `:2394`, the attempt's own slot or entry after a staging batch that did not land | the reads go on: the moved session's refusal, or `SlotLost` / `EntryLost` with nothing in doubt | stops with a store error, in doubt if a batch was | slot oversized and session deleted, at `:2362`: `NoSuchUpload` against `InDoubt { may_still_commit: true }` |
| 3 | `multipart/create.rs:670`, the admission ledger | the bucket is judged first | the error comes before the bucket is judged | bucket missing, ledger oversized: `NoSuchBucket` against a store error |
| 4 | `wyrd-server` `container_delete.rs:212`, the `mpu:` scan | the bucket is kept as `NotEmpty` if a live upload in it comes first in key order | always an error | live upload, then an oversized session: `NotEmpty` against a store error |
| 5 | `multipart/abort.rs:602`, `:609`, the public `lost`, as the custodian's reaper calls it (`crates/custodian/src/reaper.rs:1520`) | counted as a fence lost | an error, so the reaper holds the session; its pass goes on | by reading only |

None of them loses data or stops work on other rows. Number 1 is the same kind of read as this
round's item 2, on the `Conflict` path instead of the unknown-outcome path. **Decision:** add them to
#1282 or a follow-up, or accept the difference.

### NEEDS-HUMAN for #1282: two existing tests go red once redb refuses

Unchanged from round 3 and confirmed again. The fixtures read an oversized value back; no reader is
wrong.

1. `crates/core/src/metadata/placement_move.rs:457`, through its helper `snapshot` (`:35`).
2. `crates/metadata-redb/tests/redb_v4_compat.rs:145`, whose dataset has 300,000-byte values (`:58`).

### One client-visible effect, unchanged from round 3

Bulk DeleteObjects (`crates/gateway-s3/src/bulk_delete.rs:252`) goes on when the bucket's own record
is refused, and then each key fails. Before, the whole request failed. Nothing is deleted either way.

## What this round changed

| Item | Where on the target branch | Change |
|---|---|---|
| 1 | `multipart/abort.rs:538` | After a fence answered `Conflict`, a refusal that names the session key becomes `StoredValue::Refused` and the loop goes on. It then settles an earlier fence's doubt and stops with `Stop::Record`. Any other error still ends with `Stop::Store`. `lost` and `Lost` keep their types; `lost`'s doc comment now says what a refused session is. |
| 2 | `multipart/commit.rs:1024` | The first session read of a settling lap uses `read_value`. A refusal is judged as damage (`into_bytes("mpu:")`, then `judge_session`), so the lap goes on to its later reads. |
| 3 | tests only | One case each for the guards at `metadata/resolve.rs:750` and `:914` (*new* `:785`, `:970`) and for the changed-prior check at `commit.rs:1013` (*new* `:1037`). |

New cases in `crates/core/tests/oversized_value_readers.rs`, each on both stores:

| Item | Case |
|---|---|
| 1 | `an_abort_whose_next_fence_loses_to_an_oversized_session_settles_its_doubt` |
| 2 (a) | `a_part_commit_is_proved_past_a_session_oversized_at_the_first_read_of_it` |
| 2 (b) | `a_part_commit_that_landed_late_is_settled_under_an_oversized_session` |
| 3 | `a_root_read_that_fails_is_never_taken_for_a_name_that_moved` (three reads by name, two errors: "the store is down", and a refusal naming another row) |
| 3 | `a_re_upload_in_doubt_names_the_oversized_part_it_would_replace` |

In 2 (b) both stores answer `may_still_commit: false`. The cause is the damaged `mpu:` record on
plain redb and the store's refusal on the other store, because the lap's last session read is one of
the out-of-scope reads. The case accepts either cause and pins the flag.

The scripted test store gained two small abilities: a commit whose batch lands late, after a chosen
read, and a change that lands as a read fails. The two sample errors of round 3's counter case are now
shared helpers. No earlier assertion changed.

## The red, captured by hand

C4-verify's red leg cannot compile, since the type is new, as the brief expects. In a clean export of
the target branch I applied only the `wyrd-traits` change and the constant re-export, then ran the
delivered test file: **40 passed, 32 failed**. All 36 plain-redb legs pass. On the refusing store, all
but four fail:

```
a_batch_in_doubt_finds_an_oversized_slot_without_its_session                    FAILED
a_batch_in_doubt_is_kept_in_doubt_by_an_oversized_slot                          FAILED
a_create_mints_again_past_an_oversized_record                                   FAILED
a_create_settles_its_doubt_on_an_oversized_record                               FAILED
a_first_part_commit_is_not_proved_by_an_oversized_part_record                   FAILED
a_lost_part_commit_finds_an_oversized_slot_without_its_session                  FAILED
a_part_commit_is_proved_by_its_slot_past_an_oversized_part_record               FAILED
a_part_commit_is_proved_past_a_session_oversized_at_the_first_read_of_it        FAILED
a_part_commit_that_landed_late_is_settled_under_an_oversized_session            FAILED
a_re_upload_finds_an_oversized_obligation_in_its_way                            FAILED
a_re_upload_in_doubt_names_the_oversized_part_it_would_replace                  FAILED
a_release_that_finds_an_oversized_session_says_its_fence_is_gone                FAILED
a_seed_that_loses_to_an_oversized_inode_counter_lets_the_gateway_start          FAILED
a_startup_walk_resumes_past_an_oversized_row_at_a_page_boundary                 FAILED
a_value_oversized_only_at_the_confirming_read_restarts_the_read                 FAILED
an_abort_finds_an_oversized_obligation_in_its_way                               FAILED
an_abort_settles_its_doubt_on_an_oversized_session                              FAILED
an_abort_whose_next_fence_loses_to_an_oversized_session_settles_its_doubt       FAILED
an_expiry_settles_its_doubt_on_an_oversized_session                             FAILED
an_oversized_bucket_fence_still_stands                                          FAILED
an_oversized_inode_counter_lets_the_gateway_start                               FAILED
an_oversized_inode_sets_the_floor_and_is_named                                  FAILED
an_oversized_queued_repair_is_still_queued                                      FAILED
an_oversized_root_on_a_re_read_by_id_is_undecodable                             FAILED
an_oversized_root_under_a_name_that_moved_restarts_the_read                     FAILED
an_oversized_segment_is_over_the_ceiling                                        FAILED
an_oversized_segment_of_a_retired_generation_restarts_the_resolve               FAILED
an_unlink_under_an_oversized_gate_record_marks_inline                           FAILED
an_upload_goes_around_oversized_presence_records                                FAILED
an_upload_stops_on_another_parts_oversized_summary                              FAILED
the_allocator_passes_an_id_an_oversized_row_occupies                            FAILED
the_lease_sweep_skips_an_oversized_entry_and_reclaims_the_rest                  FAILED

a_counter_read_that_fails_leaves_a_torn_values_fate_unknown                     ok
a_root_read_that_fails_is_never_taken_for_a_name_that_moved                     ok
an_allocation_over_an_oversized_inode_counter_writes_nothing                    ok
an_oversized_root_under_a_name_that_holds_is_reported                           ok
```

The four green ones are meant to be: `main` already returns the store's error there, and the cases stop
a later change from doing something worse. Each of the first two guards match arms this patch adds, and
goes red when such an arm is always taken.

With the patch: **72 passed, 0 failed**.

## Refuting the test

- **(a) Genuine red? Yes.** The run above, and these changes, each applied alone in a scratch copy:

  | Reverted or broken | Goes red |
  |---|---|
  | `abort.rs` conflict arm: a refusal ends the Abort | the item-1 case, refusing store only: `expected nothing in doubt, got Err(InDoubt(… may_still_commit: true …` |
  | `commit.rs` first session read back to a plain `get` | both item-2 cases, refusing store only |
  | `resolve.rs` *new* `:785` guard always true | the root-read case, both stores: `the store's error is not the record's: ()` |
  | `resolve.rs` *new* `:970` guard always true | the same case, both stores |
  | either guard true for a refusal of **any** row | the same case, both stores, each |
  | `commit.rs` *new* `:1037`, `found.is(prior)` always true | the re-upload case, both stores: `OutcomeUnknown` |
  | `abort.rs` conflict arm: **any** error settles the doubt | `i_a_held_fence_survives_a_failed_read_after_an_unexplained_conflict` in the existing `multipart_abort.rs` |

  `cargo mutants` over this round's production changes finds two mutants, and neither compiles, so it
  adds no evidence. The table is the evidence. Rounds 1 to 3 checked their own readers the same way.
- **(b) Production path? Yes.** The new cases call `abort_session`, `upload_part`,
  `resolve_named_record`, `resolve_named_chunk_map` and `NamePin::prior`. Only stores, clocks and
  D servers are test code.
- **(c) Fixture includes the fault? Yes.** The 100,001-byte value is really stored in redb at the exact
  read under test, and each case checks that everything it scripted happened. In 2 (b) the attempt's
  own batch is what lands late, not a copy of it.

## On a redb that refuses

In a scratch copy, redb itself refuses oversized values in `get`, `scan` and `scan_page`. That change
is not in the patch. The delivered test file, unchanged: **72 passed, 0 failed**. The `wyrd-core`,
`wyrd-server` and `wyrd-metadata-redb` suites: 1,535 passed and 2 failed, the two tests listed for
#1282 above. The `wyrd-custodian` suite: 727 passed, 0 failed.

No shipped store raises the error yet, so production behaviour does not change with this patch.

## Audit (brief §5)

Every `get`, `scan` and `scan_page` caller in `crates/core/src` and `crates/server/src` that does
something with an unreadable value other than `?`, and the ones that only stop. I read every plain read
left in `multipart/` again this round.

### Converted: a refused value takes the branch of a damaged or present one

| Reader | On a refused value |
|---|---|
| `metadata/ops.rs:807` `high_water_marks` | key raises the mark, row named, walk goes on |
| `write.rs:922` `sweep_expired_leases` | listed in `skipped`, the rest reclaimed |
| `metadata/resolve.rs:244` `read_group_range`, `:1155` `repoint_chunk` | `SegmentValueOverCeiling`, or a restart / `Conflict` if the root moved on |
| `metadata/resolve.rs:140` `root_dropped`, `:624` `resolve_current_chunk_map` | `RootRecordUndecodable` |
| `metadata/resolve.rs:713`, `:750`, `:914`, `:935` named reads | restart / `Moved`, or the store's error unchanged |
| `repair.rs:153` `queued_repairs` | queued: the key is the whole obligation |
| `inode_alloc.rs:314`, `:324` `is_free` | the id is taken |
| `inode_alloc.rs:367`, `:507` `seed_floor` | counter named and left in place, gateway starts |
| `metadata/retirement.rs:204`, `:210` `RoutingGate::read` | gate shut, as for a record that does not decode |
| `metadata.rs:246` `BucketPin::read_name`, the fence | the fence stands |
| `multipart/stage.rs:1122` drain scan, `:1314` slot scan | the server is draining; the slot is taken |
| `multipart/commit.rs:1155` `staged_elsewhere` | this part's own summary is still not read; another part's is `Stop::Record` |
| `multipart/commit.rs:1009`, `:1036` `settle`, the `part:` reads | damage judged after the lap's other reads |
| `commit.rs:1026`, `:1287` slot in `settle` and `settle_compensation` | `Stop::Record`, the batch stays in doubt |
| `commit.rs:834` obligation; `:855`, `:975` slot after the session is gone | `ObligationKeyTaken`; `SessionRecordMissing` |
| `multipart/abort.rs:547`, `expire.rs:344` session after an unknown fence | doubt settled, `Stop::Record` |
| `multipart/abort.rs:606` `lost`, the obligation | `Lost::Taken` |
| `multipart/complete.rs:1420` session after a lost release | `FenceState::Gone`, `Stop::Record` |
| `multipart/create.rs:614`, `:668`, `:669` | not this create's record: a collision, mint again |
| `wyrd-server` `lib.rs:527`, `:1199`, `:1234`, `:1285`; `multipart.rs:821`; `container_delete.rs:158`, `:207` | the row is there |
| `wyrd-server` `container_delete.rs:296` | not this delete's fence |
| **this round:** `multipart/abort.rs:538` session after a lost fence | doubt settled, `Stop::Record` |
| **this round:** `multipart/commit.rs:1024` first session read of a settling lap | the lap goes on |

### Fail closed by human decision

| Reader | Undecodable value | Refused value |
|---|---|---|
| `inode_alloc.rs:210` `allocate` | replaced under a compare-and-set | the store's error; every create fails until an operator repairs the counter |
| `metadata.rs:244`, `:245`, `:260`, `:263` `BucketPin` | works: the bytes are never decoded | the store's error, for that bucket |
| `metadata/ops.rs:88` `rename` | works, same reason | the store's error, for that rename |
| `wyrd-server` `container_delete.rs:129`, the fence epoch | works, same reason | the store's error, for that delete; no fence is taken |

### Not converted, and the answer differs

The five readers in *For the human at sign-off*.

### Stops on both: now reported as a store fault instead of a damaged record

Out of scope by the carry-forward. The doubt reported is the same on both; only the cause differs.

| Reader | Damaged record | Refused value |
|---|---|---|
| `staged_publication.rs:1131` `read_group` | `SegmentMismatch` or `StrandedRow`, so `Stop::Publication` | `Stop::Store` |
| `multipart/complete.rs:1253` `read_part_set`, `:1844` `part:` | `Stop::Record` | `Stop::Store` |
| `complete.rs:1967`, `:1975` target dirent and inode | `Stop::Target` | `Stop::Store` |
| `complete.rs:947`, `:1008`, `:1018` session | `Stop::Record` | `Stop::Store` |
| `complete.rs:1717`, `:1731` session, after a publication round | stops at once, fence `Gone` | sends its release, which reads the session again and says `Gone` too (`Released` if it was repaired in between) |
| `multipart/commit.rs:935` (`owns`) obligation key, in doubt | `Stop::ObligationKeyTaken` | `Stop::Store` |
| `commit.rs:1053`, `:1290` session, in doubt | `Stop::Record` | `Stop::Store` |
| `commit.rs:1365-1366`, `:1469`, `:1475-1476`, `:1679` | `Stop::Record` | `Stop::Store` |
| `multipart/stage.rs:1115`, `:1373`, `:1447`, `:1794` session, own slot | `Stop::Record` | `Stop::Store` |
| `stage.rs:2350` own `sidx:` entry | `Stop::ChunkIdTaken` | `Stop::Store` |
| `multipart/abort.rs:496`, `expire.rs:284`, the first session read | `Stop::Record` | `Stop::Store` |

### Stops on both through `?`: no change

`read.rs:41`, `:55`; `metadata/ops.rs:170`, `:175` (`unlink`); `metadata/pending.rs:235`, `:274`;
`metadata/resolve.rs:693` (`NamePin::read`). In `wyrd-server`: `lib.rs:1250` (ListBuckets fails on a
damaged record too, by design), `:1297`; `multipart.rs:583` (the restore gate fails closed on both),
`:711`, `:761`, `:836`; `container_delete.rs:130`.

## Alternatives ruled out

- **Let `Lost::Moved` carry a refused session**, so the reaper gets it too. That changes a public type
  and its match in `crates/custodian/src/reaper.rs`. The carry-forward keeps the type.
- **Convert the five readers listed for #1282.** The first and third look like a line or two each, but
  the carry-forward says to list them.

## Checks run

- `cargo xtask ci` through `engine/xtask.sh`, on the final tree: "all checks passed", exit 0. It
  includes the formatter, clippy, the docs and spelling checks, the workspace tests and the DST tests.
  It had `cdn.jsdelivr.net` and `github.com` allowed, as in earlier rounds.
- The single-file runs, the reverts and the refusing-redb runs called `cargo test -p <crate>` under
  `timeout`, because the wrapper only runs whole gates.
- `patch.diff` applied to a clean export of `HEAD` gives this tree byte for byte.
- Self-review against the `AGENTS.md` rubric: no silent skip; no new clock read; no new global state; no
  persisted field, port, RPC or flag added. The architecture documents changed in earlier rounds; this
  round changes nothing they describe.
- I removed this round's scratch directory. `$PDCA_SCRATCH/pdca-builder-1280-red`, left by an earlier
  round, is still there: this session did not create it.
