# Build notes: #1311, iteration 2

Base `getwyrd/wyrd @ main`, `bd13ee0`. Each `path:line` is on the patched tree unless it says "base".
This file is withheld from the reviewer.

**Result.** The success criterion holds, legs (a) to (f), and the three carry-forward gaps are closed
(§4). The named test is 6 failed / 4 passed on base production code and 10 passed with the patch.
Both seeded legs are red on base and green with it. `cargo xtask ci` passes on the exact tree in
`patch.diff`: 3,667 tests, 0 failed, 6m09s.

**For the human at sign-off**
- The PR description must declare a metadata format change. The text is in §5. It changed since v1: a
  shipped store can now hold one of these records.
- §2 and §3 of the brief's design hold in the code. I raise nothing against them.

## 1. Why no order loses the grace, or never ends

`P` is the vacated position. `M1` is the move that vacates it and lands at `T1`. `M2` is any move that
takes the fragment back. `W` is any other writer of the mark. "Named" means a placement names `P`. A
mark is "unreadable" if the store refuses to return it or it does not decode.

**I1. From `T1` until the fragment is deleted or `P` is named again, one of these is true at every
instant: a settlement record stands at `P`; or `P` holds a mark stamped at `T1` or later; or `P` holds
a `reclaiming` mark somebody else put there.**

- `M1`'s one commit stops naming `P` and leaves the evidence. Over a readable mark that is a fresh
  mark, over an unreadable one the record (`premark.rs:592-644`, decided at `:601` and `:619`).
- `W` can change an unreadable mark before `M1` lands. If it did not decode, `M1` requires its bytes
  and loses, so nothing was vacated. If it was refused there are no bytes to require, so `M1` lands,
  and the record is there.
- Only two kinds of commit delete the record:
  1. A settling commit (`vacated.rs:176-205`). It requires the record's exact bytes and the mark as
     just read, and leaves a mark stamped at `T1` or later, or a `reclaiming` one.
  2. A pre-mark of `P` (`premark.rs:529`, `staged.rs:582`). It puts a fresh mark at `P` in the same
     commit. That mark is stamped after `T1`, because the pre-mark pins the record `M1` wrote.
- After the record is gone, a `W` that clears or ages the mark does so to a readable mark, as it could
  at any other position. That is not this issue.

**The mark goes absent, then `M2`'s pre-mark, then absent.** `W` clears the mark and the record stands.
`M2`'s pre-mark puts its own mark and deletes the record. `M2`'s adoption deletes that mark and names `P`
in one commit. So this sequence ends *named*, never unnamed and unmarked. A settling commit that read
"absent" at the start would find its `require_absent(mark)` true again at the end, but it loses on
`require(record)`. The mutant without that requirement is caught by leg (d). If `M2` stops between its
two commits, `P` stands under `M2`'s pre-mark, which is no older than the mark `M1` owed: ordinary
grace, then reclaim (`d_a_second_move_stops_before_it_lands`).

**I2. Nothing is deleted while the record stands or the grace runs.** GC deletes in three ways:

| Delete | What protects the fragment |
|---|---|
| Swap to `reclaiming`, then delete (`gc.rs:780`, `:1103`) | One commit requires the record absent **and** the mark's exact bytes from the window. Settling deletes the record in the commit that replaces an old mark. So a swap over the old mark loses to the record before that commit, and to the mark after it. |
| Resume an earlier pass's `reclaiming` (`gc.rs:871`) | A read of the record by its key, first. |
| Expired lease, `Reclaim` only (`gc.rs:975`, `:979`, `:984`) | A read of the record by its key, **then** of the mark by its key. |

For the lease arm: if `P` was vacated after the pass read the reference set, that set still protects it.
If it was vacated before, I1 says a record or a mark is there at every instant. A record turns into a
mark and never the reverse, so reading the record first and the mark second meets one of them, wherever
the settling commit falls. Read the other way round it does not, and that mutant is caught.

