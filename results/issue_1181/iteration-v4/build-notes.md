# Build notes: issue 1181 / unreadable-mark-holds-only-its-position (iteration 4)

Line numbers are those of the patched tree, on base `6c64510`, unless they say "base".

## What changed since iteration 3

Iteration 3 was sent back because the new test claimed more than it showed. The reviewer was right, and
the fix itself passed, so I kept it. **No production logic differs from iteration 3**: only comments,
one operator message, one document and the test.

| Finding | Now |
|---|---|
| The test's header claims (d) where it fails, and the case table leaves that case out | The header (`crates/custodian/tests/unreadable_mark_on_an_owed_position.rs:23-38`) names the exception. The tables now run every repair at every moment. The three failing repairs have a test of their own (`:1129`), which pins what really happens |
| `Debt::supersede` quotes ADR-0045 decision 3 without "or rewrite" | It quotes both halves, and says that this step does rewrite such a record and why (`crates/custodian/src/vacated.rs:227-232`) |

I found and corrected three more claims of the same kind:

- The header said "whenever" the operator acts. It now says once the drain has met the mark (item 3 below).
- GC's message about a damaged settlement record told the operator when to repair it rather than clear
  it, but missed the case where the mark is already gone. It now says to clear it only beside a mark that
  can be read (`vacated.rs:537`).
- `06-runtime-view.md:96` now says that the repaired fragment also waits for a pass that finds no
  obligation (item 1 below), and what a damaged settlement record does beside a mark the drain can write.

## The case the reviewer found

It takes two damaged rows at one position of a segmented object. The drain writes its settlement record
(`vacated:`) beside the unreadable mark, and that record is then damaged too. The operator repairs the
mark before the drain reads the position again.

- **What happens:** the next step finds a mark it may replace, writes its own, and does not look for a
  record. The obligation finishes, every other fragment goes, and expired-lease garbage goes.
- **What stays:** the one fragment, under the damaged record. GC names the record on every pass. Once the
  operator clears it, the fragment goes and no row is left.
- **Why I left it so:** one damaged row still limits only what it describes, and it has an actor who can
  end it. It is also the rule #1311 set for a move's record, and ADR-0045 leaves a malformed record to a
  human.

**Clearing the record instead** would also work. I tried it in a scratch copy, by deleting the record's
key with every mark written, and the fragment goes without the second repair. I did not take it:

- it costs a third operation per mark, so `MARKS_PER_STEP` falls from 233 to 155
  (`(500 - 2 - 32) / 3`, `crates/custodian/src/retirement.rs:324`). Every large delete then takes half
  as many steps again, and `LISTED_PER_CHUNK`, past which a chunk is held, falls from 232 to 154;
- reading the record first costs a second read per position, so about 116 positions a step;
- it would rewrite malformed records in one more place, where nothing is held up by them.

If you want that behaviour anyway, it is a small change plus those constants.

## The whole change

