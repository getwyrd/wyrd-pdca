# Adversarial review — issue 1311

I could not break the fix inside the brief's literal scope, which is a mark the store **refuses**.
I found one case outside that wording that still loses the fragment on shipped stores, and two weak
pieces of evidence. Everything below was run in a scratch copy; the target was not modified.

## Findings

- NEEDS-HUMAN [human] — `crates/custodian/src/premark.rs:626`: **the same loss remains when the
  vacated mark is readable but does not decode.** That arm pins the mark and writes no settlement
  record, so nothing durable says the grace is owed. This is the brief's third case ("an operator
  later clears it or writes an old one … needs no crash and no race"), and unlike a refused mark it
  needs no store change (#1282) to happen.
  Failing case, run for both movers on the patched tree: seed `orphan:1:81:0` = `no mark`, make the
  move, then let the operator repair the mark, under the default `Defer`.
  Replaced by an old mark: the fragment is **gone 2 ms after the move**. Cleared: it is **still there
  after 30 graces, with no mark**. The base gives the same result, so this is not a regression.
  The brief's Invariant and Success criterion ("however a move ends") cover this case, but its Design §1
  asks for a record only for a refused mark, and its test note expects none for an undecodable one.
  Decide whether to widen this change (write the record in that arm too) or to track it as its own issue.
  If it is deferred, the new comment at `crates/custodian/src/gc.rs:933-937` needs correcting: it says
  every dereference leaves a mark, a settlement record or an obligation, and this one leaves none.

- NEEDS-HUMAN [impl] — `crates/dst/tests/custodian.rs:9917`: **the GC-overlap simulation arm does not
  detect the defect it was added for.** The brief says both new arms are red on the base. With
  production reverted I ran each arm alone, with the mark changed under the move:
  - pass stops between the commits: red, 12 of 96 runs. This arm is sound.
  - GC pass overlaps the commits: **green, 0 of 576 runs red** (every change instant under the move ×
    every GC start in 0..72 half hops, both changes).

  The two commits are only a read and a commit apart, so GC never gets from its reference read to its
  swap in between. `gc_across` and `gc_between` (`:9939-9940`) are still true, because they record only
  when the pass began and ended, so the coverage leg certifies a window the base survives.
  The coverage leg also stays green on the patched tree with `require_absent(vacated_key(..))`
  removed from `crates/custodian/src/gc.rs:780`. The seeded leg caught that removal in 4 of 8 sweeps of
  50 seeds, and in the runs I read it did so through a mark changed after the move's last read, not
  through this overlap.
  Fix: delay the answer to the move's commit in the GC walk, as `rival` already does (`:9720`). With a
  delay of 16 half hops the base went red in 56 of 288 "replaced" runs, and the patch stayed green.
  Also assert a flag that GC's swap was attempted between the two commits.

- NEEDS-HUMAN [impl] — `crates/custodian/src/gc.rs:682`, `:690`, `:691`: **no test checks what GC
  answers after settling or holding.** The brief requires that a pass which settles a mark is not
  `Satisfied` (§4), nor one that holds a fragment for a record or a fresh mark (§2.1). I disabled
  `settled.any`, `sweep.settlement_held` and `settled.waiting` all at once, and **every `wyrd-custodian`
  test still passed**. GC could therefore certify a store as converged while a grace is still owed.
  The production code looks right; only the tests are missing. `collect_at`
  (`crates/custodian/tests/vacated_mark_settlement.rs:547`) checks only that the pass answered, and the
  `Partial` at `crates/custodian/src/vacated.rs:598` is also produced by a lost intent. Assert the
  answer of a pass that only settles, one that only holds an expired-lease fragment, and one that only
  leaves a waiting record. C5-mutants is still pending, so no gate has reported this.

- NEEDS-HUMAN [human] — `gate-logs/T4-batch-review.log:10`: **the gating rubric review has not run.**
  All three codex passes and their retries failed because the login token was revoked. That is an
  environment fault and says nothing against the patch, but it is why `check-gates.json` is `fail`.
  Sign in again and re-run it before sign-off.

- Minor, no action required: `crates/custodian/src/premark.rs:645-647` reports an unreadable standing
  record as `Unsettled`. The operator text for that (`crates/custodian/src/rebalance.rs:924`,
  `crates/custodian/src/reconstruction.rs:1789`) says a GC pass will mark the bytes, but GC never
  settles such a record. The `fault` field does say it waits for a human.

## Attempted to refute, and could not

- **Red→green.** Reproduced: 4 of 8 tests in `vacated_mark_settlement` fail with production reverted,
  and all 8 pass with the fix, three runs in a row. The tests drive the real `reconcile_step`.
- **GC's guards.** Each of these changes turned a crate test red: dropping the record check from the
  swap; dropping either read in the expired-lease arm, or swapping their order; keeping the record in
  the committed pre-mark; dropping the placement precondition in `settle`; never settling in GC.
- **Schedules.** 3,000 seeds of the seeded leg passed on the patch, as did a grid of 4,320 GC-overlap
  runs with the move's answer delayed by 0 to 24 half hops.
- **Other mark writers, by reading.** I found no order in which the post-restore pass
  (`crates/custodian/src/restore.rs:865`), the orphan-identity lap or the fragment-less sweep loses a
  debt. A restored record licenses no more than a restored mark already does. #1314 is a settled
  deferral and I did not pursue it.

<!-- pdca:leaf-complete -->
