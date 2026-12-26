# Build notes: #1311, iteration 3

Base `getwyrd/wyrd @ main`, `bd13ee0`. Each `path:line` is on the patched tree unless it says "base".
This file is withheld from the reviewer.

**Result.** The success criterion holds, legs (a) to (f), and the three carry-forward items are closed (§4).
The named test is 12 failed / 4 passed on base production code and 16 passed with the patch. Both seeded
legs are red on base and green with it. `cargo xtask ci`
passes on the exact tree in `patch.diff`: 3,674 tests, 0 failed, 7m04s.

**For the human at sign-off**
- **A choice of mine to check:** GC does not wait for a pending removal when the mark at the position is already
  `reclaiming`. The carry-forward does not mention that case. Waiting there would be a deadlock (§4, item 2).
- **How long settling can wait.** One pending removal anywhere stops all settling. §5 says why the wait ends, and
  when it does not.
- The PR description must declare a metadata format change. The text is in §6.
- A follow-up issue is still needed for adoptions over `MAX_BATCH_OPS` (§9).

## 1. Why no order loses the grace, or never ends

`P` is the vacated position. `M1` is the move that vacates it and lands at `T1`. `M2` is any move that takes the
fragment back. `W` is any other writer of the mark. "Named" means a placement names `P`. A mark or a record is
"unreadable" if the store refuses to return it or it does not decode.

**I1. From `T1` until the fragment is deleted or `P` is named again, one of these is true at every instant: a
settlement record stands at `P`; or `P` holds a mark stamped at `T1` or later; or `P` holds a `reclaiming` mark
somebody else put there.**

- `M1`'s one commit stops naming `P` and leaves the evidence. Over a readable mark that is a fresh mark. Over an
  unreadable one it is the record (`premark.rs:624-694`).
- `W` can change an unreadable mark before `M1` lands. If it did not decode, `M1` requires its bytes and loses, so
  nothing was vacated. If it was refused there are no bytes to require, so `M1` lands, and the record is there.
- **A record may already stand at `P`** (an older custodian left it). `M1` lands only over one whose bytes it can
  require (`vacated.rs:169-186`). It replaces one that decodes, and leaves one that does not. If the store refuses
  the record too, **`M1` is held**: nothing is committed, `P` stays named, and I1 has not started
  (`premark.rs:647-655`). So the record `M1` counted on cannot be gone when `M1` lands.
- Only two kinds of commit delete a record `M1` left:
  1. A settling commit (`vacated.rs:190-219`). It requires the record's exact bytes and the mark as just read, and
     leaves a mark stamped at `T1` or later, or a `reclaiming` one.
  2. A pre-mark of `P` (`premark.rs:568`, `staged.rs:582`). It puts a fresh mark at `P` in the same commit. That
     mark is stamped after `T1`, because the pre-mark pins the placement `M1` wrote.
- After the record is gone, a `W` that clears or ages the mark does so to a readable mark, as it could at any other
  position. That is not this issue.

**The mark goes absent, then `M2`'s pre-mark, then absent.** `W` clears the mark and the record stands. `M2`'s
pre-mark puts its own mark and deletes the record. `M2`'s adoption deletes that mark and names `P` in one commit.
So this sequence ends *named*, never unnamed and unmarked. A settling commit that read "absent" at the start would
find its `require_absent(mark)` true again at the end, but it loses on `require(record)`. If `M2` stops between its
two commits, `P` stands under `M2`'s pre-mark, which is no older than the mark `M1` owed: ordinary grace, then
reclaim (`d_a_second_move_stops_before_it_lands`).

**I2. Nothing is deleted while the record stands or the grace runs.** GC deletes in three ways:

| Delete | What protects the fragment |
|---|---|
| Swap to `reclaiming`, then delete (`gc.rs:781`, `:1104`) | One commit requires the record absent **and** the mark's exact bytes from the window. Settling deletes the record in the commit that replaces an old mark. So a swap over the old mark loses to the record before that commit, and to the mark after it. |
| Resume an earlier pass's `reclaiming` (`gc.rs:872`) | A read of the record by its key, first. |
| Expired lease, `Reclaim` only (`gc.rs:976`, `:980`, `:985`) | A read of the record by its key, **then** of the mark by its key. |

For the lease arm: if `P` was vacated after the pass read the reference set, that set still protects it. If it was
vacated before, I1 says a record or a mark is there at every instant. A record turns into a mark and never the
reverse, so reading the record first and the mark second meets one of them, wherever the settling commit falls.

