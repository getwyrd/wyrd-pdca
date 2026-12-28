# Adversarial review: issue 699

Not refuted on its main claim: P3 reproduces for both passes, and no seed failed spuriously. Two
defects found, both fixable by iterating.

Line numbers are for the patched tree: `patch.diff` applied to `e343dac`, the brief's base. See the
last note about `$PDCA_TARGET`.

## Findings

- NEEDS-HUMAN [impl] — **The property cannot tell which version the chunks were planned from.**
  `crates/dst/tests/custodian.rs:8280-8283` builds both versions from the same `chunk`, behind the
  same one-byte sibling (`:7948-7953`). Their chunk lists are therefore identical, offset included.
  The property catches "old root required, new chunks", which is P3. It does not catch the reverse,
  "new root required, old chunks", although the brief's invariant and the header at `:7839-7841` say
  the two always come from the same version.
  **Failing case, run:** I changed `resolve_chunk_map` (`crates/core/src/metadata/resolve.rs:488`) so
  that a complete read of the old `seg:` records is returned with the live root's record. All three
  new or extended legs stayed green over 50 seeds, and so did `segmented_map_repoint` and
  `segmented_map_evacuate`. Only core's `segmented_map_resolution` went red.
  **Fix, also run:** give the new version a different chunk offset. I used `len: version - 1` for the
  sibling at `:7951`. Both new legs then go red under that mutation and stay green on the real code.
  The brief's "same chunk on the same servers" still holds.

- NEEDS-HUMAN [impl] — **The rule is stated wrongly in the comment that answers the issue.**
  `crates/custodian/src/rebalance.rs:349-351` says a lost CAS means "the pass does not certify, and
  the next one plans on the newer generation. That is the rule for every maintenance pass that writes
  a chunk map (#699)". Backfill writes a chunk map and does certify after losing its CAS:
  `crates/custodian/src/backfill.rs:293` only emits the conflict, and the pass can then answer
  `Satisfied` (`:310`). `crates/custodian/tests/backfill.rs:298-303` pins that answer, and
  `backfill.rs:280-286` explains it as deliberate. The brief's rule covers only what the write is
  conditioned on, as the patch's own wording at `backfill.rs:119-122` does. Limit "does not certify"
  to the drain and repair, and apply "every maintenance pass" to the precondition alone.

## Smaller points (no decision needed; fold in if the file is reopened)

- `crates/dst/tests/custodian.rs:8467` says "However the race went, a placement names server 3 by
  now". That is false when the move landed on the old version and the writer then deleted that `seg:`
  record (`MovedOld` with `reclaimed: Some(1)`): `expected` removes the only record naming server 3
  for the chunk (`:8410-8412`). The assertion itself is sound; the comment and its failure message
  are not.
- The committed replay seeds never restart a repair. All four of their restarts are drains, and
  `committed_regression_seeds_stay_green` stays green under the repair mutation. The walk covers that
  case on every run, so this is not a coverage hole.
- The `C4-verify` "red->green" pass is green-only, as its log and the brief both say. The red
  evidence is P3, repeated below.

## Attempted and could not refute

- **P3, both mutations.** With repair's `Object::prior` or the drain's `EvacObject::prior` taken from
  the scanned `record`, the seeded leg and the walk both fail at `:8372` ("the resolve answered from
  the new version, so the move lands on it in this pass; the pass answered Blocked (restarted:
  true ...)").
- **P2, reachability.** In the one walk I logged, each of the eight pass/shape/deletion combinations
  had 4 to 6 landings that restarted and moved, and 16 or 17 that lost. The walk's own assertion
  fails if any of the four outcomes is missing.
- **Flakiness.** 10,000 seeds of the seeded leg and 600 seeds of the walk, no failure.
- **Production path.** Both passes run through the real `reconcile_step`, over
  `SimTikvMetadataStore`, against a separate writer task. Outcomes are judged from the store's
  recorded answers.
- **Scope.** The edits in `crates/custodian/src` are comments only, and no `deferred: #699` remains.

## Note on grounding

- `$PDCA_TARGET` is checked out at `c3ef83f`, not the brief's `e343dac`, and `patch.diff` does not
  apply there (`crates/dst/tests/custodian.rs:15100`). I used a scratch clone of the target at
  `e343dac`, where it applies cleanly. The gate logs show the gates ran in a different worktree,
  `wyrd.pdca-wt-l0`. This is a harness setup point, not a defect in the patch.

<!-- pdca:leaf-complete -->
