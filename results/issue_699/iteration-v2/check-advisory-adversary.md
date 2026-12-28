# Adversarial review: issue 699 / restarted-resolve-seeded-coverage (round 2)

**Result:** I could not refute the property. One sentence in its header comment is wrong. I re-ran the
patch in a scratch clone (`--cfg madsim`, `wyrd-dst --test custodian`); `target/` was only read.

## Finding

- NEEDS-HUMAN [impl] — **The header gives the wrong reason why the two P3 mutations fail.**
  `crates/dst/tests/custodian.rs:7859-7862` says that taking either pass's `prior` from the scanned
  record means "the move requires a root the store no longer holds". No such commit is ever sent.
  This round's fix starts the chunk at a different offset in each version, so the move is planned at
  the new offset and looked up in the old version. `chunk_at` finds nothing there
  (`crates/core/src/metadata/resolve.rs:1269`, `:1325`), and `repoint_chunk` answers `Conflict` before
  it builds a batch (`crates/custodian/src/reconstruction.rs:1411`,
  `crates/custodian/src/rebalance.rs:705`). **Run:** I counted the pass's placement-rewriting commits
  at the point of failure. It was 0 in every failing run, for both mutations (repair: seeds 6 and 1;
  drain: seed 1). **Fix:** say that the old version does not hold the chunk at the planned offset, so
  the move is never prepared. This is low severity: the test code is right, and only that sentence
  needs to change.

## Attempted, could not refute

- **P3, both mutations.** Repair's `prior` as the scanned record fails both new legs at
  `crates/dst/tests/custodian.rs:8386` (campaign seed 6, walk seed 1). The drain's does the same
  (seed 1 in both legs).
- **Last round's hole is closed.** With `resolve_chunk_map` answering the old `seg:` chunks beside the
  live root, both new legs and the committed-seed replay fail at `:8386`.
- **The root-pin assertion works.** With the root pin dropped from the segmented arm of
  `repoint_chunk`, both new legs fail at `:8241`, "a move requires exactly the root its resolve
  answered from".
- **The other mutants I tried are caught too.** A resolver that skips the settling re-read of the root
  fails at `:8217`. A repair that certifies after losing its race fails at `:8443`.
- **No false red found.** The campaign leg passed on 23,000 seeds. The walk leg reported no failure in
  three sweeps, each cut off at 280 s (about 370 seeds each, estimated from 0.75 s per seed).
- **P2 is reached by the campaign too.** Over 20,000 seeds, 1,455 repairs and 1,746 drains restarted
  and then landed their move, and 5,104 repairs and 5,287 drains lost it.
- **Log order matches store order.** `SimTikvMetadataStore` takes no await between reading or applying
  and returning (`crates/dst/tests/support/mod.rs:367-386`), so the wrapper logs each answer at the
  instant it happened.
- **Existing properties are unchanged.** The only edit to existing test code splits a helper out of
  `rewrites_placement` (`crates/dst/tests/custodian.rs:250-257`), and the new property is appended last
  to the replay list, so it shifts no earlier draw.
- **The corrected rule comments match the code.** `crates/custodian/src/rebalance.rs:346-354` now
  limits "does not certify" to this pass, and `crates/custodian/src/backfill.rs:119-122` claims only
  the precondition.

## Limits of the evidence (no action needed)

- **The committed seeds do not cover a restarted repair.** Of the 8 in `REGRESSION_SEEDS`
  (`crates/dst/tests/custodian.rs:15800`), 4 draw a restarted drain and none a restarted repair, so the
  replay stays green under the repair mutation. The walk leg covers that case on every seed.
- **The C4-verify row's title overstates it.** The row reads "red pre-fix, green post-fix", but
  `gate-logs/C4-verify.log` says `PASS (green-only)`. The brief says to expect this. The evidence that
  the property can fail is P3, which I repeated above.
- **C4-diff-cov is `unverifiable`.** The changed lines under `crates/custodian/src` are all comments,
  so there was nothing to measure.

<!-- pdca:leaf-complete -->
