# Build notes: issue 1280, `oversized-value-error-and-core-readers`, round 3

Line numbers are on the target branch (getwyrd/wyrd @ main, `478d125`) unless marked *new*, which
means the patched tree. "Refused" means the store answered `ValueCeilingExceeded` for that row.

This round starts from the round-2 patch, applied unchanged, and adds only the five items of the
iteration-2 carry-forward.

## For the human at sign-off

**NEEDS-HUMAN for #1282: two existing tests go red as soon as redb refuses oversized values.** I ran
the whole workspace on a temporary refusing redb (below). No reader broke. These two tests did,
because their fixtures read an oversized value back:

1. `crates/core/src/metadata/placement_move.rs:457`,
   `a_segment_row_over_the_ceiling_is_never_decoded_nor_rewritten`. Its helper `snapshot` (`:35`)
   unwraps a `scan` of the store that holds the oversized row. The production code is right: with the
   `snapshot` lines taken out, the test passes on the refusing redb.
2. `crates/metadata-redb/tests/redb_v4_compat.rs:145`, `current_redb_reads_every_record_redb_v4_wrote`.
   Its dataset has 300,000-byte values (`:58`), and `:154` expects `get` to return them. #1282 has to
   say what a file that already holds such a value should do, then change the sizes or expect the
   refusal.

I left both alone: they are not readers, and the carry-forward lists only the new test file.

**One client-visible effect outside the listed lines.** Bulk DeleteObjects
(`crates/gateway-s3/src/bulk_delete.rs:252`) asks `head_container` first. When the bucket's own record
is refused, that now answers "exists", so the request goes on and each key fails with the store's
error. Before, the whole request would have failed. It deletes nothing either way (`BucketPin` fails
closed).

## What this round changed

| # | Where on the target branch | Change |
|---|---|---|
| 1 | `crates/core/tests/oversized_value_readers.rs` (new file) | `Leg::REFUSES` is gone. `Leg::refuses()` (*new* `:93`) stores an oversized value and asks the store. `rows()` (*new* `:347`) takes a refused scan's admissible rows and proves each refused row still holds exactly the oversized value, with a commit that only requires it. No assertion was removed or loosened. |
| 2 | `crates/core/src/metadata/stored_value.rs` (new file), *new* `:118` | The one public helper: `metadata::refused_rows(&BoxError) -> &[OversizedValue]`, empty for any other error. |
| 2 | `crates/server/src/lib.rs:527`, `:1199`, `:1234`, `:1285`; `multipart.rs:821`; `container_delete.rs:158` | Read through one private function, `row_exists` (*new* `lib.rs:1578`). It answers "there" only if the refusal names the key asked for. |
| 2 | `container_delete.rs:207` | A refused entry under the bucket's prefix keeps the bucket (`NotEmpty`). A refusal of any other row, or any other error, is returned. |
| 2 | `container_delete.rs:296` | A refused fence is not this delete's, so its failed release is not sent again. `:129` is unchanged and still fails closed. |
| 3 | `multipart/abort.rs:547`, `expire.rs:344` | The read after a fence of unknown outcome settles the doubt on a refused session as on a damaged one: `Stop::Record`, nothing in doubt. |
| 3 | `multipart/complete.rs:1420` | A session refused after a `Conflict` is `FenceState::Gone` with `Stop::Record`, not `Unknown`. The arm at `:1475` and this one share a new function, `moved_to_torn`. |
| 3 | `multipart/commit.rs:834` | Refused obligation: `Stop::ObligationKeyTaken`. |
| 3 | `commit.rs:855`, `:975` (`gone_in_doubt`) | Refused slot after the session is gone: `SessionRecordMissing`. |
| 3 | `commit.rs:1026`, `:1287` (`:1051`, `:1313` in the round-2 tree) | Refused slot in `settle` and `settle_compensation`: `Stop::Record`, and the batch stays in doubt. |
| 4 | `crates/server/src/lib.rs:222-227`, `cli/store.rs:86-90`, `m4-first-deployment-blueprint.md` (after `:259`) | They now say that a refused counter is not replaced: the gateway starts, and every new inode id fails until an operator repairs the key. |
| 4 | `docs/design/architecture/06-runtime-view.md:102` | One added passage: what the bucket verbs answer when a record they only look for is refused. `AGENTS.md` ("Docs currency") asks for it. |
| 5 | `oversized_value_readers.rs`, *new* `:1151` | `a_counter_read_that_fails_leaves_a_torn_values_fate_unknown`: a generic error and a refusal naming `inode:1`, for the seed's next attempt, its re-read on giving up, and an allocation's next attempt. |

New two-store cases for item 3, one per read:

