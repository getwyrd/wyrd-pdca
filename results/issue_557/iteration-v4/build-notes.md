# Build notes: issue 557, GC's expired-lease reclaim races a pinned batch

Base: `origin/main` at `3e2b556` (the worktree's HEAD), which contains the brief's `00f4f49`.
"Base" line numbers are on `3e2b556`; "new" ones are after the patch.

## NEEDS-HUMAN: C4 is red on one existing test, and another rebuild cannot clear it

**The race is fixed, but `cargo xtask ci` still exits non-zero.** One test fails:
`the_brink_leg_reaches_every_outcome_of_the_race`, at `crates/dst/tests/network.rs:2122`:

> no seed's GC deleted a fragment before a late renewal landed

The brief says no existing test may be edited to pass, and that one which seems to need it is a
NEEDS-HUMAN item. So I left it alone, and the gate will be red again this round.

**Why no correct fix can pass it.** The test needs one seed where a renewal *commits after* GC has
deleted a fragment of the same object (`network.rs:1854-1857`, asserted at `:2122-2125`). A PUT
leases each chunk before it writes it, and a renewal pins every lease the PUT holds (base
`crates/core/src/write.rs:715`, `renew_if_due`, passes `&self.leased`). So that renewal always pins
the chunk GC is deleting. The brief's invariant and its leg (e) both forbid exactly that commit.

**Decision needed: approve the edit in the appendix, or reject it.** It is *not* in `patch.diff`. It
makes the test stricter: the forbidden event becomes an assertion that it never happens, at any seed
and on every leg of `paced_put`, and the coverage count becomes "the store refused a renewal because
GC had revoked the lease first".

I ran it in a scratch clone:

| Tree | Result |
|---|---|
| this patch + the edit | `xtask ci` exit 0, "all checks passed" |
| base `gc.rs` + the edit | `xtask dst` red: `a renewal landed after GC had deleted a fragment of the object: Some((11127, 11036))` |

To apply it, save the appendix diff to a file, run `git apply <file>` on top of the patch, then
`cargo xtask ci`.

## What this round changed

`crates/custodian/src/gc.rs` is the same as in round 3. The reviews raised one concern about it, for the
human to judge (TiKV, under "Behaviour to weigh at sign-off"), and no implementation defect. What was
missing was in the tests:

- **`REVOKED_EXPIRY_MILLIS` must be 0, and nothing pinned it.** The CLI's clock is fixed at 0
  (`crates/server/src/cli.rs:109`), so to a CLI writer a revoked lease holding any other expiry is
  live again. Every race leg now runs with the writer's clock at `EXPIRY - 1` and at 0, and so does
  the DST property.
- **Two operator signals had no assertion:** the `lease-changed` skip (new `gc.rs:929`) and the
  warning for a `pending:` key no writer spells. Both are now read back from the audit seam.

Each of these used to survive the suite. Now, through `run-verify.sh` on a mutated patch:

| Mutation | Tests that fail |
|---|---|
| `REVOKED_EXPIRY_MILLIS = 1` | 5 of 13, and the DST property too |
| no `lease-changed` skip | 1 |
| no warning for the odd key | 1 |

I read `iteration-v3/`, because the carry-forward block points there. I opened no other cycle.

## What was wrong

A pass read the reference set (base `gc.rs:527`), then the expired leases (base `:553-556`), deleted
the bytes (base `:883`), and touched the `pending:` entry only at the end (base `:613-617`). Writers
pin the entry's exact bytes (base `crates/core/src/metadata/pending.rs:264-285`; `renew_pending`
`:221-248`), so nothing GC did before that last step could refuse them.

## The fix: revoke, then judge, then delete

Under `Reclaim`, a pass now:

1. scans `pending:` and moves each expired entry, by compare-and-swap from the exact bytes read, to
   `lease_expiry_millis = 0` (new `gc.rs:542`, `revoke_expired_leases` `:2094`, constant `:402`);
2. only then reads the staged class, the reference set, `retire:bytes:` and the window (new `:554`,
   `:569`, `:600`, `:605`);
3. deletes a chunk's bytes only if its revocation committed, and the entry after the last fragment,
   as before.

A pinned batch therefore either landed before the revocation, so the reference set shows its object
(or the swap lost to its renewal), or it is refused.

- **No wire change.** An entry at 0 is an ordinary expired lease to every other reader, so an older
  custodian still handles it.
- **Bounded, and one loser costs only itself.** Commits carry at most `CONDITIONAL_BATCH` leases (new
  `:2117`). On `Conflict` each lease is retried alone, as in `record_intents`/`destroy` (base
  `:931-983`).
- **Unknown commit result.** The error ends the pass before any delete.
- **A lost lease** is skipped, and a pass that did nothing else answers `Partial`, not `Satisfied`
  (new `:669`), as a lost mark already does.
- **A key no writer spells** (`pending:07` parses to chunk 7) is named to an operator and skipped.
  Revoking it would not stop a writer that pins `pending:7`, so on base it licenses the same loss.

TiKV checks preconditions with a locking read inside the transaction
(`crates/metadata-tikv/src/lib.rs`, `commit_inner`). That is a code read; I ran no networked backend.