**I3. A removal's grace is not cut short either.** Suppose an older custodian moved the fragment back and left the
record, and then the object is removed. Now only a `retire:bytes:` obligation names `P`, and `P` has no mark until
the drain writes one. The old record's stamp is long past. GC settles nothing while any obligation is present
(`vacated.rs:367-375`). It reads the reference classes first, then the obligations, and commits last:
- The removal commits after the obligation read: the position is still in the classes this pass read, so it is kept.
- The removal commits before it, not drained yet: the obligation is found, and the record waits.
- Already drained: the drain wrote its mark before it deleted the obligation. The settling commit requires the mark
  as read. If the mark was read before the drain, the commit loses. If after, the drain's mark is the younger one and stays.

**I4. There is always an end.** Every GC pass walks every record (`vacated.rs:330-398`), and settles each one whose
position no class protects and whose mark can be read, once no removal is pending. Ordinary grace then runs from the
move. A record it cannot settle is passed over, so it never holds up the next one. A mark that stays unreadable waits
for a human, as (c) asks. A held move waits for a human too, is named on every pass, and is made by the next pass
after the record is cleared. §5 covers the wait for removals.

**The one exception is #1314**: a move that has just *returned* a fragment to `P` under `Reclaim`, whose pre-mark the
window had not seen and whose adoption has already deleted it. Both reads find nothing and the lease arm deletes a
named fragment, as on base. It is marked `// deferred: #1314` at `gc.rs:962`. Leg (d) therefore does not overlap the
second move with a `Reclaim` pass.

## 2. Every place that deletes a fragment or writes an `orphan:` key

| Place | What a standing record there means |
|---|---|
| **Fragment deletes** (the only two that decide one; `chunkstore-grpc` just forwards the call) | |
| `gc.rs:985`, expired lease | Fragment kept, reason `settlement-owed` |
| `gc.rs:1104`, `destroy`, after a committed swap or a resume | The swap loses, or the resume is held |
| **`orphan:` key deletes** | |
| `gc.rs:1107`, cleanup after `destroy` | Not reached while one stands |
| `gc.rs:1174`, `:1262`, `:1274`, sweep of marks with no fragment | The mark goes, the record stays. A later pass settles it over an empty position, and that mark is swept too |
| `orphan_identity.rs:1846`, the cleanup lap's drops | Only at positions a map or an obligation names. There only an older custodian's record can stand, and it keeps the fragment |
| `premark.rs:666`, `staged.rs:683`, an adoption consuming its own pre-mark | None: the pre-mark deleted it |
| `premark.rs:574`, `staged.rs:591`, a fragment rebuilt in place | Deleted in the same commit |
| **`orphan:` key writes** | |
| `premark.rs:568-570`, `staged.rs:576-587`, pre-marks | Deleted in the same commit: the pre-mark is fresher evidence |
| `premark.rs:672-677`, adoption over a readable mark | Not read. An older custodian's stray one stays and keeps the fragment (§9) |
| `premark.rs:681-692`, adoption over an unreadable mark | Written here. A stray one is replaced or left under its exact bytes. One the store refuses holds the move, so this commit is not sent |
| `premark.rs:748-804`, the mover's `settle` | Deleted in the same commit |
| `staged.rs:665-695`, staged adoption | None needed: an unreadable vacated mark withholds the re-place before it starts |
| `vacated.rs:330-398`, GC's settling | Deleted in the same commit |
| `restore.rs:864-867`, post-restore pass | §7 |
| `retirement/marks.rs:448`, `retirement/sessions.rs:575`, the drains | Left standing. A mark they write is stamped now, so settling leaves that mark and deletes the record |
| `core/src/metadata/retirement.rs:448-462`, inline unlink and supersede | They mark only the current placement. Only an older custodian's record can stand there. This mark is younger, so settling leaves it |
| `gc.rs:490`, `mark_orphaned`, a blind put | No mover calls it. It counts as `W` |

## 3. Every change

**Core**
- `crates/core/src/metadata.rs:458`: `parse_position`, shared by both key parsers. `:480`, `:484`, `:491`:
  `VACATED_PREFIX`, `vacated_key`, `parse_vacated_key`.
- `crates/core/src/multipart.rs:76`: the prefix joins the list in the module doc.