| Read | Case |
|---|---|
| `abort.rs:547` | `an_abort_settles_its_doubt_on_an_oversized_session` |
| `expire.rs:344` | `an_expiry_settles_its_doubt_on_an_oversized_session` |
| `complete.rs:1420` | `a_release_that_finds_an_oversized_session_says_its_fence_is_gone` |
| `commit.rs:834` | `a_re_upload_finds_an_oversized_obligation_in_its_way` |
| `commit.rs:855` | `a_lost_part_commit_finds_an_oversized_slot_without_its_session` |
| `commit.rs:975` | `a_batch_in_doubt_finds_an_oversized_slot_without_its_session` (commit and compensation) |
| `commit.rs:1026`, `:1287` | `a_batch_in_doubt_is_kept_in_doubt_by_an_oversized_slot` (commit and compensation) |

The server cases are unit tests in `lib.rs` and `container_delete.rs`, over redb behind a refusing
wrapper. They are in `src/`, so the patch still adds one `*/tests/*.rs` file.

## Item 1: the proof on a redb that refuses

In a scratch copy I changed `crates/metadata-redb/src/lib.rs` so that `get`, `scan` and `scan_page`
answer `ValueCeilingExceeded` for a value over 100,000 bytes. That change is **not** in the patch.

The delivered test file, unchanged, on that redb:

```
test result: ok. 62 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.07s
```

The round-2 test file on the same redb: 35 passed, 11 failed. So that redb does refuse, and the gap was
real.

The whole workspace on that redb: 3,345 tests passed and 5 failed. Two are the tests listed for #1282
above. The other three (`xtask` `advisory_db` ×2, `repo_hygiene_guards` ×1) failed because the scratch
copy is not a git repository ("fatal: not a git repository"); they pass in the real worktree.

## The red, captured by hand

C4-verify's red leg cannot compile (the type is new), as the brief expects. So in a clean export of the
target branch I applied only the `wyrd-traits` change and the constant re-export, then ran the
delivered test file: **34 passed, 28 failed**. All 31 plain-redb legs pass. On the refusing store:

```
a_batch_in_doubt_finds_an_oversized_slot_without_its_session                FAILED
a_batch_in_doubt_is_kept_in_doubt_by_an_oversized_slot                      FAILED
a_counter_read_that_fails_leaves_a_torn_values_fate_unknown                 ok
a_create_mints_again_past_an_oversized_record                               FAILED
a_create_settles_its_doubt_on_an_oversized_record                           FAILED
a_first_part_commit_is_not_proved_by_an_oversized_part_record               FAILED
a_lost_part_commit_finds_an_oversized_slot_without_its_session              FAILED
a_part_commit_is_proved_by_its_slot_past_an_oversized_part_record           FAILED
a_re_upload_finds_an_oversized_obligation_in_its_way                        FAILED
a_release_that_finds_an_oversized_session_says_its_fence_is_gone            FAILED
a_seed_that_loses_to_an_oversized_inode_counter_lets_the_gateway_start      FAILED
a_startup_walk_resumes_past_an_oversized_row_at_a_page_boundary             FAILED
a_value_oversized_only_at_the_confirming_read_restarts_the_read             FAILED
an_abort_finds_an_oversized_obligation_in_its_way                           FAILED
an_abort_settles_its_doubt_on_an_oversized_session                          FAILED
an_allocation_over_an_oversized_inode_counter_writes_nothing                ok
an_expiry_settles_its_doubt_on_an_oversized_session                         FAILED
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
the_allocator_passes_an_id_an_oversized_row_occupies                        FAILED
the_lease_sweep_skips_an_oversized_entry_and_reclaims_the_rest              FAILED
```

Messages for the brief's (a) to (d), then two of this round's:

```
one damaged row never fails the walk: ValueCeilingExceeded { ceiling: 100000, oversized: 1, first: Some(("inode:10", 100001)), admissible: 2, next: None }
the sweep stopped instead of skipping one entry: metadata read met 1 value(s) over the 100000-byte value ceiling and returned none of them (first: pending:2, 100001 bytes)
not a chunk-map fault of the object: metadata read met 1 value(s) over the 100000-byte value ceiling and returned none of them (first: seg:0123456789abcdef0123456789abcdef:7:000000, 100001 bytes)
not a chunk-map fault of the object: metadata read met 1 value(s) over the 100000-byte value ceiling and returned none of them (first: inode:5, 100001 bytes)
a_release_that_finds_…: assertion `left == right` failed   left: Unknown { epoch: 1 }   right: Gone { epoch: 1 }
an_abort_settles_…: expected nothing in doubt, got Err(InDoubt(InDoubt { …, cause: Store(ValueCeilingExceeded { ceiling: 100000, oversized: 1, …
```

