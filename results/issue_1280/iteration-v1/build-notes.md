# Build notes — issue 1280, `oversized-value-error-and-core-readers`

Line numbers are on the target branch (getwyrd/wyrd @ main, `00f4f49`) unless marked *new*, which
means the patched tree.

## What changed and why

The seam gets one typed error, and `wyrd-core` gets one place that turns it back into rows. Every
converted reader then decides per row, as it already did, and never handles the error itself.

| Where | Change |
|---|---|
| `crates/traits/src/lib.rs` after `:324` (new `:326-387`) | `MAX_VALUE_BYTES`, `OversizedValue`, `ValueCeilingExceeded`, beside the peer `ScanCapExceeded` (`:288-324`). `Display` names the first oversized key with `escape_ascii`, and the count. 3 unit tests at the end of the file. |
| `crates/core/src/metadata.rs:510` | `MAX_VALUE_BYTES` is now a re-export of the seam's constant. |
| `crates/core/src/metadata/stored_value.rs` (new file) | `StoredValue` = `Read(bytes)` or `Refused { bytes, ceiling }`. `value_at` / `rows_under` / `page_under` wrap `get` / `scan` / `scan_page` and merge refused keys back into key order. Any other error, and a refusal that does not name what was read, passes through unchanged. 3 unit tests. |
| `crates/core/src/metadata/paging.rs:26-45` | `checked_page` returns merged rows and holds the page contract over the merged key sequence. |
| `crates/core/src/metadata/ops.rs:791-850` | `high_water_marks`: the key raises the mark first, then the row is named as `undecodable-inode-record`. |
| `crates/core/src/write.rs:917-947` | `sweep_expired_leases`: a refused row goes into `skipped`. Nothing else in `write.rs` changes. |
| `crates/core/src/metadata/resolve.rs:244-286` | `read_group_range`: a refused `seg:` row is the `SegmentValueOverCeiling` anomaly already built at `:277`, after the same grammar, group and claim checks, and `retired_or` still decides. |
| `resolve.rs:1155-1169` | `repoint_chunk`: the same fault from the `get`. |
| `resolve.rs:140`, `:624` | Root re-reads by id: `RootRecordUndecodable` (new helper `read_root_record`). |
| `resolve.rs:713`, `:750`, `:914`, `:935` | Named reads: a refused root is `Moved` or a restart if the dirent changed, otherwise the store's error unchanged. A refused value on a confirming read is "not the bytes I read", so the read starts again. |
| `docs/design/architecture/06-runtime-view.md:33` | How the resolver and the named reads answer a refused value. The brief says `:31`; the paragraph is at `:33`. |
| `crates/core/src/metadata/chunk_map.rs:331`, `:368` | Variant docs only. |
| `crates/core/tests/segmented_map_record.rs:551` | This existing test parsed `MAX_VALUE_BYTES` out of the text of `metadata.rs`, which no longer spells the number. It now reads the symbol. What it asserts is unchanged. |

The §2 rule also reaches readers Plan did not list. They are in the audit below, "Converted".

## The red, captured by hand

C4-verify's red leg cannot compile (the type is new), as the brief expects. So I put
every `crates/core/src` file back to `HEAD`, keeping only the `wyrd-traits` change and the constant
re-export in `metadata.rs`, and ran `cargo test -p wyrd-core --test oversized_value_readers`:

