# Build notes: issue 557, GC's expired-lease reclaim races a pinned batch

Base: `origin/main` at `3e2b556` (the worktree's HEAD). Of the files the brief cites, only
`metadata/ops.rs` shifted since its `00f4f49`. "Base" line numbers are on `3e2b556`; "new"
ones are after the patch.

## NEEDS-HUMAN: one existing test demands the behaviour this issue removes, so C4 stays red

**The race is fixed, but `cargo xtask ci` is red, on one test.** That test is
`the_brink_leg_reaches_every_outcome_of_the_race`, at `crates/dst/tests/network.rs:2122`:

> no seed's GC deleted a fragment before a late renewal landed

It is the only failure in the whole `cargo xtask ci` run on this patch. The brief says no existing
test may be edited to pass, and that one which seems to need it is a NEEDS-HUMAN item, so I did not
edit it.

**Why no correct fix can pass it.** The test needs at least one seed in which a lease renewal
*commits after* GC has deleted a fragment of the same object (`network.rs:1854-1857`, asserted at
`:2122-2125`). A PUT's renewal pins every lease the PUT holds, including the one on the chunk GC is
deleting. The brief's invariant is: "once GC may delete any byte of a chunk, no batch that pins that
chunk's lease can commit any more", renewals included. So the test asks for exactly the event the
invariant forbids. Leg (e) of the success criterion forbids the same event. #560 added the assertion
to show its writer-side re-check was exercised while this race was still open.

**This probably explains both carry-forward rounds.** They failed at the same command
(`cargo test -p wyrd-dst (--cfg madsim)`). I did not open `iteration-v1/` or `iteration-v2/` (my
input is the brief only), so whether it was this test there is an inference. Another automatic
rebuild will not clear it.

**Decision needed: approve the edit in the appendix, or reject it.** It is written and tested but is
*not* in `patch.diff`. It makes the test stricter:

- The event becomes an assertion that it never happens, at every seed and on every leg of
  `paced_put`.
- The coverage count becomes "the store refused a renewal because GC had revoked a lease first".

What I measured with it, in a scratch checkout:

| Tree | `xtask dst` |
|---|---|
| this patch + the edit | exit 0, every binary green; over 64 seeds: committed 11, late and refused 25, revoked first 28 |
| base `gc.rs` + the edit | red: `a renewal landed after GC had deleted a fragment of the object: Some((11127, 11036))` |

To apply it, save the appendix diff as a file and run `git apply <file>` on top of the patch, then
`cargo xtask ci`. I ran the DST tier with the edit, not a second full CI run.

## What was wrong

A pass read the reference set (base `gc.rs:527`), then the expired leases (base `:553-556`), deleted
the bytes (base `:883`), and touched the `pending:` entry only at the end (base `:613-617`). Writers
pin the entry's exact bytes (`crates/core/src/metadata/pending.rs:264-285`, `renew_pending`
`:221-248`), so nothing GC did before that last step could refuse them.

## What changed: revoke, then judge, then delete

Under `Reclaim`, a pass now:

1. scans `pending:` and moves each expired entry, by compare-and-swap from the exact bytes read, to
   `lease_expiry_millis = 0` (new `gc.rs:542`, `revoke_expired_leases` `:2094`,
   `REVOKED_EXPIRY_MILLIS` `:402`);
2. only then reads the staged class, the reference set, `retire:bytes:` and the window (new `:554`,
   `:569`, `:600`, `:605`);
3. deletes a chunk's bytes only if its revocation committed, and the entry after the last fragment,
   as before.

A pinned batch therefore either landed before the revocation, and the reference set shows its object
(or the swap lost to its renewal), or it is refused.

- **Zero** is live on no clock, including the CLI's fixed 0. It is an ordinary expired lease to every
  other reader, so there is no wire change, and an older custodian still handles it.
- **Bounded, one loser costs only itself:** commits of at most `CONDITIONAL_BATCH`; on `Conflict` each
  lease is retried alone. This mirrors `record_intents`/`destroy` (base `gc.rs:931-983`).
- **Unknown commit result:** the error ends the pass before any delete.
- **A lost lease** is skipped as `lease-changed` (new `:925-929`), and a pass that otherwise did
  nothing answers `Partial`, not `Satisfied` (new `:669`), as a lost mark already does.
- **Entries under a key no writer spells** (`pending:07`, which parses to chunk 7) are named to an
  operator and skipped. Revoking `pending:07` would not stop a writer that pins `pending:7`, so on
  base such an entry licenses the same loss. This is a small addition the invariant needs.

Networked backends honour this: TiKV reads preconditions with `get_for_update`
(`crates/metadata-tikv/src/lib.rs:1391`) and FDB with non-snapshot reads
(`crates/metadata-fdb/src/lib.rs:1489`). That is a code read; I ran neither backend.

