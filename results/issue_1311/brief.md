# Brief — issue 1311 / vacated-mark-settlement-survives-a-crash

- **Slug:** vacated-mark-settlement-survives-a-crash
- **Track:** alpha
- **Defect:** when a repair or evacuation moves a fragment, its commit also marks the position it
  vacates, so GC keeps the old bytes for a grace period. If the store refuses to return the mark that
  is already there, the move lands without marking the position (`crates/custodian/src/premark.rs:607`)
  and settles the mark in a second commit (`settle`, `:655`). Nothing durable says the second commit
  is still owed. So the vacated fragment can lose its grace, or never be reclaimed, when:
  - the refused mark was replaced or cleared before the move landed, and the pass stops between the
    two commits;
  - a GC pass overlaps the two commits, after the mark was replaced by an old one;
  - the mark is **still refused** when `settle` reads it (`:676`), and an operator later clears it or
    writes an old one. This needs no crash and no race: it is the ordinary repair of a damaged mark.
- **Success criterion:** however a move ends, the fragment it vacates keeps its whole grace, counted
  from the move, and is reclaimed after it. `crates/custodian/tests/vacated_mark_settlement.rs`
  passes, RED on the base and GREEN with the change. It drives `reconcile_step` over a wrapper on
  in-memory redb that refuses values over 100,000 bytes, for both movers (a reconstruction and a
  rebalance):
  (a) **the pass stops between the commits:** another writer replaces the refused mark with one whose
  grace is long over, or clears it, just before the move lands. Every store call after the move's
  commit then fails, until the pass has ended. The same with the move's commit landing but answering
  `CommitUnknownResult`. Later passes run on a healthy store: one millisecond before the grace ends
  the fragment is still there, and after it the fragment and its mark are gone;
  (b) **the operator repairs the mark after the pass:** the mark is still refused when the pass ends,
  and is later cleared, or replaced by an old one. Same guarantee;
  (c) **while the mark stays refused:** the move still lands, the mark is unchanged byte for byte, the
  fragment is kept however long that lasts, and the mark is named to the operator;
  (d) **the fragment moves back first:** after (a) with the mark cleared, a second move returns the
  fragment to the position before anything has settled it. GC never deletes it, past the grace
  included, and no mark is left on the position. This holds in every order under
  `ExpiredPendingPolicy::Defer`, the default, and under `Reclaim` when no GC pass overlaps the second
  move; that overlap is #1314 (Scope);
  (e) **nothing is left over:** at the end of (a), (b) and (d) the store holds no row it would not
  hold after the same move with a readable mark;
  (f) **an expired lease does not cut the grace short:** the chunk still holds an expired `pending:`
  entry and GC runs under `Reclaim`. The mark is cleared, or replaced by an old one, just before the
  move lands. A GC pass then starts, and the move's second commit lands inside it. Run it once for
  each store call the pass makes, the commit landing just before that call. Every time the fragment is
  still there one millisecond before the grace ends, and gone after it.
  Seeded simulation (`crates/dst/tests/custodian.rs`, the property at `:9393`) gains two arms: the
  pass stops between the commits, and a GC pass overlaps them, starting anywhere from before the move
  lands to after the mark is settled. Both stay under `Defer`: under `Reclaim`, a pass that starts
  before the move lands can meet #1314. Its coverage leg shows that both windows are reached.
  `cargo xtask ci` is green.
- **Falsifiability:** RED on the plain cargo runner. On the base, (a) and (b) lose the fragment early
  when the mark was replaced and keep it for ever when it was cleared. The issue reproduced (a) by
  removing the `settle` call. Plan reproduced (b) on `bd13ee0`, for both movers: with the mark cleared
  after the pass, the fragment was still there after 30 graces of GC passes; with an old mark written,
  it was gone one millisecond before its grace ended. (f) is red by reading: with the mark cleared, the
  base's GC finds none in its window, the second commit writes one, and GC deletes on the old reading
  (`crates/custodian/src/gc.rs:873-912`). (c) is green before and after, and guards against a
  regression. The simulation arms are red on the base under `--cfg madsim`, which C4-ci runs; quote that red in
  `build-notes.md`, because the verify gate runs only the new test file.
