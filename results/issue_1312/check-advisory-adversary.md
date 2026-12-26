# Adversarial review: issue 1312, refused-value-answers-as-damaged

**Result: I tried to refute the evidence, the fix and the verdict, and could not. No NEEDS-HUMAN findings.**

All runs were in a throwaway copy of `$PDCA_TARGET`, since deleted. An early write probe of mine
left an empty file `x` in the root of `$PDCA_TARGET`. I removed it, and `git status` there now lists
only this patch.

## The evidence

- **Red to green, re-run: it holds.** `crates/core/tests/refused_value_outcomes.rs` passes 22 of 22
  with the patch. With `crates/core/src` put back to the base, 9 fail and 13 pass. The 9 are exactly
  the refusing-store legs of the nine paired cases, and they reach the production functions, not a copy.
- **One gate line overstates this.** The `C4-verify` row says "22 test(s) ran red". 22 ran and 9 were
  red (`gate-logs/C4-verify.log`, "13 passed; 9 failed"). The other 13 are the nine plain-redb legs
  and four guards for behaviour that must not change, so they should be green on the base. Read the
  row as "9 red". The verdict stands.
- **A loop could hide an unproven case: it does not.** Several cases loop over keys and outcomes, and
  the base run stops at the first failure, so the red log alone does not prove each read. I undid the
  changes one at a time by hand, 20 mutations in all. Every one was caught:
  - the three reads of `read_again` (`crates/core/src/metadata.rs:284`), and its creation-identity
    comparison;
  - each of the five staging reads in `crates/core/src/multipart/stage.rs`, the part commit's first
    session read, and the create's ledger read;
  - the create's re-read going back to one that takes a pin, and Complete ignoring a changed bucket;
  - the `rows_under` guard weakened (core test) and removed (server test);
  - in the bucket delete, the sort, and the scan itself;
  - in the gateway, `container_lost` and both re-reads of a DELETE.
- **`C5-mutants` is still pending** (deferred to the settled round). The hand mutations are not a
  substitute for that sweep.

## The fix

- **A bucket answer that changed by accident: none found.** `read_again` replaces three different
  comparisons. I compared it with the base for a missing record, a standing fence, a new creation, and
  a pin that holds no record. Each caller gets the same answer as before for values the store returns
  (`crates/core/src/metadata.rs:284`, `crates/server/src/lib.rs:560`).
- **A refused value taken as absent, or put in a precondition: none found.** Every read that takes a
  pin still uses the plain `get` (`crates/core/src/metadata.rs:249-250`) and stops with the store's
  error. The guards also cover the two less obvious cases: a create after an identity collision, and
  Complete's read behind its own fence.
- **Doubt let go too early: none found.** The staging reads keep their order. A batch that may still
  commit stays in doubt for Create and Complete, and the tests check it. Treating a damaged slot as
  settled was left with the human, so I did not reopen it.
- **Scan order (the round 1 blocker): fixed.** The sessions are sorted before they are judged
  (`crates/server/src/container_delete.rs:229-230`), and the tests scan in descending order too.
- **The architecture sentence (the round 3 blocker): now matches the code.** I checked
  `docs/design/architecture/06-runtime-view.md:104` against the PUT, DELETE, Create and Complete paths,
  including Complete's read behind its fence and a DELETE of an absent key.

## The verdict

- **Scope, for information.** The iteration 2 decision names three callers that read the bucket again.
  The patch also changes the two re-reads of an object DELETE (`crates/server/src/lib.rs:1142`,
  `:1163`). The invariant needs this: with either one put back to the base read,
  `a_delete_whose_container_is_damaged_under_it_has_no_container` fails. An undecodable value there
  keeps the answer it has today.

<!-- pdca:leaf-complete -->
