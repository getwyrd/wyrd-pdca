# Adversarial review: issue 557

**Result:** I could not refute the production fix. I did refute the assumption that C4's red can be fixed by rebuilding. An existing test requires the interleaving this fix has to make impossible, and the brief forbids editing existing tests.

## Needs a human

- NEEDS-HUMAN [human] — **The gating C4 failure is a contradiction in the brief, not a build defect; another Do round cannot clear it.** `crates/dst/tests/network.rs:2122-2125` (existing, not touched by the patch) fails unless some seed has GC delete a fragment *before* a late renewal lands.
  - **Why no correct fix can pass it:** a renewal pins every lease the PUT holds (`crates/core/src/write.rs:726-728`). A renewal that lands after a delete is therefore exactly what the brief's invariant and leg (e) forbid (`crates/custodian/tests/gc_expired_lease_race.rs:714`).
  - **Measured**, with separate build directories for base and fix, over the test's own 64 fixed seeds:

    | Outcome of the PUT | Base | Fix |
    |---|---|---|
    | Committed | 11 | 11 |
    | Refused; renewal landed late, nothing deleted before it | 33 | 25 |
    | Refused; renewal landed late, after a GC delete (**what the test requires**) | 20 | **0** |
    | Refused; GC deleted fragments, no late renewal landed | 0 | 17 |
    | Refused; no late renewal, nothing deleted | 0 | 11 |

  - The seeds are fixed, so this is deterministic, not a flake. It is the only failing step in both attempts in `gate-logs/C4-ci.log`. The other 11 tests in the file pass with the fix.
  - **The plan missed it:** the brief says a rough version passed "all other `wyrd-custodian` tests". This test is in `wyrd-dst`. The brief also says a test that seems to need editing is a NEEDS-HUMAN item, which is this one.
  - **Decision needed:** allow an edit to this one test. The table suggests asserting `reclaimed_first == 0`, plus a new reach check for "GC deleted fragments and the renewal was refused" (17 seeds with the fix, 0 on base). The comments at `:1694-1696` and `:2097-2098` describe the old behaviour and would change too.

## Gate claims that say more than they show

- `C4-diff-cov` reports that "the shipped test did not pass under llvm-cov". That is wrong: the test that failed there is the same existing one, `crates/dst/tests/network.rs:2122`, not a test this patch ships. Coverage is unmeasured for the reason above, and the row says nothing against the patch.
- `C4-verify` reports "14 test(s) ran red". In fact 10 failed and 4 passed on base. The four are (f), (g), (h) and `a_pass_that_finishes_a_chunk_only_deletes_its_entry`, which the test file's header declares green on both sides. The red-to-green result itself holds.

## Attempts to refute the fix that failed

- **Red-to-green evidence:** reproduced. `gc_expired_lease_race.rs` gives 10 failed / 4 passed on base and 14 / 14 with the fix, through the production `reconcile_step`, `create_leased`, both leased overwrites and `renew_pending`. Both new DST tests also fail on base and pass with the fix. In my one base run, the reach test failed on the rule itself (`crates/dst/tests/custodian.rs:8701`: answered `Committed`, bytes deleted). The seeded one failed earlier, on its "GC pass failed" assertion (`:8680`), so that run does not show it going red on the rule.
- **Weak tests:** I broke `crates/custodian/src/gc.rs` five ways, and the new test file caught each one:
  - revoked expiry of 1 instead of 0 (`:402`), which addresses the round 3 finding about the CLI's zero clock;
  - a lost swap counted as revoked;
  - a swap with no precondition;
  - no per-lease retry after a batch conflict;
  - revocation moved after the reference-set read (`:543` / `:569`).
- **A schedule that breaks the race:** none found. The seeded property (`crates/dst/tests/custodian.rs:8729`) held over 20,000 seeds and the reach test (`:8745`) over 2,000. CI runs 50.
- **Unknown commit result, late-landing revocation, two GC passes at once (by reading):** an error ends the pass before any delete (`gc.rs:2117` onward). A revocation that lands late either loses its swap or revokes an entry whose object the next pass sees as referenced.
- **Moving the `pending:` read earlier (by reading):** the order of reference set, then `retire:bytes:`, then window is unchanged, so the #1085 argument still holds. All `wyrd-custodian` tests pass with no existing test edited.

## Minor, no action required this round

- Two server comments still say the swept writer "commits a chunk map over missing bytes": `crates/server/src/cli/custodian_role.rs:178` and `crates/server/src/custodian.rs:649`. The fix makes that false, and the patch corrected the same sentence in `gc.rs`. The brief's scope list does not name these files. The advice they support (keep `Defer` while writers run) is still right, because a healthy write is still lost.

<!-- pdca:leaf-complete -->