At an owed position whose mark nobody can read, and which no record the drain keeps still names, the
drain does what a move does there (#1311). It leaves the mark and writes the position's settlement
record in the same step, carrying the mark it would have written. The obligation then finishes. GC
already keeps a fragment while such a record stands, names the mark on every pass, and settles the record
once the mark is readable or gone and no obligation is left.

| Where | What |
|---|---|
| `crates/custodian/src/retirement/marks.rs:545` | the old hold, now only where `entry.retained` (a `part:` record) |
| `marks.rs:556-573` | getting past a mark that may not be replaced |
| `marks.rs:409`, `:708` | `Recorded` and `recorded()`: what stands under the record's key; one read out of the step's budget |
| `marks.rs:733` | `owe()`: queue the record; carries `// deferred: #660` (`:730`) |
| `crates/custodian/src/retirement.rs:1053` | `visit` puts the records in the step's one commit |
| `retirement.rs:1113`, `:1424` | `Owed`, and `emit_owed`: names the mark left, and any unreadable record replaced |
| `crates/custodian/src/vacated.rs:233` | `Debt::supersede`; `decode_owed` is `pub(crate)`. GC's rules and a move's are unchanged |

Docs and comments: the hold lists (`retirement.rs:163-174` and `Hold::UnreadableMark`), the guard's
module doc (`marks.rs:31-105`), `vacated.rs`, `gc.rs`, `crates/core/src/metadata.rs`,
`05-building-block-view.md`, `06-runtime-view.md`, `08-crosscutting-concepts.md`, `14-threat-model.md`
and proposal 0016. The rollback sentence #1182 needs is `orphan_identity.rs:172-181`, a comment only.

## For the human at sign-off

I did not change these; the carry-forward keeps them for you.

1. **The repaired fragment waits for every obligation, not only its own.** GC settles no record while
   *any* `retire:bytes:` obligation exists (`vacated.rs:378-390`). The brief asked me to check that rule
   against this use:
   - It cannot deadlock: the drain counts its own record as evidence and never waits for GC to settle one.
   - It does delay. If an unrelated obligation is held for good, the one fragment under the repaired
     mark stays too. A steady stream of deletes does the same. No test here has two obligations at once.
   - It is existing behaviour for moves. Narrowing it to the record's own obligation would be a new rule
     for GC.
2. **The drain overwrites a settlement record it cannot read**, where the mark cannot be replaced either.
   ADR-0045 decision 3 says maintenance loops never act on or rewrite a malformed record, and a *move*
   leaves such a record alone. I think the drain is right to differ there:
   - nothing is taken from the record: the obligation says what is owed;
   - left alone, it would hold the whole obligation, which the brief's invariant forbids;
   - a mover's pre-mark already deletes such a record "whatever it holds";
   - the replacement is named in the audit log (`replaced-vacated-record`), though its bytes are lost.

   The damaged `orphan:` mark itself is never written.
3. **Criterion (d) before the drain arrives.** If an operator puts an *old* mark in place before the drain
   reaches the position, GC judges it by its old stamp and can delete the fragment at once. The base does
   the same. Clearing the mark is safe.
4. **Damage after the drain has passed a position for good is not repaired by the drain.** In a flat
   object that is every position. If the record is damaged then and an operator clears both rows, nothing
   names the fragment. A move's record has the same limit on the base, and GC's message warns of it.

## Other alternatives ruled out

- **Hold the obligation over a damaged settlement record too.** About 15 lines, and no leak. But two
  damaged rows at one position would again stop the whole obligation and all expired-lease garbage.
- **Leave the damaged record beside an unreadable mark, and require its exact bytes** (iteration 1).
  Leaks: once both rows are cleared, nothing names the fragment.
- **Seeded simulation now.** The brief defers it to #660.
- **Refuse the delete, or do not certify the cleanup.** Decided against at Plan.

## Tests

- **New:** `crates/custodian/tests/unreadable_mark_on_an_owed_position.rs`, 7 tests: delete, overwrite and
  Complete; flat and segmented; undecodable and 100,001 bytes; four repairs at three moments; and a
  settlement record that is itself old or damaged. The rows left must equal those of a run with no damage.
  It takes 22 seconds, up from 8, because of the fuller tables.
- **`multipart_retirement_marks.rs`:** the test the brief names is renamed (`:1283`); the mark never being
  written over still holds. Added: three `(U)` legs for the step itself, a second `(H)` leg (`:1539`) for
  the hold that must stay, and an `(S)` leg (`:2159`).
- **`oversized_value_readers.rs`**, a second existing test the brief did not name: `the_drain_holds_a_mark`
  asserted the old hold, so it is now `the_drain_gets_past_a_mark` (`:2610`).

## Refuting my own test

- **(a) Genuine red? Yes.** The project's `run-verify.sh`, on this patch: 7 of 7 pass with the fix, 7 of 7
  fail with it reverted, each with "the drain never finishes". That shows only criterion (a), so I also
  gave the verifier four deliberately wrong versions:

  | Wrong version | Result |
  |---|---|
  | the test claims what iteration 3 claimed | 1 of 7 fails, at "it goes too": the reviewer's case |
  | every mark written also deletes the settlement record | only the new test fails, so it pins the behaviour |
  | no settlement record is written | 7 of 7 fail |
  | the record is stamped long before the drain | 4 of 7 fail, on the grace |

  I made no wrong version for (b), whose rule is GC's own and unchanged here.
- **(b) Production path? Yes.** Objects are written and removed by the production writers, every pass is
  `reconcile_step`, and the production cleanup writes the marker over the damaged mark. The store is real
  in-memory redb behind a thin wrapper that times what is done to the rows inside a drain.
- **(c) Does the fixture include the fault? Yes.** The damaged rows sit at a position the object really
  uses, and redb itself refuses the 100,001 bytes. The unrelated expired-lease garbage is there, under
  `ExpiredPendingPolicy::Reclaim`.

## Gates

- **Diff coverage**, the project's script: 94.8%, 73 of 77 lines (floor 80%).
- **Mutants:** not re-run, since no production logic changed. Four harmless survivors remain from
  iteration 2, in the operation and byte counts of `owe` (`marks.rs:734-735`): a step runs out of reads
  long before either count matters.
- **`cargo xtask ci`:** run through the instance's wrapper on the final tree: exit 0, "all checks passed"
  (3901 passed, 0 failed, 16 ignored). It includes the seeded simulation suite, clippy, formatting,
  `cargo deny`, the spelling check and the docs lint.
- **Commit hook:** `gitleaks` finds nothing in the patch. Formatting and spelling are clean.

I ran the verify and coverage scripts in a scratch clone, because their usual worktrees are outside what
I may write.

## Limits

- **Seeded simulation (DST) of the new commit is deferred to #660**, as the brief says.
- **A fragment under a mark nobody ever repairs is kept for good** (#811, out of scope).

External dependencies: none found beyond the brief.
