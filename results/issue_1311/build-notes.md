# Build notes: #1311, iteration 4

Base `getwyrd/wyrd @ main`, `bd13ee0`. Each `path:line` is on the patched tree unless it says "base".
This file is withheld from the reviewer.

**Result.** The success criterion holds, legs (a) to (f), on a store where every custodian has this change. The four
carry-forward items are closed (§4). The named test is 15 failed / 5 passed on base production code and 20 passed with
the patch. Both seeded legs are red on base and green with it. `cargo xtask ci` passes
on the exact tree in `patch.diff`: 3,678 tests, 0 failed, 6m56s.

**For the human at sign-off**
- **One change you did not ask for.** Your fix for item 1 opened a new hole under `Defer`: a pass could settle a
  position under a fresh mark and then delete the fragment on the old `reclaiming` mark its window held. I reproduced
  it and closed it with one more keyed read (`gc.rs:882`). §4, item 1.
- **The PR description must declare the format change and the rule against mixed versions.** The text is in §6.
- A follow-up issue is still needed for adoptions over `MAX_BATCH_OPS` (§9).

## 1. Why no order loses the grace, or never ends

`P` is the vacated position. `M1` is the move that vacates it and lands at `T1`. `M2` is any move that takes the
fragment back. `W` is any other writer of the mark. "Named" means a placement names `P`. A mark or a record is
"unreadable" if the store refuses to return it or it does not decode. Every custodian here knows the record; §6 rules
the others out.

**I1. From `T1` until the fragment is deleted or `P` is named again, one of these is true at every instant: a
settlement record stands at `P`; or `P` holds a mark stamped at `T1` or later; or `P` holds a `reclaiming` mark
somebody else put there.**

- `M1`'s one commit stops naming `P` and leaves the evidence. Over a readable mark that is a fresh mark. Over an
  unreadable one it is the record (`premark.rs:625-695`).
- `W` can change an unreadable mark before `M1` lands. If it did not decode, `M1` requires its bytes and loses, so
  nothing was vacated. If it was refused there are no bytes to require, so `M1` lands, and the record is there.
- `M1` writes the record only where none stands, or over one whose bytes it can require (`vacated.rs:177-193`). If the
  store refuses one that stands there, `M1` is held and `P` stays named (`premark.rs:651`).
- Only two kinds of commit delete a record `M1` left:
  1. A settling commit (`vacated.rs:198-227`). It requires the record's exact bytes and the mark as just read, and
     leaves a mark stamped at `T1` or later, or a `reclaiming` one.
  2. A pre-mark of `P` (`premark.rs:569`, `staged.rs:582`). It puts a fresh mark at `P` in the same commit, stamped
     after `T1`, because the pre-mark pins the placement `M1` wrote.
- After the record is gone, a `W` that clears or ages the mark does so to a readable mark, as it could at any other
  position. That is not this issue.

**The mark goes absent, then `M2`'s pre-mark, then absent.** `W` clears the mark and the record stands. `M2`'s
pre-mark puts its own mark and deletes the record. `M2`'s adoption deletes that mark and names `P` in one commit.
So this sequence ends *named*, never unnamed and unmarked. A settling commit that read "absent" at the start would
find its `require_absent(mark)` true again at the end, but it loses on `require(record)`. If `M2` stops between its
two commits, `P` stands under `M2`'s pre-mark: ordinary grace, then reclaim.

**I2. Nothing is deleted while the record stands or the grace runs.** A pass reads in this order: the staged records,
the placements (`gc.rs:567`, `:582`), its window of the ledger (`:618`), and only then settles the records (`:631`).
It judges fragments last. If `P` was still named when the placements were read, the pass keeps the fragment. So take
`P` vacated before that. By I1 a record or a mark is there at every later instant, and a record turns into a mark,
never the reverse.

| Delete | Why it is safe |
|---|---|
| Swap to `reclaiming`, then delete (`gc.rs:785`, `:1117`) | One commit requires the record absent **and** the mark's exact window bytes. While the record stands it loses. Once the record is gone, either the mark was replaced since the window and the swap loses to the new bytes, or the mark is as young as `M1` and its own grace is over. The order of the reads does not matter here |
| Resume an earlier pass's `reclaiming` (`gc.rs:880-887`) | Reads the record by its key, **then** the mark by its key, and goes on only while that mark is still the `reclaiming` one from the window. If `W` cleared it, whoever settled the record left a fresh mark in the same commit, so one of the two reads finds something |
| Expired lease, `Reclaim` only (`gc.rs:989`, `:993`, `:998`) | Reads the record, **then** the mark, and goes on only if both are absent. The window found no mark, so if this pass has settled `P` itself, its own mark is found here |

