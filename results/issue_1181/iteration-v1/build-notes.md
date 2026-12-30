# Build notes: issue 1181 / unreadable-mark-holds-only-its-position

Line numbers are those of the patched tree, on base `6c64510`, unless they say "base".

## What changed

At an owed position whose mark nobody can read, and which no record the drain keeps still names, the
drain now does what a move does there (#1311). It leaves the mark as it is and writes the position's
settlement record, `vacated:<dserver>:<chunk>:<index>`, in the same step. The record's value is the mark
the step would have written: its stamp and this obligation's event. The obligation then finishes. GC
already keeps a fragment while such a record stands, names the mark on every pass, and settles the
record once the mark is readable or gone and no obligation is left. So the fragment gets a whole grace
counted from the drain.

| Where | What |
|---|---|
| `crates/custodian/src/retirement/marks.rs:539` | the old hold, now only where `entry.retained` (a `part:` record) |
| `marks.rs:550-585` | the two new arms: get past an unreadable mark, or past a `reclaiming` one this drain has already answered for |
| `marks.rs:401`, `:722` | `Recorded` and `recorded()`: what stands under the record's key, one read out of the step's budget |
| `marks.rs:746` | `owe()`: queue the record within the batch's operations and bytes; carries `// deferred: #660` (`:743`) |
| `crates/custodian/src/retirement.rs:1055-1059` | `visit` folds the records into the step's one commit through `Debt::owe` |
| `retirement.rs:1119`, `:1425` | `Owed`, and `emit_mark_left`: the audit event, named once the step has committed |
| `crates/custodian/src/vacated.rs:307` | `decode_owed` is `pub(crate)`. The only code change there; no rule of GC's or of a move's changed |

Docs and comments: `retirement.rs:167-177` and `:429-434` (hold lists), `marks.rs:39-86` (the guard, the
new section), `vacated.rs:29-34` and nearby, `gc.rs:46-50` and `:973`, `crates/core/src/metadata.rs:515-518`,
`orphan_identity.rs:172-179` (the rollback sentence, #1182), `06-runtime-view.md:88`, `:96`, `:100`,
`05-building-block-view.md:280`, `08-crosscutting-concepts.md:95`, `14-threat-model.md:154`, and
`0016-multipart-commit-protocol.md:1359-1362`.

## Choices worth a look at sign-off

- **The step does not require the damaged mark's bytes.** A refused mark has none to require, and an
  undecodable one can be 100 KB per position. It is not needed: whatever the mark becomes, the record
  holds the fragment.
- **A record with this obligation's own event counts as its mark** and is never re-stamped. Otherwise each
  step would restart the grace, and a segment, deleted only once all its positions were marked by an
  earlier step, would never go.
- **That also holds under a `reclaiming` mark.** If an operator puts one back in the middle of a drain, GC
  keeps to the record until the grace is over, so waiting for GC would hold the obligation, and all
  expired-lease garbage, for a grace.
- **A different record already at the position** is met as a move meets it: replaced if readable, left and
  required if it does not decode. If the store refuses to return it, the obligation is held, naming both
  keys, since there are no bytes to require. Only a custodian older than the record, or later damage,
  gets there. This is the one hold left for these two kinds of obligation.

## GC settles nothing while an obligation is present: checked, unchanged

The brief asked for this check. The drain counts its own record as evidence and never waits for GC to
settle it, so the two cannot wait for each other. The only effect is that settling waits until no
obligation is left, as it already does for a move's record.

Ruled out: exempting records with a retirement event from that rule. It needs a branch in `settle_all`
(`vacated.rs:425-431`), about five lines, and it would let GC write a mark at a position another
obligation has yet to mark. Nothing in the success criterion needs it.

## Other alternatives

- **Refuse the delete, or do not certify the cleanup:** decided against at Plan.
- **Skip the position and only log it.** Saves about 65 lines of code (`Recorded`, `recorded`, `owe`,
  `Owed`). Once the mark was cleared the fragment would
  have no mark and no record. By default GC would then never reclaim it, and under
  `--gc-expired-pending` it could go with no grace. Fails (d).
- **A new kind of record for the drain.** Would repeat `Debt`, `settle_all` and GC's guards: `vacated.rs`
  is about 530 lines before its unit tests. The existing record says exactly what is owed here.

## Tests

- **New:** `crates/custodian/tests/unreadable_mark_on_an_owed_position.rs`, 4 tests. They cover delete,
  overwrite and Complete; flat (100 chunks RS(6,3)) and segmented (2 x 100 RS(2,1)); undecodable and
  100,001 bytes; four repairs (cleared, old legacy, old structured, old `reclaiming`); and the repair made
  long after, inside the grace, or between two steps of the drain. The rows left must equal those of a
  control run with no damaged mark. It is the only file added under `tests/`, and names no symbol the
  patch adds.
- **`multipart_retirement_marks.rs`:** the test the brief names is now
  `c_a_mark_of_none_of_the_three_shapes_is_left_and_holds_only_its_own_fragment` (`:1282`); the mark never
  being written over still holds. Three `(U)` legs cover the step itself: a record as evidence, another
  record already there, and the step's bounds. A second `(H)` leg pins the hold that must stay, over a
  `part:` record.
- **`oversized_value_readers.rs`, a second existing test the brief did not name.**
  `the_drain_holds_a_mark` asserted the old hold for a `{generation}` obligation, so it could not stay as
  it was. It is now `the_drain_gets_past_a_mark` (`:2610`). What that file is about, a refused value
  treated as an undecodable one, is still asserted.

## Refuting my own test

- **(a) Genuine red? Yes.** I reversed the changes under `crates/custodian/src` and `crates/core/src`, kept
  the tests, and ran the three files. All 4 new tests failed at the drain loop, with
  `Delete Flat { chunks: 100 } Some(Undecodable): the drain never finishes` or the same for `Segmented`.
  The control run with no damaged mark passed first in each. Also red: the 3 `(U)` legs, the renamed `(C')`
  test, and both runs of `the_drain_gets_past_a_mark`: 10 tests in all, and nothing else in the three
  files. Then I put the source back, checked its hash, and the new file passed again (4 tests, 8 s). In the
  new file the undecodable cases run first, so its red run stops before the 100,001-byte ones;
  `the_drain_gets_past_a_mark::on_a_store_that_refuses_it` is the red for those. The second `(H)` leg
  passes on the base, as it should: it pins a hold that is not to change.
- **(b) Production path? Yes.** Objects are written and removed by the production writers, every pass is
  `reconcile_step`, and the orphan-identity marker is written by the production cleanup over the damaged
  mark. The store is the real in-memory redb behind a thin wrapper that seeds rows and times the
  operator's repair.
- **(c) Does the fixture include the fault? Yes.** The damaged mark sits on a position the object really
  uses, and redb itself refuses the 100,001 bytes. The unrelated expired-lease garbage is there, under
  `ExpiredPendingPolicy::Reclaim`.

## Mutation check

`cargo mutants` over the changed lines of the drain, against three test files: 37 mutants, 24 caught, 5
that do not compile, 8 missed. One miss was a real gap, `entry.retained` forced to false at `marks.rs:539`;
the second `(H)` leg closes it. The other seven were run again with the whole custodian suite and still
survive. I left them:

- `marks.rs:756`, `:757`: a few bytes' difference in a 5 MB budget, and `<` against `<=` on it.
- `marks.rs:761`: the operation count. A step runs out of reads first, two at each such position.
- `marks.rs:843-844` (three): the check for a step with nothing to write. Recording a debt always moves
  the cursor, so the new term cannot matter alone. The other two terms are old code and survived too.

In `vacated.rs`, whose messages changed, removing `emit_settled` survived; the new test now counts that event.

## Limits

- **Seeded simulation (DST) of the new commit is deferred to #660**, as the brief says.
- **An operator's own old mark, put there before the drain arrives, is judged by its old stamp.** That is
  so on the base too, and is not changed.
- **A fragment under a mark nobody ever repairs is kept for good** (#811, out of scope).

## Gate

`cargo xtask ci` on the final tree exits 0, "all checks passed": 3,897 tests passed, none failed, with the
seeded simulation suite, clippy, formatting, `cargo deny`, the spelling check and the docs lint. An earlier
run failed on one clippy style lint in a test I had written; that is fixed. `patch.diff` was applied to a
clean copy of the base and gives the same files as the tree that was tested.

External dependencies: none found beyond the brief.