**Custodian**
- `crates/custodian/src/vacated.rs` (new; `lib.rs:36`): the record, `is_unreadable` (`:92`), writing it (`:169`), the
  one settling commit both actors share (`:190`), **`Held` (`:236-262`, new this round)**, the read by key (`:281`),
  GC's paged walk (`:330`) with **the wait for a removal (`:367-375`, new)**, audit events (`:402-468`), unit tests (from `:471`).
- `crates/custodian/src/premark.rs`: module doc `:23-34`, `:93-135`; **`Adoption` (`:496`) and `held` (`:508`), new**;
  the pre-mark deletes the record (`:568`); the adoption writes it, **or is held (`:624-715`)**; `MarkLeft` (`:723`);
  `settle` (`:748-804`). Both `deferred: #1311` markers are gone.
- `crates/custodian/src/reconstruction.rs`: **the repair is withheld before it writes (`:1037-1054`) or held at its
  adoption (`:1464-1480`)**; what the pass then answers (`:350`, `:425`, `:562-566`); `emit_repair_held` (`:1844`);
  texts (`:1797-1837`).
- `crates/custodian/src/rebalance.rs`: **the same for an evacuation (`:567-585`, `:725-744`)**; `emit_move_held`
  (`:973`); texts (`:927-967`).
- `crates/custodian/src/gc.rs`: rule `:46-54`; `INTENT_BATCH` `:230`; settle before the window `:607`; the pass's
  answer `:683`, `:691-692`; swap `:781`; resume `:872`; lease arm `:933-985`; hold `:1013`; the reason a lost intent is
  named under `:1074`; `retirement_owed` is now `pub(crate)` (`:2234`).
- `crates/custodian/src/reconstruction/staged.rs:582`: the staged pre-mark deletes the record.
- `crates/custodian/src/orphan_identity.rs:149-166`: the certification argument, its corrected claim, its citations.
- `crates/custodian/src/reconciliation.rs:56-57`: what `Partial` now also covers.