**What settling after the window adds.** A mark GC writes carries `M1`'s time, so it can be past its grace the moment it
is written. Written after the window, it is not in the window, so no arm of this pass can act on it. The next pass that
reads it has read the placements afresh. The cost is one more pass before the reclaim; on a ledger larger than one
window, up to one more lap.

**I3. A removal's grace is not cut short either.** GC settles nothing while any `retire:bytes:` obligation is present,
because an old record's stamp could end a removal's grace before the drain has marked the position. It reads the
reference classes first, then the obligations, and commits last (`vacated.rs:374-391`). A removal that commits after the
obligation read is still in the classes this pass read. One already drained left its marks first, and the settling
commit requires the mark as read.

**I4. There is always an end.** Every GC pass walks every record, and settles each one whose position no class protects
and whose mark can be read, once no removal is pending. Ordinary grace then runs from the move. A record it cannot
settle is passed over, so it never holds up the next one. A mark that stays unreadable waits for a human, as (c) asks. A
held move is named on every pass, and is made by the next pass after the record is cleared. §5 covers the wait for
removals.

**The one exception is #1314**: a move that has just *returned* a fragment to `P` under `Reclaim`, whose pre-mark the
window had not seen and whose adoption has already deleted it. Both reads find nothing and the lease arm deletes a
named fragment, as on base. It is marked `// deferred: #1314` at `gc.rs:975`.

## 2. Every place that deletes a fragment or writes an `orphan:` key

| Place | What a standing record there means |
|---|---|
| **Fragment deletes** (the only two that decide one; `chunkstore-grpc` just forwards the call) | |
| `gc.rs:998`, expired lease | Fragment kept, reason `settlement-owed` |
| `gc.rs:1117`, `destroy`, after a committed swap or a resume | The swap loses, or the resume is held |
| **`orphan:` key deletes** | |
| `gc.rs:1120`, cleanup after `destroy` | Not reached while one stands |
| `gc.rs:1272-1290`, sweep of marks with no fragment | The mark goes, the record stays. A later pass settles it over an empty position, and that mark is swept too |
| `orphan_identity.rs:1847`, the cleanup lap's drops | Only at positions a map or an obligation names, where no record stands (§6) |
| `premark.rs:667`, `staged.rs:683`, an adoption consuming its own pre-mark | None: the pre-mark deleted it |
| `premark.rs:575`, `staged.rs:591`, a fragment rebuilt in place | Deleted in the same commit |
| **`orphan:` key writes** | |
| `premark.rs:569-571`, `staged.rs:576-587`, pre-marks | Deleted in the same commit: the pre-mark is fresher evidence |
| `premark.rs:673-678`, adoption over a readable mark | Not read: none stands at a named position (§6) |
| `premark.rs:682-693`, adoption over an unreadable mark | Written here |
| `premark.rs:749-805`, the mover's `settle` | Deleted in the same commit |
| `staged.rs:665-695`, staged adoption | None needed: an unreadable vacated mark withholds the re-place before it starts |
| `vacated.rs:340-408`, GC's settling | Deleted in the same commit |
| `restore.rs:864-867`, post-restore pass | §7 |
| `retirement/marks.rs:448`, `retirement/sessions.rs:518`, the drains | Left standing. A mark they write is stamped now, so settling leaves that mark and deletes the record |
| `core/src/metadata/retirement.rs:456`, inline unlink and supersede | They mark only the current placement, where no record stands (§6) |
| `gc.rs:485`, `mark_orphaned`, a blind put | No mover calls it. It counts as `W` |

## 3. Every change

**Core**
- `crates/core/src/metadata.rs:458`: `parse_position`, shared by both key parsers. `:480`, `:484`, `:491`:
  `VACATED_PREFIX`, `vacated_key`, `parse_vacated_key`.
- `crates/core/src/multipart.rs:76`: the prefix joins the list in the module doc.

