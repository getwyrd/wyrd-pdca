# Build notes: issue 557, gc-expired-lease-reclaim-races-publish (iteration 2)

Built on worktree HEAD `3e2b556`. The brief cites `00f4f49`, an ancestor; the files it cites are the
same in both. "patched" lines are after `patch.diff`.

## Status

- **`cargo xtask ci` is still RED, so the brief's success criterion is not fully met.** One existing
  test fails. Clearing it needs an approval I do not have (next section).
- `gc_expired_lease_race.rs`: red on the base (10 of 13 fail, including all of (a)-(e)), green with the
  patch (13 of 13). Run through `engine/scripts/run-verify.sh`.
- The seeded DST property is red on the base `gc.rs`, green with the patch, and reaches both outcomes.
- **`patch.diff` is the same as iteration 1's.** That review passed the production change (C3, C5,
  T1-T3). The only gating failure is this test, which no permitted change to the patch can fix.

## NEEDS-HUMAN: may one existing test be edited?

The brief asks for two things that cannot both hold: "`cargo xtask ci` is green" and "no existing test
may be edited to pass". It says such a case is a NEEDS-HUMAN item, and the carry-forward holds this
question for the human as "not build work". So I left the test alone. **Another Do round without that
approval will fail the same way.**

The test is `the_brink_leg_reaches_every_outcome_of_the_race` (`crates/dst/tests/network.rs:2098-2126`,
from #560). It requires at least one seed where a renewal **commits after GC has deleted a fragment of
the same object**. That is the defect this issue removes:

- A renewal pins every lease the PUT holds, in one batch (`crates/core/src/write.rs`, `renew_if_due`;
  `crates/core/src/metadata/pending.rs:221-248`).
- So every run the test counts breaks the brief's invariant and contradicts leg (e). Any fix that
  passes (e) brings the count to zero.

### Proposed edit (NOT in `patch.diff`)

It turns the old reach check into a "never" assertion on every property-9 run, and keeps a reach check
for the case that replaces it. It makes the test stricter. Apply it on top of `patch.diff`:

```diff
diff --git a/crates/dst/tests/network.rs b/crates/dst/tests/network.rs
index 975a86a..ce190b3 100644
--- a/crates/dst/tests/network.rs
+++ b/crates/dst/tests/network.rs
@@ -1662,8 +1662,6 @@ struct PacedRun {
     renewed_while_writing: u64,
     /// The first renewal that applied at or past its deadline: `(at, deadline)`.
     late_renewal: Option<(u64, u64)>,
-    /// Whether GC deleted a fragment of the object before that renewal applied.
-    reclaimed_before_late_renewal: bool,
 }
 
 /// Start a cluster of [`PacedDServer`]s sharing one [`Pacer`]. Returns the cluster, the pacer and
@@ -1692,8 +1690,9 @@ async fn start_paced() -> (Cluster, Arc<Pacer>, [Arc<DStore>; N]) {
 /// Asserted at every seed, whichever way the race went, from the order the commits applied in:
 ///  * **no lease is revived** — no `pending:` key GC retired is ever leased or renewed again;
 ///  * **no publication over a lease GC retired**, nor **after a renewal that landed at or past
-///    its deadline** — by then GC may have read the lease as expired and deleted its fragments,
-///    the entry going last, so the renewal's preconditions still held;
+///    its deadline** — by then the lease was no longer the write's to extend;
+///  * **no renewal lands over a chunk GC has begun deleting** — GC revokes an expired lease before
+///    it deletes any fragment, which fails every batch that pins the lease (#557);
 ///  * **a published object is whole** — GC deleted none of its fragments, every one is on its D
 ///    server, it reads back byte-identical, and its pending entries are released;
 ///  * **a refused PUT publishes nothing**.
@@ -1851,10 +1850,16 @@ async fn paced_put(
             let state = pacer.state.lock().unwrap();
             (state.reclaimed.first().copied(), state.late.clone())
         };
-        let reclaimed_before_late_renewal = matches!(
-            (first_reclaim, late_renewal),
-            (Some(reclaim), Some((at, _))) if reclaim < at
-        );
+        // Every renewal pins every lease the PUT holds, so none may land after GC's first delete.
+        for event in &applied {
+            if let (Applied::Renewed { at, .. }, Some(reclaim)) = (event, first_reclaim) {
+                assert!(
+                    *at <= reclaim,
+                    "a renewal landed at {at}, after GC deleted a fragment of the object at \
+                     {reclaim}"
+                );
+            }
+        }
 
         match outcome {
             CommitOutcome::Committed => {
@@ -1988,7 +1993,6 @@ async fn paced_put(
             late: late.len(),
             renewed_while_writing: meta.renewed_while_writing.load(Ordering::SeqCst),
             late_renewal,
-            reclaimed_before_late_renewal,
         }
     })
     .await
@@ -2082,8 +2086,8 @@ async fn a_stalled_put_waits_out_its_writes_and_fails_closed_beside_gc() {
 
 /// Property 9 (issue #560), brink leg — one chunk completes just before the first lease's
 /// deadline, and the renewal it triggers lands on either side of that deadline while GC runs
-/// every millisecond across it, reading the leases as expired once it passes and deleting their
-/// fragments before it retires them. Whichever way the race goes, [`paced_put`]'s invariants hold:
+/// every millisecond across it, revoking the leases it reads as expired once it passes and then
+/// deleting their fragments. Whichever way the race goes, [`paced_put`]'s invariants hold:
 /// in particular, a renewal that lands at or past its deadline is never relied on to publish.
 #[madsim::test]
 async fn a_renewal_racing_gc_at_the_deadline_never_publishes_over_a_lapsed_lease() {
@@ -2094,11 +2098,11 @@ async fn a_renewal_racing_gc_at_the_deadline_never_publishes_over_a_lapsed_lease
 /// The brink leg over [`PACED_SEEDS`] fixed seeds reaches every way the race can go, so the
 /// invariants [`paced_put`] asserts are tested against each: a renewal that landed in time and a
 /// PUT that committed; a renewal that landed at or past its deadline and a PUT that failed closed;
-/// and, among those, one where GC had already deleted some of the object's fragments when the late
-/// renewal landed, which a PUT relying on that renewal would have published over.
+/// and one where GC revoked the leases first and reclaimed the object's fragments, no late renewal
+/// having landed.
 #[test]
 fn the_brink_leg_reaches_every_outcome_of_the_race() {
-    let (mut committed, mut late_refused, mut reclaimed_first) = (0, 0, 0);
+    let (mut committed, mut late_refused, mut gc_first) = (0, 0, 0);
     for seed in 0..PACED_SEEDS {
         let rt = madsim::runtime::Runtime::with_seed_and_config(seed, madsim::Config::default());
         let run = rt.block_on(async {
@@ -2108,11 +2112,9 @@ fn the_brink_leg_reaches_every_outcome_of_the_race() {
         match run.outcome {
             CommitOutcome::Committed => committed += 1,
             CommitOutcome::Conflict if run.late_renewal.is_some() => late_refused += 1,
+            CommitOutcome::Conflict if run.reclaimed >= 1 => gc_first += 1,
             CommitOutcome::Conflict => {}
         }
-        if run.reclaimed_before_late_renewal {
-            reclaimed_first += 1;
-        }
     }
     assert!(committed >= 1, "no seed's renewal landed in time");
     assert!(
@@ -2120,8 +2122,8 @@ fn the_brink_leg_reaches_every_outcome_of_the_race() {
         "no seed's renewal landed past its deadline"
     );
     assert!(
-        reclaimed_first >= 1,
-        "no seed's GC deleted a fragment before a late renewal landed"
+        gc_first >= 1,
+        "no seed's GC reclaimed the object's fragments with the renewal refused"
     );
 }
 
```

Evidence, all with this edit in a scratch clone:

- `cargo xtask ci` with the patch: `all checks passed`, every DST binary included. In the real gate the
  DST binaries after `network` never start, because `cargo test` stops at the first failing one. This
  run shows nothing else is hidden there.
- The same tests with the base `gc.rs`: red, for example "a renewal landed at 11127, after GC deleted a
  fragment of the object at 11099". So the new assertion detects the defect.

One comment would also be out of date and could go in the same edit:
`crates/core/tests/buffered_lease_renewal.rs:498-501` ("its pending entry, which GC deletes last, still
matched the batch's preconditions"). That test still passes.

## NEEDS-HUMAN: a published PUT can be answered with an error on TiKV

Found by iteration 1's adversary and held for the human. I did not fix it.

- **What happens:** a PUT commits just before its lease expires, and GC revokes that lease while the
  PUT's `release` is in flight. `release` is a blind delete, and on TiKV a blind batch that loses a lock
  race is an error. The object is published and whole, but the client is told the PUT failed.
- **When:** only with `--gc-expired-pending`, in a window about one round trip wide.
- **Why not in `gc.rs`:** I looked for another read order that avoids it and found none. The race needs
  only that GC's ledger write lands while the release is in flight. Any GC step that stops a pinned
  batch has to write that entry, wherever it sits in the pass.
- **Where the fix belongs:** the writer's side, by retrying `release` or not failing a PUT that has
  committed. The brief puts writers out of scope, so I suggest a tracking issue.

## C4-ci on the worktree (this round)

The brink test is the only failure. fmt, clippy, typos, docs lint and render, build, workspace tests,
machete, deny (both configs), conformance, statics and deploy-guard all pass.

## Prior art (the T4 item)

Re-checked against api.github.com on 2026-12-23:

- #557 is open. The only open PR is #1290 (docs-immutability CI), unrelated.
- PRs mentioning 557, all merged: #559, #565, #617, #621, #627, #1148, and #601, a dependency bump.
- Closed unmerged PRs matching "gc": only #647 (segmented chunk maps). Matching "lease": none.

This agrees with the brief: nothing duplicates this fix, and no earlier attempt at it was rejected.

## The change

`gc::reconcile` now **revokes** every expired lease before it reads what it judges chunks by (patched
`gc.rs:538`).

- `revoke_expired_leases` (patched `:2084`): a compare-and-swap per lease, from the raw bytes the scan
  returned to `lease_expiry_millis: 0`. At most `CONDITIONAL_BATCH` leases per commit. On `Conflict`,
  each lease is tried alone, so one loser costs only itself: the shape of `Sweep::record_intents`
  (base `:931-983`).
- `expired_pending_chunks` (patched `:2135`, base `:2006`) returns leases already revoked separately
  from those still to revoke, so a held chunk costs one ledger write in all.
- The `pending:` entry is still deleted last, and only when nothing of the chunk is left.

**Why expiry 0.** A writer whose clock lags could read the new bytes and pin those, so the new value must
be dead on every clock. Every lease consumer tests `expiry <= now`, so 0 is the only such value. It is
still an ordinary lease to every reader, older custodians included: no format change.

**Unknown results.** An `Err` from a revocation ends the pass before anything is judged or deleted. The
next pass reads the revoked or the original entry, and handles both.

**Clock.** No new clock read. The pass's own `now_millis` decides expiry, as before.

## Read order

Was: gate, staged, reference set, `pending:`, `retire:bytes:`, window.
Now: gate, **`pending:` and revocation**, staged, reference set, `retire:bytes:`, window.

- **Staged before reference set:** unchanged. The `pending:` read precedes both, so a commit that landed
  before the revocation is in whichever reading GC judges the chunk by.
- **`retire:bytes:` after the reference set, before the window:** unchanged. That argument is about when a
  fragment became unreferenced, and uses no fact about when the lease was read.
- **A lease read earlier can go stale, harmlessly.** Once revoked it cannot be renewed. If its writer
  releases it, the object is already in the reference set. If that object is unlinked before the
  reference-set read, the later two reads see the unlink's marks or its obligation, as before. A mark
  outside the pass's window already leaves the fragment for a later pass.

## What I ruled out

- **Deleting the entry first** (the issue's direction): the brief measured at least 9 broken tests, and a
  pass that dies loses the evidence.
- **Revoking after the reference set, then reading the set again:** also correct, but it adds a second full
  `inode:` scan and `seg:` resolution to every pass with new expired leases. Moving the read adds none.
- **A check on the writer's side:** it cannot see a delete GC has not recorded (the brief's argument).

## Side effects to know about

- Leases are revoked even in a pass that then reclaims nothing (incomplete reference set, retirement owed).
  A writer still inside the clock-skew window is refused then too. Fail-closed.
- Expired entries of committed objects whose release never ran are rewritten once. Their bytes stay
  protected by the reference set.
- A pass that loses a lease and reclaims nothing answers `Partial`, as one that loses an intent does.
- Already on the base, not fixed: an entry whose fragments were all deleted by a pass that died before
  removing it stays in the ledger. No bytes are involved.

## Changes beyond the brief's list

- **Only the chunk's own key counts as its lease.** `pending:07` parses to chunk 7, so on the base an expired
  entry under that spelling let GC delete a chunk whose real lease, `pending:7`, was live. Revoking the odd
  key stops no writer, so the invariant needs this. The entry is skipped and named to the operator.
- **Comments the change made false:** `ExpiredPendingPolicy` in `gc.rs`,
  `crates/server/src/cli/custodian_role.rs:178-180` and `crates/server/src/custodian.rs:648-649` said the
  writer then commits over missing bytes. Comment-only. The `Defer` default, the flag and the `#1276` "yet"
  wording are untouched.

## Refuting my own tests

- **(a) Genuine red? Yes.** `run-verify.sh` reverts production and keeps the test: (a)-(e) fail with "the
  writer was answered `Committed` and GC deleted its bytes". (f), (g) and (h) pass on both sides, as the brief
  asks. With the base `gc.rs`, both DST property tests and the regression-seed replay fail.
- **(b) Production path? Yes.** The tests drive `reconcile_step`, `create_leased`, both overwrites and
  `renew_pending`. Only the stores are test doubles, at the trait seams.
- **(c) Fixture includes the fault? Yes.** The writer's batch really commits inside the pass, and a leg whose
  cut is never reached panics instead of passing. The DST reach leg asserts, for each batch, a win by the
  writer, a win by GC, a win after GC read the lease as expired, and an answer between two deletes.

Not covered: the audit line for a lost revocation (`emit_lease_changed`) has no assertion, and the DST writer
stops at its commit, so it cannot show the TiKV release error above. Real TiKV was not run.