Comments and docs the change made false: `gc.rs` module doc (base `:43-44`), the arm's comment (base
`:874-877`) and `ExpiredPendingPolicy` (base `:418-420`); `write.rs:668-670`; `pending.rs:45` and
`:260-263`; `06-runtime-view.md:22` and `:86`. The streaming PUT's "yet" wording (#1276) is unchanged.

## The read that moved

Only the `pending:` read moved: from after the reference set to before the staged read. Staged,
referenced, `retire:bytes:`, window stay in that order.

- **Staged before referenced:** untouched, so a publication still cannot slip between them.
- **`pending:` before referenced:** a create that landed earlier is in the later read. The old order
  protected a chunk whose lease was *released* between the two reads. Release follows the commit, so
  the reference set now shows that object too.
- **Object unlinked during the pass:** its lease may still be there and be revoked. The unlink leaves
  an `orphan:` mark or a `retire:bytes:` record, both read after the reference set, so the grace
  window and the owed-retirement hold apply as before.
- **`retire:bytes:`:** still skipped when no lease is reclaimable (new `:600`).

## Behaviour to weigh at sign-off

- **On TiKV, a PUT that succeeded can be answered with an error** (deferred from an earlier round, and
  still true). GC may now write the entry of an object that has just committed. If that meets the
  writer's release, the release can fail, and all three callers pass the error on
  (base `write.rs:566`, `:638`, `crates/server/src/lib.rs:473`). The object is published and whole; no
  bytes are lost. It needs a commit just before the lease expires, or a writer whose clock is behind,
  with a pass at that moment. Only a pass armed with `--gc-expired-pending` does this. The writer's
  side is out of scope here, and re-ordering GC would narrow the window but not close it.
- An expired lease is revoked even if its chunk is not reclaimed in that pass. A slow writer is then
  refused where it might have been lucky.
- `Defer`, the deployed default, reads and writes nothing here, as before.

## Alternatives ruled out

- **Delete the entry first.** The brief measured it: it fails (a) and (b) in the old read order, and
  in the new one breaks at least 9 existing tests, because the evidence goes before the bytes.
- **Judge, revoke, then read everything again.** Correct, but every pass would read `mpu:`, `sidx:`,
  `part:`, `inode:`, `retire:` and the window twice. It buys only not revoking leases whose chunk is
  kept.
- **A `revoked` field on `PendingEntry`.** A wire change plus its round-trip test, and it still needs
  the zero expiry, because older writers would ignore the field.
- **Reuse `orphan:` reclaiming marks.** Writers do not pin marks, so a mark refuses no commit.

## Refuting my own test

- **(a) Genuine red? Yes.** `run-verify.sh` on this exact patch: 13 of 13 pass with the fix. With
  production reverted 10 fail and 3 pass, and the 3 are the guards (f), (g), (h). With `gc.rs`
  reverted the DST property is red too: the writer is answered `Committed` and bytes are gone.
- **(b) Production path? Yes.** The legs drive the real `reconcile_step`, `create_leased`, both leased
  overwrites and `renew_pending`. Only the stores are in-memory, as in the crate's other tests.
- **(c) Fixture includes the fault? Yes.** The writer really commits inside the pass, at the scan or
  the delete. Every racing leg also has an expired chunk nobody claims, which must be reclaimed, so a
  GC that deletes nothing fails. The DST property proves its seeds reach both outcomes and the point
  between two deletes, for each writer clock.

Beyond the brief's legs (a)-(h), the test file covers both leased overwrites, a pass that died between
two deletes, an unknown commit result, a pass that lost its only lease, and the odd-key entry.

## Checks run

| Check | Result |
|---|---|
| `run-verify.sh`, final patch | PASS (13 green; 10 red without the fix) |
| `xtask ci`, this patch | **red**: only `network.rs:2122`; 259 other test targets ok, every other check passed |
| `xtask dst`, final patch | red: the same single test |
| `xtask ci`, patch + appendix edit | exit 0, 264 test targets ok |
| `cargo fmt --all --check`, `git diff --check`, `typos` | clean |
| gitleaks over the patch (the target's pre-commit hook) | no leaks |

- `xtask ci` stops the DST tier at the first failing binary, so the ones after `network` only ran in
  the run with the edit.
- Both `xtask ci` runs predate one re-wrapped doc comment in `crates/dst/tests/custodian.rs`.
- The scratch clone's first CI run also failed two downloads the sandbox blocks (the docs' mermaid
  bundle and the RustSec database). I copied the worktree's cached copies in and re-ran.

No existing test's body or assertions were edited. In `crates/dst/tests/custodian.rs` the patch only
adds lines: the property, its two registrations, and one call at the end of
`committed_regression_seeds_stay_green`.

## Follow-ups, not done here

- Two comments in `crates/server` still say the writer can commit "over missing bytes" under
  `Reclaim` (`src/custodian.rs:649`, `src/cli/custodian_role.rs:178`). That is now out of date, but the
  files are outside the brief's scope. The advice to keep `Defer` still holds: a healthy write can
  still be lost.
- The doc comment at `crates/core/tests/buffered_lease_renewal.rs:498-502` has the same problem, and
  it is an existing test.
- `write::sweep_expired_leases` would delete a revoked entry on any clock, which could strand
  fragments of a half-reclaimed chunk. The brief leaves that function alone.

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
