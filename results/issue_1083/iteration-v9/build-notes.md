# Build notes — issue 1083, iteration 9 (`orphan-identity-cleanup-gate`)

Target: `getwyrd/wyrd @ main`, base `be363db`. All `path:line` cites are in the patched worktree
unless they say "base".

## 0. Result

- `patch.diff`: 27 files, 11,621 insertions, 106 deletions. It is iteration 8's patch (25 files)
  plus this re-plan's changes: `retirement.rs` and `reaper.rs` are new to the patch, and five
  files changed (`orphan_identity.rs`, `orphan_identity/tests.rs`, `reconciliation.rs`,
  `tests/orphan_identity_cleanup.rs`, `06-runtime-view.md`). The other 20 files are byte-identical
  to iteration 8's (checked by applying `iteration-v8/patch.diff` to a clean base and comparing).
- The named test, `crates/custodian/tests/orphan_identity_cleanup.rs`: 74 tests. On the base with
  only this file added, it compiles and **72 fail** (the two that pass pin behaviour that must not
  change, and each goes red under its own mutation — section 9). With the patch all 74 pass.
- Inline unit tests, `crates/custodian/src/orphan_identity/tests.rs`: 46.
- `cargo xtask ci` through `./engine/xtask.sh ci` on the worktree: green, all checks passed
  (section 11).
- **One finding needs the human** (section 1). The brief asked Do to check a residual, not assume
  it. The check found a writer.

## 1. NEEDS-HUMAN — Production reach (d): one in-tree writer does leave a mark under an `Open` upload's `part:` record

This is not an external dependency, so it does not use that marker. It is the §6 item the brief
asks for at `brief.md:611-620`: "If Do finds such a writer, that is a §6 item for the human, not
a silent residual."

**What the brief assumed.** While a session is `Open`, a lost adoption leaves its repair queued
(`staged.rs:630-632`), and the retry either consumes the old pre-mark or repoints the part away.
So a mark under an `Open` upload's part record "takes a restored or pre-0016 mark".

**What the code does.** A staged in-place rebuild leaves one, with no restore and no old mark:

1. The move pre-marks every destination before it writes
   (`crates/custodian/src/reconstruction/staged.rs:509-531`). The mark is structured, with event
   `replace:<chunk-hex>:<stamp>`. For an in-place rebuild the destination is the part's own
   position.
2. The fragment write lands.
3. The adoption does not commit. Three ways: (a) the store fails that commit; (b) the custodian
   stops between the write and the commit; (c) the D server could not certify a write that did
   land, so the move aborts as `write-unverified` (`staged.rs:574-583`). `deferred: #825`
   (`staged.rs:533-540`) leaves every aborted move's pre-marks standing. The leg below drives
   (a) only; (b) and (c) are read from the code, not run.
4. The repair stays queued for that pass only. The next pass gathers the chunk, finds every
   fragment present, and `Gathered::settle` answers `Assessment::Drain`
   (`crates/custodian/src/reconstruction.rs:996-998`; staged side `staged.rs:288-296`). The repair
   obligation is deleted as a duplicate finding. The retry never reaches an adoption, so nothing
   consumes the pre-mark.
5. The pre-mark now sits under the `Open` upload's `part:` record. The cleanup's staged class
   blocks on it every lap. No marker is written, so GC reclaims no marked fragment anywhere in
   the store.

**What ends it.** The upload ending. A Complete that names the part publishes it; the records
drain then retires the record and the mark is dropped under the committed map. An Abort, a reaper
expiry, or a Complete that leaves the part unnamed makes the record its teardown's namer (the new
J3d rule) and the mark is dropped at once. With the reaper running, the wait is bounded by the
upload's life. **Under a reaper refusal the reaper ends no upload**, so the wait lasts until the
client ends it, an operator aborts it, or the profile is fixed. That is the case the brief
wanted ruled out. The operator's exit is `wyrd mpu abort`: for an `Open` upload it makes the
client Abort's commit and reads no budget profile (`crates/core/src/multipart/abort.rs:15`,
`:375`; `crates/server/src/cli/mpu.rs` has no profile check). I did not run the CLI under a
refusal; the leg ends the upload with `abort_session`, the same commit.

**Evidence.** `j3a_a_lost_in_place_rebuilds_pre_mark_blocks_while_its_upload_is_open`
(`crates/custodian/tests/orphan_identity_cleanup.rs:2686`). It uses the production `stage_part`
and `commit_part`, removes one fragment from a server that is still up, queues the repair with
`enqueue_repair`, and fails the adoption commit once through the store wrapper. It then asserts:
the fragment was written and the pre-mark stands with event `replace:<chunk>:`; on each of three
refused steps the repair obligation is gone, the step blocks naming the part record, no drop, no
marker, and GC keeps every fragment; the session record is unchanged. After a production
`abort_session` the next refused step drops the mark and writes the marker. The leg is green, so
it pins the behaviour as it is: a reviewer who reads the test file sees the case even though they
do not see these notes.

