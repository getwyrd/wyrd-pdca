# Build notes: issue 557, GC's expired-lease reclaim races a pinned batch

Base: `origin/main` at `3e2b556` (the worktree's HEAD), which contains the brief's `00f4f49`.
"Base" line numbers are on `3e2b556`; "new" ones are after the patch.

## NEEDS-HUMAN: `cargo xtask ci` is still red, and only a decision can clear it

**The race is fixed, but the success criterion is not fully met.** `cargo xtask ci` fails on one
existing test, `the_brink_leg_reaches_every_outcome_of_the_race`
(`crates/dst/tests/network.rs:2122`): "no seed's GC deleted a fragment before a late renewal landed".

That test requires the bug, so three terms of the brief cannot all hold:

1. leg (e) and the invariant: once GC has deleted a byte of a chunk, a renewal pinning its lease is
   refused;
2. `cargo xtask ci` is green, which includes this test, and it needs a seed where such a renewal
   *commits*;
3. "no existing test may be edited to pass".

**Decision needed: allow the `network.rs` edit in the appendix, or change term 1 or 2.** I did not
put the edit in `patch.diff`, because the brief reserves that call for you. It turns the requirement
into its opposite: no renewal may land after GC has deleted a fragment, checked at every seed.

| Tree | Result this round |
|---|---|
| this patch | `xtask ci` red, on that one assertion only |
| this patch + the edit | `xtask ci` exit 0, "all checks passed" |
| unfixed base + the edit | `xtask dst` red in 2 tests: `a renewal landed after GC had deleted a fragment of the object: Some((11127, 11036))` |

To apply it: save the appendix diff to a file, `git apply <file>` on top of the patch, then
`cargo xtask ci`.

**Another automatic rebuild will end the same way.** Rounds 1 to 5 were all sent back with this gate
red. I did not use the `NEEDS-HUMAN external dependency:` marker, because nothing external is missing.

### Why no correct fix can pass that test

- It counts a seed only if GC's first delete is earlier than a late renewal that *applied*
  (`network.rs:1854-1857`). A refused renewal is never recorded (`:1426-1428`).
- A PUT leases each chunk before writing it, and every renewal is one batch pinning **all** its leases
  (`crates/core/src/write.rs:726-728`; base `crates/core/src/metadata/pending.rs:221-248`). So the
  renewal always pins the chunk GC is deleting.
- The simulated store applies the batch and returns with no hop in between
  (`crates/dst/tests/support/mod.rs:348-357`), so timing cannot produce the event either.

## What this round changed

- **One new test**, `a_pass_that_finishes_a_chunk_only_deletes_its_entry` (`gc_expired_lease_race.rs:817`).
  Round 5's adversary found that nothing pinned "an already revoked entry is written no second time"
  (new `gc.rs:2111`). With that branch removed the new test fails, and it is the only one that does.
- **No production change.** Round 5's reviews found no defect in the code, and the only failure the
  carry-forward names is the test above.

I read `iteration-v5/`, because the carry-forward block points there, and opened no other cycle.

## What was wrong

A pass read the reference set (base `gc.rs:527`), then the expired leases (base `:553-556`), deleted
the bytes (base `:883`), and touched the `pending:` entry only at the end (base `:613-617`). Writers
pin the entry's exact bytes (base `pending.rs:264-285`, `:221-248`), so nothing GC did before that
last step could refuse them.

## The fix: revoke, then judge, then delete

Under `Reclaim`, a pass now:

1. scans `pending:` and moves each expired entry, by compare-and-swap from the exact bytes read, to
   `lease_expiry_millis = 0` (new `gc.rs:543`, `revoke_expired_leases` `:2094`, constant `:402`);
2. only then reads the staged class, the reference set, `retire:bytes:` and the window (new `:554`,
   `:569`, `:600`, `:605`);
3. deletes a chunk's bytes only if its revocation committed, and the entry after the last fragment,
   as before.

So a pinned batch either landed before the revocation, and the reference set shows its object (or the
swap lost to its renewal), or it is refused.

- **Why zero:** the CLI's clock is fixed at 0 (`crates/server/src/cli.rs:109`), so any other expiry
  would read as live to it.
- **No wire change.** To every other reader an entry at 0 is an ordinary expired lease.
- **Bounded, and one loser costs only itself.** At most `CONDITIONAL_BATCH` leases per commit (new
  `:2117`). On `Conflict` each lease is retried alone, as in `record_intents`/`destroy` (base
  `:931-983`).
- **Unknown commit result:** the error ends the pass before any delete.
- **A lost lease** is skipped as `lease-changed` (new `:929`), and a pass that did nothing else answers
  `Partial`, not `Satisfied` (new `:669`), as a lost mark already does.
- **A key no writer spells** (`pending:07` parses to chunk 7) is named to an operator and skipped.
  Revoking it would not stop a writer that pins `pending:7`.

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

- **On TiKV, a PUT that succeeded could be answered with an error.** GC may now write the entry of an
  object that has just committed. If that meets the writer's release, the release can fail, and all
  three callers pass the error on (base `write.rs:566`, `:638`, `crates/server/src/lib.rs:473`). The
  object is published and whole. It needs a commit just before the lease expires, or a writer whose
  clock is behind, with a pass at that moment, and only with `--gc-expired-pending`. The writer's side
  is out of scope here.
- **A lease is revoked even if its chunk is not reclaimed in that pass.** A slow writer is then refused
  where it might have been lucky. The invariant needs the revocation before the reads that decide.
- `Defer`, the deployed default, reads and writes nothing here, as before.
- TiKV checks preconditions with a locking read inside the transaction
  (`crates/metadata-tikv/src/lib.rs:1391`), so the swap and a pinned commit should conflict there too.
  That is a code read; I ran no networked backend.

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

- **(a) Genuine red? Yes.** `run-verify.sh`: 14 of 14 pass with the fix. With production reverted 10
  fail, including all of (a)-(e). The 4 that pass are guards: (f), (g), (h) and this round's new test.
  With only `gc.rs` reverted, the DST property is red too (`crates/dst/tests/custodian.rs:8701`).
- **(b) Production path? Yes.** The legs drive the real `reconcile_step`, `create_leased`, both leased
  overwrites and `renew_pending`. Only the stores are in-memory, as in the crate's other tests.
- **(c) Fixture includes the fault? Yes.** The writer really commits inside the pass, at the scan or
  the delete. Every racing leg also has an expired chunk nobody claims, which must be reclaimed, so a
  GC that deletes nothing fails. The DST property proves its seeds reach both outcomes and the point
  between two deletes, for each writer clock.

Beyond the brief's legs (a)-(h), the test file covers both leased overwrites, a pass that died between
two deletes, the pass that finishes such a chunk, an unknown commit result, a pass that lost its only
lease, and the odd-key entry.

## Checks run this round

| Check | Result |
|---|---|
| `run-verify.sh` | PASS (14 green; 10 red without the fix) |
| `run-verify.sh`, with the already-revoked branch removed | the new test fails, 13 pass |
| `xtask ci`, this patch | **red**: only `network.rs:2122`; every other check passed |
| `xtask ci`, patch + appendix edit | exit 0, all checks passed |
| `xtask dst`, unfixed base + appendix edit | red, as it should be |
| `xtask dst`, patch with `gc.rs` reverted | red: the 2 new properties and the seed replay that calls one |
| `cargo fmt --all --check`, `git diff --check`, `typos` | clean |
| gitleaks over the patch (the target's pre-commit hook) | no leaks |

- On this patch alone, the DST tier stops at `network`, so the binaries after it did not run. They
  passed in the run with the edit.
- The runs with the edit used a scratch clone. The first full one also failed two checks, the docs
  build and the advisory database, because the sandbox blocked their downloads. Both had passed in
  the worktree. I reran it with those two hosts allowed, and that rerun is the row above.

No existing test's body or assertions were edited. In `crates/dst/tests/custodian.rs` the patch only
adds lines: the property, its two registrations, and one call at the end of
`committed_regression_seeds_stay_green`.

## Review findings not acted on

- **Two comments in `crates/server` are now out of date** (`src/custodian.rs:649`,
  `src/cli/custodian_role.rs:178`): they say the writer can commit "over missing bytes" under
  `Reclaim`. Those files are outside the brief's scope list. Their advice to keep `Defer` still holds,
  since a healthy write can still be lost. The doc comment at
  `crates/core/tests/buffered_lease_renewal.rs:498-502` has the same problem, in an existing test.
- **The threat model's "Premature GC" rows** (`docs/design/architecture/14-threat-model.md:103`,
  `:151`) do not mention revocation. They are still true, only less specific, and not in scope.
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
