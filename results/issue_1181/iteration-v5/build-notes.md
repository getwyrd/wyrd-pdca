# Build notes — issue 1181, attempt 5

Diff base: `6c64510` (main plus the integrated #1180). "Base" line numbers are that commit's; all
others are the patched tree's.

## What the fix does

The drain of a `retire:bytes:` obligation used to stop, and hold the whole obligation, at a position
whose `orphan:` mark nobody can read (base `crates/custodian/src/retirement/marks.rs:488-496`). Now it
stops only where a record it keeps still names the position (`marks.rs:514`, `retained`). Everywhere
else it writes the mark it would have written into the position's **settlement record** (`vacated:`,
#1311) in the same step, names the damaged mark to the operator, and goes on (`marks.rs:523-528`,
`Walk::owe` at `marks.rs:547`). GC already keeps a fragment while such a record stands and settles it
later, so the damaged mark holds one fragment and the obligation ends.

**The new part, and why.** Round 4 was rejected for overwriting a settlement record nobody can read;
round 1 for ending the obligation on such a record, which states no grace, and for waiting for ever on
one beside a `reclaiming` mark. All three come from one position having only one place to state what is
owed. So a position gets a second key, `vacated:<position>:spare`
(`crates/core/src/metadata.rs:536-564`):

- The drain writes under the first key that is free or holds a record it can read
  (`Records::room`, `crates/custodian/src/vacated.rs:423`). A malformed or refused record is never
  written over (ADR-0045 decision 3, `docs/design/adr/0045-metadata-validation-boundaries.md:55-59`).
- Beside a `reclaiming` mark it does the same if a record there is damaged, because GC would never
  finish that reclaim. If none is damaged it waits for GC as before.
- Either key holds the fragment against all three GC deletes: the swap requires both absent
  (`crates/custodian/src/gc.rs:792`), and the two deletes with no commit of their own look at both and
  then at the mark (`vacated.rs:365`, called at `gc.rs:893`, `:1002`, `:1100`).
- GC settles either (`vacated.rs:495`), and a mover's pre-mark deletes both (`vacated.rs:130`,
  `premark.rs:572`, `reconstruction/staged.rs:582`).
- If both records are damaged the obligation is held, as `unreadable-settlement-record`
  (`crates/custodian/src/retirement.rs:437`). Nothing else in the store could then say that the
  fragment is owed a grace.

Production size: 215 code lines added and 43 removed, without comments and unit tests.

**The rule the brief asked to check** (GC settles nothing while an obligation is present,
`gc.rs:2260`): left as it is. There is no circular wait. The drain never waits for a record GC is
waiting to settle: it either finds the grace stated, or states it, or waits for a `reclaiming` mark
whose record GC settles even while an obligation is owed.

**Side effects to know about**

- `INTENT_BATCH` goes from 166 to 125 (`gc.rs:231`), since an intent is now four operations. A full
  window of 65,536 marks takes 525 intent commits instead of 395.
- A pre-mark batch has one more delete per destination.
- The spare key is a **persisted format addition**. A custodian that knows `vacated:` but not the
  spare is not held by one. That falls under the existing rule for this record (section 8.7, until
  the first production release); ADR-0050 decision 7 wants it in the release notes.

## Existing tests that changed

- `multipart_retirement_marks.rs:1280`, `c_a_mark_of_none_of_the_three_shapes_…`: as the brief says.
  Renamed to `…_holds_its_position_alone_and_is_never_restamped`. The mark is still pinned byte for
  byte, and the fragment kept.
- `oversized_value_readers.rs`, `the_drain_holds_a_mark`: **not named in the brief**, but it pinned the
  same hold for a removed generation. It now drives `part:` records, where the hold stays, and a new
  `the_drain_goes_past_a_mark` covers the generation.
- `gc_reclaim_intent.rs`: the literal 166 becomes 125.
- `staged_repair.rs`, `vacated_mark_settlement.rs`, `multipart_keys.rs`: spare-key assertions added.

## Alternatives rejected, with their cost