**What I did about it.** I kept the block. It is the safe side: it never reclaims early. I did
not widen the rule to cover it, because that is a design call with a race to weigh, and the brief
names the rule's reach exactly. The docs in the patch state the case as found
(`docs/design/architecture/06-runtime-view.md:94`, last five sentences of the new paragraph;
`orphan_identity.rs:106-111`) instead of saying "a restored or pre-0016 mark only".

**Options for the human.**

- (A) Accept it as a residual. The cost is: marked reclamation stops store-wide while one such
  upload stays open under a refused profile, until its client or an operator ends it. The block
  is named on the audit seam every lap (`staged-named`, with the part record's key), so an
  operator can find the upload to abort.
- (B) A follow-up that drops a repair's own `replace:<chunk>:…` pre-mark when the `Open` upload's
  part record names that same position through a trusted placement, under the record's exact
  bytes. First reading says this is sound for the in-place case: the written fragment is at a
  position the record still names, and a late adoption requires the pre-mark's bytes, so it
  loses. I have not proved it and it needs Plan's race analysis. "Leave" instead of "drop" would
  be wrong: a certified lap would then trust a mark older than a later unreference.
- (C) Fix the writer in #825: settle a move's pre-marks when the repair drains at full
  redundancy.

**The other half of the residual holds.** I found no writer that leaves a mark on a position
only an `sidx:` entry names. Writers of `orphan:` keys surveyed, all under `crates/`:
`core/src/metadata/ops.rs:177`, `:292`, `:496` (the inline unlink, overwrite and supersede
marks); `custodian/src/restore.rs:799` (the post-restore pass);
`custodian/src/reconstruction/staged.rs:520`, `:617` (a staged move's pre-mark and vacated
mark); `custodian/src/premark.rs:473`, `:541`, `:549` (a committed move's, which rebalance and
committed reconstruction share); `custodian/src/retirement/marks.rs:445` (the marking drain);
`custodian/src/retirement/sessions.rs:511` (the owned walk). None writes a mark at a chunk
position that only an owned entry names, other than the session leg's own walk, which then
deletes the entry. A staged move reads `part:` records only, so it pre-marks no `sidx:`-only
position.

## 2. What this iteration changed, and where

### Dispatch (the records drain runs on a refused fleet step)

- `crates/custodian/src/reconciliation.rs:197-218`. The retirement block now reads: if `reap()`
  answered true, the whole leg as on the base; otherwise `retirement::drain_records_alone`. The
  step still answers `Blocked` for the refusal (`reap`, `:314-333`, unchanged logic).
- `reconciliation.rs:219-243`. The cleanup runs after it whatever either answered (iteration 8's,
  kept). `reconstruction_first(repaired, [retired, cleaned])` orders the errors.
- `reconciliation.rs:244-262`. The no-fleet arm is unchanged in behaviour: reaper, then the
  record-only leg only if the reaper ran. Refused, it runs nothing and writes nothing. The
  comment now says so.
- `reconciliation.rs:122-138` and `:300-313`. Doc comments for `reconcile_step` and `reap`.
- `crates/custodian/src/retirement.rs:60-86` (module doc), `:243-252` (`RECORDS_CURSOR_KEY`),
  `:739-776` (`drain_records_alone`, `enum Walk`, `Walk::range`), `:780-861` (`walk_ledger` takes
  a `Walk`), `:863-893` (`visit`), `:1297-1311` (`emit_unusable_cursor` names which position
  record held the bad value).
- `crates/custodian/src/reaper.rs:20-29`, `:37-38`, `:465-467`, `:594`. Doc comments only: what a
  refusal stops and what it does not.

**A reaper fault is not a refusal.** If `reap()` returns an error, the retirement block ends with
that error and no records drain runs, as on the base (`reconciliation.rs:209-210`). The cleanup
still runs. I kept this because the brief changes the refusal path only. Running the drain after
a store fault in the reaper would be about six more lines and a behaviour nobody asked for.

### Precedence (an ended upload's part record is its teardown's namer)

- `crates/custodian/src/orphan_identity.rs:812-827`. `StagedNamer` gained `owed_by:
  Option<(key, bytes)>`: the `retire:bytes:` obligation that owes this record, as read.
- `:1594-1608`. The obligation reading sets `owed_by` on a `part:` namer when `owes()` says the
  payload owes it (`:1771-1786`: own upload, `{parts}` holding its number or `all`). An owned
  `sidx:` entry is never reclassified.
- `:927-954`. `Evidence::staged_class` (namers with no `owed_by`), `teardown_whole` (owed, but
  the placement is not trusted), `teardown_guard` (owed and trusted: the drop's guard is the part
  record's bytes and the obligation's bytes).
- `:1027-1082`. `verdict`: a `reclaiming` mark still blocks on any staged record
  (`staged_any`, `:1048`); the staged block uses `staged_class` (`:1067`); an untrusted owed
  record blocks as a whole-chunk namer (`:1042`, `:1070`); a trusted one allows the drop
  (`:1077`).
- `:869-887`. `Evidence::retained` counts the kept obligation, so the P2 bound stays honest.
- `:85-111`. Module doc for the rule and for the `Open` case in section 1.

The obligation reading reads `retire:bytes:` only, so a published part's record (owed by a
`retire:records:` obligation) is never reclassified. J6 and J6a are unchanged.

