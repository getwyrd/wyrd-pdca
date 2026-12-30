# Build notes: issue 1181 / unreadable-mark-holds-only-its-position (iteration 2)

Line numbers are those of the patched tree, on base `6c64510`, unless they say "base".

## What changed since iteration 1

Iteration 1 handled one damaged mark. Its two defects came from one place: what the drain did when the
**settlement record** (`vacated:<position>`) at the position was damaged as well.

| Iteration 1 finding | Now |
|---|---|
| Stall: a `reclaiming` mark beside a damaged record. The drain waited for GC, and GC cannot settle such a record (T4, C5, adversary, code review) | The drain replaces the record with its own and goes on. It waits for GC only where **no** record stands (`crates/custodian/src/retirement/marks.rs:555-572`) |
| Leak: both rows damaged. The drain counted the damaged record as evidence and finished. Once an operator cleared both rows, nothing named the fragment | The drain's own record takes the damaged one's place in the step that gets past the position. Only the mark is left for an operator |
| The same stall with a record over 100,000 bytes (adversary) | Same rule. The old hold on it is gone too |
| Diff coverage 76.2% | 94.8% (73 of 77 lines), measured with `cargo llvm-cov` on the brief's test file alone |

One rule replaces three. Where the drain may not replace the mark, its own record is evidence and any
other record is replaced, whatever it holds (`Debt::supersede`, `crates/custodian/src/vacated.rs:232`).

**A test from iteration 1 did not test what it said.** Position 310 was described as lying in the second
segment. Complete puts 158 chunks in the first, so it was in the first, and the drain never read it
again. The "inside the drain" cases therefore never met a changed mark at a position already answered
for. The position is now in the second segment, and the fixture checks the split against the stored
segment record.

## The whole change

At an owed position whose mark nobody can read, and which no record the drain keeps still names, the
drain does what a move does there (#1311). It leaves the mark and writes the position's settlement
record in the same step, carrying the mark it would have written. The obligation then finishes. GC
already keeps a fragment while such a record stands, names the mark on every pass, and settles the
record once the mark is readable or gone and no obligation is left.

| Where | What |
|---|---|
| `marks.rs:544` | the old hold, now only where `entry.retained` (a `part:` record) |
| `marks.rs:555-572` | getting past a mark that may not be replaced |
| `marks.rs:408`, `:707` | `Recorded` and `recorded()`: what stands under the record's key; one read out of the step's budget |
| `marks.rs:732` | `owe()`: queue the record; carries `// deferred: #660` (`:729`) |
| `crates/custodian/src/retirement.rs:1053` | `visit` puts the records in the step's one commit |
| `retirement.rs:1113`, `:1424` | `Owed`, and `emit_owed`: names the mark left, and any unreadable record replaced |
| `vacated.rs:232` | `Debt::supersede`; `decode_owed` is `pub(crate)`. GC's rules and a move's are unchanged |

Docs and comments: the hold lists (`retirement.rs:163-174` and `Hold::UnreadableMark`), the guard's
module doc (`marks.rs:31-104`), `vacated.rs`, `gc.rs`, `crates/core/src/metadata.rs`,
`05-building-block-view.md`, `06-runtime-view.md`, `08-crosscutting-concepts.md`, `14-threat-model.md`
and proposal 0016. The rollback sentence #1182 needs is `orphan_identity.rs:172-181`, a comment only.

## For the human at sign-off

1. **The drain overwrites a settlement record it cannot read.** ADR-0045 decision 3 says maintenance
   loops never act on or rewrite a malformed record, and a *move* does leave such a record alone. I
   think the drain is right to differ:
   - nothing is taken from the record: the obligation says what is owed;
   - while an obligation alone names the position, the drain is the record's only writer;
   - a mover's pre-mark already deletes the record "whatever it holds" (base `premark.rs:572`), on the
     same ground: fresh evidence replaces it in the same commit;
   - the replacement is named in the audit log (`replaced-vacated-record`).

   The damaged `orphan:` mark itself is never written.
2. **Not addressed, as the carry-forward says: criterion (d) before the drain arrives.** If an operator
   puts an *old* mark in place before the drain reaches the position, GC judges it by its old stamp and
   can delete the fragment at once. The base does the same. Clearing the mark is safe.
3. **Damage after the drain has passed a position is not repaired by the drain.** If its own record is
   damaged later and an operator then clears both rows, nothing names the fragment. A move's record and
   an ordinary mark have the same limit on the base. GC's message now says to repair such a record
   rather than clear it (`vacated.rs`, `emit_unreadable_record`).

## Alternatives ruled out

- **Hold the obligation over a damaged record too.** About 15 lines (`Recorded::Other(Some(_))` to
  `Stop::Held`), and no leak. But two damaged rows at one position would again stop the whole obligation
  and all expired-lease garbage, which the brief's invariant forbids.
- **Leave the damaged record and require its exact bytes** (iteration 1, and one reviewer's
  suggestion). That is the leak above.
- **Require the exact bytes of the record being replaced.** An oversized one has none to require, so the
  write must be safe without them anyway. It would also put up to 100 KB per position in the batch and
  need a second budget check. The step still requires the obligation as it read it.
- **Skip the position and only log it.** Once the mark was cleared, the fragment would have no mark and
  no record. Fails (d).
- **Refuse the delete, or do not certify the cleanup.** Decided against at Plan.

## GC settles nothing while an obligation is present: checked, unchanged

The brief asked for this check. The drain counts its own record as evidence and never waits for GC to
settle one, so the two cannot wait for each other. The two places that gave "the drain waits for that
reclaim" as the reason for GC's `reclaiming` exception are corrected (`settle_all`'s doc and
`06-runtime-view.md`); the exception itself stays.