```
test a_create_mints_again_past_an_oversized_record::on_a_store_that_refuses_the_value ... FAILED
test a_create_mints_again_past_an_oversized_record::on_plain_redb ... ok
test a_create_settles_its_doubt_on_an_oversized_record::on_a_store_that_refuses_the_value ... FAILED
test a_create_settles_its_doubt_on_an_oversized_record::on_plain_redb ... ok
test an_abort_finds_an_oversized_obligation_in_its_way::on_a_store_that_refuses_the_value ... FAILED
test an_abort_finds_an_oversized_obligation_in_its_way::on_plain_redb ... ok
test an_oversized_bucket_fence_still_stands::on_a_store_that_refuses_the_value ... FAILED
test an_oversized_bucket_fence_still_stands::on_plain_redb ... ok
test an_oversized_inode_sets_the_floor_and_is_named::on_a_store_that_refuses_the_value ... FAILED
test an_oversized_inode_sets_the_floor_and_is_named::on_plain_redb ... ok
test an_oversized_queued_repair_is_still_queued::on_a_store_that_refuses_the_value ... FAILED
test an_oversized_queued_repair_is_still_queued::on_plain_redb ... ok
test an_oversized_root_on_a_re_read_by_id_is_undecodable::on_a_store_that_refuses_the_value ... FAILED
test an_oversized_root_on_a_re_read_by_id_is_undecodable::on_plain_redb ... ok
test an_oversized_root_under_a_name_that_holds_is_reported::on_a_store_that_refuses_the_value ... ok
test an_oversized_root_under_a_name_that_holds_is_reported::on_plain_redb ... ok
test an_oversized_root_under_a_name_that_moved_restarts_the_read::on_a_store_that_refuses_the_value ... FAILED
test an_oversized_root_under_a_name_that_moved_restarts_the_read::on_plain_redb ... ok
test an_oversized_segment_is_over_the_ceiling::on_a_store_that_refuses_the_value ... FAILED
test an_oversized_segment_is_over_the_ceiling::on_plain_redb ... ok
test an_oversized_segment_of_a_retired_generation_restarts_the_resolve::on_a_store_that_refuses_the_value ... FAILED
test an_oversized_segment_of_a_retired_generation_restarts_the_resolve::on_plain_redb ... ok
test an_unlink_under_an_oversized_gate_record_marks_inline::on_a_store_that_refuses_the_value ... FAILED
test an_unlink_under_an_oversized_gate_record_marks_inline::on_plain_redb ... ok
test an_upload_goes_around_oversized_presence_records::on_a_store_that_refuses_the_value ... FAILED
test an_upload_goes_around_oversized_presence_records::on_plain_redb ... ok
test an_upload_stops_on_another_parts_oversized_summary::on_a_store_that_refuses_the_value ... FAILED
test an_upload_stops_on_another_parts_oversized_summary::on_plain_redb ... ok
test a_part_commit_is_proved_by_its_slot_past_an_oversized_part_record::on_a_store_that_refuses_the_value ... FAILED
test a_part_commit_is_proved_by_its_slot_past_an_oversized_part_record::on_plain_redb ... ok
test a_startup_walk_resumes_past_an_oversized_row_at_a_page_boundary::on_a_store_that_refuses_the_value ... FAILED
test a_startup_walk_resumes_past_an_oversized_row_at_a_page_boundary::on_plain_redb ... ok
test a_value_oversized_only_at_the_confirming_read_restarts_the_read::on_a_store_that_refuses_the_value ... FAILED
test a_value_oversized_only_at_the_confirming_read_restarts_the_read::on_plain_redb ... ok
test the_allocator_passes_an_id_an_oversized_row_occupies::on_a_store_that_refuses_the_value ... FAILED
test the_allocator_passes_an_id_an_oversized_row_occupies::on_plain_redb ... ok
test the_lease_sweep_skips_an_oversized_entry_and_reclaims_the_rest::on_a_store_that_refuses_the_value ... FAILED
test the_lease_sweep_skips_an_oversized_entry_and_reclaims_the_rest::on_plain_redb ... ok
test result: FAILED. 20 passed; 18 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.04s
```

18 of 19 wrapper legs fail and all 19 plain-redb legs pass. The messages for (a)-(d), long lines cut:

```
an_oversized_inode_sets_the_floor_and_is_named (crates/core/tests/oversized_value_readers.rs:622:29)
    one damaged row never fails the walk: ValueCeilingExceeded { ceiling: 100000, oversized: [OversizedValue { key: [105, 110, 111, 100, 101, 58, 49, 48], bytes: 100001 }], admissible: [([105, 110, 111, 100, 101, 58, 49], b"{\"size\":4,\"chunk_ …
the_lease_sweep_skips_an_oversized_entry_and_reclaims_the_rest (crates/core/tests/oversized_value_readers.rs:673:13)
    the sweep stopped instead of skipping one entry: metadata read met 1 value(s) over the 100000-byte value ceiling and returned none of them (first: pending:2, 100001 bytes)
an_oversized_segment_is_over_the_ceiling (crates/core/tests/oversized_value_readers.rs:377:23)
    not a chunk-map fault of the object: metadata read met 1 value(s) over the 100000-byte value ceiling and returned none of them (first: seg:0123456789abcdef0123456789abcdef:7:000000, 100001 bytes)
an_oversized_segment_of_a_retired_generation_restarts_the_resolve (crates/core/tests/oversized_value_readers.rs:731:90)
    called `Result::unwrap()` on an `Err` value: ValueCeilingExceeded { ceiling: 100000, oversized: [OversizedValue { key: [115, 101, 103, 58, 48, 49, 50, 51, 52, 53, 54, 55, 56, 57, 97, 98, 99, 100, 101, 102, 48, 49, 50, 51, 52, 53, 54, 55, 56 …
an_oversized_root_on_a_re_read_by_id_is_undecodable (crates/core/tests/oversized_value_readers.rs:377:23)
    not a chunk-map fault of the object: metadata read met 1 value(s) over the 100000-byte value ceiling and returned none of them (first: inode:5, 100001 bytes)
```