**Tests**
- `crates/custodian/tests/vacated_mark_settlement.rs` (new, the brief's file, and the only test file added). It names
  no symbol the patch adds.
- `crates/dst/tests/custodian.rs:9393-10074`: property 25.
- `crates/custodian/tests/oversized_value_readers.rs:1669-1688`: refused and undecodable runs now leave the same rows.
- `crates/core/tests/multipart_keys.rs`: the prefix list; the key names the position its `orphan:` key names.
- `crates/custodian/tests/gc_reclaim_intent.rs`: 166 intents a commit. `gc_ledger_walk.rs`: a comment.
  `staged_repair.rs`: the staged pre-mark deletes the record.

**Docs**: architecture views 05 (`:260`), 06 (`:44`, `:88`, `:100`), 08 (`:93`), 14 (`:151`), and an "as landed" note
in proposal 0016 (`:1336`).

## 4. How the three carry-forward items were closed

**1. Mark and standing record both refused: the move is held.**
- `adopt` commits nothing when the vacated mark is unreadable and the store refuses the record there
  (`premark.rs:647-655`).
- Both movers also ask before they write anything (`reconstruction.rs:1051`, `rebalance.rs:582`). Without that, every
  pass would pre-mark and copy fragments for a move it cannot make. The check in `adopt` is what makes it safe: it
  judges the readings the commit is built on. The early one costs one keyed read per moved fragment on every move.
- The record is named NEEDS-HUMAN as `unreadable-vacated-record`, on every pass. The pass answers `Blocked`.
- Nothing else changed: a move over a refused mark with no record, or with a readable one, still lands. Neither value
  is ever rewritten.
- Tests, both movers and both policies:
  - `h_a_refused_record_holds_the_move`: placement, mark and record stay, nothing is written. After an operator clears
    the record, the next pass makes the move and the fragment keeps its grace.
  - `h_a_refused_record_changes_under_a_move`: the refused record appears before each store call of the move in turn, and
    both values change before each later one, up to the landing commit.
  - `h_a_refused_record_holds_no_move_over_a_readable_mark`: the hold does not go too far.
  - `h_a_damaged_record_is_left_and_named` keeps the undecodable half of the old leg (h), unchanged.
- The seeded property draws a stray refused record in one race of four.

**2. GC does not settle while a removal is pending.**
- `settle_all` reads `retirement_owed` after both reference classes, at the first record that could be settled, and
  once a pass (`vacated.rs:367-375`). The two tests an unconditional read breaks still pass.
- **The exception:** a record under a `reclaiming` mark does not wait. The drain of a position so marked waits for GC to
  finish that reclaim, and GC does not finish it while the record stands. Waiting would block all three for ever.
  Settling writes no mark there, so no stamp can cut a grace short. Unit test:
  `a_record_waits_for_a_removal_except_over_a_reclaim`.
- Tests: `i_a_removal_meets_an_older_custodians_record` is the case you reproduced.
  `i_a_removal_or_its_drain_overlaps_a_gc_pass` lands the removal, or its whole drain, before each store call of a GC pass.
- The claims in `orphan_identity.rs` and in the module doc of `vacated.rs` now say that an older custodian can leave a
  record at a named position, and what then protects the fragment.

**3. The staged class.** `i_a_staged_part_still_names_the_vacated_position`: a `part:` record names the position and the
mark is cleared. GC writes no mark and answers `Partial`. With the check disabled the test fails.

## 5. What a long run of pending removals does to settling

**It delays reclaim. It never shortens a grace.** While any `retire:bytes:` obligation is present, GC settles no record,
so each fragment under one is kept. GC names each record it leaves (`skip-vacated-mark`, `retirement-owed`) and answers
`Partial`. A mover's own `settle` does not wait, so in the ordinary case, where the mark was repaired by then, there is
nothing left for GC.

**Why it ends.** The retirement leg runs on every reconstruction pass. A pass visits up to 64 obligations and commits up
to 16 drain steps, and it starts where the last one stopped, so each obligation is reached once a lap
(`retirement.rs:22-49`). Draining waits for no settlement record: the only way it could is through a `reclaiming` mark,
and §4 exempts that. The first GC pass that finds the ledger empty settles every record that can be settled.

**Where it does not end by itself:**
- An obligation the drain cannot finish without a human holds up settling until the human comes. It is named on every lap.
- If removals arrive so steadily that every GC pass meets one, settling waits as long as that lasts. The damage is
  storage, not data: only vacated fragments whose mark nobody could read are affected.

Expired-lease garbage waits on exactly the same reading already (`gc.rs:917`), so this adds no new kind of wait. A
narrower rule would have to look inside the obligations, which can name a whole segmented object. If the wait ever
matters, a cheaper follow-up is to let GC stamp its own clock when it settles over a pending removal. That starts the
grace again, so it is safe, but it is then not counted from the move.

## 6. Declaration (for the PR description)

> **Metadata format change, declared under ADR-0050.** This adds one record kind,
> `vacated:<dserver>:<chunk>:<index>`. A committed repair or evacuation writes one when nobody can read the `orphan:`
> mark at the position it vacates, because the mark does not decode or the store refuses to return it. An older
> custodian ignores the record. It misreads nothing, but it can reclaim such a fragment inside its grace, as it can
> today, and it does not delete the record when it moves the fragment back. A current custodian expects such leftovers:
> they never shorten a grace, and a move over one that the store refuses to return waits until an operator clears it.
> Decision 1 counts this as a format change. Decision 7 allows one before the first production release without an
> epoch, if it is declared: please carry this into the release notes. No shipped store refuses a value yet (#1282 makes
> them), so today a store holds such a record only where a move met a mark that does not decode.

## 7. Metadata restore, confirmed by reading `crates/custodian/src/restore.rs`

The post-restore pass neither reads nor writes these records.
- One commit writes the record and the placement, so an image holds both or neither.
- The pass marks only a position no class names and that holds no `orphan:` mark of any value. An unreadable mark counts
  as already marked (`:842-854`). Its own mark is stamped at the restore (`:864-867`), so it is younger than any
  restored record.
- GC then finds the younger mark, leaves it and deletes the record. If the mark is still unreadable, the record stands as
  it did before the restore.
- So a restored record says no more than a restored mark does today.

## 8. Refuting my own test

**(a) Genuine red? Yes.** I ran the final test file over base production code, in a scratch copy: 12 failed, 4 passed.

| Test | On base |
|---|---|
| `a_pass_stops_between_the_move_and_its_mark` | `Repair Refused Defer Stops Before replaced false: reclaimed inside its grace` |
| `b_the_mark_changes_after_the_pass` | `Repair Refused Defer replaced at 0: reclaimed inside its grace` |
| `f_a_gc_pass_overlaps_the_moves_second_commit` | `Defer Repair Refused replaced Before before call 7: reclaimed by that very pass` |
| `f_the_mark_changes_during_a_gc_pass` | `Defer Repair Refused, then replaced before 1 and 1: reclaimed by that very pass` |
| `g_what_a_gc_pass_answers_over_a_vacated_position` | `Satisfied` where `Changed` is due |
| `h_a_damaged_record_is_left_and_named` | the record is not named: `[]` against `["vacated:1:81:0"]` |
| `h_a_refused_record_holds_the_move` | `Changed` where `Blocked` is due |
| `h_a_refused_record_holds_no_move_over_a_readable_mark` | `Changed` where `Partial` is due |
| `h_a_refused_record_changes_under_a_move` | `Repair Refused: one is held late` |
| `i_a_removal_meets_an_older_custodians_record` | `Satisfied` where `Partial` is due |
| `i_a_removal_or_its_drain_overlaps_a_gc_pass` | the old record is left behind |
| `i_a_staged_part_still_names_the_vacated_position` | `Satisfied` where `Partial` is due |
| `c_…` and the three `d_…` | green on base and with the patch |

The first four rows are the defect in the issue. Base does not know the record, so the (g), (h) and (i) rows are red there
because it does nothing with one, not because it loses a fragment. **What shows that (h) and (i) guard against loss is the mutant table
below:** with v2's behaviour put back, (h) loses the fragment (`Repair Refused Defer replaced before 5 and 8: reclaimed inside
its grace`), and without the wait for a removal both `i_a_removal…` tests fail.

(c) and (d) do not show the defect by themselves. (c) is green on base by the brief's design. (d) guards against a wrong
fix, a record that outlives a second move.

**Simulation, red on base at the gate's 50 seeds:**
- Campaign leg, seed 1798240135852124346: `a vacated position has no mark (Refused, Cleared at 28, Around { answer: 7,
  rival: false, stops: Some(43), gc: None, stray: true }: [ReadMark, Adopted, ReadMark, Changed])`
- Coverage leg, seed 1798240135852110640: `GC at 1000000 (Refused, Replaced at 17, Around { answer: 0, rival: false,
  stops: None, gc: None, stray: false }: [ReadMark, Adopted, ReadMark, Changed])`

**The GC-overlap arm alone, on base, with the mark changed under the move.** The refused mark is replaced, and the answer
to the move's commit comes 24 half hops late:
- Changed at half hop 11 or 12: 22 of 48 GC starts are red, each. The same runs with no GC pass are green, so the red
  is this arm's own. Changed at 9 or 10, before the move has read the mark: 0 of 48, as it should be.
- `gone before GC at 1000000 (Refused, Replaced at 11, Around { answer: 24, rival: false, stops: None, gc: Some(11), stray:
  false }: [GcBegan, ReadMark, Changed, Adopted, GcSwapped { landed: true }, GcEnded, ReadMark, Marked { landed: true }])`

With the patch both legs pass at 50 seeds, and the campaign leg passed 2,000. With v2's behaviour put back, both are red, for
example `Refused, Replaced at 17, Around { …, stray: true }: [ReadMark, Adopted, Changed]`.

**(b) Production path? Yes.** Every pass in the named test, mover and GC alike, is a real `reconcile_step`, and so is the
drain. One thing is simulated: the store is real in-memory redb behind a wrapper that returns production's
`ValueCeilingExceeded`, because no shipped store refuses a value yet. The undecodable half needs no such wrapper. Two fixtures
are written by the test rather than by a production writer: the older custodian's leftover record, and the removal. The
removal's obligation and the `part:` record are checked with production's own decoders. In the seeded property the second
mover is simulated, as on base. The three (d) tests cover the real one.

**(c) Fixture includes the fault? Yes.** The damaged mark, the refused record and the pending obligation are in the
store. The store really fails every call after the landed commit, or loses its answer. The other writer's commit really
lands. The simulation asserts that every schedule it is about is reached, a held move among them.

**Guards removed one at a time, on this tree.** The unmutated control is green.

| Mutant | Caught by |
|---|---|
| **New this round** | |
| No early check in the movers | `h_a_refused_record_holds_the_move` |
| No check in `adopt` | `h_a_refused_record_changes_under_a_move`: `Repair Refused Defer replaced before 5 and 8: reclaimed inside its grace` |
| Neither (v2's behaviour) | both of those, and both seeded legs |
| The move is held over a refused record alone, whatever the mark | `h_a_refused_record_holds_no_move_over_a_readable_mark` |
| GC does not wait for a removal (v2's behaviour) | both `i_a_removal…` tests, unit |
| GC reads the obligations before the reference classes | `i_a_removal_or_its_drain_overlaps_a_gc_pass`: `Defer false before call 3` |
| A record under a `reclaiming` mark waits too | unit only |
| GC ignores the staged class | `i_a_staged_part…` |
| **From v1 and v2** | |
| Record only for a refused mark (v1's behaviour) | (a), (b), both (f), (g), two of (h), `oversized_value_readers.rs` |
| Swap ignores the record | (f) during, two of (h), unit |
| Lease arm ignores the record | (f) during, (g), unit |
| Lease arm ignores the mark | (f) during |
| Resume ignores the record | unit only |
| GC settles a position a placement names | (g), unit |
| Settling does not require the record | (d) overlap |
| Walk stops at an unreadable record, or reads one page only | unit only |
| Committed pre-mark keeps the record | two (d) tests |
| Staged pre-mark keeps the record | `staged_repair.rs` |
| Adoption does not pin an undecodable mark | two `rebalance::tests::d4_*`, `oversized_value_readers.rs` |
| Adoption rewrites a damaged record | (h), unit |
| Adoption does not pin a damaged record | unit only |
| `settled.any`, `settlement_held`, `settled.waiting` | (g), each alone |

## 9. What is left open

- **#1314**, as in §1.
- **Adoptions over `MAX_BATCH_OPS`** need the follow-up issue you named. On base an ordinary move crosses 500 operations at
  125 fragments. With this patch a move that writes a record beside an undecodable mark for each fragment
  crosses it at 100. I added no check.
- **An older custodian's leftover record beside a readable mark.** The move re-marks the position and does not touch the
  record, and GC then deletes it over the younger mark. If another writer clears that *readable* mark before GC gets there, the
  old stamp is what GC writes. No writer in the tree does that. Closing it costs one more operation per
  moved fragment in every adoption, which brings the limit above down to 100 for ordinary moves too.
- **A mixed fleet.** An older GC ignores the record, so it can reclaim early, as today. Declared in §6.
- **A record that does not decode** is never rewritten. It holds the fragment until a human deals with it. If the
  human clears it while the mark is cleared or old, the grace is lost: nothing else says when the move was.
- **Test time.** The two seeded tests take about 82 s at 50 seeds, as in v2.

## 10. Alternatives rejected

- **No record; GC re-reads the mark before it deletes.** It cannot work. A mark stamped at 1,000 looks the same whether it
  is stale or its grace is over, and a cleared mark leaves nothing to read. (a) and (b) stay open.
- **Check for a refused record only before the move writes, or only in `adopt`.** Only before: the record can turn up
  in between, and the fragment is lost (mutant "no check in `adopt`"). Only in `adopt`: safe, but every pass would write and
  strand a copy of each fragment for as long as the record stands.
- **Hold the move over any unreadable mark**, as the staged re-place does. A damaged chunk would stay unrepaired until a human
  came, which #1281 rejected.
- **Wait only for removals that name this position.** One obligation can name a whole segmented object, so GC would read up
  to its every segment, per record and per pass. Reading whether any exists is one page of one row.
- **Load every record into memory as a protection set.** The brief rules it out. The walk holds at most 512.
- **Keep 250 intents a commit.** An intent is now three operations, so 250 make 750, over the 500 of `MAX_BATCH_OPS`. At
  166, a pass makes about 1.5 times as many intent commits.

**Cost in steady state:** one more paged read per GC pass, one read by key per resumed delete, two per expired-lease
delete, one per fragment a mover moves. Only over an unreadable mark does a move also pay one read before its commit, and one more
precondition and one more put in it.

## 11. Checks, and what I did not do

- `cargo xtask ci` on the final tree: "all checks passed" (formatter, clippy, tests, simulation at 50 seeds, docs lint,
  typos, unused dependencies, `cargo deny`). The diff of that tree has the same SHA-256 as `patch.diff`, `eb04cc17…`.
- `patch.diff` applies to a clean `bd13ee0` with no whitespace error and reproduces the tested tree, all 23 files.
- The simulation's base-red and v2 runs, and the run of 2,000 seeds, came before a last comment edit in `rebalance.rs`. The base
  run of the named test used the final file.
- Single tests ran through `cargo test` under an explicit timeout. The gate runs the same files.
- Self-review against the target's rubric: one clock per move and per pass; no global state; every new await is a store call under
  the store's own bound; damaged values are contained and never rewritten (ADR-0045); docs are in the same patch.
- I read `iteration-v1/`, `iteration-v2/` and `review-batch.md` because the carry-forward points at them.
- No external dependency was missing. Nothing was committed, pushed or opened.
