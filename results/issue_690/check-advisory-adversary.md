# Adversarial review: issue 690 / restore-reports-malformed-placement

**Verdict: I tried to refute the evidence, the fix and the gate claims, and could not.** I found no
input that breaks the fix, so nothing here is marked NEEDS-HUMAN. The three small observations at the
end are for information; none is worth a rebuild on its own.

I re-ran everything below in a scratch clone of `$PDCA_TARGET`, not just from the gate logs.

## Refutation attempts that failed

- **Red→green evidence holds.** `crates/custodian/tests/restore_malformed_placement.rs`: with the fix,
  8 passed. With only `crates/custodian/src/restore.rs` reverted to the base, 7 failed, all by assertion
  and none by a compile error. The eighth, `:480`, is the criterion (7) control, meant to pass on both.
  Every leg calls the production `reconcile_after_restore`; only the stores are doubles.
- **The tests are not passing for the wrong reason.** `cargo mutants --in-diff` on the `wyrd-custodian`
  half, run against this test and `restore_reconcile`: 19 mutants, 7 caught, 12 unviable, 0 missed.
  This covers that half of the still-pending C5 row only.
- **The CLI half is pinned.** C4-verify never turns it red, because its tests name the new field. By
  hand: dropping `restore.rs:448` from `needs_human()` fails the agreement test, and suppressing the
  paragraph in `crates/server/src/cli/custodian_role.rs` fails two tests.
- **Shapes the tests leave out behave correctly.** Added as probes:
  - A malformed placement inside a **segmented** object's `seg:` record is named under its `inode:` key,
    with nothing marked.
  - A record malformed at the first reading and **undecodable** at the second gives the chunk-only
    finding plus an `unresolvable` entry. A genuine stray beside it is withheld, as the one-reading rule
    requires.
  - A record **replaced by one naming a different chunk** between the readings still reports the old
    chunk, and its fragment is not marked.
  - **One object** holding a malformed and a valid reference to the same chunk gets both the finding and
    the dangling verdict. A truncated RS vector (1 entry of 3) is reported with the right lengths.
- **Event ordering is right.** The notice (`restore.rs:706`) precedes the `pending:` scan and the finding
  (`:717`) precedes the fleet listing, so neither can be lost to the next `?`.

## Observations (no action required)

- `crates/custodian/src/restore.rs:1808`: **the counter rule has no test.** The brief says only
  `malformed-placement` ticks the counter. Deleting this line, or also ticking it from
  `emit_malformed_seen` (`:1793`), leaves all 8 tests green, and no other test names the counter. So
  C4-diff-cov's 100% means this line ran, not that it was checked. The code is correct today, and no
  sibling `restore_*` counter is asserted by a test either, so I am not sending it back for this.
- `crates/server/src/cli/custodian_role.rs:688` (and
  `docs/design/architecture/m4-first-deployment-blueprint.md:657`): **one sentence is inaccurate in one
  narrow case.** The text says a verdict on the same chunk elsewhere "comes from another reference to
  it". In criterion (6)'s second shape (`restore_malformed_placement.rs:410-419`) the DANGLING verdict
  for `0xAB` comes from the *same* record, repaired between the readings. The verdict still stands, but
  an operator could look for a second object that does not exist. The brief prescribed this wording, and
  the case needs a write during a pass that is run with writers stopped.
- C4-verify's summary says "8 test(s) ran red". Its own log shows 7 failed and 1 passed. The PASS is
  right; the count is of tests run, not tests that failed.

<!-- pdca:leaf-complete -->