The wrapper leg that is green without the fix is
`an_oversized_root_under_a_name_that_holds_is_reported`. That is by design: main already returns the
store's error there. It guards the brief's "never `RootRecordUndecodable`", and it does go red when
that arm is made to answer `RootRecordUndecodable`.

With the patch: 38 passed, 0 failed.

## Refuting the test

- **(a) Genuine red? Yes.** See above. A revert of everything at once only proves the first reader
  each case meets, so I also reverted readers one at a time (sweep, repair queue, both allocator
  reads, both gate records, bucket fence, `lost`, drain scan, slot scan, `psum:` scan and its
  own-part skip, create's three reads, settle's part read, both by-id root re-reads, both named root
  reads, both confirming reads, `repoint_chunk`, the group page, the recovery naming). Each one
  turned at least one test red. Two were *not* caught at first (`NamePin::holds`, create's settling
  read), and one case was green on main for the wrong reason (the unlink gate, whose map was too
  small for the gate to be read). All three now have a case that binds them.
- **(b) Production path? Yes.** Every case calls the public `wyrd-core` function. Only the
  store, the clocks and the D servers are test code.
- **(c) Fixture includes the fault? Yes.** The 100,001-byte value is really stored in redb on both
  legs. The wrapper returns the refusal from the read that met it, with the other rows beside it.
  Rows are seeded and checked on the inner redb, so a refusal cannot hide a wrong write.

No shipped store raises the error yet, so production behaviour does not change with this patch.

## Audit (brief §5)

### Converted: these did not stop on an unreadable value, and now do not stop on a refused one

| Reader | On a refused value |
|---|---|
| `metadata/ops.rs:791` `high_water_marks` | key raises the mark, row named, walk goes on |
| `write.rs:921` `sweep_expired_leases` | listed in `skipped`, the rest reclaimed |
| `metadata/resolve.rs:244` `read_group_range`, `:1155` `repoint_chunk` | `SegmentValueOverCeiling`, or a restart / `Conflict` if the root moved on |
| `metadata/resolve.rs:140` `root_dropped`, `:624` `resolve_current_chunk_map` | `RootRecordUndecodable` |
| `metadata/resolve.rs:713`, `:750`, `:914`, `:935` named reads | restart / `Moved`, or the store's error unchanged |
| `repair.rs:153` `queued_repairs` | queued: the key is the whole obligation |
| `inode_alloc.rs:314`, `:324` `is_free` | the id is taken |
| `metadata/retirement.rs:204`, `:210` `RoutingGate::read` | gate shut, as for a record that does not decode |
| `metadata.rs:246` `BucketPin::read_name`, the fence | the fence stands |
| `multipart/stage.rs:1122` drain scan, `:1314` slot scan | the server is draining; the slot is taken |
| `multipart/commit.rs:1155` `staged_elsewhere` | this part's own summary is still not read; another part's is `Stop::Record`, as before |
| `multipart/commit.rs:1009`, `:1036` `settle`, the `part:` reads | damage judged after the lap's other reads, so a re-upload that landed is still `Committed` |
| `multipart/abort.rs:606` `lost`, the obligation | `Lost::Taken` |
| `multipart/create.rs:614`, `:668`, `:669` | not this create's record: a collision, mint again |

### Stops on both: now reported as a store fault instead of a damaged record

These still stop. Only the cause they report changes, plus the detail in the last column.

