# Adversarial review — issue 557 / gc-expired-lease-reclaim-races-publish

**Verdict:** I could not break the production fix. The patch still cannot be accepted as it
stands: the gating C4-ci red is caused by the patch, repeats every run, and cannot be cleared
within the brief's own rules. One human decision is needed.

All runs were in throwaway copies of `$PDCA_TARGET`, one patched and one at the pre-fix base.

## Needs a decision

- NEEDS-HUMAN [human] — `crates/dst/tests/network.rs:2122-2125`: **an existing test requires the
  defect this patch removes, so three of the brief's terms cannot all hold.**
  `the_brink_leg_reaches_every_outcome_of_the_race` asserts that in some seed GC deleted one of the
  object's fragments and a late renewal pinning its leases then still *applied*. Leg (e) of the
  brief forbids exactly that.
  - **Measured:** at the shipped 64 seeds the test passes on the base and fails with the patch.
    Widened to 3000 seeds, `reclaimed_first` is **807 on the base and 0 with the patch**
    (`committed` is 726 on both). It is unreachable, not rare. It is the only failing test in both
    C4-ci attempts (`gate-logs/C4-ci.log:6069`, `:11149`).
  - **Nothing else is hidden behind it.** `cargo test` stops at the first failing binary, so C4-ci
    never ran the three `wyrd-dst` binaries after `network`. I ran the whole crate with
    `--no-fail-fast` at 50 seeds: those three pass, and this is the crate's only failure.
  - **The conflict:** leg (e), "`cargo xtask ci` is green" and "no existing test may be edited to
    pass" are mutually unsatisfiable. The brief's no-edit rule rests on a trial of the
    `wyrd-custodian` tests only; it does not mention `wyrd-dst`. The brief says such a case is a
    NEEDS-HUMAN item.
  - **Another automatic rebuild will not help.** Round 1 was sent back for a `wyrd-dst` red, and
    this round is red there too. Any correct fix fails this assertion.
  - **Decision:** authorise an edit to this one test. I suggest replacing the assertion with its
    inverse (`reclaimed_first == 0`), plus a new reach check that some seed's late renewal was
    *refused* after GC had deleted a fragment, so the leg still proves it reaches the window.
    `Ledger::apply` does not record refused batches today, so that check needs a small addition.
    The same edit should correct the prose the fix makes false, at `network.rs:1695-1696` and
    `:2095-2098`.

## Gate claims that are wrong or misleading

- `check-gates.json`, C4-diff-cov: "the shipped test did not pass under llvm-cov" is wrong. The
  shipped tests passed there (`gate-logs/C4-diff-cov.log:35-41`, `:1147`). The run exited 101 on the
  same `network.rs:2122` assertion (`:1208-1215`). Diff coverage is therefore unmeasured because of
  the item above, and says nothing against the new tests.
- `check-gates.json`, C4-verify: "13 test(s) ran red" overstates it. On the base 10 failed and 3
  passed (`gate-logs/C4-verify.log:118`). The 3 are the guard legs (f), (g) and (h), which the brief
  expects to be green before and after. The red→green verdict itself holds.
- `check-gates.json`, T4 batch review: "0 blocking" is not evidence that the patch is mergeable. All
  three passes returned no findings on a patch that fails an existing DST test every time.

## Minor, no decision needed

- `crates/custodian/src/gc.rs:2104` and `:2155`: the two new operator signals are untested. With both
  removed (the `lease-changed` audit event, and the naming of a skipped `pending:07`-style key), all
  718 `wyrd-custodian` tests still pass. The second matters more: the function's doc promises the
  entry is "skipped and named", and the test at
  `crates/custodian/tests/gc_expired_lease_race.rs:660` checks only that it is left in place. The
  peer signals are asserted (`crates/custodian/tests/gc.rs:1194`, `gc_mark_sweep.rs:1378`). Worth
  adding in whichever round makes the edit above; not worth a round of its own.
- `crates/custodian/src/gc.rs:539`: by reading only, not run. The `pending:` scan now comes before the
  corrupt-record signals at `:556-585`; on the base it came after them. Under `Reclaim`, if that scan
  fails on every pass (for example, past the scan cap), the pass ends before naming any unreadable
  committed or staged record. The base named them first and then failed. The fix needs this order, so
  it is a cost to know about, not a defect.
- `crates/server/tests/custodian_gc.rs:763-764`: this comment still says the swept writer "then
  commits a chunk map over missing bytes", which is no longer true. The patch corrected the same
  sentence in `custodian_role.rs` and `server/src/custodian.rs`.

## Attempted to refute; could not

- **Red→green evidence.** The new tests drive the real `reconcile_step` and the real
  `metadata::*_leased` and `renew_pending` functions, not copies. The new DST property fails on the
  base for the stated reason and passes with the patch at 400 seeds.
- **Tests passing for the wrong reason.** Four mutants were all caught: revoked expiry of 1 instead
  of 0, a revocation with no precondition, revocation moved after the reference read, and a lost
  revocation not recorded.
- **Write skew** (a create that only *requires* the lease commits beside GC's rewrite of it). This
  would defeat the design, but the networked backends prevent it: TiKV reads preconditions with a
  locking `get_for_update` (`crates/metadata-tikv/src/lib.rs:1391`), and FDB reads them non-snapshot
  (`crates/metadata-fdb/src/lib.rs:1486-1489`). The DST model locks precondition keys too.
- **A writer that leases but does not pin.** Every production commit of leased chunks goes through a
  `_leased` variant (`crates/core/src/write.rs:319`, `:368`, `:398`).
- **A writer whose clock is far behind**, including the CLI's fixed zero: expiry 0 is refused at every
  clock reading, so it cannot pin the revoked entry again.
- **A revocation with an unknown result, or a writer's batch that lands late:** the pass ends before
  any delete, and a late batch no longer matches the rewritten entry.

<!-- pdca:leaf-complete -->