Three refusing-store cases are green without the fix, by design. `main` already returns the store's
error there, and the cases stop a later change from doing something worse. Item 5's case is one of
them: it guards two match arms this patch adds, and it goes red when either is always true (below).

With the patch: 62 passed, 0 failed.

## Refuting the test

- **(a) Genuine red? Yes.** The run above, and 24 single reverts or broken guards this round, each
  applied alone in a scratch copy. **All 24 go red**:

  | Reverted or broken | Goes red |
  |---|---|
  | each of the nine multipart reads of item 3, back to a plain `get` (the abort also with a refused value that keeps the held doubt) | its own case on the refusing store, and only that case |
  | *new* `inode_alloc.rs:540` guard always true; `:594` guard always true | the item-5 case, on both stores, each |
  | `row_exists`: a refusal is an error; a refusal of any row counts | 3 server tests; 1 server test |
  | each of the five callers of `row_exists` in `lib.rs` and `multipart.rs` back to a plain `get` | the bucket test, each |
  | `container_delete.rs:158` back to a plain `get` | its own test |
  | `container_delete.rs:207`: refused entry is an error; any refusal keeps the bucket | its own test, each |
  | `container_delete.rs:296`: refused fence taken as ours; any refusal, or any error, taken as not ours | its own test, each |

  `cargo mutants` over this round's non-test changes (the difference from round 2): 55 mutants, 20 that
  do not compile, and **all 35 others caught**. It needs `--cap-lints=true`: without it the repo's
  denied warnings make 43 of the 55 look unviable. I ran it with the new test file and the unit tests,
  which caught 27, then the other 8 with the full `wyrd-core` and `wyrd-server` suites, which caught
  them all. Round 2's two missed mutants were the guards at `:540` and `:594`; both now go red (table).

- **(b) Production path? Yes.** Every core case calls a public `wyrd-core` function. The server tests
  call the `Gateway` verbs, `delete_held`, `is_empty`, `release_then` and `row_exists` themselves. Only
  stores, clocks and D servers are test code.
- **(c) Fixture includes the fault? Yes.** The 100,001-byte value is really stored in redb on both legs,
  and stays there: `rows()` proves it on a store that refuses to return it. In the item-3 cases a rival
  puts it there at the exact read under test. In item 5 the torn value is really held after 1 and after
  8 lost compare-and-sets.

No shipped store raises the error yet, so production behaviour does not change with this patch.

## Audit (brief §5)

Every `get`, `scan` and `scan_page` caller in `crates/core/src` and `crates/server/src` that does
something with an unreadable value other than `?`, and the ones that only stop.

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
| `multipart/commit.rs:1155` `staged_elsewhere` | this part's own summary is still not read; another part's is `Stop::Record`, as before |
| `multipart/commit.rs:1009`, `:1036` `settle`, the `part:` reads | damage judged after the lap's other reads |
| `multipart/abort.rs:606` `lost`, the obligation | `Lost::Taken` |
| `multipart/create.rs:614`, `:668`, `:669` | not this create's record: a collision, mint again |
| **this round:** `multipart/abort.rs:547`, `expire.rs:344`, `complete.rs:1420`, `commit.rs:834`, `:855`, `:975`, `:1026`, `:1287` | see *What this round changed* |
| **this round:** `wyrd-server` `lib.rs:527`, `:1199`, `:1234`, `:1285`; `multipart.rs:821`; `container_delete.rs:158`, `:207`, `:296` | see *What this round changed* |

### Fail closed by human decision

| Reader | Undecodable value | Refused value |
|---|---|---|
| `inode_alloc.rs:210` `allocate` | replaced under a compare-and-set | the store's error; every create fails until an operator repairs the counter |
| `metadata.rs:244`, `:245`, `:260`, `:263` `BucketPin` | works: the bytes are never decoded | the store's error, for that bucket |
| `metadata/ops.rs:88` `rename` | works, same reason | the store's error, for that rename |
| `wyrd-server` `container_delete.rs:129`, the fence epoch | works, same reason | the store's error, for that delete; no fence is taken |

### Stops on both: now reported as a store fault instead of a damaged record

Out of scope by the carry-forward. None breaks #1282: each stops the same work on both.

