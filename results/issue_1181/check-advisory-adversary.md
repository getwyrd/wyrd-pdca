# Adversarial review: issue 1181, iteration 6

**Result: I could not refute the fix.** One residual case needs a human's risk decision. The rest are small notes that do not justify another build round.

Line numbers are on the unpatched target at `$PDCA_TARGET`; names of new code are from `patch.diff`. I ran everything in a throwaway clone of the target. There the patch applies cleanly except for hunks in `05-building-block-view.md` and `06-runtime-view.md`, which I read against the versions the patch was cut from.

## Needs a decision

- NEEDS-HUMAN [human] — **In one case the drain still records a full grace over a fragment that GC deletes at once, and the threat model says it never does** (`docs/design/architecture/14-threat-model.md:154`; code at `crates/custodian/src/retirement/marks.rs:480`).
  - **Claim:** the patched row says "where GC has already decided to reclaim the fragment, under a mark an operator put back, the drain records no grace for it".
  - **Failing order, reproduced:**
    1. The drain reads an unreadable mark.
    2. An operator puts an old mark back.
    3. An overlapping GC pass commits its `reclaiming` swap and stops just before the delete.
    4. The `vacated:` record at that position becomes undecodable.
    5. The drain claims `vacated-spare:`, reads `reclaiming` beside a record nobody can read, and commits a fresh grace.
    6. GC resumes and deletes the fragment 0 ms into that 60,000 ms grace.
  - **Already known to the builder:** the new `retirement/unmarkable.rs` module doc admits this in brackets and says nothing at the position tells the two cases apart. Neither the threat-model row nor `06-runtime-view.md` mentions it.
  - **A nearer gap in the same row:** after the claim, if the operator puts back a mark that is already `reclaiming`, the fragment also goes at once although GC had decided nothing. The patch's own test accepts this (`Race::taken`, `unrecorded && PutsReclaiming`).
  - **Severity: low.** The reproduced order needs two damaged values, an operator repair and overlapping passes, and GC had already chosen to delete.
  - **Decision:** accept the residual and add one clause to the row, or ask for a different rule at a `reclaiming` mark beside an unreadable record.

## Attempts that did not refute it

- **Red to green evidence: holds.** I re-ran both legs: 17 of 17 pass with the patch, and 17 of 17 fail with the production code reverted. The test drives `reconcile_step` and the production writers, not a copy.
  - "17 red" overstates the proof. Eight tests fail on the reported defect: the obligation is held as `unreadable-mark` (`crates/custodian/src/retirement/marks.rs:484`). The other nine (seven `r_*`, `s_between_two_steps_of_the_drain`, `s_neither_record_can_be_read`) fail only because the base has no claim step or no new hold name. Eight are enough.
- **The round 5 race (repair, then GC intent, then settlement commit): closed.** I ran 1,499 seeded random interleavings of up to five overlapping drain and GC passes. They included passes killed midway, clock movement, all four repairs, and a `vacated:` record that was absent or damaged from the start. No fragment was deleted inside a recorded grace, and every run drained and cleaned up.
  - The probe can detect the defect: with the drain's second read of the mark disabled, 8 of 299 seeds failed.
  - With the `vacated:` record damaged midway, 34 of 999 further seeds tripped a check. I looked at the last 14: one was the early delete above, and 13 were my own check being too strict (deletes long after the grace, once the operator had cleared everything). I did not look at the other 20.
- **The new test's strength: good.** Five hand mutations were all caught: `owed_at` checking one key, the intent requiring one key absent, the grace commit counting as evidence for deletes, no immediate replan after a claim, and ignoring `reclaiming` on the second read. The `C5-mutants` row is still pending, so this does not replace it.
- **Reuse of an obligation's name: harmless.** The patch says "a token is never reused", but an inode id can be handed out again after a counter reset (`crates/core/src/inode_alloc.rs:43-49`). Chunk ids are not reused, so a new obligation never names an old position. The worst effect is a leftover claim or mark that waits for one more drain.
- **Deadlocks between the drain and GC: none found.** I checked a `reclaiming` mark beside this drain's claim, beside another writer's record, and with either key unreadable.

## Notes, no action required

- **One new line has no test.** If the movers' pre-mark deletes only `vacated:` and not `vacated-spare:` (`crates/custodian/src/premark.rs:572`, `crates/custodian/src/reconstruction/staged.rs:582`), the whole `wyrd-custodian` suite still passes. I found no reachable failure, because a spare record stands only where a removed object was and its chunk ids are never placed again. If the file is reopened, add the second key to the case at `crates/custodian/tests/staged_repair.rs:958`.
- **A comment went stale.** `crates/custodian/src/gc.rs:204-205` still says a reclaim intent "costs one more" operation than a two-operation record. With the second key it costs two more.
- **A new sentence is too strong.** The text added after `crates/custodian/src/vacated.rs:67` says the drain "never returns to a position it has answered for". It does within an unfinished segmented step, which `s_between_two_steps_of_the_drain` relies on.

<!-- pdca:leaf-complete -->
