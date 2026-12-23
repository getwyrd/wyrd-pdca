# Adversarial review: issue 557

I tried to refute the fix and could not. No input I tried published an object over missing bytes. The gating red is real, but it comes from a conflict between the brief and an existing test, not from a defect in the patch. Another rebuild under the same brief will fail the same way.

I re-ran the evidence in scratch clones of the target. The toolchain was available, so nothing below is provisional.

## Needs a decision

- NEEDS-HUMAN [human] — **The brief cannot be satisfied as written: an existing test requires the bug to be reachable.** `crates/dst/tests/network.rs:2122-2125` (`the_brink_leg_reaches_every_outcome_of_the_race`) asserts `reclaimed_first >= 1`. That means some seed must have GC delete a fragment before a renewal pinning the same leases lands. The brief's invariant forbids exactly that ("once GC may delete any byte of a chunk, no batch that pins that chunk's lease can commit any more"). A renewal pins every lease the PUT holds in one batch (`crates/core/src/write.rs:726-736`), so any correct fix drives this count to zero.
  - **Measured:** the count is 20 of 64 seeds on the base, 0 of 64 with the patch, and 0 of 2,000 with the patch when I raised the seed count. The other two outcomes the test wants are still reached with the patch (11 committed, 25 refused late).
  - **Why iterating does not help:** the brief demands a green `cargo xtask ci` and also says "no existing test may be edited to pass". Plan checked its rough version only against the `wyrd-custodian` tests, so it did not see this one. All four earlier rounds were sent back for a `wyrd-dst` failure of this gate. This round's failure is this one assertion, in both attempts (`gate-logs/C4-ci.log`).
  - **Decision needed:** allow this one test to change. I suggest asserting `reclaimed_first == 0`, which turns it into a regression check for #557, and correcting the comments at `:1513-1514`, `:2083-2087` and `:2094-2098`, which describe the old order. With that assertion inverted in a scratch clone, both brink tests pass.

## What else the red gate hides

- **Three DST test binaries never ran in the gate.** `cargo test -p wyrd-dst` (`xtask/src/main.rs:1811-1814`) stops at the first failing binary, so `no_fdb_linkage`, `segmented_publication` and `tikv_await_commit_interleaving` have no gate evidence this round. I ran those three on the patch at the gate's 50 seeds, and all pass. A run of the whole tier with `--no-fail-fast`, at one seed per test, fails only on the assertion above. The unverifiable diff-coverage row has the same cause.

## Observations that need no decision

- **A writer can now lose its commit in a pass that reclaims nothing.** Leases are revoked at `crates/custodian/src/gc.rs:542`, before the pass learns that a retirement is owed (`:600`) or that the reference set is incomplete (`:569`).
  - **Concrete case:** one expired lease, one `retire:bytes:` record present, and a writer whose clock is behind. The pass keeps every fragment in both versions, but the later `create_leased` is answered `Committed` on the base and `Conflict` with the patch.
  - **Why I do not count it against the fix:** it fails closed, the invariant needs the revocation before those reads, and `--gc-expired-pending` already requires that no writers are running. The cost is only partly stated at `gc.rs:443-446`, which describes the write being lost along with its fragments.
- **Two production comments still describe the old data loss.** `crates/server/src/custodian.rs:647-649` says reclaiming "lets the writer commit over missing bytes", and `crates/server/src/cli/custodian_role.rs:177-179` says "silent data loss". With the patch the writer is refused instead. The patch corrected the same claim at `crates/custodian/src/gc.rs:443-446` but not these. The comment at `crates/core/tests/buffered_lease_renewal.rs:498-501` is stale in the same way. The brief did not list these files, so they can be fixed together with the test change above.
- **One claim has no test.** `crates/custodian/src/gc.rs:2073-2074` says an already revoked entry "is written no second time". Removing that branch (`:2111-2112`) leaves all 13 new tests passing. The only effect is an extra write per pass, so correctness is not at stake.

## Attempted to refute; could not

- **Red to green:** the new test file passes 13 of 13 with the patch. In the gate's red leg 10 fail on the base; the 3 that pass are (f), (g) and (h), which the brief says hold before and after. The gate's "13 test(s) ran red" counts tests run, not tests that failed.
- **Production path:** the tests drive the real `reconcile_step`, `create_leased`, both leased overwrites and `renew_pending`, not copies of them.
- **The DST property detects the bug:** both new properties (`crates/dst/tests/custodian.rs:8729`, `:8745`) fail when run against the base `gc.rs`. C4-verify does not check this.
- **Tests that would miss a broken fix:** I broke the fix in eight other ways and the new tests caught each one. These were a revoked expiry of 1, treating a lost swap as revoked, giving up on a whole batch after one loss, unbounded batches, double-sized batches, ignoring an unknown commit result, shifting the expiry boundary, and revoking after the reference set is read.
- **Write skew on the networked stores:** a commit that only reads the `pending:` key still conflicts with the revocation. TiKV takes a locking read (`crates/metadata-tikv/src/lib.rs:1391`) and FoundationDB a non-snapshot read (`crates/metadata-fdb/src/lib.rs:1489`). This is from reading the code; I did not run either backend.
- **Re-leasing a revoked chunk:** `put_pending` writes blindly and could revive a revoked entry if a chunk id were reused. The gateway and CLI PUT paths mint fresh ids under a random epoch (`crates/server/src/lib.rs:575-624`), so I found no way to reach it.

<!-- pdca:leaf-complete -->