### Clock

Unchanged from iteration 8: `let certified_at = now_millis.max(clock.now_millis());`
(`orphan_identity.rs:733`), read after the last class reading. J5a step 7 now pins it.

### Docs

`docs/design/architecture/06-runtime-view.md`, §6.7 item 2 only:

- `:92`. Three sentences changed in iteration 8's paragraph: where the cleanup runs; that the
  marker waits on a record "fresh or stale" on a position a staged record names; and where the
  certification instant is read from.
- `:94`. One new paragraph: how long a staged record holds the marker, by whose it is.
- `:98`. Main's refusal sentences corrected in place. They no longer say the obligation walk does
  not run; they say which obligations are left alone, that records-only ones still drain on a
  pass with a fleet, and that the one-shot and the no-fleet loop write nothing.

Nowhere does the text say a refusal "pauses multipart retirement and nothing else".
`05-building-block-view` does not list the custodian's position records, so the new record is
documented in §6.7 and in `retirement.rs` only.

## 3. The bounds

- **Window.** `W` is GC's `ORPHAN_WINDOW`, 65,536 (`crates/custodian/src/gc.rs:135`). Not smaller.
- **Passes per clean lap.** At most `⌈L / (W − a)⌉ + 1`, for a ledger of `L` marks and `a < W`
  marks added ahead of the position per pass. The `+ 1` is the pass that finds the end when the
  last window was exactly full. A ledger smaller than one window takes at most two passes.
  Nothing in it is the namespace's size (`orphan_identity.rs:153-156`).
- **Reads per pass.** Three keyed reads (fence, marker, lap record) and one clock reading; at
  most `W` ledger entries; every staged record, `inode:` record and `retire:bytes:` obligation
  once; each segmented root's `seg:` range plus the resolver's one re-read of that root; each
  segmented generation obligation's `seg:` range; and one keyed read per drop that lost its
  commit. Linear in the reference records plus `W` (`orphan_identity.rs:157-162`). Once the
  marker is valid a pass reads the fence record and the marker and nothing else.
- **Names per diagnostic.** `NAMED_PER_PASS = 16` records named on the audit seam per pass
  (`orphan_identity.rs:247`). Every record is counted, named or not; the pass says how many it
  left unnamed.
- **Steps to the marker in the D legs** (the brief asks for a stated number). D4: the first
  refused step retires the upload's `part:`/`psum:` records and its lap writes the marker; both
  objects' fragments go in the second full pass. D4b: the step in which the session ends drops
  the pre-mark and writes the marker; the plain object's fragments go in the second full pass.
  Each leg asserts these.
- **Staged namers kept per position.** `STAGED_NAMERS = 2` (`orphan_identity.rs:228`), plus the
  key of the next one, which always blocks.

## 4. The records-only walk

**Mechanism.** `walk_ledger` takes a `Walk`. `Walk::Whole` is the base walk: prefix `retire:`,
position `custodian:retire-cursor`. `Walk::RecordsAlone` reads the prefix `retire:records:` only
and keeps its own position, `custodian:retire-records-cursor`. Same budgets: 64 visits, 16 steps,
pages of 16. It carries no clock and no fleet, so a marking step cannot be planned from it; a
`retire:bytes:` key cannot appear in its range, and if one did `visit` passes it by before a step
is spent (`retirement.rs:889-893`). It never answers `Satisfied` (`:851`).

**Why its position cannot starve either walk.**

- Each position is moved only by its own walk. A refused step never writes
  `custodian:retire-cursor`, so the whole walk's lap is what it is with no refusal ever. An
  admitted step never writes `custodian:retire-records-cursor`.