- **Production reach:** no shipped store refuses a value yet; only the test wrappers do. #1282 makes
  the stores refuse, and depends on this. The code runs in the shipped movers and in GC.
- **Invariant to restore:** every durable byte is at every instant either protected by a record that
  names it, or evidenced for reclamation, and every state has an actor that exits it in bounded time.
  Here: from the commit that stops naming a position until its fragment is gone, the store itself
  shows that the fragment is owed its grace. No process has to remember it. Sources:
  `docs/principles.md` §5 C-1 and §6 (storage lifecycle); proposal 0016 (`0016:670`, `:1224-1226`);
  ADR-0045 decision 3 (a mark nobody can read is never overwritten).
- **Repo + branch target:** getwyrd/wyrd @ main
- **Conflicts with:** 1303
- **Ordering note:** both edit `rebalance.rs` and `06-runtime-view.md`. Neither needs the other. 1312
  shares no file with it. #1282 depends on this one.
- **Surfaces:** data
- **Difficulty:** high
- **Size budget:** accepted — the record, the cleanup hold and the settling only protect data together
- **Do model:** opus
- **Scope:** the window in which a vacated fragment's grace is owed but nothing durable says so, for
  the committed movers, together with everything that may then delete the fragment or reuse the
  position. / out of scope: withholding the move when the mark is refused (#1281 rejected that: a
  damaged chunk would stay unrepaired); overwriting a mark that is still refused; the staged
  re-place's own vacated marks, which it withholds on (`reconstruction/staged.rs:350`); an in-place
  repair behind a late commit (#1100); settling the pre-marks of aborted moves (#825); a new
  `MetadataStore` operation; whether a fragment under a mark that stays unreadable should be reclaimed
  without an operator (#811 would change that rule; (c) keeps today's); a GC pass
  under `Reclaim` that deletes a fragment some move has just **placed** (#1314: it happens on the base
  with any move and any mark, so a durable settlement cannot close it); making stores refuse (#1282).
- **Repro instruction:** run `a_vacated_mark_changes_under_a_move`
  (`crates/custodian/tests/oversized_value_readers.rs:1700`) with the `settle` call removed from
  `adopt` (`premark.rs:619`). The fragment is gone one millisecond before its grace ends, or stays
  with no mark.
- **External dependencies:** none
- **Test file:** `crates/custodian/tests/vacated_mark_settlement.rs` (NEW). It must be the only file
  this patch adds under any `tests/` directory: the verify gate runs every added one as a test of its
  own, a shared helper module included. So it carries its own small store and fleet. It must not name
  a symbol this patch adds, or the red leg will not compile; check (e) by comparing the store's rows.
- **Citations expected:** path:line on the target branch for every change. Peers: `retirement_draining`
  (`crates/custodian/src/gc.rs:951`) and the `retirement_owed` hold (`:861-874`) are how GC
  already waits on another record, whatever that record's value; `desired_dserver_key`
  (`crates/core/src/metadata.rs:476`) is a key two crates share.
- **Prior-art check (triage cycles):** searched by file path (`premark.rs`, `gc.rs`, `staged.rs`) in
  merged history, open PRs and closed unmerged PRs, on `bd13ee0`. No earlier attempt. #1281 (merged as
  PR #1313) added `settle` and left this gap on purpose, with `// deferred: #1311` at
  `premark.rs:123` and `:606`.
- **Disposition hint:** likely-fix

## Design

**§1. A durable record, written by the move's own commit.** For each vacated mark the store refused,
the adoption also writes one small record, under a key prefix of its own, that names the position and
carries the mark the adoption would have written there. A refused read gives no bytes to require and
the trait has no other precondition, so no single commit can both land the move and pin the mark. Name
the prefix in core beside `orphan_key`, disjoint from every other prefix (list: `multipart.rs:76`).

**§2. What must hold while a record stands.**

1. **No GC path deletes a fragment at that position.** For a marked fragment, the swap to `reclaiming`
   (`gc.rs:738`) must itself require that no record stands. A check made earlier in the pass is not
   enough, because the move can land in between. The expired-lease path (`gc.rs:912`) deletes with no
   commit of its own, so there the order of the reads is what protects the fragment: the reference set
   (`gc.rs:560`), then the record for this position by its key, then **the mark at this position again,
   by its key**. It deletes only if both are absent. The mark from the window (`gc.rs:596`) will not
   do: settling writes the mark and removes the record in one commit, so a pass that read its window
   before that commit and the record after it would see neither. Read in the order above, a missing
   record means either that the debt was settled, and its mark is there to be read, or that none was
   owed yet, and then the reference set still names the position. A fragment held by either read is
   judged again by the next pass, and this pass is not `Satisfied`.
   Look records up one position at a time; never load all of them into memory (0016 decision 4.2 sets
   that rule for retirement obligations, for the same reason). Do not copy `retirement_owed`'s one
   read of the whole prefix before the window either: it is safe, but one mark that stays refused would
   then hold all expired-lease garbage in the fleet.
2. **A move back to the position ends the debt in its own pre-mark commit**, for the committed movers
   (`premark.rs:495`) and the staged one (`staged.rs:570`). The pre-mark is a fresh mark, so nothing
   is owed any more. Without this, a record from an earlier vacating could stand over a live fragment.
3. **Its presence is what counts.** A record that does not decode, or that the store refuses, holds
   the fragment and is named. It is never rewritten.

**§3. Who finishes it.** The move tries at once, as today. Whatever it leaves, the GC pass finishes,
because GC is what the debt protects against. One commit, conditioned on the exact bytes of the record
and of the mark as read, does the following and removes the record:

| The mark now | What is done |
|---|---|
| absent, or older than the move | write the mark the record carries |
| as young as the move, or younger | leave it |
| `reclaiming` | leave it, as today |
| still refused, or does not decode | nothing; the record stands and the mark is named |

A mark is never written on a position a placement names. If the reference set or the staged class
protects the position, or either set is incomplete, write no mark and leave the record: the set may be
older than the move that wrote it, so deleting the record could drop a debt that is still owed. Read
the records in bounded pages, and never let ones that cannot be finished yet keep later ones from
being reached.

**§4. Answers.** A mark that stays refused must not change what GC answers today. A pass that settles
a mark is not `Satisfied`.

**§5. Upgrade and restore.** This is a new kind of record, and an older custodian does not know it.
Such a custodian ignores the record and behaves as today, gap included; it misreads nothing. ADR-0050
decision 1 counts a change an older reader could lose as a format change, and its decision 7 allows
one without that machinery before the first production release if it is declared. Say so in
`build-notes.md`, for the PR description. A metadata restore brings the record back with the same
image as the placement and the mark it belongs to, so it says no more than a restored mark does today.
Confirm that against `restore.rs`.

**§6. Alternatives rejected.** Documenting the gap only: C-1 forbids accepting early reclaim or a
permanent leak as a cost, and #1282 makes both reachable. Queueing a repair instead: the next
reconstruction finds the chunk whole and drops the entry, and GC would not wait for it.

If §2 or §3 turns out to be wrong in the code, stop and say so in `build-notes.md` as a NEEDS-HUMAN
item. Do not narrow the guarantee quietly.

## Notes for Do

- `build-notes.md` opens with the argument that no order of the move, GC, a second move and another
  writer of the mark leaves the fragment without its grace or without an end. Include the case where
  the mark goes from absent, to a second mover's pre-mark, and back to absent. The argument covers
  `Reclaim` too, apart from #1314: name that exception and nothing wider.
- Put `// deferred: #1314` at the expired-lease delete (`gc.rs:873`), and correct the comment there: it
  argues only for fragments that stop being named after the reference set was read.
- List every place that deletes a fragment or writes an `orphan:` key, with what a standing record
  means there. The post-restore pass (`restore.rs:865`), the retirement drains and the
  orphan-identity cleanup write or delete marks too.
- One existing test compares every row of a refused run with an undecodable run
  (`a_committed_move_leaves_a_vacated_mark`, `oversized_value_readers.rs:1670`). The refused run now
  leaves one more row while the mark stays refused. Allow exactly that row, as `vacated_marks_left`
  already does for the event. Keep every other assertion in the `a_vacated_mark*` tests.
- Remove both `// deferred: #1311` markers. Correct the passages that describe the gap: the module
  doc of `premark.rs:117-123`, the comment at `rebalance.rs:669-673`, and the
  `unsettled-vacated-mark` texts in `rebalance.rs:915` and `reconstruction.rs:1780`. They say GC may
  reclaim early or keep the bytes for ever.
- Update the comment on the size of an intent commit (`gc.rs:182`) for the added precondition.
- Architecture document, same PR (`AGENTS.md`, "Docs currency"): `06-runtime-view.md` describes the
  second commit, its gap and GC's swap, and gains the new record. `05-building-block-view.md` (record
  types and their prefixes) and `08-crosscutting-concepts.md:93` (how an orphan mark evolves) name it
  too. Proposal 0016 decision 4.2 gets a short "as landed" note, like the ones already there. `14-threat-model.md` needs no
  exception once this lands; add the settlement to its "Premature GC" test row (`:151`).

## STOP discipline

Draft only until Check sign-off. A draft PR may be opened for CI. It must not be marked ready.

Plan-review response: both accepted. Finding 1: §2.1 now fixes the order of the reads, and (f) tests
it under `Reclaim`. Finding 2: a real bug, but not this one. Plan reproduced it on `bd13ee0` with an
ordinary rebalance move, no refused mark and no move back, and filed it as #1314; (d), Scope and the
notes now name it as the one exception.

## Iteration 1 — carry-forward (from the previous attempt)
- Sign-off rationale: The settlement-record design is right: keep it. No independent review has run yet (Codex login revoked), so the reviewers see this patch for the first time next round. Close these three gaps; each was reproduced at sign-off. 1. A vacated mark that is READABLE but does not decode still loses the grace (`Vacated::Undecodable` in `adopt`, `crates/custodian/src/premark.rs:626`). With the mark `no mark`, for both movers under `Defer`: replaced by an old mark after the move, the fragment is gone 2 ms after the move; cleared, it is still there after 30 graces with no mark. In that arm also write the settlement record, in the same commit, keeping the `require` on the mark's exact bytes and never rewriting the mark. This widens the brief's Design §1, which asks for a record only for a refused mark; the success criterion ("however a move ends") covers it. - Test it for both movers, replaced and cleared, in `vacated_mark_settlement.rs`: kept one millisecond before the grace ends, gone after it, no row left over. - An undecodable run now leaves the same extra row as a refused one, so adjust the row comparison in `oversized_value_readers.rs` (`a_committed_move_leaves_a_vacated_mark`). - Update the comments and design docs that say only a refused mark leaves a record, and check that the comment at `crates/custodian/src/gc.rs:933-937` is then true. 2. The GC-overlap simulation arm detects nothing of its own (`crates/dst/tests/custodian.rs:9917`). On base production code, 0 of 384 overlap runs went red with the mark changed under the move; the runs that do go red also go red with no GC pass. Delay the answer to the move's commit in the GC walk, as `rival` already does (the adversary got red on base with 16 half hops). Make the coverage leg assert that GC attempted its swap between the move's two commits, not only that the pass began and ended around them. Quote the base red of this arm, with the mark changed under the move, in `build-notes.md`. 3. No test checks what GC answers. With `settled.any`, `sweep.settlement_held` and `settled.waiting` (`crates/custodian/src/gc.rs:682`, `:690`, `:691`) all removed, every wyrd-custodian test still passes. Assert the answer of a pass that only settles a record, one that only holds an expired-lease fragment, and one that only leaves a waiting record. Minor, while there: the operator text for an unreadable settlement record (`rebalance.rs:924`, `reconstruction.rs:1789`) says a GC pass will mark the bytes, but GC never settles such a record.
- Sign-off session carry-forward (captured live, before §9 flattened it):
  The settlement-record design is right: keep it. No independent review has run yet (Codex login revoked), so the reviewers see this patch for the first time next round. Close these three gaps; each was reproduced at sign-off.

  1. A vacated mark that is READABLE but does not decode still loses the grace (`Vacated::Undecodable` in `adopt`, `crates/custodian/src/premark.rs:626`). With the mark `no mark`, for both movers under `Defer`: replaced by an old mark after the move, the fragment is gone 2 ms after the move; cleared, it is still there after 30 graces with no mark. In that arm also write the settlement record, in the same commit, keeping the `require` on the mark's exact bytes and never rewriting the mark. This widens the brief's Design §1, which asks for a record only for a refused mark; the success criterion ("however a move ends") covers it.
     - Test it for both movers, replaced and cleared, in `vacated_mark_settlement.rs`: kept one millisecond before the grace ends, gone after it, no row left over.
     - An undecodable run now leaves the same extra row as a refused one, so adjust the row comparison in `oversized_value_readers.rs` (`a_committed_move_leaves_a_vacated_mark`).
     - Update the comments and design docs that say only a refused mark leaves a record, and check that the comment at `crates/custodian/src/gc.rs:933-937` is then true.

  2. The GC-overlap simulation arm detects nothing of its own (`crates/dst/tests/custodian.rs:9917`). On base production code, 0 of 384 overlap runs went red with the mark changed under the move; the runs that do go red also go red with no GC pass. Delay the answer to the move's commit in the GC walk, as `rival` already does (the adversary got red on base with 16 half hops). Make the coverage leg assert that GC attempted its swap between the move's two commits, not only that the pass began and ended around them. Quote the base red of this arm, with the mark changed under the move, in `build-notes.md`.

  3. No test checks what GC answers. With `settled.any`, `sweep.settlement_held` and `settled.waiting` (`crates/custodian/src/gc.rs:682`, `:690`, `:691`) all removed, every wyrd-custodian test still passes. Assert the answer of a pass that only settles a record, one that only holds an expired-lease fragment, and one that only leaves a waiting record.

  Minor, while there: the operator text for an unreadable settlement record (`rebalance.rs:924`, `reconstruction.rs:1789`) says a GC pass will mark the bytes, but GC never settles such a record.
- Failing gate: T4 batched multi-pass rubric review (3x codex, union, triaged) — review-branch: only 0/3 passes produced a usable result after one retry — refusing to certify a thinner union. Re-run wh
- Full previous attempt preserved in `iteration-v1/` (patch.diff, build-notes.md, SUMMARY.md, check-*).
- Address the above; do NOT re-attempt the rejected approach unchanged. Satisfy the brief's Success criterion (the end result).

## Iteration 2 — carry-forward (from the previous attempt)
- Sign-off rationale: The settlement-record design is right: keep it. Everything #1282 needs must be done in this change, so the first item cannot be deferred. Close these; 1 and 2 were reproduced at sign-off. 1. Mark AND standing settlement record both refused by the store: HOLD THE MOVE (human's decision). Today `Debt::owe` (`crates/custodian/src/vacated.rs:163-170`) adds neither a precondition nor a record, and `adopt` (`crates/custodian/src/premark.rs:592-665`) still commits. With the mark replaced by an old one and the record cleared just before the move lands, both movers, under both policies, lose the fragment 1 ms after the move. - When the vacated mark is unreadable and the store refuses the record standing at that position, do not commit the adoption. The placement, the mark and the record stay as they are, the record is named to the operator as NEEDS-HUMAN, and the pass does not answer `Satisfied`. Precedent: the staged re-place withholds over an unreadable vacated mark (`reconstruction/staged.rs:342-363`). - Nothing else changes: a move over a refused mark with no record, or with a readable one, still lands (#1281). A record that is returned but does not decode is pinned by its bytes, and that case is already safe. Never rewrite either value (ADR-0045 decision 3). - Test both movers and both policies: mark and record refused, both changed just before the move would land; the fragment is never lost inside its grace. Once an operator has cleared the record, a later pass makes the move. Leg (h) now expects the move to land over a refused record: change that case only. - Update the comments and design docs that say the move lands and leaves such a record (`MarkLeft::Unrecorded`, the module docs, the operator texts). 2. GC settles a leftover record while a removal is still pending (`settle_all`, `crates/custodian/src/vacated.rs:298-304`). With a stale record at a position (left through a custodian rollback), the object's root gone and `retire:bytes:g:<inode>:<version>` installed but not drained, one GC pass writes the old stamp and deletes the fragment at once. Without the record the fragment is kept. - Leave the record waiting (`Partial`) while `retirement_owed` is true. A trial at sign-off did this and passed every wyrd-custodian test. Read `retirement_owed` after both reference classes, and only once a record that could be settled is found: an unconditional read breaks `d_a_draining_retirement_protects_by_keyed_lookup` and `e_gc_reads_its_reference_set_before_it_reads_for_an_obligation`. - Say in `build-notes.md` what a long run of pending removals does to settling, and why it still ends. - Add this case as a test. Correct the claims at `orphan_identity.rs:160-161` and `vacated.rs:28`. 3. No test covers the staged class in `settle_all` (`vacated.rs:300`): with that check disabled, every wyrd-custodian test passes. Add the case: a `part:` record still names the position, the mark is cleared, and GC writes no mark and answers `Partial`. Out of scope, for a follow-up issue: an adoption over `MAX_BATCH_OPS` (`premark.rs:640`). Ordinary moves already pass the limit at 125 fragments on the base, and #1282 does not need it. Do not add a limit check here.
- Sign-off session carry-forward (captured live, before §9 flattened it):
  The settlement-record design is right: keep it. Everything #1282 needs must be done in this change, so the first item cannot be deferred. Close these; 1 and 2 were reproduced at sign-off.

  1. Mark AND standing settlement record both refused by the store: HOLD THE MOVE (human's decision). Today `Debt::owe` (`crates/custodian/src/vacated.rs:163-170`) adds neither a precondition nor a record, and `adopt` (`crates/custodian/src/premark.rs:592-665`) still commits. With the mark replaced by an old one and the record cleared just before the move lands, both movers, under both policies, lose the fragment 1 ms after the move.
     - When the vacated mark is unreadable and the store refuses the record standing at that position, do not commit the adoption. The placement, the mark and the record stay as they are, the record is named to the operator as NEEDS-HUMAN, and the pass does not answer `Satisfied`. Precedent: the staged re-place withholds over an unreadable vacated mark (`reconstruction/staged.rs:342-363`).
     - Nothing else changes: a move over a refused mark with no record, or with a readable one, still lands (#1281). A record that is returned but does not decode is pinned by its bytes, and that case is already safe. Never rewrite either value (ADR-0045 decision 3).
     - Test both movers and both policies: mark and record refused, both changed just before the move would land; the fragment is never lost inside its grace. Once an operator has cleared the record, a later pass makes the move. Leg (h) now expects the move to land over a refused record: change that case only.
     - Update the comments and design docs that say the move lands and leaves such a record (`MarkLeft::Unrecorded`, the module docs, the operator texts).

  2. GC settles a leftover record while a removal is still pending (`settle_all`, `crates/custodian/src/vacated.rs:298-304`). With a stale record at a position (left through a custodian rollback), the object's root gone and `retire:bytes:g:<inode>:<version>` installed but not drained, one GC pass writes the old stamp and deletes the fragment at once. Without the record the fragment is kept.
     - Leave the record waiting (`Partial`) while `retirement_owed` is true. A trial at sign-off did this and passed every wyrd-custodian test. Read `retirement_owed` after both reference classes, and only once a record that could be settled is found: an unconditional read breaks `d_a_draining_retirement_protects_by_keyed_lookup` and `e_gc_reads_its_reference_set_before_it_reads_for_an_obligation`.
     - Say in `build-notes.md` what a long run of pending removals does to settling, and why it still ends.
     - Add this case as a test. Correct the claims at `orphan_identity.rs:160-161` and `vacated.rs:28`.

  3. No test covers the staged class in `settle_all` (`vacated.rs:300`): with that check disabled, every wyrd-custodian test passes. Add the case: a `part:` record still names the position, the mark is cleared, and GC writes no mark and answers `Partial`.

  Out of scope, for a follow-up issue: an adoption over `MAX_BATCH_OPS` (`premark.rs:640`). Ordinary moves already pass the limit at 125 fragments on the base, and #1282 does not need it. Do not add a limit check here.
- Failing gate: T4 batched multi-pass rubric review (3x codex, union, triaged) — review-branch: 4 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_1311/review-
- Full previous attempt preserved in `iteration-v2/` (patch.diff, build-notes.md, SUMMARY.md, check-*).
- Address the above; do NOT re-attempt the rejected approach unchanged. Satisfy the brief's Success criterion (the end result).

## Iteration 3 — carry-forward (from the previous attempt)
- Sign-off rationale: The settlement-record design is right: keep it. The success criterion holds when every custodian is current. What is left comes from an older custodian on the same store, plus tests and wording. Keep this round small: close the four items below and add nothing else. 1. GC deletes a LIVE fragment when an older custodian's move back overlaps the pass (the red T4 finding; reproduced at sign-off). A record stands, its mark is cleared and its grace is over. GC reads the placements, then an older mover pre-marks, adopts and deletes its pre-mark without deleting the record. `settle_all` (`crates/custodian/src/vacated.rs:377`) writes the old stamp, and the same pass reclaims under it. Under `Defer` this lost the fragment at 4 of 12 landing points; a mover that deletes the record lost none. - Fix: in `reconcile` (`crates/custodian/src/gc.rs:607`), call `settle_all` AFTER `OrphanWindow::read` and `record_resume_point`, not before. A pass then never reclaims under a mark it has just settled. Tried at sign-off: no loss under `Defer` at any landing point, and all 16 tests in `vacated_mark_settlement.rs` passed. The full custodian suite, the simulation and `cargo xtask ci` were NOT run with it, so run them. - Re-argue the read order for the swap, resume and expired-lease arms in `build-notes.md`, and correct the comments that say settling comes before the window (`gc.rs`, the docs of `settle_all`, `06-runtime-view.md`). - Add the regression to `vacated_mark_settlement.rs`: the older move back (pre-mark, then adoption, record left standing) lands before each store call of a GC pass, under `Defer`, and the live fragment is never deleted. Under `Reclaim` the overlap can still meet #1314: leave that out and name it. 2. Mixed versions: ruled out in writing (human's decision). Before the first production release, an older custodian must not run on a store once a settlement record may exist: no rolling upgrade, no rollback, no older move still in flight. Do not build further protection for it. - Why it is needed: item 1 does not close every case. With an old record standing, an older custodian vacates the position over a mark that does not decode; once the mark is cleared, GC settles on the old stamp, and the fragment is gone 1 ms after the move (reproduced; without the record it is kept). Item 1 can also leave the old mark on a position a placement names. - Correct the claims that a leftover record never costs a fragment its grace: `vacated.rs:35-47`, `:306-310`, `orphan_identity.rs:149-166`, `08-crosscutting-concepts.md:93`, and `05-`, `06-`, `14-` and the 0016 note where they say the same. State the rule there, and keep the existing guards, described as extra care and not as support for mixed versions. - Put the rule in the format-change declaration in `build-notes.md` §6, for the PR description. ADR-0050 decision 7 allows a format change by discarding stores if the release notes say so. 3. Safeguards no test guards. Each was removed alone at sign-off, and every wyrd-custodian test still passed. Add a test that fails without each: - `require_absent(vacated:<P>)` in `Debt::owe` (`vacated.rs:176`). `h_a_refused_record_changes_under_a_move` reaches this schedule but leaves its loop with no assertion when the move has landed (`vacated_mark_settlement.rs:1291-1293`): assert there that it did not land over the refused record. - the pin on a mark as young as the move, in `Debt::settling` (`vacated.rs:203-207`). - the pin on a `reclaiming` mark (`vacated.rs:211`). - deleting the record at a fragment rebuilt in place (`premark.rs:568`). The staged twin (`reconstruction/staged.rs:582`) was reported by the adversary only, not checked at sign-off: cover it too. 4. Wording: the `unsettled-vacated-mark` texts (`rebalance.rs:953`, `reconstruction.rs:1823`) promise a whole grace after GC marks the bytes. The grace is counted from the move, so they may be reclaimed as soon as GC marks them. Say that. Out of scope, unchanged: #1314, and adoptions over `MAX_BATCH_OPS` (follow-up issue). Size: kept whole, as the brief already accepts.
- Sign-off session carry-forward (captured live, before §9 flattened it):
  The settlement-record design is right: keep it. The success criterion holds when every custodian is current. What is left comes from an older custodian on the same store, plus tests and wording. Keep this round small: close the four items below and add nothing else.

  1. GC deletes a LIVE fragment when an older custodian's move back overlaps the pass (the red T4 finding; reproduced at sign-off). A record stands, its mark is cleared and its grace is over. GC reads the placements, then an older mover pre-marks, adopts and deletes its pre-mark without deleting the record. `settle_all` (`crates/custodian/src/vacated.rs:377`) writes the old stamp, and the same pass reclaims under it. Under `Defer` this lost the fragment at 4 of 12 landing points; a mover that deletes the record lost none.
     - Fix: in `reconcile` (`crates/custodian/src/gc.rs:607`), call `settle_all` AFTER `OrphanWindow::read` and `record_resume_point`, not before. A pass then never reclaims under a mark it has just settled. Tried at sign-off: no loss under `Defer` at any landing point, and all 16 tests in `vacated_mark_settlement.rs` passed. The full custodian suite, the simulation and `cargo xtask ci` were NOT run with it, so run them.
     - Re-argue the read order for the swap, resume and expired-lease arms in `build-notes.md`, and correct the comments that say settling comes before the window (`gc.rs`, the docs of `settle_all`, `06-runtime-view.md`).
     - Add the regression to `vacated_mark_settlement.rs`: the older move back (pre-mark, then adoption, record left standing) lands before each store call of a GC pass, under `Defer`, and the live fragment is never deleted. Under `Reclaim` the overlap can still meet #1314: leave that out and name it.

  2. Mixed versions: ruled out in writing (human's decision). Before the first production release, an older custodian must not run on a store once a settlement record may exist: no rolling upgrade, no rollback, no older move still in flight. Do not build further protection for it.
     - Why it is needed: item 1 does not close every case. With an old record standing, an older custodian vacates the position over a mark that does not decode; once the mark is cleared, GC settles on the old stamp, and the fragment is gone 1 ms after the move (reproduced; without the record it is kept). Item 1 can also leave the old mark on a position a placement names.
     - Correct the claims that a leftover record never costs a fragment its grace: `vacated.rs:35-47`, `:306-310`, `orphan_identity.rs:149-166`, `08-crosscutting-concepts.md:93`, and `05-`, `06-`, `14-` and the 0016 note where they say the same. State the rule there, and keep the existing guards, described as extra care and not as support for mixed versions.
     - Put the rule in the format-change declaration in `build-notes.md` §6, for the PR description. ADR-0050 decision 7 allows a format change by discarding stores if the release notes say so.

  3. Safeguards no test guards. Each was removed alone at sign-off, and every wyrd-custodian test still passed. Add a test that fails without each:
     - `require_absent(vacated:<P>)` in `Debt::owe` (`vacated.rs:176`). `h_a_refused_record_changes_under_a_move` reaches this schedule but leaves its loop with no assertion when the move has landed (`vacated_mark_settlement.rs:1291-1293`): assert there that it did not land over the refused record.
     - the pin on a mark as young as the move, in `Debt::settling` (`vacated.rs:203-207`).
     - the pin on a `reclaiming` mark (`vacated.rs:211`).
     - deleting the record at a fragment rebuilt in place (`premark.rs:568`). The staged twin (`reconstruction/staged.rs:582`) was reported by the adversary only, not checked at sign-off: cover it too.

  4. Wording: the `unsettled-vacated-mark` texts (`rebalance.rs:953`, `reconstruction.rs:1823`) promise a whole grace after GC marks the bytes. The grace is counted from the move, so they may be reclaimed as soon as GC marks them. Say that.

  Out of scope, unchanged: #1314, and adoptions over `MAX_BATCH_OPS` (follow-up issue). Size: kept whole, as the brief already accepts.
- Failing gate: T4 batched multi-pass rubric review (3x codex, union, triaged) — review-branch: 1 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_1311/review-
- Full previous attempt preserved in `iteration-v3/` (patch.diff, build-notes.md, SUMMARY.md, check-*).
- Address the above; do NOT re-attempt the rejected approach unchanged. Satisfy the brief's Success criterion (the end result).
