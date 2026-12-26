# Brief — issue 1326 / restored-reclaiming-mark-keeps-grace

- **Slug:** restored-reclaiming-mark-keeps-grace
- **Track:** alpha
- **Defect:** when a move vacates a position whose `orphan:` mark nobody can read, it writes a
  settlement record (`vacated:<dserver>:<chunk>:<index>`, #1311) so the old fragment keeps its grace.
  If a `reclaiming` mark is then put at that position before the record is settled, settling leaves
  the mark and deletes the record at once (`crates/custodian/src/vacated.rs:219`). GC resumes a
  `reclaiming` mark with no age check (`crates/custodian/src/gc.rs:868`), so the same GC pass deletes
  the fragment while a reader of the old placement may still need it. GC cannot have written that
  mark: its swap to `reclaiming` requires that no record stands (`Intent::record`, `gc.rs`). It comes
  from outside, for example an operator restoring an old value over a damaged one.
- **Success criterion:** a fragment a move vacated keeps its whole grace, counted from the move, when
  a `reclaiming` mark appears at its position before the settlement record is settled, and is
  reclaimed after the grace. `crates/custodian/tests/restored_reclaiming_mark.rs` passes, RED on the
  base and GREEN with the change. Through `reconcile_step`, for both movers (a reconstruction and a
  rebalance) and both `ExpiredPendingPolicy` values, over a mark that does not decode:
  (a) **after the move's pass:** the damaged mark is replaced by a `reclaiming` one stamped long
  before the move, at 0 ms, at 1 ms and halfway through the grace. GC passes then run. One millisecond
  before the grace ends the fragment, the mark (byte for byte) and the record are still there, and no
  pass has answered `Satisfied`. One millisecond after it, the fragment, the mark and the record are
  gone;
  (b) **during the move's pass:** the same mark is put there right after the move's commit lands and
  before the move reads the mark again. Same guarantee;
  (c) **the mark changes again:** as in (a), and once a GC pass has run over the `reclaiming` mark
  the mark is cleared, inside the grace. A pass that then finds no mark settles as today: it writes
  the owed mark, stamped at the move, deletes the record, and a later pass may answer `Satisfied`. So
  only the fragment is held to (a) here: it is still there one millisecond before the grace ends, and
  one millisecond after it the fragment, the mark and the record are gone;
  (d) **after the grace:** the mark is put there when the grace is already over. The next passes
  reclaim the fragment and leave neither mark nor record.
  The seeded simulation property (`crates/dst/tests/custodian.rs:9947`, `:9995`) gains this change of
  the mark, and its coverage leg shows a run where the restored mark is still there when a GC pass
  looks at the record. `cargo xtask ci` is green.
- **Falsifiability:** RED on the plain cargo runner, on in-memory redb. Plan reproduced it on
  `1328e6a`, whose tree is identical to `main` at `afb103d`, for both movers, both policies and both kinds of damage: in all 24 cases
  with the mark put back inside the grace, the first GC pass deleted the fragment and answered
  `Changed`. With a store that refuses the damaged mark, and the `reclaiming` one put there just
  before the move lands, the move itself deleted the record. (d) is green before and after and guards
  against holding for ever. (c) is red by reading only: the base has deleted the fragment before the
  mark is cleared. The simulation arm runs only under `--cfg madsim`, which C4-ci does; Plan did not
  run it, so quote its red on the base in `build-notes.md`.
- **Invariant to restore:** from the commit that stops naming a position until its grace is over, the
  store itself shows that the fragment there is owed that grace, whatever another writer makes of the
  mark, and every such state ends in bounded time. Sources: `docs/principles.md` §5 C-1 and §6
  (storage lifecycle); proposal 0016 decision 4; ADR-0045 decision 3.
- **Repo + branch target:** getwyrd/wyrd @ main
- **Ordering note:** the code to fix came with #1311 (PR #1325), merged to `main` as `afb103d`. So
  this is an ordinary PR of its own, and waits for nothing. #1282 depends on this one: both edit
  `vacated_mark_settlement.rs` and `06-runtime-view.md`.
- **Surfaces:** data
- **Difficulty:** medium
- **Do model:** opus
- **Scope:** the loss of a vacated fragment's grace when a `reclaiming` mark stands at its position
  while its settlement record does. / out of scope: any mark written by hand once the record is
  settled, or at a position that never had one (nothing in the store then says a grace is owed);
  overwriting a `reclaiming` mark (it stays terminal, `08-crosscutting-concepts.md:93`); how records
  settle under every other mark; #1314 (GC deleting a fragment a move has just placed); how long the
  grace is (#566); custodians older than the record; making stores refuse values (#1282).
- **Repro instruction:** at `afb103d`, in `crates/custodian/tests/vacated_mark_settlement.rs`: build
  `World::over(Damage::Undecodable.mark(), policy)`, run the move, put
  `encode_orphan_mark(&OrphanMark::legacy(1_000).into_reclaiming())` at `vacated()`, run one GC pass
  at the same instant. `left_behind()` is false.
- **External dependencies:** none
- **Test file:** `crates/custodian/tests/restored_reclaiming_mark.rs` (NEW). It must be the only file
  this patch adds under any `tests/` directory, since the verify gate runs each added one as a test of
  its own. So it carries its own small store wrapper and fleet; copy what it needs from
  `vacated_mark_settlement.rs`. It must not name a symbol this patch adds, or the red leg will not
  compile.
- **Citations expected:** path:line on the target branch for every change. Line numbers here are at
  `afb103d`. Peer: the within-grace test on a stamped mark in
  `Sweep::judge` (`crates/custodian/src/gc.rs`, the `ReadMark::Stamped` arm) is how GC compares a
  stamp with the grace window.
- **Prior-art check (triage cycles):** searched by file path (`vacated.rs`, `premark.rs`, `gc.rs`) in
  merged history, open PRs and closed unmerged PRs. No earlier attempt. Today's behaviour follows
  #1311's brief, whose table said to leave a `reclaiming` mark and remove the record.
- **Disposition hint:** likely-fix

## Design

**The choice.** The issue leaves open whether to hold the record until the grace is over, or to
declare a hand-written `reclaiming` mark out of bounds in the threat model. This brief holds the
record. The record is already there and already stops GC; it is only given up too early. Documenting
the gap would leave early data loss as the result of an operator's ordinary repair, which C-1 rules
out as an accepted cost.

**What must hold.**

1. While a record's grace is running, no one deletes the record because of a `reclaiming` mark. This
   covers both places that settle: the GC pass (`settle_all`, `vacated.rs:340`) and the move's own
   second commit (`settle`, `premark.rs:749`). The grace is counted from the record's own stamp, with
   GC's own window. The `reclaiming` mark's stamp says nothing here, whatever it is.
2. Once the grace is over, GC settles the record and finishes the reclaim as today, still under the
   exact bytes of the mark it read.
3. After the grace, a pending removal must still not delay this case (`vacated.rs:379`). A removal's
   drain waits for the reclaim, and the reclaim waits for the record, so making the record wait for
   the drain would block both for ever. Inside the grace the wait ends by itself.
4. A pass that leaves a record for this reason counts it as waiting, like any other record it leaves
   for a later pass, so it does not answer `Satisfied`.

A trial of this at Plan, on a scratch copy, kept the fragment to the last millisecond and reclaimed it
after, in (a), (c), (d) and the refused-mark case. It did not run (b) or the simulation. Of the
wyrd-custodian tests it broke exactly three, each because it states today's rule. If the design turns out to be wrong in
the code, stop and say so in `build-notes.md` as a NEEDS-HUMAN item.

## Notes for Do

- The three tests to change, only in their `reclaiming` arms:
  - `f_a_mark_is_cleared_as_the_position_is_settled` (`vacated_mark_settlement.rs:1171`);
  - `f_the_move_settles_the_position_as_a_gc_pass_would_delete` (`:1219`);
  - `a_record_waits_for_a_removal_except_over_a_reclaim` (unit test in `vacated.rs`).
- Those arms are also what guards three checks: the pin on the `reclaiming` mark (`vacated.rs:219`),
  and the resume arm's read of the record and then of the mark (`gc.rs:868` on). Do not just drop
  them. Move them past the grace, or cover the checks another way, and show in `build-notes.md` that
  removing each check alone still turns a test red.
- Extend `vacated_mark_settlement.rs` with the case only a refusing store can show: the `reclaiming`
  mark replaces a refused one just before the move lands.
- Simulation: the changes of the mark are `enum Change` (`crates/dst/tests/custodian.rs:9479`). The
  property expects a mark stamped at the move on every vacated position (`as_young`, `:9851`). Under a
  restored `reclaiming` mark expect instead that mark unchanged, the record and the fragment, until
  the grace is over.
- Correct the text that states the old rule: the module docs of `vacated.rs` (`:17`, `:22-28`) and
  `premark.rs` (`:30`, `:128-131`), the docs of `settle_all` (`vacated.rs:331-333`),
  `06-runtime-view.md` (`:44` and `:88`, where a `reclaiming` mark is "left to GC"), the "Premature GC"
  row of `14-threat-model.md` (`:151`), and the "as landed" note in proposal 0016 (`:1336`).
- #1325 listed as a known limit that a `reclaiming` mark cleared after settling gives no new grace.
  Say in `build-notes.md` what is left of that after this change, for the PR description.

## STOP discipline

Draft only until Check sign-off. A draft PR may be opened for CI. It must not be marked ready.
