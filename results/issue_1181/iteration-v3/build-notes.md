# Build notes: issue 1181 / unreadable-mark-holds-only-its-position (iteration 3)

Line numbers are those of the patched tree, on base `6c64510`, unless they say "base".

## What changed since iteration 2

Iteration 2 was sent back for one thing: a document claimed test coverage that does not exist. The fix
itself passed, so I kept it. Production code differs from iteration 2 in **one comment only**.

| Finding | Now |
|---|---|
| **The threat model claims seeded simulation of the drain's case** (`docs/design/architecture/14-threat-model.md:154`) | The seeded evidence is back beside the claims about moves, word for word as on the base. The drain's claim names its own evidence: `unreadable_mark_on_an_owed_position` only, a deterministic test, no seeded simulation yet, #660. I found no other such claim in the patch |
| Three surviving mutants in `finish` (reviewer, C5): equivalent, or a missing test? | **A missing test.** While a session's segments must go first, a step can mark a later part though its cursor cannot move; each mutant loses those marks until the segments are gone. New test `s_marks_go_on_behind_a_part_the_segments_hold_back` (`crates/custodian/tests/multipart_retirement_marks.rs:2159`). All three are now caught |
| The new test's header claims more than it tests (adversary) | It now says which legs run with a damaged settlement record, for which shape, and what is not covered |
| A unit-test comment still says the drain waits for GC (adversary) | Corrected (`crates/custodian/src/vacated.rs:859-863`) |

## The whole change