**The one exception is #1314**: a move that has just *returned* a fragment to `P` under `Reclaim`, whose
pre-mark the window had not seen and whose adoption has already deleted it. Both reads find nothing and
the lease arm deletes a named fragment, as on base. It is marked `// deferred: #1314` at `gc.rs:961`.
Leg (d) therefore does not overlap the second move with a `Reclaim` pass.

**I3. There is always an end.** Every GC pass walks every record and settles each one whose position no
class protects and whose mark can be read (`vacated.rs:266-325`). Ordinary grace then runs from the move.
A record it cannot settle is passed over, never waited for. A mark that stays unreadable waits for a
human, as (c) asks.

## 2. Every place that deletes a fragment or writes an `orphan:` key

| Place | What a standing record there means |
|---|---|
| **Fragment deletes** (the only two that decide one; `chunkstore-grpc` just forwards the call) | |
| `gc.rs:984`, expired lease | Fragment kept, reason `settlement-owed` |
| `gc.rs:1103`, `destroy`, after a committed swap or a resume | The swap loses, or the resume is held |
| **`orphan:` key deletes** | |
| `gc.rs:1106`, cleanup after `destroy` | Not reached while one stands |
| `gc.rs:1173`, `:1258`, sweep of marks with no fragment | The mark goes, the record stays. A later pass settles it over an empty position, and that mark is swept too |
| `orphan_identity.rs:1831`, the cleanup lap's drops | Only at positions a map or an obligation names, where no record can stand |
| `premark.rs:615`, `staged.rs:682-685`, an adoption consuming its own pre-mark | None: the pre-mark deleted it |
| `premark.rs:535`, `staged.rs:588-593`, a fragment rebuilt in place | Deleted in the same commit |
| **`orphan:` key writes** | |
| `premark.rs:529-531`, `staged.rs:575-587`, pre-marks | Deleted in the same commit: the pre-mark is fresher evidence |
| `premark.rs:621-626`, adoption over a readable mark | Cannot stand at a named position (an older custodian's stray one: §8) |
| `premark.rs:629-642`, adoption over an unreadable mark | Written here. A stray one is replaced under its exact bytes, or left if nobody can read it (`vacated.rs:152-173`) |
| `premark.rs:696-752`, the mover's `settle` | Deleted in the same commit |
| `staged.rs:665-695`, staged adoption | None needed: an unreadable vacated mark withholds the re-place before it starts (`staged.rs:342-363`) |
| `vacated.rs:266-325`, GC's settling | Deleted in the same commit |
| `restore.rs:864-867`, post-restore pass | §6 |
| `retirement/marks.rs:448`, `retirement/sessions.rs:518`, the drains | Left standing. A mark they write is stamped now, so settling leaves that mark and deletes the record |
| `core/src/metadata/retirement.rs:448-462`, inline unlink and supersede | They mark only the current placement, where none can stand |
| `gc.rs:491`, `mark_orphaned`, a blind put | No mover calls it. It counts as `W` |

## 3. Every change

**Core**
- `crates/core/src/metadata.rs:458`: `parse_position`, shared by both key parsers. `:480`, `:484`,
  `:491`: `VACATED_PREFIX`, `vacated_key`, `parse_vacated_key`.
- `crates/core/src/multipart.rs:76`: the prefix joins the list in the module doc.

**Custodian**
- `crates/custodian/src/vacated.rs` (new; `lib.rs:36`): the record, `is_unreadable` (`:77`), writing it
  (`:152`), the one settling commit both actors share (`:176`), the read by key (`:231`), GC's paged walk
  (`:266`), audit events (`:329-395`), unit tests (from `:397`).
- `crates/custodian/src/premark.rs`: module doc `:23-34`, `:93-135`; the pre-mark deletes the record
  (`:529`); the adoption writes it (`:592-644`); `MarkLeft::Unrecorded` (`:682`); `settle` (`:696-752`).
  Both `deferred: #1311` markers are gone.
- `crates/custodian/src/gc.rs`: rule `:46-54`; `INTENT_BATCH` `:230`; settle before the window `:606`;
  the pass's answer `:682`, `:690-691`; swap `:780`; resume `:871`; lease arm `:932-984`; hold `:1012`;
  the reason a lost intent is named under `:1073`.
- `crates/custodian/src/reconstruction/staged.rs:582`: the staged pre-mark deletes the record.
- `crates/custodian/src/rebalance.rs:671-673`, `:899-938` and `reconstruction.rs:1401-1403`,
  `:1764-1803`: comments and operator texts.
- `crates/custodian/src/orphan_identity.rs:149-164`: the certification argument and its citations.
- `crates/custodian/src/reconciliation.rs:56-57`: what `Partial` now also covers.

**Tests**
- `crates/custodian/tests/vacated_mark_settlement.rs` (new, the brief's file, and the only test file
  added). It names no symbol the patch adds.
- `crates/dst/tests/custodian.rs:9393-10035`: property 25.
- `crates/custodian/tests/oversized_value_readers.rs:1668-1688`: §4, item 1.
- `crates/core/tests/multipart_keys.rs`: the prefix list; the key names the position its `orphan:` key
  names.
- `crates/custodian/tests/gc_reclaim_intent.rs`: 166 intents a commit. `gc_ledger_walk.rs`: a comment.
  `staged_repair.rs`: the staged pre-mark deletes the record.

**Docs**: architecture views 05 (`:260`), 06 (`:44`, `:88`, `:100`), 08 (`:93`), 14 (`:151`), and an "as
landed" note in proposal 0016 (`:1336`).

## 4. How the carry-forward gaps were closed

**1. A mark that does not decode.** The adoption now writes the record whenever the mark is unreadable. It
still requires an undecodable mark's exact bytes, and never rewrites it.
- (a), (b), (c), both (f) legs and (h) run over both kinds of damage, both movers and both policies. (a), (b)
  and (f) run each replaced and cleared.
- In (a) and (f) an undecodable mark changes just *after* the move lands. Before that the move requires its
  bytes and loses, so nothing is vacated; the seeded property covers that order.
- In `oversized_value_readers.rs` v1's special case is gone. Refused and undecodable runs leave the same
  rows, so they compare equal row for row, and the test also asserts the record's value.
- The `gc.rs` comment the carry-forward asks about (now `:932-957`) says every writer that dereferences a
  fragment leaves a mark, a record or an obligation. With this change that is true.
- `settle` does not name a mark that is still undecodable, because every GC pass names it.

**2. The GC simulation arm.** The answer to the move's commit now arrives up to 24 half hops late, so a GC
pass fits between the two commits. The coverage leg asserts that GC *settled* the position and *sent its
swap* between them, once for a pass that began before the move landed and once for one that began after
(`custodian.rs:10025-10033`). §7 has this arm's own red on base.

Also, the mutant "the swap ignores the record" passed v1's coverage leg. It now fails there.

**3. What GC answers.** `g_what_a_gc_pass_answers_over_a_vacated_position`:

| The pass | Answer |
|---|---|
| only settles a record | `Changed`, and the next one `Satisfied` |
| only meets a mark still unreadable | `Satisfied`, as today, with the mark named |
| only leaves a waiting record | `Partial` |
| only holds an expired-lease fragment | `Partial` |

`settled.any`, `sweep.settlement_held` and `settled.waiting` were each removed alone. (g) fails each time.

**4. Operator text.** An unreadable settlement record now has its own event, `unreadable-vacated-record`. It
says that no pass settles it and that a human must repair it. Leg (h) checks both movers.

**Beyond what was asked:** leg (h), and the seeded property draws the kind of damage. Both guard this
iteration's new arm.

## 5. Declaration (for the PR description)

> **Metadata format change, declared under ADR-0050.** This adds one record kind,
> `vacated:<dserver>:<chunk>:<index>`. A committed repair or evacuation writes one when nobody can read the
> `orphan:` mark at the position it vacates, because the mark does not decode or the store refuses to
> return it. An older custodian ignores the record. It misreads nothing, but it can reclaim such a fragment
> inside its grace, as it can today, and it does not delete the record when it moves the fragment back.
> Decision 1 counts that as a format change. Decision 7 allows one before the first production release
> without an epoch, if it is declared: please carry this into the release notes. No shipped store refuses a
> value yet (#1282 makes them), so today a store holds such a record only where a move met a mark that does
> not decode.

## 6. Metadata restore, confirmed by reading `crates/custodian/src/restore.rs`

The post-restore pass neither reads nor writes these records.
- One commit writes the record and the placement, so an image holds both or neither.
- The pass marks only a position no class names and that holds no `orphan:` mark of any value. An unreadable
  mark counts as already marked (`:839-853`). Its own mark is stamped at the restore (`:864-867`), so it is
  younger than any restored record.
- GC then finds the younger mark, leaves it and deletes the record. If the mark is still unreadable, the
  record stands as it did before the restore.
- So a restored record says no more than a restored mark does today.

## 7. Refuting my own test

**(a) Genuine red? Yes.** I ran the final test over base production code, in a scratch clone:

| Test | On base |
|---|---|
| `a_pass_stops_between_the_move_and_its_mark` | `Repair Refused Defer Stops Before replaced false: reclaimed inside its grace` |
| `b_the_mark_changes_after_the_pass` | `Repair Refused Defer replaced at 0: reclaimed inside its grace` |
| `f_a_gc_pass_overlaps_the_moves_second_commit` | `Defer Repair Refused replaced Before before call 7: reclaimed by that very pass` |
| `f_the_mark_changes_during_a_gc_pass` | `Defer Repair Refused, then replaced before 1 and 1: reclaimed by that very pass` |
| `g_what_a_gc_pass_answers_over_a_vacated_position` | `Repair Defer: it settled one`, `Satisfied` where `Changed` is due |
| `h_a_damaged_record_is_left_and_named` | the record is not named: `[]` against `["vacated:1:81:0"]` |
| `c_…` and the three `d_…` | green on base and with the patch |

The first failure hides the undecodable half, so I ran that alone too: `Repair Undecodable Defer replaced at
0: reclaimed inside its grace` and `Repair Undecodable Defer cleared at 0: never reclaimed`.

(c) and (d) do not show the defect by themselves. (c) is green on base by the brief's design. (d) guards
against a wrong fix, a record that outlives a second move, and the mutants below show that it does.

**Simulation, red on base at the gate's 50 seeds:**
- Coverage leg, `custodian.rs:9883`, seed 1798226685031135450: `Refused, Replaced at 17, Around { answer: 0,
  rival: false, stops: None, gc: None }: [ReadMark, Adopted, ReadMark, Changed]`
- Campaign leg, seed 1798226685534405881: `Undecodable, Replaced at 36, Around { answer: 16, rival: true,
  stops: Some(29), gc: None }: [ReadMark, Adopted, Stopped, Changed]`

**Each arm alone, on base, with the mark changed under the move.** Red runs of all runs, over every start:

| Arm | Refused, replaced | Refused, cleared | Undecodable, replaced or cleared |
|---|---|---|---|
| no other pass | 0/6 | 0/6 | 9/9 |
| the pass stops | 36/288 | 36/288 | 297/432 |
| GC pass, answer at once (v1's arm) | 0/288 | 0/288 | 432/432 |
| GC pass, answer 24 half hops late | **132/288** | 0/288 | 432/432 |

- **The GC arm's own red.** With the refused mark replaced, the same runs with no GC pass are green:
  `gone before GC at 1000000 (Refused, Replaced at 11, Around { answer: 24, rival: false, stops: None, gc:
  Some(11) }: [GcBegan, ReadMark, Changed, Adopted, GcSwapped { landed: true }, GcEnded, ReadMark, Marked {
  landed: true }])`
- The stop arm: `GC at 1000000 (Refused, Replaced at 11, Around { answer: 0, rival: false, stops: Some(15),
  gc: None }: [ReadMark, Stopped, Changed, Adopted])`
- "Refused, cleared" with GC is green on base, as it should be: under `Defer`, GC keeps an unmarked fragment
  and the second commit then marks it.
- The undecodable column is red with or without another pass, so it says nothing about the arms.

With the patch, both legs pass at 50 seeds, and the campaign leg passed 3,000.

**(b) Production path? Yes.** Every pass in the named test, mover and GC alike, is a real `reconcile_step`.
One thing is simulated: the store is real in-memory redb behind a wrapper that returns production's
`ValueCeilingExceeded`, because no shipped store refuses a value yet. The undecodable half needs no such
wrapper. In the seeded property the second mover is simulated, as on base. The three (d) tests cover the real
one.

**(c) Fixture includes the fault? Yes.** The damaged mark is in the store. The store really fails every call
after the landed commit, or loses its answer. The other writer's commit really lands. The simulation asserts
that every schedule it is about is reached.

**Guards removed one at a time.** All caught on this tree; the unmutated control is green:

| Mutant | Caught by |
|---|---|
| Record only for a refused mark (v1's behaviour) | (a), (b), both (f), (g), (h) |
| Swap ignores the record | (f) during, (h), unit, seeded coverage leg |
| Lease arm ignores the record | (f) during, (g), unit |
| Lease arm ignores the mark, or reads the mark first | (f) during |
| Resume ignores the record | unit only |
| GC settles a position a placement names | (g), unit |
| GC settles without requiring the record | (d) overlap |
| Walk stops at an unreadable record, or reads one page only | unit only |
| Committed pre-mark keeps the record | two (d) tests |
| Staged pre-mark keeps the record | `staged_repair.rs` |
| Adoption does not pin an undecodable mark | two `rebalance::tests::d4_*` |
| Adoption rewrites a damaged record | (h), unit |
| Adoption promises a GC pass over a damaged record | (h) |
| GC does not name the waiting mark | (g) |
| `settled.any`, `settlement_held`, `settled.waiting` | (g), each alone |

## 8. What is left open

- **#1314**, as in §1.
- **A mixed fleet.** An older GC ignores the record. An older custodian that takes a fragment back leaves the
  record over a named position. GC leaves it there and answers `Partial` until it goes. If that position later
  stops being named with no fresh mark, the record's old stamp could shorten the grace. Declared in §5.
- **A record that is itself damaged** is never rewritten. It holds the fragment until a human repairs it, and
  is named on every pass.
- **Test time.** The coverage leg takes about 81 s at 50 seeds, against about 74 s in v1 and 43 s on base (both
  from v1's notes). It is the price of the late answers.

## 9. Alternatives rejected

- **No record; GC re-reads the mark before it deletes.** It cannot work. A mark stamped at 1,000 looks the
  same whether it is stale or its grace is over, and a cleared mark leaves nothing to read. (a) and (b) stay
  open.
- **Withhold the move over an undecodable mark.** Its bytes can be required, so this was possible. But a
  damaged chunk would stay unrepaired until a human came, which #1281 rejected for the refused mark.
- **Load every record into memory as a protection set.** The brief rules it out. The walk holds at most 512.
- **Keep 250 intents a commit.** An intent is now three operations, so 250 make 750, over the 500 of
  `MAX_BATCH_OPS`. At 166, a pass makes about 1.5 times as many intent commits.
- **GC stamps its own clock when it settles.** The grace would start over after a long wait, so it would not be
  counted from the move.

**Cost in steady state:** one more paged read per GC pass, one read by key per resumed delete, two per
expired-lease delete. A mover pays only over an unreadable mark: one more read before its commit, one more
precondition and one more put in it.

## 10. Checks, and what I did not do

- `cargo xtask ci` on the final tree: "all checks passed" (formatter, clippy, tests, simulation at 50 seeds, docs
  lint, typos, unused dependencies, `cargo deny`).
- `patch.diff` applies to `bd13ee0` with no whitespace error and reproduces the tested tree, all 23 files.
- The red leg, the arm table and about half of the mutants ran just before two last edits: citations in a comment of
  `orphan_identity.rs`, and one line of the test's (g) doc. Neither changes code.
- Single tests ran through `cargo test --offline` under an explicit timeout. The gate runs the same files.
- Self-review against the target's rubric: one clock per move and per pass; no global state; every new await is a
  store call under the store's own bound; damaged values are contained and never rewritten (ADR-0045); docs are
  in the same patch.
- I read `iteration-v1/` (patch, test, notes and check reports) because the carry-forward points at it.
- No external dependency was missing. Nothing was committed, pushed or opened.
