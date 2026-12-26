# Build notes: #1311, the vacated mark is settled even if the move's pass stops

Base: `getwyrd/wyrd @ main`, `bd13ee0`. Every `path:line` is on the patched tree unless it says
"base". Withheld from the reviewer.

**Result.** All legs (a) to (f) of the success criterion hold. The new test goes from 4 failed / 4
passed on base production code to 8 passed. The DST property fails on base in both new arms. The
full gate (`cargo xtask ci`) passes on the exact tree in `patch.diff`: 3,665 tests, 0 failed, 7m01s.

**Two things to know at sign-off**

- I read the brief once in full. A second read, late in the work, was refused by the session's
  automatic permission check, and I did not try another way. The criterion's wording was therefore
  checked from my notes of the first read, not against the text again.
- The PR description must declare a format change. Text is in "Declaration" below.

## 1. The fix in one paragraph

When the store refuses to return the vacated position's `orphan:` mark, the adoption commit now also
writes a **settlement record** `vacated:<dserver>:<chunk>:<index>`, whose value is the mark it would
have written (a legacy mark stamped at the move). While a record stands, GC deletes nothing at that
position. The record goes in the one commit that leaves a mark at least as young as the move, made by
the mover at once or by any later GC pass, or in the pre-mark of a move that takes the position again.

## 2. Why no order loses the grace or never ends

`P` is the vacated position. `M1` is the move that vacates it and lands at instant `T1`. `M2` is any
move that takes the fragment back. `W` is any other writer of the mark. "Named" means a placement
names `P`.

**I1. From T1 until the fragment is deleted or P is named again, at every instant either the record
stands, or P holds a mark stamped at T1 or later, or P holds a `reclaiming` mark somebody else put
there.**

- `M1`'s commit writes the record and stops naming `P` in one commit (`premark.rs:629-636`).
- The record is deleted in only two kinds of commit:
  1. A settling commit (`vacated.rs:169-198`). It requires the record's exact bytes and the mark as
     just read, and it leaves a mark stamped at T1 or later, or a `reclaiming` one.
  2. A pre-mark of `P` (`premark.rs:527`, `staged.rs:582`). It puts a fresh structured mark at `P` in
     the same commit. That mark is stamped after T1, because the pre-mark pins the record `M1` wrote.
- `W` can change the mark at any time. While the record stands that does not matter. Once the record
  is gone, a `W` that clears or ages the mark is doing so to a readable mark, which is the same as on
  any other position and is not this issue.

**The mark going absent, then `M2`'s pre-mark, then absent.** `W` clears the refused mark; `P` holds no
mark, and the record stands. `M2`'s pre-mark puts its mark and deletes the record. `M2`'s adoption
deletes that mark and names `P` in the same commit. So this sequence always ends *named*, never
unnamed and unmarked. A settling commit that read "absent" at the start would still find its
`require_absent(mark)` true at the end, but it loses on `require(record)`. Mutant M7 removes that
requirement and leg (d) fails, so the order is exercised, not only argued. If `M2` stops between its
two commits, `P` stands under `M2`'s pre-mark, which is no older than the mark `M1` owed: ordinary
grace, then reclaim (`d_a_second_move_stops_before_it_lands`).

**I2. Nothing is deleted while the record stands or the grace runs.** GC deletes in three ways:

| Delete | What it checks |
|---|---|
| Swap to `reclaiming`, then delete (`gc.rs:780`, `:1102`) | One commit requires the record absent **and** the exact mark bytes the window read. Settling deletes the record in the commit that replaces an old mark, so a swap over the old mark loses before it to the record and after it to the mark. |
| Resume an earlier pass's `reclaiming` (`gc.rs:871`) | Keyed read of the record first. |
| Expired lease, `Reclaim` only (`gc.rs:974`, `:978`) | Keyed read of the record, **then** of the mark. |

For the lease arm: if `P` was vacated after the pass read the reference set, the set still protects it
this pass. If it was vacated before, I1 says a record or a mark is there at every instant. A record
only ever turns into a mark, never the reverse, so reading the record first and the mark second meets
one of them wherever the settling commit falls. Reading them the other way round does not (mutant M3c).

The **only named exception is #1314**: a move that has just *returned* a fragment to `P` under
`Reclaim`, whose pre-mark the window had not seen and whose adoption has already deleted it. Both reads
then find nothing, and the lease arm deletes a named fragment. That is as on base. It is marked
`// deferred: #1314` at `gc.rs:960`, and leg (d) does not overlap the second move with a `Reclaim`
pass for that reason. The brief sets it out of scope.