Comments and docs the change made false: `gc.rs` module doc (base `:43-44`), arm comment (base
`:874-876`), `ExpiredPendingPolicy` (base `:418-420`); `write.rs:668-670`; `pending.rs:45` and
`:260-263`; `06-runtime-view.md:22` and `:86`. The streaming PUT's "yet" wording (#1276) is unchanged.

## The read that moved

Only the `pending:` read moved: from after the reference set to before the staged read. Staged, then
referenced, then `retire:bytes:`, then window is unchanged.

- **Staged before referenced:** untouched, so a publication still cannot slip between them.
- **`pending:` before referenced:** a create that landed earlier is in the later read. The old order
  protected a chunk whose lease was *released* between the two reads. Release follows the commit, so
  the reference set now shows that object too.
- **Object unlinked during the pass:** its lease could still be present and be revoked. The unlink
  leaves an `orphan:` mark or a `retire:bytes:` record, and both are still read after the reference
  set, so the grace window and the owed-retirement hold apply as before.
- **`retire:bytes:`:** still skipped when no lease is reclaimable (new `:600`).

## Behaviour to be aware of

- An expired lease is revoked even if its chunk is not reclaimed in that pass. A slow writer is then
  refused where it might have been lucky. That is fail-closed, and such a lease was already dead.
- A leftover entry of a committed object costs one extra write, once.
- `Defer`, the deployed default, reads and writes nothing here, as before.

## Alternatives ruled out

- **Delete the entry first.** The brief measured it: it fails (a) and (b) in the old read order, and
  in the new one breaks at least 9 existing tests, because the evidence goes before the bytes.
- **Judge, revoke, then read everything again.** Correct, but each pass reads `mpu:`/`sidx:`/`part:`,
  `inode:`, `retire:` and the window twice, for about 40-60 more lines. It buys only not revoking
  leases whose chunk is kept.
- **A `revoked` field on `PendingEntry`.** A wire change plus its round-trip test, and it still needs
  the zero expiry, because older writers would ignore the field.
- **Reuse `orphan:` reclaiming marks.** Writers do not pin marks, so a mark refuses no commit.

## Refuting my own test

- **(a) Genuine red? Yes.** `run-verify.sh` on this exact patch: 13 of 13 pass with the fix; with
  production reverted 10 fail and 3 pass, and the 3 are the guards (f), (g), (h). The DST property is
  also red with `gc.rs` reverted: both new tests and the regression-seed test fail with the writer
  answered `Committed` and bytes gone.
- **(b) Production path? Yes.** The legs drive the real `reconcile_step`, `create_leased`, both leased
  overwrites and `renew_pending`. Only the stores are in-memory, as in the crate's other tests.
- **(c) Fixture includes the fault? Yes.** The writer really commits inside the pass, at the scan or
  the delete. Every run also has an expired chunk nobody claims, which must be reclaimed, so a GC that
  deletes nothing fails. The DST property proves its seeds reach both outcomes, and the point between
  two deletes.

Beyond the brief's legs (a)-(h) the test file covers both leased overwrites, a pass that died between
two deletes, an unknown commit result, a pass that lost its only lease, and the odd-key entry.

## Checks run