- The records walk resumes after the last obligation it visited, so a run of obligations it
  cannot step (held, or more than 16) delays the rest by at most one lap.
- Its lap is over the records obligations alone. `retire:bytes:` sorts before `retire:records:`,
  so however many marking obligations a long refusal lets pile up, the records walk reads none
  of them.
- Both walks drain a records obligation by the same step under `require(retire:… == prior)`, so
  when both reach one obligation, one commit wins and the other re-reads. A stale position costs
  at most a lap.

Pinned by `d4_the_refused_records_drain_keeps_its_own_position_and_steps_no_marking_obligation`
(`tests/orphan_identity_cleanup.rs:2035`): 41 records obligations, the first 20 held, beside 20
marking obligations. `⌈41/16⌉ = 3` refused steps drain all but the held ones; the first step's
position is the sixteenth key; `custodian:retire-cursor` is never written by a refused step; no
mark is written; released, 2 more steps finish; an admitted step then starts the whole walk at
the head and leaves the records position alone.

**Alternatives, with their cost.**

- *Shared `LEDGER_CURSOR_KEY`, passing marking obligations by* (the brief's example). Smaller
  diff: about 10 lines in `visit` and a flag, against 162 changed lines in `retirement.rs` for the
  chosen design (about 60 of them doc). The cost is behaviour, and it is measurable:
  - with `N` marking obligations ahead in key order, a refused step spends its 64 visits passing
    them by, so the first records obligation is reached only after `⌈N/64⌉` refused steps. A long
    refusal grows `N`;
  - a refused step moves the whole walk's position past obligations it did not drain. On
    alternating refused and admitted steps the same marking obligations can be passed by every
    lap.
  Mutation `walk-shared-cursor` goes red on the bounds leg above.
- *No position, start at the head every pass.* About 15 lines fewer. Sixteen held obligations at
  the head spend all 16 steps every pass, and the seventeenth is never reached. Mutation
  `walk-no-position` goes red on the same leg.

**Not observable at the step:** "never answers `Satisfied`". A refused step is `Blocked` whatever
the walk answers, so no leg can see it. It is one `matches!` at `retirement.rs:851`.

## 5. New records

| Key | Written by | Deleted by | Read by |
|---|---|---|---|
| `custodian:orphan-identity-marker` | the cleanup, by the pass whose lap certifies, under `require` on the fence record, the lap record and the marker as read | never; replaced by a later certification | the cleanup and GC's gate, by keyed `get` |
| `custodian:orphan-identity-lap` | the cleanup: at a lap's start, and by each pass that ends inside the ledger, each under `require` on the bytes read | the cleanup, at a lap's end | the cleanup, by keyed `get`; removed by a restore's new generation |
| `custodian:retire-records-cursor` (new this iteration) | `drain_records_alone` only, a blind put, and only when the position moved; empty at the end of a lap | never | `drain_records_alone`, by keyed `get` |

All three are under `custodian:`. No ledger walk (`retire:`, `orphan:`) and no reference scan
(`mpu:`, `sidx:`, `part:`, `inode:`, `seg:`, `pending:`) reads that prefix. The only prefix scans
under `custodian:` are `custodian:owned-walk:` and `custodian:owned-scan:`
(`retirement/sessions.rs:204`, `:208`), which none of the three keys starts with. Each value is a
position or a claim checked against the fence generation, never evidence on its own: a records
cursor outside `retire:records:` or over-long is named on the audit seam and read as the head
(`retirement.rs:783-793`).

## 6. K3 and P3

- **K3** is an inline unit test (`orphan_identity/tests.rs:637`). It drives the production pass
  function `run` with a window of 16 and a page cap of 8, over a ledger of 40 stale marks, at 12
  and 48 objects, with an unlink and an overwrite adding 6 marks before every pass. It asserts at
  most `⌈40 / (16 − 6)⌉ + 1 = 5` passes, at least 3, and the same count at both sizes. The window
  is lowered because a lap of several 65,536-mark windows is not a fixture a unit test can build;
  the pass function is the same at any window. The production window is GC's own constant, which
  GC's own test pins.
- **P3** is an integration leg (`tests/orphan_identity_cleanup.rs:4938`), counted in a real step.
  The store wrapper tells the cleanup's reads from the other legs': the cleanup is the step's
  last leg and its first read after the fence record is the marker's. It counts every key handed
  out and every keyed miss.
- The brief's one mutation for both ("each window re-reading the classes") is covered by two:
  a class read twice in a pass → P3 red; each window read from the head → K3 red.

## 7. Legs changed because the refusing reaper holds less

A refusing reaper (`Rig::hold_drain`) now holds the session leg and the marking drain only. These
legs needed a published part's `part:`/`psum:` records left in place, so they now also hold the
records drain by its own commit fault (`Rig::hold_records`, `:994`; the store refuses a records
step's commit, which the drain reports as `commit-failed`, as
`h_a_refused_commit_holds_its_obligation_only` does):

- `j3b_j3c_a_published_part_blocks_until_its_records_drain` (`:2465`, hold at `:2476`);
- `j6a_another_uploads_part_of_the_owed_number_blocks` (`:3675`, hold at `:3688`);
- `p3_one_reading_per_class_per_pass` (`:4938`, hold at `:4962`);
- the published-upload control of `j3d_the_rule_reaches_no_other_staged_record` (new; `:2637`).

Every other leg that calls `hold_drain` holds only the marking drain and keeps the refusal.

Two helper changes: `overwrite_on` (`:1452`) now stamps `modified`, as the gateway's PUT does. An
overwrite with no stamp over a Complete's stamped version is refused (`UnstampedOverwrite`), which
the D4 overwrite leg hit. `complete_on` now goes through `complete_with` (`:335`) so a leg can
name a subset of parts.

## 8. Existing tests touched

No existing test file changed in this iteration. All 17 are iteration 8's, byte-identical. For
the record, they are:

- Fifteen files give their in-memory store a marker certified at instant 0 under no fence
  (`certified()` or `certified_backend()`, built with the public `Marker::new(None, 0)`), so
  every test in them runs as on a store whose lap has certified and whose clock is one grace
  window on. The marker is planted, not earned by a lap; the gate itself is not weakened, and a
  stamped mark is due only at `stamp + grace`, by when that marker's gate is open. No assertion
  in any of them changed:
  `crates/custodian/tests/gc.rs`, `gc_delete_backstop.rs`, `gc_ledger_walk.rs`,
  `gc_mark_sweep.rs`, `gc_reclaim_intent.rs`, `gc_telemetry.rs`,
  `multipart_retirement_drain.rs`, `multipart_retirement_marks.rs`,
  `multipart_session_terminal.rs`, `reconstruction.rs`, `segmented_map_reconstruction.rs`,
  `segmented_map_repoint.rs`, `staged_repair.rs`, `staged_protection.rs` and
  `crates/server/tests/custodian_gc.rs`.
- `staged_protection.rs` has two more edits. Its `restore_pass` helper puts in place the marker a
  real lap would write after the restore (under the generation the pass opened, certified at
  `NOW`); those legs seed damage that would rightly stop a real lap. And the helper
  `a_store_fault_under_a_staged_read_fails_both_passes` runs its healed GC pass at `NOW + GRACE`
  instead of `NOW`, one grace window past that certification. Its assertions are unchanged.
- `crates/custodian/tests/restore_reconcile.rs`: `after_the_pass_gc_reclaims_the_stranded_fragment`
  now runs one real cleanup step after the restore pass and asserts the marker
  (`fence_generation == Some(1)`, certified at the step's instant) before GC reclaims. This is
  the one existing test that earns its marker through a lap. No other test in the file changed.
- `crates/dst/tests/custodian.rs`: an `open_the_gate` helper, called by
  `prop_gc_reclaims_only_true_orphans`,
  `prop_gc_over_a_segmented_map_never_reclaims_it_and_never_over_certifies`,
  `gc_walk_under_a_concurrent_unlink`, `staged_handoffs_under`, `adoption_races_gc` and
  `drain_races_gc`.

The two refusal tests the brief names stay green with their assertions unchanged:
`deployed_step_with_reconstruction_and_reaper_refuses_or_drains_in_one_step`
(`crates/custodian/tests/gc.rs`; its test body is untouched, only the store's default changed) and
`profile_mismatch_signals_and_mutates_nothing` / `lost_ledger_signals_and_mutates_nothing`
(`crates/server/tests/multipart_reaper.rs`, not in the patch).

One inline bound moved: the P2 unit test's `retained <= 12` is now `<= 14`
(`orphan_identity/tests.rs:1087`), because each of the two kept namers can also keep the
obligation that owes it. It is still a constant, independent of how many records name the
position.

## 9. Demonstrated reds

Each row is one mutation of the production code, applied alone, run with
`cargo test -p wyrd-custodian --lib --test orphan_identity_cleanup --no-fail-fast` under
`timeout`, then restored. After the last one the three source files' hashes matched the ones
taken before the first. "unit" means a test in `orphan_identity/tests.rs`.

| # | Mutation | Red on |
|---|---|---|
| 1 | gate read as open with no marker | `g1_…`, both `g2_…` (8 red) |
| 2 | cleanup dispatched only when `reap()` is true | `d1_…`, both D4, both D4b (34 red) |
| 3 | cleanup run on the no-fleet arm | both D2 legs, 8 `reaper::tests` |
| 4 | records drain run on the no-fleet arm under a refusal | `d2_a_refused_no_fleet_step_leaves_the_store_byte_identical` |
| 5 | records drain only when `reap()` is true (iteration 8's dispatch) | both D4 legs ("`part:…:1` retired under the refusal"), the D4 bounds leg, D4b-unnamed, `j3b_j3c_…` |
| 6 | whole retirement leg run on a refusal | both D4 legs ("the refusal holds the session leg"), `deployed_step_with_reconstruction_and_reaper_refuses_or_drains_in_one_step` (24 red) |
| 7 | staged block removed | `j3a_a_staged_namer_blocks_and_is_named`, J3b (19 red) |
| 8 | committed drop allowed over a staged namer | `j3b_j3c_…`, J3d controls, two J4 legs |
| 9 | whole-chunk namer drops, committed side | `j4_a_whole_chunk_namer_blocks_never_drops` |
| 10 | whole-chunk namer drops, obligation side | `j4_j5_an_obligation_naming_a_chunk_whole_blocks`, 2 unit |
| 11 | `reclaiming` under a committed reference not blocking | `j5_a_reclaiming_mark_under_a_live_reference_blocks`, both J5a, both step 7 |
| 12 | gate opened without its grace window | both J5a, both step 7, J5 pending, J8 (9 red) |
| 13 | certification instant taken from `now_millis` | `j5a_a_supersede_inside_the_certifying_step_flat`, `…_segmented`, unit `the_marker_records_the_later_of_the_steps_instant_and_the_clocks_reading` |
| 14 | teardown-owed part record kept in the staged class | both D4b, both J3d, the J3a rebuild leg, 3 unit |
| 15 | reclassification widened to an `Open` upload's record | J3d controls, `j3a_a_staged_namer_…` (18 red) |
| 16 | widened to a published (records-owed) record | `j3b_j3c_…`, J3d controls, P3, four R2 legs |
| 17 | widened to a `reclaiming` mark | J3d controls, unit |
| 18 | untrusted owed record allowed to drop | J3d controls, unit |
| 19 | teardown drop not pinned to the part record | 2 unit |
| 20 | teardown drop not pinned to the obligation | 2 unit |
| 21 | "another obligation" block removed | three J6 legs, unit |
| 22 | exemption widened to the same upload's other records | `j6a_the_own_obligation_exemption_is_exact` and others |
| 23 | exemption widened to another upload's records | both `j6a_another_uploads_…` legs, unit |
| 24 | drop without the judged records' bytes | `r1_a_complete_before_the_drop_commits_wins`, both R3, unit |
| 25 | committed maps read before the staged class | both R2 publish legs |
| 26 | marker written over an unreadable record | every K1 leg (14 red) |
| 27 | resolver's extents fault taken as "names nothing" | K1 extents mismatch, gap, undecodable segment |
| 28 | lap forgets an earlier block (`clean: true`) | 2 unit (K2) |
| 29 | a class read twice in a pass | `p3_one_reading_per_class_per_pass`, K4 legs |
| 30 | each window read from the head | unit `k3_the_lap_ends_in_bounded_passes_whatever_the_namespace`, 4 unit |
| 31 | counter incremented only inside the name cap | both K4 legs, 2 unit |
| 32 | any `orphan:` position accepted | W1 integration leg, 2 unit |
| 33 | position stuck at a malformed key | unit `w2_malformed_ledger_keys_never_pin_the_walk` |
| 34 | auxiliary index uncapped | 3 unit (P2) |
| 35 | marker read without its generation | `t1_a_restore_invalidates_the_marker`, unit |
| 36 | marker commit not pinned to the fence bytes | `t2_a_restore_before_the_marker_commit_wins` |
| 37 | lap identity rebuilt from (generation, clock) | `t2_a_lap_begun_again_at_the_same_instant_takes_no_marker_in_flight`, 2 unit |
| 38 | records walk shares the whole walk's position | D4 bounds leg |
| 39 | records walk has no position | D4 bounds leg |

Two things a reader might expect and will not find:

- Under mutation 24 the unlink and overwrite R1 legs stay green. The mark's own precondition
  catches those two races; the Complete and the `seg:` rewrites are the ones only the guard
  catches.
- Under mutation 29, K3 stays green; mutation 30 is the one that turns K3 red.

## 10. The three refutation answers

**(a) Genuine red? Yes.**
- With the fix absent: a clone at `be363db` with only the test file added. It compiles. 72 of 74
  fail. Samples: `g1_with_no_valid_marker_gc_reclaims_no_marked_fragment` — "(0, FragmentId {
  chunk: 1000, index: 0 }) was reclaimed"; `g2_a_complete_over_a_flat_object_…` — "(0, FragmentId
  { chunk: 2000, index: 0 }) was reclaimed"; `d1_…` — "the lap judged the ledger: []";
  `d4_…_a_published_uploads_records` — "`part:…:000001` retired under the refusal", left `Some`,
  right `None`; `j3d_an_aborted_…` — "Abort: []"; `j5a_a_supersede_inside_the_certifying_step_flat`
  — left `Satisfied`, right `Blocked`. The two that pass are
  `d2_the_no_fleet_step_runs_no_cleanup` and
  `d2_a_refused_no_fleet_step_leaves_the_store_byte_identical`: they pin what must not change, and
  go red under mutations 3 and 4.
- With the fix present and one line wrong: the 39 mutations above.

**(b) Production path? Yes.** Every integration leg calls `wyrd_custodian::reconcile_step` with
the contexts the deployed loop passes, over `RedbMetadataStore::in_memory()`. Objects and uploads
are made by the production functions: the write path's phases, `metadata::unlink`,
`commit_overwrite`, `create_session`, `stage_part`, `commit_part`, `complete_upload`,
`abort_session`, `enqueue_repair`, `reconcile_after_restore`. The store wrapper adds faults and
interleavings; it does not answer for the code under test. The chunk store is a placement-aware
double, as in the crate's other loop tests. The unit tests call the production `run`, `verdict`
and codecs directly. One unit test I first wrote built its own commit batch; I replaced it with
one that drives the real pass through the existing `Measured` store double
(`j3d_the_drop_requires_the_part_record_and_the_obligation_as_read`).

**(c) Fixture includes the fault? Yes.**
- D4: the reaper really refuses (a stored profile that does not match), and the records
  obligation is the one a production Complete wrote. The planted ones in the bounds leg are
  checked byte-for-byte against a real Complete's first (epoch 1, `{"parts":[[1,1]]}`).
- D4b: a real fragment is removed from the fleet, the real reconstruction pre-marks and rewrites
  it, and the session is ended by the production Abort or Complete just before the adoption
  commit. No mark is planted.
- The J3a rebuild leg: the same real rebuild, with the adoption commit failed once by the store
  wrapper and the session left `Open`.
- J3d controls: the records that must still block are present in the same store as the mark.
- J5a step 7: the supersede lands inside the certifying step, after `now_millis` was read.
- R and T legs: the racing writer is the production one, run at the read or commit boundary.

## 11. Runner and gates

- **Development loop and mutations.** The project has no wrapper that runs one test file in the
  worktree, so I used `cargo test -p wyrd-custodian …` under `timeout` (420 to 590 seconds). That
  is the command the gate itself runs, with a bound.
- **`./engine/scripts/run-verify.sh`** was not run by me, except with `--classify`, which only
  reads the patch (it reports `ADDED_TEST crates/custodian/tests/orphan_identity_cleanup.rs`,
  crates `custodian`, `dst`, `server`). A full run fetches in the primary checkout and creates or
  resets `../wyrd-verify`, both outside the roots I may write. The red leg above was done on a
  throwaway clone under `$PDCA_SCRATCH` instead. Check's `C4-verify` will run the real one.
- **`git apply --check`** of the bundle's `patch.diff` on a clean `be363db`: applies cleanly.
- **`./engine/xtask.sh ci`** with `PDCA_WORKTREE` set, bounded by `timeout 7100`: **green**,
  "xtask ci: all checks passed", exit 0. Every step ran: typos, the docs lint and site render,
  the three xtask guards, `cargo fmt --all -- --check`, clippy on the workspace with all targets,
  build, `cargo test --workspace --exclude wyrd-dst` (2,848 passed, 0 failed, 14 ignored),
  cargo-machete, the three `cargo deny` rows, the statics and deploy guards, then clippy and
  tests for `wyrd-dst` under `--cfg madsim` (124 passed, 0 failed, 2 ignored). In that run:
  `orphan_identity_cleanup` 74 of 74, the custodian's unit tests 128 of 128 (46 of them
  `orphan_identity::tests`), and the three refusal tests the brief names all `ok`.
- I ran it three times, each green with the same counts. The first run was on the patch as first
  written. The self-review then changed two things, neither in production logic: one assertion
  in the D4 bounds leg (section 14), and three sentences of doc text that said only the client
  can end a stuck upload, when an operator's abort can too (`orphan_identity.rs:106-111`,
  `06-runtime-view.md:94`, and the J3a rebuild leg's doc comment). The second run followed the
  first change and the third followed the second. **The third run is on the shipped bytes**:
  after it, the worktree's `git diff HEAD` is byte-identical to the bundle's `patch.diff`, and
  the bundle's top-level `orphan_identity_cleanup.rs` to the file in the worktree.
- The red leg on the base was run again with the final test file: still 72 of 74 red, the same
  two green. Mutations 5, 38 and 39 were run again against the final D4 bounds leg: still red on
  it (38 and 5 at the first step's position check, 39 at "one lap retires all but the held
  ones").
- **`host-tikv` row**, the command as `pdca.toml` spells it, run in the worktree under
  `timeout 1500` on the final state: `cargo clippy -p wyrd-metadata-tikv --features tikv --tests`
  and `cargo clippy -p wyrd-server --features tikv,etcd --tests` both finished with exit 0 and no
  warning.
- Nothing was pushed and no PR was opened.
- **Scratch left behind.** I made two folders under `$PDCA_SCRATCH`
  (`/var/tmp/pdca/wyrd-pdca-9c587031/issue_1083`): `pdca-builder-1083-i9-redleg` (17 MB, the
  base-commit clone for the red leg) and `pdca-builder-1083-i9-mut` (1.2 MB, the mutation driver
  and the gate logs `ci.log`, `ci2.log`, `ci3.log`, `tikv.log`, `redleg2-full.log`). My `rm -rf`
  of each was refused by the sandbox, and I did not route around the refusal. Both are safe to
  delete. They are on disk, not on the `/tmp` tmpfs. The older `pdca-builder-1083-*` folders
  there belong to earlier iterations; I did not read or touch them, apart from four files of my
  own that I first wrote into `pdca-builder-1083-mut` by mistake and moved out again.

## 12. Other alternatives rejected

- **Reclassify a published part's record too, by reading `retire:records:`.** It would make D4
  pass without the dispatch change. The brief rules it out (J3b: staged outranks committed, never
  a drop). Cost shown by mutation 16: 7 legs red — J3b/J3c, the J3d controls, P3 and four R2
  legs.
- **Hold the records drain in the legs by planting no records obligation.** That would curate the
  fault out of the fixture. The legs use a real Complete and fail the records step's commit.
- **Drop the `Open` upload's pre-mark (section 1, option B) in this patch.** Not in the brief; it
  changes a rule the brief fixes; left for the human.

## 13. Residuals

- A position with more than `STAGED_NAMERS` staged namers keeps the first two and the key of the
  next. The overflow namer is never reclassified, so such a position blocks even when every namer
  is owed by a teardown. That is conservative and needs a damaged store to reach.
- `visit`'s pass-by arm for a marking obligation in the records walk is defensive: the range it
  reads cannot hold one.
- Out of scope and untouched: unlink/supersede routing (#1085), the expired-lease arm, the
  reaper's own pass, seeded DST (#660), proposal 0016 and the ADRs, `Cargo.lock`, `deny*.toml`.

## 14. Self-review against the target's rubric

- One clock per lifecycle: the cleanup stamps from the loop's clock only; the records walk reads
  no clock.
- Narrow seams: `drain_records_alone(meta)` takes the store and nothing else. This iteration adds
  no public type. `RECORDS_CURSOR_KEY` is `pub` beside `LEDGER_CURSOR_KEY`, as that one is.
- Validation at the boundary: a stored records position is checked against its own range and the
  key length limit before use, and named when unusable.
- No shared mutable globals added.
- Docs currency: the new record and the changed refusal behaviour are in §6.7 and in the three
  modules' doc comments.
- Nothing silently absent: the no-fleet arm's "runs nothing" is stated and pinned by D2.
- No count-only assertion where a property is claimed. The review found one in my own new leg:
  the D4 bounds leg checked that 20 `part:` and 20 `psum:` records were left, which could pass
  with the wrong 20. It now compares the exact key set with the records the held obligations owe
  (`tests/orphan_identity_cleanup.rs:2116-2127`). The other `.len()` checks in the new legs are
  fixture preconditions ("exactly one obligation exists") or exact emptiness.
- Test fidelity: section 10. Seeded Tier-0 DST of the new concurrent paths is deferred to #660,
  as the brief says, with `deferred: #660` markers in `reconciliation.rs`, `orphan_identity.rs`
  and the test file's header.
- Formatter and lints: `cargo fmt --all -- --check` and clippy with `-D warnings` are part of the
  gate run in section 11.