At an owed position whose mark nobody can read, and which no record the drain keeps still names, the
drain does what a move does there (#1311). It leaves the mark and writes the position's settlement
record (`vacated:<position>`) in the same step, carrying the mark it would have written. The obligation
then finishes. GC already keeps a fragment while such a record stands, names the mark on every pass, and
settles the record once the mark is readable or gone and no obligation is left.

| Where | What |
|---|---|
| `crates/custodian/src/retirement/marks.rs:544` | the old hold, now only where `entry.retained` (a `part:` record) |
| `marks.rs:555-572` | getting past a mark that may not be replaced |
| `marks.rs:408`, `:707` | `Recorded` and `recorded()`: what stands under the record's key; one read out of the step's budget |
| `marks.rs:732` | `owe()`: queue the record; carries `// deferred: #660` (`:729`) |
| `crates/custodian/src/retirement.rs:1053` | `visit` puts the records in the step's one commit |
| `retirement.rs:1113`, `:1424` | `Owed`, and `emit_owed`: names the mark left, and any unreadable record replaced |
| `crates/custodian/src/vacated.rs:232` | `Debt::supersede`; `decode_owed` is `pub(crate)`. GC's rules and a move's are unchanged |

Docs and comments: the hold lists (`retirement.rs:163-174` and `Hold::UnreadableMark`), the guard's
module doc (`marks.rs:31-104`), `vacated.rs`, `gc.rs`, `crates/core/src/metadata.rs`,
`05-building-block-view.md`, `06-runtime-view.md`, `08-crosscutting-concepts.md`, `14-threat-model.md`
and proposal 0016. The rollback sentence #1182 needs is `orphan_identity.rs:172-181`, a comment only.

## For the human at sign-off

I did not change these; the carry-forward keeps them for you.

1. **The repaired fragment waits for every obligation, not only its own.** GC settles no record while
   *any* `retire:bytes:` obligation exists (`vacated.rs:376-388`). The brief asked me to check that rule
   against this use:
   - It cannot deadlock: the drain counts its own record as evidence and never waits for GC to settle one.
   - It does delay. If an unrelated obligation is held for good, the one fragment under the repaired
     mark stays too, although its operator has done their part. A steady stream of deletes does the same.
     No test has two obligations at once, so nothing here shows it.
   - It is existing behaviour for moves, and the same reading holds expired-lease garbage, which the
     brief puts out of scope. Narrowing it to the record's own obligation would be a new rule for GC.
2. **The drain overwrites a settlement record it cannot read.** ADR-0045 decision 3 says maintenance
   loops never act on or rewrite a malformed record, and a *move* leaves such a record alone. I think the
   drain is right to differ:
   - nothing is taken from the record: the obligation says what is owed;
   - while an obligation alone names the position, the drain is the record's only writer;
   - a mover's pre-mark already deletes the record "whatever it holds", on the same ground;
   - the replacement is named in the audit log (`replaced-vacated-record`), though its bytes are lost.

   The damaged `orphan:` mark itself is never written.
3. **Criterion (d) before the drain arrives.** If an operator puts an *old* mark in place before the drain
   reaches the position, GC judges it by its old stamp and can delete the fragment at once. The base does
   the same. Clearing the mark is safe.
4. **Damage after the drain has passed a position for good is not repaired by the drain.** In a flat
   object that is every position. If the record is damaged then and an operator clears both rows, nothing
   names the fragment. A move's record has the same limit on the base. GC's message says to repair such a
   record rather than clear it (`vacated.rs`, `emit_unreadable_record`).

## Alternatives ruled out

- **Hold the obligation over a damaged settlement record too.** About 15 lines, and no leak. But two
  damaged rows at one position would again stop the whole obligation and all expired-lease garbage, which
  the brief's invariant forbids.
- **Leave the damaged record and require its exact bytes** (iteration 1). Leaks: once both rows are
  cleared, nothing names the fragment.
- **Require the exact bytes of the record being replaced.** An oversized one has none to require, so the
  write must be safe without them anyway. It would also put up to 100 KB per position in the batch and
  need a second budget check. The step still requires the obligation as it read it.
- **Skip the position and only log it.** I tried it this time: the new test fails (below).
- **Seeded simulation now, instead of correcting the row.** The brief defers it to #660.
- **Refuse the delete, or do not certify the cleanup.** Decided against at Plan.

## Tests

- **New:** `crates/custodian/tests/unreadable_mark_on_an_owed_position.rs`, 6 tests: delete, overwrite and
  Complete; flat and segmented; undecodable and 100,001 bytes; four repairs at three moments; and a
  settlement record that is itself old or damaged. The rows left must equal those of a run with no damage.
- **`multipart_retirement_marks.rs`:** the test the brief names is renamed (`:1283`); the mark never being
  written over still holds. Three `(U)` legs cover the step itself, a second `(H)` leg (`:1539`) pins the
  hold that must stay, and the `(S)` leg above is new in this iteration.
- **`oversized_value_readers.rs`**, a second existing test the brief did not name: `the_drain_holds_a_mark`
  asserted the old hold, so it is now `the_drain_gets_past_a_mark` (`:2610`).

## Refuting my own test

- **(a) Genuine red? Yes.** The project's `run-verify.sh`, on this patch: 6 of 6 pass with the fix, 6 of 6
  fail with it reverted, each with "the drain never finishes". That is only criterion (a), so I also gave
  the verifier two deliberately wrong fixes that do finish the drain:
  - *no settlement record is written:* 6 of 6 fail, five of them because GC no longer names what the
    position is owed (c);
  - *the record is stamped long before the drain:* 3 of 6 fail, on "a whole grace" (d) and "its grace".

  I did not make a wrong fix for (b), whose rule is GC's own and unchanged here.
- **(b) Production path? Yes.** Objects are written and removed by the production writers, every pass is
  `reconcile_step`, and the production cleanup writes the marker over the damaged mark. The store is real
  in-memory redb behind a thin wrapper that times what is done to the rows inside a drain.
- **(c) Does the fixture include the fault? Yes.** The damaged rows sit at a position the object really
  uses, and redb itself refuses the 100,001 bytes. The unrelated expired-lease garbage is there, under
  `ExpiredPendingPolicy::Reclaim`.

## Mutation check

`scripts/mutants-in-diff`, on the changed condition in `finish` only: 5 mutants, 4 caught, 1 does not
compile. I did not re-run the rest, since that code is the same as in iteration 2. Four survivors remain
from there, in the operation and byte counts of `owe` (`marks.rs:733-734`). They are harmless: each such
position takes two of a step's 233 reads, so a step writes at most 116 such records and runs out of reads
long before either count matters.

Diff coverage was 94.8% in iteration 2; I did not measure it again.

## Limits

- **Seeded simulation (DST) of the new commit is deferred to #660**, as the brief says, and the threat
  model now says so too.
- **A fragment under a mark nobody ever repairs is kept for good** (#811, out of scope).

## Gate

`cargo xtask ci`, through the instance's own wrapper, on the final tree: exit 0, "all checks passed"
(3900 passed, 0 failed, 16 ignored). It includes the seeded simulation suite, clippy, formatting,
`cargo deny`, the spelling check and the docs lint. `gitleaks`, the target's commit hook, finds nothing in
the patch. `patch.diff` applied to a clean copy of the base gives the same files as the tree that was
tested.

External dependencies: none found beyond the brief.