| Check | Result |
|---|---|
| `run-verify.sh`, final patch | PASS (13 green; 10 red without the fix) |
| `xtask ci`, final tree | **red**: only `network.rs:2122`; every other check passed |
| `xtask dst`, unpatched base | green |
| `cargo fmt --all --check`, `git diff --check` | clean |
| gitleaks over the patch | no leaks (the target's pre-commit hook) |
| patch applies to `origin/main` | yes |

No existing test's body or assertions were edited. In `crates/dst/tests/custodian.rs` the patch only
adds lines: the property, its two registrations, and one call at the end of
`committed_regression_seeds_stay_green`.

T4 (prior art) from round 1: I have nothing to add to the brief's own search; it is for the human.

## Follow-up, not done here

Two comments in `crates/server` still say the writer can commit "over missing bytes" under `Reclaim`:
`crates/server/src/custodian.rs:649` and `crates/server/src/cli/custodian_role.rs:178`. That is now
out of date (the commit is refused), but the files are outside the brief's scope. The advice to keep
`Defer` still holds, because a healthy write can still be lost.

## Appendix: the proposed `network.rs` edit (NOT in `patch.diff`)

```diff
diff --git a/crates/dst/tests/network.rs b/crates/dst/tests/network.rs
index 975a86a..0267a90 100644
--- a/crates/dst/tests/network.rs
+++ b/crates/dst/tests/network.rs
@@ -1377,6 +1377,9 @@ struct Ledger {
     renewal_lag: u64,
     applied: Mutex<Vec<Applied>>,
     renewed_while_writing: AtomicU64,
+    /// Renewals the store refused: the writer had judged every lease live, and GC changed an entry
+    /// before the batch landed.
+    renewals_refused: AtomicU64,
     expiries: Mutex<HashMap<Vec<u8>, u64>>,
 }
 
@@ -1424,6 +1427,9 @@ impl Ledger {
         let outcome = self.inner.commit(batch).await?;
         let at = self.clock.now();
         if outcome == CommitOutcome::Conflict {
+            if renewal {
+                self.renewals_refused.fetch_add(1, Ordering::SeqCst);
+            }
             return Ok(outcome);
         }
         let mut expiries = self.expiries.lock().unwrap();
@@ -1660,10 +1666,10 @@ struct PacedRun {
     late: usize,
     /// Renewals that applied while D servers held unpublished writes of the object.
     renewed_while_writing: u64,
+    /// Renewals the store refused because GC had revoked a lease before they landed.
+    renewals_refused: u64,
     /// The first renewal that applied at or past its deadline: `(at, deadline)`.
     late_renewal: Option<(u64, u64)>,
-    /// Whether GC deleted a fragment of the object before that renewal applied.
-    reclaimed_before_late_renewal: bool,
 }
 
 /// Start a cluster of [`PacedDServer`]s sharing one [`Pacer`]. Returns the cluster, the pacer and
@@ -1692,8 +1698,9 @@ async fn start_paced() -> (Cluster, Arc<Pacer>, [Arc<DStore>; N]) {
 /// Asserted at every seed, whichever way the race went, from the order the commits applied in:
 ///  * **no lease is revived** — no `pending:` key GC retired is ever leased or renewed again;
 ///  * **no publication over a lease GC retired**, nor **after a renewal that landed at or past
-///    its deadline** — by then GC may have read the lease as expired and deleted its fragments,
-///    the entry going last, so the renewal's preconditions still held;
+///    its deadline** — the lease it extended was already dead;
+///  * **no renewal lands once GC has deleted a fragment** of the object — GC revokes the lease
+///    first (#557), so the batch that pins it is refused from then on;
 ///  * **a published object is whole** — GC deleted none of its fragments, every one is on its D
 ///    server, it reads back byte-identical, and its pending entries are released;
 ///  * **a refused PUT publishes nothing**.
@@ -1764,6 +1771,7 @@ async fn paced_put(
             renewal_lag,
             applied: Mutex::new(Vec::new()),
             renewed_while_writing: AtomicU64::new(0),
+            renewals_refused: AtomicU64::new(0),
             expiries: Mutex::new(HashMap::new()),
         });
         let done = Arc::new(AtomicBool::new(false));
@@ -1855,6 +1863,10 @@ async fn paced_put(
             (first_reclaim, late_renewal),
             (Some(reclaim), Some((at, _))) if reclaim < at
         );
+        assert!(
+            !reclaimed_before_late_renewal,
+            "a renewal landed after GC had deleted a fragment of the object: {late_renewal:?}"
+        );
 
         match outcome {
             CommitOutcome::Committed => {
@@ -1987,8 +1999,8 @@ async fn paced_put(
             outstanding,
             late: late.len(),
             renewed_while_writing: meta.renewed_while_writing.load(Ordering::SeqCst),
+            renewals_refused: meta.renewals_refused.load(Ordering::SeqCst),
             late_renewal,
-            reclaimed_before_late_renewal,
         }
     })
     .await
@@ -2094,11 +2106,10 @@ async fn a_renewal_racing_gc_at_the_deadline_never_publishes_over_a_lapsed_lease
 /// The brink leg over [`PACED_SEEDS`] fixed seeds reaches every way the race can go, so the
 /// invariants [`paced_put`] asserts are tested against each: a renewal that landed in time and a
 /// PUT that committed; a renewal that landed at or past its deadline and a PUT that failed closed;
-/// and, among those, one where GC had already deleted some of the object's fragments when the late
-/// renewal landed, which a PUT relying on that renewal would have published over.
+/// and a renewal refused because GC had revoked a lease before it landed.
 #[test]
 fn the_brink_leg_reaches_every_outcome_of_the_race() {
-    let (mut committed, mut late_refused, mut reclaimed_first) = (0, 0, 0);
+    let (mut committed, mut late_refused, mut revoked_first) = (0, 0, 0);
     for seed in 0..PACED_SEEDS {
         let rt = madsim::runtime::Runtime::with_seed_and_config(seed, madsim::Config::default());
         let run = rt.block_on(async {
@@ -2110,8 +2121,8 @@ fn the_brink_leg_reaches_every_outcome_of_the_race() {
             CommitOutcome::Conflict if run.late_renewal.is_some() => late_refused += 1,
             CommitOutcome::Conflict => {}
         }
-        if run.reclaimed_before_late_renewal {
-            reclaimed_first += 1;
+        if run.renewals_refused > 0 {
+            revoked_first += 1;
         }
     }
     assert!(committed >= 1, "no seed's renewal landed in time");
@@ -2120,8 +2131,8 @@ fn the_brink_leg_reaches_every_outcome_of_the_race() {
         "no seed's renewal landed past its deadline"
     );
     assert!(
-        reclaimed_first >= 1,
-        "no seed's GC deleted a fragment before a late renewal landed"
+        revoked_first >= 1,
+        "no seed's GC revoked a lease before the renewal landed"
     );
 }
 
```