## Tests

- **New:** `crates/custodian/tests/unreadable_mark_on_an_owed_position.rs`, 6 tests. Four cover the
  criterion: delete, overwrite and Complete; flat and segmented; undecodable and 100,001 bytes; four
  repairs at three moments. Two are new in this iteration: a record already there (an older
  custodian's, undecodable, oversized), and the drain's own damaged between two steps, with the mark as
  it was or replaced by a `reclaiming` one. The rows left must equal those of a run with no damage.
- **`multipart_retirement_marks.rs`:** the test the brief names is renamed (`:1282`); the mark never
  being written over still holds. Three `(U)` legs cover the step itself, and a second `(H)` leg (`:1538`)
  pins the hold that must stay.
- **`oversized_value_readers.rs`, a second existing test the brief did not name:** `the_drain_holds_a_mark`
  asserted the old hold, so it is now `the_drain_gets_past_a_mark` (`:2610`).

## Refuting my own test

- **(a) Genuine red? Yes.** I reversed the changes under `crates/custodian/src` and `crates/core/src`,
  kept the tests, and ran the three files. All 6 new tests failed with "the drain never finishes". So did
  4 tests in `multipart_retirement_marks.rs` and both runs of `the_drain_gets_past_a_mark`; nothing else.
  With iteration 1's source instead, exactly the 2 new tests of this iteration failed. I then restored the
  source, checked its hashes, and everything passed. The second `(H)` leg passes on the base, as it should.
- **(b) Production path? Yes.** Objects are written and removed by the production writers, every pass is
  `reconcile_step`, and the production cleanup writes the marker over the damaged mark. The store is real
  in-memory redb behind a thin wrapper that times what is done to the rows inside a drain.
- **(c) Does the fixture include the fault? Yes.** The damaged rows sit at a position the object really
  uses, and redb itself refuses the 100,001 bytes. The unrelated expired-lease garbage is there, under
  `ExpiredPendingPolicy::Reclaim`.

## Mutation check

`cargo mutants` over the changed lines, against the custodian unit tests and five test files: 34 mutants,
22 caught, 5 that do not compile, 7 missed. I left the seven:

- `marks.rs:733-734` (four): the step's operation and byte counts. A step runs out of reads first, two at
  each such position, so neither count decides anything.
- `marks.rs:820-821` (three): the check for a step with nothing to write. Leaving a record always moves
  the cursor, so the new term cannot matter alone; the others are old code.

## Limits

- **Seeded simulation (DST) of the new commit is deferred to #660**, as the brief says.
- **A fragment under a mark nobody ever repairs is kept for good** (#811, out of scope).

## Gate

`cargo xtask ci`, through the instance's own wrapper, on the final tree: exit 0, "all checks passed"
(tests: 3899 passed, 0 failed). It includes the seeded simulation suite, clippy, formatting, `cargo deny`, the
spelling check and the docs lint. `patch.diff` applied to a clean copy of the base gives the same files as
the tree that was tested.

External dependencies: none found beyond the brief.
