# Adversarial review: issue 557

**Result:** I could not refute the GC fix. The bundle still cannot pass: its one red gating row is caused by the fix, and another rebuild under the brief's current rules cannot clear it (first finding).

All runs were in a scratch copy byte-identical to the target's changed files, offline, on toolchain 1.96.0.

## Findings

- NEEDS-HUMAN [human] — **The red `C4-ci` gate needs a decision, not another rebuild.** `crates/dst/tests/network.rs:2122` (`the_brink_leg_reaches_every_outcome_of_the_race`) requires that in at least one seed GC deletes a fragment of the object *before* a late renewal of that object's leases applies. That is the interleaving this fix exists to forbid, and the brief's leg (e) requires that such a renewal be refused.
  - Why no seed can satisfy it: a renewal pins every lease the PUT holds (`crates/core/src/write.rs`, `renew_if_due`). GC now revokes a chunk's lease before it deletes any of its bytes (`crates/custodian/src/gc.rs:543`). So once any fragment of the object is gone, the renewal conflicts.
  - Measured: with the base `gc.rs` the test passes. With the fix it fails at its 64 seeds, and still fails with the count raised to 3000. Both gate attempts and the `C4-diff-cov` run fail at the same line.
  - The conflict is inside the brief: "`cargo xtask ci` is green" and "no existing test may be edited to pass" cannot both hold. The brief says such a case is a NEEDS-HUMAN item. Rounds 1 and 2 were also sent back on this DST step.
  - Decision needed: allow an edit to this test. I suggest replacing the `reclaimed_first >= 1` reach check with its opposite (no late renewal ever applies after a reclaim), plus a check that some seed's renewal was *refused* after GC had revoked the lease. Simply deleting the assertion would lose coverage of that window.
  - The same permission is needed for test prose the fix makes false: `crates/dst/tests/network.rs:1696`, `:2086`, `:2097-2098`, and `crates/core/tests/buffered_lease_renewal.rs:500`. All describe GC deleting bytes while the entry still satisfies the renewal.

- NEEDS-HUMAN [impl] — **No test pins the value that makes a revoked lease dead to the CLI writer.** `REVOKED_EXPIRY_MILLIS` must be 0 (`crates/custodian/src/gc.rs:402`), because the CLI stamps and commits on a clock fixed at 0 (`crates/server/src/cli.rs:109`). The new tests only use a writer 1 ms behind the pass (`crates/custodian/tests/gc_expired_lease_race.rs`, `WRITER_NOW = EXPIRY - 1`; the DST property does the same).
  - Concrete case: change the constant to 1 and all 13 new tests pass, as does the whole `wyrd-custodian` suite (718 tests). Set the writer's clock to 0 as well and 5 of the 13 fail, for example `Create at Deleted ... answered Committed, and the raced pass left 0 of the chunk's 3 fragments`. That is the original data loss.
  - The shipped fix is correct here: with the writer's clock at 0, all 13 tests pass. Only the regression test is missing. Running the existing race legs at writer clock 0 as well as `EXPIRY - 1` closes it.

- Minor, no decision needed: two new operator signals have no assertion. Disabling the `lease-changed` skip (`crates/custodian/src/gc.rs:928`) or removing the warning for a key no writer spells (`crates/custodian/src/gc.rs:2108`) leaves all 718 `wyrd-custodian` tests green. Neither affects which bytes are deleted. They may show up as survivors when the deferred `C5-mutants` row runs.

## Gate evidence that reads wrongly

- `C4-diff-cov` says "the shipped test did not pass under llvm-cov". The shipped test did pass there, 13 of 13 (`gate-logs/C4-diff-cov.log:43`). The failure was the `network.rs` test above (`:1215`). Coverage of the fix is unmeasured, not failed.
- `C4-ci` stopped at the `network` suite, so `no_fdb_linkage`, `segmented_publication` and `tikv_await_commit_interleaving` never ran in the gate. I ran them with the fix and all pass (9, 3 and 1 tests).

## Attempted to refute, could not

- **Red to green is real and uses production code.** I re-ran the green leg: 13 of 13. The red leg in `gate-logs/C4-verify.log` fails 10 of 13, with (a) to (e) each reporting `Committed` over 0 of 3 fragments; the other three are the guard legs (f), (g) and (h). The tests drive the real `reconcile_step` and the real `create_leased`, `renew_pending` and leased-overwrite functions.
- **The DST property has teeth.** Both new DST tests fail on the base `gc.rs` and pass with the fix at 50 seeds. The both-outcomes test fails on the rule itself. In my base run the seeded test failed on a GC pass error (a blind batch losing a lock race), not on the rule.
- **Read order and compare-and-swap are pinned.** Revoking after the reference set is read fails (a), (b) and the overwrite leg. Revoking without the exact-value precondition fails (d) and the lost-lease leg. Treating a whole conflicted batch as lost fails (g).
- **No publisher bypasses the lease.** Every production commit in `crates/core/src/write.rs:319`, `:368` and `:398` goes through a leased function.
- **Revoked entries reaped early.** `write::sweep_expired_leases` would delete a revoked entry on any clock, which could strand fragments of a half-reclaimed chunk. It has no production caller, and the brief puts it out of scope.

<!-- pdca:leaf-complete -->