**Custodian** (bold: new this round)
- `crates/custodian/src/vacated.rs` (new; `lib.rs:36`): the record, writing it (`:177`), the one settling commit both
  actors share (`:198`), `Held` (`:244`), the read by key (`:289`), GC's paged walk (`:340`), audit events, unit tests
  (from `:481`). **The rule against older custodians (`:34-54`).**
- `crates/custodian/src/gc.rs`: rule `:46-54`; `INTENT_BATCH` `:231`; **settling after the window (`:623-631`)**; the
  pass's answer `:687`, `:695-696`; swap `:785`; **resume, with the second read (`:875-890`)**; lease arm `:942-998`;
  hold `:1026`; the reason a lost intent is named under `:1087`; `retirement_owed` is now `pub(crate)` (`:2247`).
- `crates/custodian/src/premark.rs`: module doc `:23-34`, `:93-135`; `Adoption` (`:497`) and `held` (`:509`); the
  pre-mark deletes the record (`:569`); the adoption writes it, or is held (`:625-716`); `MarkLeft` (`:724`); `settle`
  (`:749-805`). Both `deferred: #1311` markers are gone.
- `crates/custodian/src/reconstruction.rs`: the repair is withheld before it writes (`:1037-1054`) or held at its
  adoption (`:1476`); `emit_repair_held` (`:1845`); **text at `:1818`**.
- `crates/custodian/src/rebalance.rs`: the same for an evacuation (`:582`, `:739`); `emit_move_held` (`:974`); **text at
  `:948`**.
- `crates/custodian/src/reconstruction/staged.rs:582`: the staged pre-mark deletes the record.
- `crates/custodian/src/orphan_identity.rs:149-166`: the certification argument, **its claim about older custodians
  corrected**, its citations.
- `crates/custodian/src/reconciliation.rs:56-57`: what `Partial` now also covers.