| Reader | Damaged record | Refused value | Also different |
|---|---|---|---|
| `staged_publication.rs:1131` `read_group` | `SegmentMismatch` or `StrandedRow`, so `Stop::Publication` | `Stop::Store` | |
| `multipart/complete.rs:1253` `read_part_set`, `:1844` `part:` | `Stop::Record` | `Stop::Store` | |
| `complete.rs:1967`, `:1975` target dirent and inode | `Stop::Target` | `Stop::Store` | |
| `complete.rs:947`, `:1008`, `:1018` session | `Stop::Record` | `Stop::Store` | |
| `complete.rs:1717`, `:1731` session, after a publication round | `Stop::Record`, fence `Gone` | the release follows, reads the session again and says `Gone` too | the cause names the store |
| `multipart/commit.rs:935` (`owns`) obligation key | `Stop::ObligationKeyTaken` | `Stop::Store` | in doubt either way |
| `commit.rs:1024`, `:1053`, `:1290` session, in doubt | `Stop::Record` | `Stop::Store` | in doubt either way |
| `commit.rs:1365-1366`, `:1469-1476`, `:1679` | `Stop::Record` | `Stop::Store` | |
| `multipart/stage.rs:1115`, `:1373`, `:1447`, `:1794` session, own slot | `Stop::Record` | `Stop::Store` | |
| `stage.rs:1704`, `:1724`, `:2362` own slot after a batch that did not land | `Stop::SlotLost`; if the session also moved, its refusal | `Stop::Store` | the client gets a store error where it would get e.g. `NoSuchUpload` |
| `stage.rs:2350`, `:2373`, `:2394` own `sidx:` entry | `Stop::ChunkIdTaken` / `EntryLost` | `Stop::Store` | |
| `multipart/abort.rs:496` and `expire.rs:284`, the first session read | `Stop::Record` | `Stop::Store` | nothing is in doubt yet |
| `abort.rs:602`, `:609` `lost`, the session | `Moved(bytes)`, then `Stop::Record` | an error, so `Stop::Store` | an operator Abort with an older fence still in doubt stays in doubt; the custodian's reaper (`crates/custodian/src/reaper.rs:1525`) holds the session instead of counting the fence lost, and its pass goes on |
| `multipart/create.rs:670` `mpuctl` ledger | `CreateError::Ledger` | `CreateError::Store` | |
| `wyrd-server` `container_delete.rs:212`, the `mpu:` scan | an error, unless a live upload of the bucket comes first in key order (`NotEmpty`) | always an error | the bucket is kept and the fence released either way |

### Stops on both through `?`: no change

`read.rs:41`, `:55`; `metadata/ops.rs:170`, `:175` (`unlink`); `metadata/pending.rs:235`, `:274`;
`metadata/resolve.rs:693` (`NamePin::read`). In `wyrd-server`: `lib.rs:1250` (ListBuckets fails on a
damaged record too, by design), `:1297`; `multipart.rs:583` (the restore gate fails closed on both),
`:711`, `:761`, `:836`; `container_delete.rs:130`.

## Alternatives ruled out

- **Make `StoredValue` and its reads public** instead of `refused_rows`. That is five public items
  (`StoredValue`, `RefusedValue`, `value_at`, `rows_under`, `page_under`) for four server sites. The
  helper is one function with a one-expression body.
- **A public `row_exists` in `wyrd-core`.** It serves six of the eight server sites, but not the
  `scan_page` at `container_delete.rs:207` nor the fence at `:296`, so a second public item would be
  needed.
- **Convert the first session read in the abort and the expiry too.** Two lines each, but it is a read
  that stops either way, which the carry-forward puts out of scope.
- **Loosen `rows()` to skip refused rows.** A wrong write to such a row would then go unseen. The
  require-only commit costs about ten lines and keeps every exact comparison.

## Checks run

- `cargo xtask ci` through `engine/xtask.sh`, on the final tree: "all checks passed", exit 0. It includes the formatter,
  clippy, the docs and spelling checks, the workspace tests and the DST tests. An earlier run this
  round failed on two clippy `type_complexity` errors in the new test file; two type aliases fixed it.
- I ran it with `cdn.jsdelivr.net` and `github.com` allowed, because round 1 found it needs them.
- The single-file runs, the reverts and the refusing-redb runs called `cargo test -p <crate>` under
  `timeout`, because the wrapper only runs whole gates. The 24 reverts ran before the two type aliases were
  added to the test file; no production code has changed since.
- `patch.diff` applied to a clean export of `HEAD` gives this tree byte for byte.
- Self-review against the `AGENTS.md` rubric: no silent skip (a refused row is named, counted, or
  blocks); no new clock read; no new global state; no persisted field, port, RPC or flag added;
  `#![forbid(unsafe_code)]` in the new test file; the architecture documents updated with the change.
- I removed this round's scratch directory. `$PDCA_SCRATCH/pdca-builder-1280-red`, which round 2 could
  not remove, is still there: this session did not create it.