**I3. There is always an end.** Every GC pass walks every record and settles each one whose position no
class names and whose mark can be read (`vacated.rs:259-318`); ordinary grace then runs from the move.
One it cannot settle is passed over, never waited for. A mark that stays refused, or does not decode,
waits for a human, which is what (c) asks.

## 3. Every place that deletes a fragment or writes an `orphan:` key

| Place | A standing record there means |
|---|---|
| **Fragment deletes** (the only two production calls) | |
| `gc.rs:983`, expired lease | Fragment kept, `settlement-owed` |
| `gc.rs:1102` `destroy`, after a committed swap or a resume | Swap loses, or the resume is held |
| **`orphan:` key deletes** | |
| `gc.rs:1105`, cleanup after `destroy` | Not reached while one stands |
| `gc.rs:1172-1225`, fragment-less sweep | Mark goes, record stays; a later pass settles it over an empty position, and that mark is swept too |
| `orphan_identity.rs`, lap drops | Named positions only, where no record can stand |
| `premark.rs:613`, `staged.rs:682-685`, adoption consuming its own pre-mark | None: the pre-mark deleted it |
| `premark.rs:533`, `staged.rs:591`, in-place rebuild | Deleted in the same commit |
| **`orphan:` key writes** | |
| `premark.rs:529` and `staged.rs:574-595`, pre-marks | Deleted in the same commit: the pre-mark is fresher evidence |
| `premark.rs:616-622`, adoption, readable mark | Not possible at a named position (an older custodian's stray: §7) |
| `premark.rs:629-634`, adoption, refused mark | Written here. A stray one is replaced under its exact bytes, or left if nobody can read it (`vacated.rs:145-165`) |
| `premark.rs:686`, the mover's `settle` | Deleted in the same commit |
| `staged.rs:665-695`, staged adoption | None needed: a refused or undecodable vacated mark withholds the re-place before it starts (`staged.rs:342-363`) |
| `vacated.rs:284-301`, GC's settling | Deleted in the same commit |
| `restore.rs:864-867`, post-restore pass | §6 |
| `retirement/marks.rs:448`, `retirement/sessions.rs:518`, drains | Left standing. Any mark they write is stamped now, so settling leaves that mark and deletes the record |
| `core/src/metadata/retirement.rs:445-462`, inline unlink and supersede | Marks only the current placement, where none can stand |
| `gc.rs:491` `mark_orphaned`, blind put | No production caller among the movers; it counts as `W` |

## 4. Every change

**Core**
- `crates/core/src/metadata.rs:458`: `parse_position`, shared by both key parsers. `:480`, `:484`,
  `:491`: `VACATED_PREFIX`, `vacated_key`, `parse_vacated_key`.
- `crates/core/src/multipart.rs:76`: the prefix joins the list in the module doc.

**Custodian**
- `crates/custodian/src/vacated.rs` (new; registered at `lib.rs:36`): the record, the one settling
  commit both actors share (`:169`), the keyed presence read (`:224`), GC's paged walk (`:259`), the
  audit events (`:322-388`), unit tests (from `:390`).
- `crates/custodian/src/premark.rs`: module doc `:23-34`, `:103-134`; the pre-mark deletes the record
  `:527`; the adoption writes it `:596-636`; `settle` rebuilt on the shared commit `:686-742`. The two
  `deferred: #1311` markers are gone.
- `crates/custodian/src/gc.rs`: `:46-54` rule; `:230` `INTENT_BATCH`; `:606` settle before the window;
  `:682-691` the pass's answer; `:780` swap; `:871` resume; `:932-984` lease arm; `:1011` hold; `:1072`
  which reason a lost intent is named under.
- `crates/custodian/src/reconstruction/staged.rs:582`: the staged pre-mark deletes the record.
- `crates/custodian/src/rebalance.rs:671-673`, `:901-924`; `reconstruction.rs:1766-1789`: the operator
  texts no longer say the bytes may go inside their grace or stay for ever.
- `crates/custodian/src/orphan_identity.rs:152-166`: the certification argument and its citations.
- `crates/custodian/src/reconciliation.rs:56`: what `Partial` now also covers.

**Tests**
- `crates/custodian/tests/vacated_mark_settlement.rs` (new, the brief's file).
- `crates/dst/tests/custodian.rs:9393-9943`: the stop arm and the GC arm.
- `crates/core/tests/multipart_keys.rs`: the prefix list, and that the key names the position its
  `orphan:` key names. The DST property spells the whole key by literal.
- `crates/custodian/tests/oversized_value_readers.rs:454`, `:619-621`, `:1680-1700`: exactly one more
  row, and only where the store refused the mark.
- `crates/custodian/tests/gc_reclaim_intent.rs:1096`: intents per commit, now 166.
- `crates/custodian/tests/gc_ledger_walk.rs`: a doc comment.
- `crates/custodian/tests/staged_repair.rs`: the staged pre-mark deletes the record.

**Docs**: architecture views 05 (`:260`), 06 (`:44`, `:88`), 08 (`:93`), 14 (`:151`), and an
"as landed" note in proposal 0016 (`:1336-1348`).

## 5. Declaration (for the PR description)

> **Metadata format change, declared under ADR-0050.** This adds one record kind,
> `vacated:<dserver>:<chunk>:<index>`. An older custodian ignores it, so it can reclaim a vacated
> fragment inside its grace, as it can today, and does not delete the record when it moves a fragment
> back. Decision 1 counts that as a format change. Decision 7 allows one before the first production
> release without an epoch, provided the release notes say so: please carry this into them. No
> shipped store refuses a value yet (#1282 makes them), so no existing store holds such a record.

## 6. Metadata restore (`crates/custodian/src/restore.rs`), confirmed by reading

The post-restore pass neither reads nor writes these records.

- The record and the placement are written in one commit, so an image holds both or neither.
- The pass marks only a position no class names and that holds no `orphan:` mark of any value; a
  refused mark counts as already marked (`:836-846`). Its mark is stamped at the restore
  (`:864-867`), so it is younger than any restored record.
- GC then finds the younger mark, leaves it and deletes the record. If the mark was still refused, the
  record stands as before the restore.
- For a displaced last copy, a restored record behaves as a restored mark does today: it neither adds
  nor removes exposure.

## 7. Refuting my own test

**(a) Genuine red? Yes.** I reversed only the production diff (`crates/core/src`,
`crates/custodian/src`), kept the final test file and ran it:

| Test | On base |
|---|---|
| `a_pass_stops_between_the_move_and_its_mark` | `Repair Defer Stops replaced false: reclaimed inside its grace` |
| `b_the_mark_changes_after_the_pass` | `Repair Defer replaced: reclaimed inside its grace` |
| `f_a_gc_pass_overlaps_the_moves_second_commit` | `Defer Repair replaced before call 7: reclaimed by that very pass` |
| `f_the_mark_changes_during_a_gc_pass` | `Defer Repair refused, then replaced before calls 1 and 1: reclaimed by that very pass` |
| (c), and the three (d) tests | green, before and after |

The first failure hides the "cleared" cases, so I ran base once more with only those. They fail too, with
the other half of the defect: `Repair Defer Stops cleared false: never reclaimed`, `Repair Defer cleared:
never reclaimed`, `Defer Repair refused, then replaced before calls 1 and 1: never reclaimed` (the label
is the case's name; the change was a clear), and, from the lease arm, `Reclaim Repair cleared before call
9: reclaimed by that very pass`.

Legs (c) and (d) are green on base, so by themselves they do not show this defect. (c) is green by the
brief's design. (d) guards against a wrong fix: a record that outlives a second move. The mutants show
that it does so.

**DST, red on base** (1,515 of 3,000 seeds; 170 of those runs had only a stop, 212 only a GC pass). Both
in `crates/dst/tests/custodian.rs`:
- stop arm, `MADSIM_TEST_SEED=2020`, `:9829`: ``assertion `left == right` failed: GC at 1000000
  (Replaced at 14, Around { rival: None, stops: Some(19), gc: None }: [ReadMark, Changed, Adopted,
  Stopped])``
- GC arm, `MADSIM_TEST_SEED=65`, `:9825`: `gone before GC at 1000000 (Replaced at 20, Around { rival:
  None, stops: None, gc: Some(20) }: [ReadMark, Adopted, GcBegan, ReadMark, Changed, GcMarked,
  GcEnded])`

On the fix the campaign leg passed 5,000 seeds, and the coverage leg the gate's 50.

**(b) Production path? Yes.** Every pass, mover and GC alike, is a real `reconcile_step`. The test
re-implements none of it. The one simulated part is the ceiling: the store is real in-memory redb behind
a wrapper that returns production's `ValueCeilingExceeded`, because no shipped store refuses a value yet.
In the DST property the second mover is simulated (as on base), so its pre-mark was made to delete the
record as production's does. The three (d) tests cover the real second mover.

**(c) Fixture includes the fault? Yes.** The refused mark is in the store, the store really fails every
call after the landed commit (or loses its answer), and the other writer's commit really lands. Leg (f)
asserts that the move is paused at the commit that marks the position. Leg (d) counts its orders: with
the second move planned early, 48 pre-marks landed and 6 lost to a GC pass that settled in between, per
pair of movers; planned late, 54 landed and none lost. The DST coverage leg asserts that the stop between
the commits and the GC pass across and between them are all reached.

**Guards removed one at a time, each caught:**

| Mutant | Caught by |
|---|---|
| M1 committed pre-mark keeps the record | two (d) tests |
| M2 swap ignores the record | (f) mid-pass; unit |
| M3 lease arm ignores the record | (f) mid-pass; unit |
| M3b lease arm ignores the mark; M3c reads the mark first | (f) mid-pass |
| M4 resume ignores the record | unit only |
| M6 GC settles a protected position | unit only (needs an older custodian's stray record) |
| M7 GC settles without requiring the record | (d) overlap |
| M8 GC takes an old mark for a fresh one | (a), (b), both (f) |
| M9 stops at an unreadable record; M10 reads only the first page | unit only |
| M11 the adoption rewrites a damaged record | unit only |
| M12 staged pre-mark keeps the record | `staged_repair.rs` |

M2, M3 and M3b first survived the integration file, because GC settles before it reads its window. That
is why `f_the_mark_changes_during_a_gc_pass` exists.

## 8. Alternatives I rejected

- **Load every record as a protection set.** The brief rules it out. Its memory grows with the number of
  records; the walk holds at most 512 at a time.
- **No record; GC re-reads the mark before deleting.** Adds no format, but it cannot work: a mark
  stamped at 1,000 looks the same whether it is stale or the grace really ended, and a cleared mark
  leaves nothing to read. It leaves (a), (b) and the "never reclaimed" half open.
- **Keep 250 intents a commit.** An intent is now three operations: 250 × 3 = 750, over the 500 of
  `MAX_BATCH_OPS`. Hence 166. The price is `⌈n/166⌉` intent commits instead of `⌈n/250⌉`, about 1.5
  times as many for a large pass.
- **GC stamps its own clock when it settles.** One field fewer in the record, but the grace would start
  over after a long refusal, and (e) would not hold. The record carries the move's stamp instead.

**What it costs in steady state**: one more paged read per GC pass, one keyed read per resumed delete, and
two per expired-lease delete. A mover pays only for a refused mark: one read before the commit, and two
more operations in it (the record's precondition and its put).

## 9. What is left open

- **#1314**, as above.
- **A readable mark that does not decode** gets no record: the adoption pins its bytes, as on base. If an
  operator later replaces it with an old stamp, that fragment can lose grace. Worth a follow-up; out of
  this brief.
- **Mixed fleet.** An older GC ignores records. An older custodian that takes a fragment back leaves the
  record over a named position; GC leaves it, and answers `Partial` until it goes. If the position is
  later dereferenced with no fresh mark, the old stamp could shorten that grace. Declared in §5.
- **A standing record that is itself refused** cannot be pinned by a new adoption. It is left in place,
  holds the fragment, and is named for a human.
- **DST time.** The property's coverage leg takes 73.5 s at the gate's 50 seeds, against 42.7 s on base.

## 10. Checks run

- `cargo xtask ci` on the final tree: "all checks passed" (fmt, clippy, tests, DST at 50 seeds, docs
  lint, typos, machete, deny). An earlier run failed two checks only because the sandbox blocked
  `cdn.jsdelivr.net` (mermaid) and `github.com` (RustSec database); with those hosts allowed it passed.
- The single test was run with `cargo test --offline -p wyrd-custodian --test vacated_mark_settlement`
  under an explicit timeout, for the red and green legs. The gate runs the same file.
- `patch.diff` applies to `bd13ee0` with no whitespace error and reproduces the tested tree exactly.
- Self-review against the rubric: one clock per move and per pass; no global state; every new await is a
  store call under the store's own bound; damaged values are contained and never rewritten (ADR-0045).
- No external dependency was missing. Nothing was committed, pushed or opened.