**Tests**
- `crates/custodian/tests/vacated_mark_settlement.rs` (new, the brief's file, and the only test file added). It names
  no symbol the patch adds.
- `crates/dst/tests/custodian.rs:9393-10074`: property 25.
- `crates/custodian/tests/oversized_value_readers.rs:1669-1688`: refused and undecodable runs leave the same rows.
- `crates/core/tests/multipart_keys.rs`: the prefix list; the key names the position its `orphan:` key names.
- `crates/custodian/tests/gc_reclaim_intent.rs`: 166 intents a commit. `gc_ledger_walk.rs`: a comment.
  `staged_repair.rs:959`: the staged pre-mark deletes the record, **now also for a fragment rebuilt in place**.

**Docs**: architecture views 05 (`:260`), 06 (`:44`, `:88`, `:100`), 08 (`:93`), 14 (`:151`), and an "as landed" note
in proposal 0016 (`:1336`).

## 4. How the four carry-forward items were closed

**1. GC settles after its window.**
- `settle_all` now runs after `OrphanWindow::read` and `record_resume_point` (`gc.rs:618-631`), as you tried.
- Regression: `d_a_move_back_past_the_grace_overlaps_a_gc_pass`. The move back is a real mover pass whose store drops only
  its deletes of the record, which is what an older custodian does. Its pre-mark lands before the `n`th GC call and its
  adoption before the `m`th, for every pair. With the old order it fails: `Repair Repair, older true, before calls 0 and
  5: a named fragment is gone`. `Reclaim` is left out and #1314 is named there.
- **The hole this order opened.** The window reads a `reclaiming` mark beside a record. `W` clears the mark. The pass then
  settles the position under a fresh mark and deletes the record. The resume arm looked only for the record, found none,
  and deleted the fragment inside its grace: `Repair Defer {"orphaned_at_millis":1000,"reclaiming":true} before GC's call
  Some(6): reclaimed by that very pass`. In the old order this took a second actor settling at the same time; now one
  cleared mark was enough. The resume arm now reads the mark after the record, as the lease arm does. It costs one keyed
  read per *resumed* delete, which only follows a pass that died part-way. No in-tree writer puts a `reclaiming` mark
  beside a record, so today it takes a mark written by hand.
- **Two tests had stopped guarding what they guarded**, because GC now settles later:
  - Swapping the lease arm's two reads failed no test any more. `f_the_move_settles_the_position_as_a_gc_pass_would_delete`
    now guards the order in both arms.
  - A mark wrongly written over a pending removal now does its harm one pass later.
    `i_a_removal_or_its_drain_overlaps_a_gc_pass` now runs that pass before the drain.
- The simulation's coverage leg needed a new definition of "GC sent its swap between the move's two commits": the pass
  now settles the position first and then sends its swap of the old mark, which loses. The wait for the answer is 32 half
  hops, up from 24, because the pass makes more calls before its swap.

**2. Mixed versions are ruled out in writing.** The rule stands in 08 (`:93`, section 8.7) and in `vacated.rs:34-40`. 05,
06, the 0016 note, `orphan_identity.rs`, `premark.rs` and the two test headers point to it. The claim that a leftover
record never costs a grace is gone everywhere, 14 included. The guards stay, described as extra care. I built no further
protection.

**3. Safeguards no test guarded.** Each of these fails when its safeguard is removed alone (§8):
- `require_absent(vacated:<P>)`: `h_a_refused_record_changes_under_a_move` now asserts that the move did not land over
  the refused record, and that the record is unchanged.
- The pins on a mark as young as the move, and on a `reclaiming` one: `f_a_mark_is_cleared_as_the_position_is_settled`,
  for the move's own second commit and for every call of a GC pass until it settles.
- Deleting the record at a fragment rebuilt in place: `i_a_fragment_rebuilt_in_place_ends_what_was_owed_there`, and the
  staged twin in `staged_repair.rs`.

**4. Wording.** Both `unsettled-vacated-mark` texts now say that the grace is counted from the move, so once it is over
the bytes may be reclaimed as soon as they are marked. Two neighbours promised the same thing, so I corrected them too:
GC's text for an unreadable mark (`vacated.rs:442`) and the doc of `MarkLeft`.

## 5. What a long run of pending removals does to settling

**It delays reclaim. It never shortens a grace.** While any `retire:bytes:` obligation is present, GC settles no record,
names each one it leaves (`skip-vacated-mark`, `retirement-owed`) and answers `Partial`. A mover's own `settle` does not
wait. A record under a `reclaiming` mark does not wait either, because the drain would wait for that reclaim in turn.

**Why it ends.** The retirement leg runs on every reconstruction pass and reaches each obligation once a lap. Draining
waits for no settlement record. The first GC pass that finds the ledger empty settles every record that can be settled.

**Where it does not end by itself.** An obligation the drain cannot finish without a human holds up settling until the
human comes; it is named on every lap. If removals arrive so steadily that every GC pass meets one, settling waits as
long as that lasts. The damage is storage, not data. Expired-lease garbage already waits on the same reading
(`gc.rs:926`).

## 6. Declaration (for the PR description)

> **Metadata format change, declared under ADR-0050.** This adds one record kind,
> `vacated:<dserver>:<chunk>:<index>`. A committed repair or evacuation writes one when nobody can read the `orphan:`
> mark at the position it vacates, because the mark does not decode or the store refuses to return it.
>
> **Do not run an older custodian on a store once this one has run on it.** No rolling upgrade, no rollback, and no move
> of an older custodian still in flight when the new one starts. An older custodian ignores the record and leaves it
> behind when it moves the fragment back or off again. Garbage collection may then act on that record's old timestamp: a
> later move's fragment can be reclaimed inside its grace, and a position a placement names can get an old mark. To go
> back to an older custodian, discard the store. ADR-0050 decision 1 counts this as a format change. Decision 7 allows
> one on these terms before the first production release, provided the release notes say so: please carry this into them.
>
> No shipped store refuses a value yet (#1282 makes them), so today a store holds such a record only where a move met a
> mark that does not decode.

The declaration says "once this one has run", which is stricter than "once a record may exist": an operator cannot easily
tell whether one does.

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

**(a) Genuine red? Yes.** The final test file over base production code, in a scratch copy: 15 failed, 5 passed.

| Test | On base |
|---|---|
| `a_pass_stops_between_the_move_and_its_mark` | `Repair Refused Defer Stops Before replaced false: reclaimed inside its grace` |
| `b_the_mark_changes_after_the_pass` | `Repair Refused Defer replaced at 0: reclaimed inside its grace` |
| `f_a_gc_pass_overlaps_the_moves_second_commit` | `Defer Repair Refused replaced Before before call 7: reclaimed by that very pass` |
| `f_the_mark_changes_during_a_gc_pass` | `Defer Repair Refused, then replaced before 1 and 1: reclaimed by that very pass` |
| `f_a_mark_is_cleared…`, `f_the_move_settles…` | base has no record to settle, so the setup's own check fails |
| `g_…`, four `h_…`, four `i_…` | base does nothing with a record it does not know |
| `c_…` and four `d_…` | green on base and with the patch |

The first four rows are the defect in the issue. The other red rows are red because base does not know the record, not
because it loses a fragment. **What shows that those tests guard against loss is the table of removed safeguards below.**
(c) is green on base by the brief's design. The (d) tests guard against a wrong fix, so they are no red→green proof.

**Simulation, red on base at the gate's 50 seeds:**
- Campaign leg, seed 1798246081262302971: `GC at 1000000 (Undecodable, Replaced at 40, Around { answer: 8, rival: false,
  stops: None, gc: None, stray: false }: [ReadMark, Adopted, Changed])`
- Coverage leg, seed 1798246081262316787: `GC at 1000000 (Refused, Replaced at 17, Around { answer: 0, … gc: None, … }:
  [ReadMark, Adopted, ReadMark, Changed])`

**The GC-overlap arm alone, on base, with the mark changed under the move** (a throwaway probe over `race`, not shipped):
- Refused mark replaced at half hop 11, 12, 13 or 14: 30 of 48 GC starts are red, each. The same runs with no GC pass
  are green, so the red is this arm's own. Replaced at 8 to 10, before the move has read the mark: 0 of 48.
- `gone before GC at 1000000 (Refused, Replaced at 11, Around { answer: 32, rival: false, stops: None, gc: Some(11), stray:
  false }: [GcBegan, ReadMark, Changed, Adopted, GcSwapped { landed: true }, GcEnded, ReadMark, Marked { landed: true }])`
- With the mark *cleared* instead, 0 of 48: under `Defer` base's GC does nothing at a position with no mark.

With the patch both legs pass at 50 seeds, and the campaign leg passed 2,000.

**(b) Production path? Yes.** Every pass in the named test, mover and GC alike, is a real `reconcile_step`, and so is the
drain. What is simulated:
- The store is real in-memory redb behind a wrapper that returns production's `ValueCeilingExceeded`, because no shipped
  store refuses a value yet. The undecodable half needs no such wrapper.
- The older custodian is this one's mover with its deletes of the record dropped. An older binary was not run.
- The leftover record, the removal and the `part:` record are written by the test. The last two are checked with
  production's own decoders.
- In the seeded property the second mover is simulated, as on base. The (d) tests cover the real one.

**(c) Fixture includes the fault? Yes.** The damaged mark, the refused record and the pending obligation are in the
store. The store really fails every call after the landed commit, or loses its answer. The other writer's commit really
lands, before each call in turn. The simulation asserts that every schedule it is about is reached.

**Safeguards removed one at a time, on this round's tree.** The unmutated control is green.

| Removed or changed | Caught by |
|---|---|
| **The four from the carry-forward** | |
| `require_absent(vacated:<P>)` in `Debt::owe` | `h_a_refused_record_changes_under_a_move`: `it landed over the refused record` |
| Pin on a mark as young as the move | `f_a_mark_is_cleared…`: `never reclaimed` |
| Pin on a `reclaiming` mark | `f_a_mark_is_cleared…`: `never reclaimed`, `f_the_move_settles…` |
| Record deleted at a fragment rebuilt in place | `i_a_fragment_rebuilt_in_place…`; staged twin: `the_premark_ends_what…` |
| **The read order** | |
| GC settles before its window | `d_a_move_back_past_the_grace…` |
| Resume ignores the mark | `f_a_mark_is_cleared…`, `f_the_move_settles…` |
| Resume reads the mark before the record | `f_the_move_settles…` |
| Lease arm reads the mark before the record | `f_the_move_settles…` |
| Resume ignores the record | `f_the_move_settles…`, unit |
| Lease arm ignores the record | `f_the_move_settles…`, (g), unit |
| Lease arm ignores the mark | nine tests |
| Swap ignores the record | two of (h), unit |
| **The rest of GC's part** | |
| Settling does not require the record | `d_a_second_move_overlaps…` |
| Committed pre-mark keeps the record | two of (d), `i_a_fragment_rebuilt…` |
| GC does not wait for a removal | both `i_a_removal…`, unit |
| Obligations read before the reference classes | `i_a_removal_or_its_drain…` |
| A record under a `reclaiming` mark waits too | unit only |
| GC ignores the placements | (g), `i_a_removal_or_its_drain…`, unit |
| GC ignores the staged class | `i_a_staged_part…` |
| `settled.any`, `settlement_held`, `settled.waiting` | (g), each alone |

The safeguards in `adopt` and in the movers' early check did not change this round. I did not remove those again; the
results are in `iteration-v3/build-notes.md` §8. The simulation no longer notices a swap that ignores the record, because
GC now settles first; the tests named above do.

## 9. What is left open

- **#1314**, as in §1.
- **Adoptions over `MAX_BATCH_OPS`** need the follow-up issue you named. On base an ordinary move crosses 500 operations at
  125 fragments. A move that writes a record beside an undecodable mark for each fragment crosses it at 100. I added no
  check.
- **A `reclaiming` mark cleared too late.** Once GC has settled a record under a `reclaiming` mark it may finish that
  reclaim at once, as Design §3 asks. Whoever clears the mark after that gets no grace for the fragment.
- **A record that does not decode** is never rewritten. It holds the fragment until a human deals with it. If the
  human clears it while the mark is cleared or old, the grace is lost: nothing else says when the move was.
- **Test time.** The two seeded tests take about 82 s at 50 seeds, as before. The named test takes 15 s.

## 10. Alternatives rejected

- **No record; GC re-reads the mark before it deletes.** It cannot work. A mark stamped at 1,000 looks the same whether it
  is stale or its grace is over, and a cleared mark leaves nothing to read. (a) and (b) stay open.
- **Settle before the window, and hold what the pass settled** (the adversary's trial). It also works, but the pass must
  remember every position it settled, so its memory grows with the number of records. Settling later needs no memory.
- **Close the resume hole by not settling under a mark the window saw as `reclaiming`.** The record would then stand
  until the mark goes, and GC does not finish the reclaim while it stands: a deadlock.
- **Hold the move over any unreadable mark**, as the staged re-place does. A damaged chunk would stay unrepaired until a
  human came, which #1281 rejected.
- **Load every record into memory as a protection set.** The brief rules it out. The walk holds at most 512.
- **Keep 250 intents a commit.** An intent is now three operations, so 250 make 750, over the 500 of `MAX_BATCH_OPS`. At
  166, a pass makes about 1.5 times as many intent commits.

**Cost in steady state:** one more paged read per GC pass, two reads by key per resumed delete, two per expired-lease
delete, one per fragment a mover moves. Only over an unreadable mark does a move also pay one read before its commit, and
one more precondition and one more put in it.

## 11. Checks, and what I did not do

- `cargo xtask ci` on the final tree: "all checks passed" (formatter, clippy, tests, simulation at 50 seeds, docs lint,
  typos, unused dependencies, `cargo deny`). The diff of that tree has the same SHA-256 as `patch.diff`, `041a6915…`.
- `patch.diff` applies to a clean `bd13ee0` with no whitespace error and reproduces the tested tree, all 23 files.
- The full custodian suite and the simulation, which had not been run with the item 1 fix at sign-off, both pass with it.
- The base run of the named test used the final file. The simulation's base run and the overlap probe used the final
  schedule. Every row of the safeguards table in §8 was run on the final production code.
- Single tests ran through `cargo test` under an explicit timeout. The gate runs the same files.
- Self-review against the target's rubric: one clock per move and per pass; no global state; every new await is a store call under
  the store's own bound; damaged values are contained and never rewritten (ADR-0045); docs are in the same patch.
- I started from `iteration-v3/patch.diff`, because the carry-forward says to keep the design, and read that round's review
  files. One read, of `session-carry-forward` together with the batch review, was denied by the sandbox. I did not retry
  it: `brief.md` carries the same sign-off text.
- No external dependency was missing. Nothing was committed, pushed or opened.
- Four scratch directories of mine are still there: `pdca-builder-1311-{mut,base,v3,check}` under `$PDCA_SCRATCH`. My `rm`
  of them was denied, and I left it at that. They are throwaway copies and build caches and can be deleted.