| Reader | Damaged record today | Refused value | Also different |
|---|---|---|---|
| `staged_publication.rs:1131` `read_group` | `PublicationError::SegmentMismatch` or `StrandedRow`, so `Stop::Publication` | store error, so `Stop::Store` | |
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
| `multipart/abort.rs:496`, `:547`, `:602`, `:609` session | `Stop::Record` | `Stop::Store` | a fence of unknown outcome stays in doubt, since a refused read settles nothing. `lost` returns `Err` where it returned `Moved(bytes)`: the custodian reaper sees that too (custodian sibling) |
| `multipart/expire.rs:284`, `:344` session | `ExpireStop::Record` | `ExpireStop::Store` | same as abort |
| `multipart/create.rs:670` `mpuctl` ledger | `CreateError::Ledger` | `CreateError::Store` | |

### Stops on both through `?`: no change

`read.rs:41`, `:55`; `metadata/ops.rs:170`, `:175` (`unlink`); `metadata/pending.rs:234`, `:272`;
`metadata/resolve.rs:693` (`NamePin::read`). In `wyrd-server`: `lib.rs:1136`, `:1183`;
`multipart.rs:583` (the restore gate fails closed on both), `:711`, `:761`, `:836`;
`container_delete.rs:130`, `:212`.

### Fits no rule, or outside this child: needs a human decision

- NEEDS-HUMAN — **the inode counter.** `inode_alloc.rs:210` (`allocate`), `:367` (`seed_floor`) and
  `:507` (`settle`) read `meta:next_inode`. Bytes that do not parse are replaced today by a
  compare-and-set that requires those exact bytes. A refused value returns no bytes, so the repair
  cannot be made. As built, the store's error comes out: `Gateway::recover`
  (`crates/server/src/lib.rs`) fails, so **the gateway does not start**, and every allocation
  fails. Options: (1) `seed_floor` names the counter and returns `Ok`, as it does when it loses every
  compare-and-set, so the gateway starts and serves reads while creates fail; (2) an operator repair.
  Decide before the sibling that makes stores refuse. The value is a short decimal, so only outside
  damage gets it there.
- NEEDS-HUMAN — **bucket records and rename.** `metadata.rs:244`, `:245`, `:260`, `:263` (`BucketPin`)
  and `metadata/ops.rs:88` (`rename`) never decode the value: they require its exact bytes in the
  commit. Undecodable bytes work today. A refused value stops every write in that one bucket, or
  that one rename. As built, they return the store's error.
- NEEDS-HUMAN — **`wyrd-server` reads that never decode the value.** The brief's scope is `wyrd-core`,
  and no sibling it names owns these. They work today whatever the bytes are, and will fail once a
  store refuses. Presence only, where §2's answer would be "present": `lib.rs:488` (every object
  read in the bucket), `:1085`, `:1120`, `:1171`; `multipart.rs:821`; `container_delete.rs:158`,
  `:207`. Compared with this delete's own fence: `container_delete.rs:296`. Exact bytes required by a
  commit, like the bucket records above: `container_delete.rs:129`.

## Alternatives ruled out

- **Match the error in each reader.** `high_water_marks`, `sweep_expired_leases`,
  `read_group_range`, `is_free`, `queued_repairs`, `draining`, `reserve` and `staged_elsewhere` would
  each need the downcast and the merge of two lists in key order. That merge is 28 lines
  (`with_refused`), so eight copies against one, and each copy could drop a row or break the page
  contract.
- **Log and skip in `checked_page`.** The brief rules it out: the caller needs the key for the mark.
- **`StoredValue` in `wyrd-traits`.** Only `wyrd-core` uses it now. If the custodian sibling wants the
  same merge it can be made public then, one `pub` and a move.
- **Convert `stage.rs`'s own-row compares too** (`:1704`, `:1724`, `:2350-2394`): six reads and
  `reconcile`'s signature, about 14 lines plus three scripted-race tests. They stop on both, which
  §2 allows, so they are recorded above instead. `settle` was converted because its answer really
  changed: a part that had landed was reported in doubt.

## Checks run

- `cargo xtask ci` through `engine/xtask.sh`, on the final tree: "all checks passed", exit 0.
- It needs `cdn.jsdelivr.net` (pinned mermaid file for the docs check) and `github.com` (RustSec
  database). My first run had neither allowed and failed those two steps, plus two clippy lints in
  the new test, since fixed.
- Self-review against the `AGENTS.md` rubric: docs currency (§6.2 updated); no silent skip (every
  refused row is named, counted or blocks); no new statics in production code;
  `#![forbid(unsafe_code)]` in the new test file.
