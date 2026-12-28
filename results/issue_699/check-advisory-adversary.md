# Adversarial review: issue 699, restarted-resolve-seeded-coverage (round 3)

**Verdict: I tried to refute the property and could not.** One low-severity stale comment needs a scope decision (first bullet).
I ran everything below in a scratch copy of `$PDCA_TARGET`, under `--cfg madsim`. Each source mutation was applied alone and then undone.

## Needs a decision

- NEEDS-HUMAN [human] — **The patch adds the property that a production comment still says is missing.** `crates/custodian/src/reconstruction.rs:1379-1381` says "deferred: #682 — the seeded Tier-0 DST property for this move (repoint versus supersede); until it lands, its interleavings are scripted". Property 27 (`crates/dst/tests/custodian.rs:7835`) is that property for the repair move, so the comment becomes false when this merges. The brief also says #682 is closed, so nothing would prompt anyone to clear it. The drain's twin at `crates/custodian/src/rebalance.rs:725-727` goes stale in part (its "and a supersede"). The patch corrects the same claim in `crates/custodian/tests/segmented_map_repoint.rs:30-33`. This is tagged `[human]` because the brief's Scope lists the comments to edit and names neither of these two. Either allow a comment-only edit to both, or accept them as they are. No behaviour is affected, and I would not hold the patch for it.

## Refutation attempts that failed

- **P3, repair.** With `Object::prior` taken from the scanned `record` (`crates/custodian/src/reconstruction.rs:849`), both new legs go red at `crates/dst/tests/custodian.rs:8387`: the campaign at seed 6, the walk at seed 1.
- **P3, drain.** With `EvacObject::prior` taken from the scanned `record` (`crates/custodian/src/rebalance.rs:491`), both legs go red at `:8387`, at seed 1.
- **Round 1's gap (new root, old chunks) is closed.** I changed `resolve_chunk_map` (`crates/core/src/metadata/resolve.rs`) to return the old version's chunks beside the live root. Both legs and `committed_regression_seeds_stay_green` go red.
- **Round 2's wording fix is accurate.** The header at `crates/dst/tests/custodian.rs:7859-7866` says the mis-planned move "prepares no commit". Under all three mutations above, the failure is the "move lands" assertion at `:8387`, not the root-pin assertion at `:8242`. The pin assertion runs first and would have fired if a commit requiring the wrong root had been sent.
- **Other defects the property should catch, and does.** Each of these turned both legs red:
  - removing the root pin from `repoint_chunk` (`crates/core/src/metadata/resolve.rs:1212`), caught at `:8242`;
  - letting the drain certify after a lost move (`crates/custodian/src/rebalance.rs:563`), caught at `:8444`;
  - letting repair certify after a lost move (`crates/custodian/src/reconstruction.rs:501`), caught at `:8444`;
  - removing the resolver's final root re-read in `read_segments`, caught at `:8218`.
- **P2 is not met by luck.** I printed the outcome of every step for 60 seeds. Every walk had 3 to 6 landings where the resolve restarted and the move landed, and at least 16 where the move lost. The outcomes at the boundaries vary by seed, so the ties described at `:7884-7889` do occur.
- **I found no flaky seed.** On the unmodified patch, 40,000 further campaign seeds and 360 further walk seeds all passed. That exercises the writer's retry limit (`:7892`) and the "lost only to a lock" assertion (`:8373`).
- **No production behaviour changes.** Every changed line under `crates/custodian` is a comment. The `rewrites_placement` refactor (`crates/dst/tests/custodian.rs:250`) is equivalent. The new property runs last for each regression seed, so existing properties draw the same values as before.
- **The rule in the comments matches the code.** I checked `crates/custodian/src/backfill.rs:119-122` and `crates/custodian/src/rebalance.rs:346-354` against each custodian pass that calls `resolve_chunk_map`. "Does not certify" is now limited to the drain, as round 1 asked.

## Reading the gates

- **`C4-verify` is not evidence of a red.** Its row is titled "red pre-fix, green post-fix", but its log says `PASS (green-only)`. The brief predicted this. The red evidence is P3, which I reproduced above.
- **`C4-diff-cov` "unverifiable" is harmless here.** The only production lines changed are comments, so there was nothing to measure.
- **`C5-mutants` is still pending.** I did not run a sweep, because the diff has no production code to mutate.

<!-- pdca:leaf-complete -->