| Alternative | Cost |
|---|---|
| Replace the damaged settlement record | About 60 code lines fewer, by my estimate (no second key). Breaks ADR-0045 decision 3: rejected in round 4. |
| End the obligation on the damaged record alone | Same saving. Once the operator clears it nothing says the fragment may ever go: the round 1 leak. |
| Hold the obligation on any damaged record | About 80 lines fewer, by my estimate. One damaged row again stops the object's other fragments and all expired-lease garbage, which is the defect. |
| One more keyed read per reclaim candidate, instead of a fourth operation per intent | Keeps `INTENT_BATCH` at 166, but adds up to 65,536 reads a pass, and the read is not atomic with the swap. |
| Require the unreadable mark's bytes in the drain's step | Impossible for a refused value (there are no bytes to require), and unnecessary: the record stands whatever becomes of the mark. |

## Limits, stated in the code and in the test header

- A settlement record damaged **after** the drain's last read of its position must be *repaired*, not
  cleared. Cleared, it takes with it what it said. A move's record has had the same limit since #1311.
- If the drain's record is damaged between two steps, and before the second one the operator both
  clears it **and** puts in a mark that is past its grace or `reclaiming`, nothing states the grace and
  GC takes that mark at its word. The matrix leaves out exactly this combination, and the header says so.
- Seeded simulation of the routed removal is deferred: `// deferred: #660` at `marks.rs:544`. The
  threat model says the drain case has the deterministic test only (the round 2 finding).

## Refute your own test

**(a) Genuine red? Yes.** I reverse-applied the diff of `crates/core/src` and `crates/custodian/src` and
ran the new test. It compiled and 7 of 8 tests failed: six on "it is held" in `World::drain_within`,
and `g_` on the hold it expects. `i_a_reclaiming_mark_gc_can_finish_is_waited_for` passes both ways: it
pins a wait that must not change. With the fix put back, 8 of 8 pass.

I also ran 15 mutations of the fix, each restored afterwards, against the custodian's unit tests and
seven test files. 14 are caught. One of those (a step deleting a segment's record together with its last
settlement records) survived at first, and the marks-before-deletes assertion was added for it. Leaving
out the precondition on the key written is caught only by the existing `c_the_three_arms_…`, since marks
and records share that code (`retirement.rs`, `Mark::write`). The one survivor is
`self.owed.is_empty()` in the idle check (`marks.rs`, `finish`), which I believe is equivalent: a step
that records something also moves its cursor. The mutations ran before one last addition to the test, the
record damaged as the step lands.

**(b) Production path? Yes.** Removals go through `metadata::unlink`, `write::commit_overwrite` and
`complete_upload`; passes through `reconcile_step`; the marker is the cleanup's own. The test writes by
itself only the damage, the operator's repairs, one expired lease, in `i_` the record of an earlier
move, and in `e_either_…` an obligation that stays owed. The store is redb in memory, which refuses values over 100,000 bytes itself.

**(c) Fixture includes the fault? Yes.** The damaged value is in the store before the drain, and every GC
pass asserts that each damaged row is named and byte-identical (`h_`, where every mark is damaged,
checks only the bounds and the fragments). The damaged position is the awkward one:
in the flat object the last read a step has, in the segmented one a position a later step reads again.
Writes timed to a step assert that the step was reached; an earlier version of the hook silently did not
fire in one case, and I fixed it.

## Checks

- `cargo xtask ci`: exit 0, with the madsim tier, `cargo deny`, typos and docs lint. One clause of the
  threat-model row was narrowed after it; typos, docs lint and render, and `cargo fmt` pass again.
- Coverage of changed lines by the new test alone (`cargo llvm-cov`): 134 of 146, 91.8% (floor 80%).
  Measured on `crates/custodian`; the few new lines in `crates/core` were not instrumented.
- Self-reviewed against the `AGENTS.md` review rubric. Docs updated for the persisted key: sections 5,
  6, 8 and 14 of the architecture, and the as-landed note of proposal 0016.
- No external dependency was missing.
