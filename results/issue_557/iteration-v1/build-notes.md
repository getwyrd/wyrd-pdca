# Build notes: issue 557, gc-expired-lease-reclaim-races-publish

Built on worktree HEAD `3e2b556`. The brief cites `00f4f49`, an ancestor; `crates/custodian`,
`pending.rs`, `write.rs` and `06-runtime-view.md` are identical in both, so the brief's line numbers
hold. "base" lines below are that tree; "patched" lines are after `patch.diff`.

## Status

- `gc_expired_lease_race.rs`: red on the base (10 of 13 fail, including all of (a)-(e)), green with
  the patch (13 of 13). Run through `engine/scripts/run-verify.sh`: `PASS`.
- The seeded DST property is red on the base and green with the patch, and reaches both outcomes.
- **`cargo xtask ci` is NOT green.** One existing DST test fails and needs a human decision (next).

## NEEDS-HUMAN: an existing test asserts that the bug is reachable

`the_brink_leg_reaches_every_outcome_of_the_race` (`crates/dst/tests/network.rs:2098-2126`, added
with #560) ends with

    reclaimed_first >= 1, "no seed's GC deleted a fragment before a late renewal landed"

That count is runs where GC had already deleted a fragment of the PUT's object when a renewal pinning
that object's leases **committed**. It is the hole this issue closes: the renewal pins every lease
the PUT holds, so any run it counts breaks the brief's invariant ("once GC may delete any byte of a
chunk, no batch that pins that chunk's lease can commit any more") and contradicts leg (e). No change
that passes (e) can keep it above zero. Plan's trial ran the `wyrd-custodian` tests, not the DST tier.

The brief forbids editing an existing test to pass and makes this a NEEDS-HUMAN item, so **I left
the test alone** and `C4-ci` will be red on it, and only on it.

Proposed edit: turn the count into a "never" assertion, and keep the reach check on the case that
replaces it.

```diff
--- a/crates/dst/tests/network.rs
+++ b/crates/dst/tests/network.rs
@@ -2110,7 +2111,11 @@ fn the_brink_leg_reaches_every_outcome_of_the_race() {
             CommitOutcome::Conflict if run.late_renewal.is_some() => late_refused += 1,
             CommitOutcome::Conflict => {}
         }
-        if run.reclaimed_before_late_renewal {
+        assert!(
+            !run.reclaimed_before_late_renewal,
+            "seed {seed}: a renewal landed over a lease whose chunk GC had begun deleting"
+        );
+        if run.reclaimed >= 1 && run.late_renewal.is_none() {
             reclaimed_first += 1;
         }
     }
@@ -2121,7 +2126,7 @@
     assert!(
         reclaimed_first >= 1,
-        "no seed's GC deleted a fragment before a late renewal landed"
+        "no seed's GC deleted a fragment before a renewal that was then refused"
     );
```

I ran the whole `cargo xtask ci` in a scratch clone with the patch plus this edit: every test passed,
the DST tier included. The edit is **not** in `patch.diff`. These comments in the same file also
describe the old order and want the same pass: `:2094-2098` (this test's doc) and the `paced_put` doc
sentence "the entry going last, so the renewal's preconditions still held".

## CI evidence

`cargo xtask ci` on the worktree reported three failures:

1. the DST test above;
2. `render_site.py --check`: the sandbox blocked its download of mermaid;
3. the advisory-database pin: the sandbox blocked the fetch from github.com.

2 and 3 are environment, not patch. Re-run with those hosts allowed, both pass (`link audit OK`;
`cargo xtask advisories`: `advisories ok`). fmt, clippy, typos, statics, machete and conformance passed.

## The change

`gc::reconcile` (patched `gc.rs:523-602`) now **revokes** every expired lease before it reads what it
judges chunks by.

- `revoke_expired_leases` (patched `:2084`): a compare-and-swap per lease, from the raw bytes the
  scan returned to `lease_expiry_millis: 0`. `CONDITIONAL_BATCH` (250) leases per commit, two
  operations each. On `Conflict`, each lease alone, so one loser costs only itself: the shape of
  `Sweep::record_intents` (base `:931-983`).
- `expired_pending_chunks` (patched `:2135`, base `:2006`) returns leases already revoked separately
  from those still to revoke, so a held chunk costs one ledger write in all.
- The entry is still deleted last, and only when nothing of the chunk is left (patched `:646`).

**Why expiry 0.** Changing the bytes fails batches that pinned the old ones. A writer whose clock lags
could still read the new bytes and pin those, so the new value must be dead on every clock. Every
lease consumer tests `expiry <= now`, so 0 is the only such value. It is still an ordinary lease to
every reader, older custodians included, so there is no format change.

**Unknown results.** An `Err` from a revocation ends the pass before anything is judged or deleted.
The next pass reads either the revoked or the original entry, and both are handled.

**Clock.** No new clock read. `now_millis`, the pass's own reading, decides expiry as before.

## Read order

Was: gate, staged, reference set, `pending:`, `retire:bytes:`, window.
Now: gate, **`pending:` and revocation**, staged, reference set, `retire:bytes:`, window.
Only the `pending:` read moved.

- **Staged before reference set**: unchanged. The `pending:` read goes before both, so a commit that
  landed before the revocation is in whichever reading GC judges the chunk by.
- **`retire:bytes:` after the reference set, before the window**: unchanged. The argument there is
  about a fragment unreferenced before or after the reference-set read, and uses no fact about when
  the lease was read.
- **A lease read earlier can go stale, harmlessly.** Once revoked it cannot be renewed. If its writer
  releases it, the object is already in the reference set. If that object is unlinked before the
  reference-set read, the unlink's marks or obligation are seen by the later two reads, as before.

## What I ruled out

- **Delete the entry first** (the issue's direction): the brief measured at least 9 broken tests, and
  it loses the evidence if a pass dies.
- **Revoke after the reference set, then read the set again**: also correct, but costs a second full
  `inode:` scan (up to 1,048,576 rows) and `seg:` resolution every pass that has expired leases.
  Moving the read costs nothing.
- **A check on the writer's side**: cannot see a delete GC has not recorded (the brief's argument).

## Side effects to know about

- Leases are revoked even in a pass that then reclaims nothing (incomplete reference set, retirement
  owed). A writer still inside the clock-skew window is refused in that case too. Fail-closed.
- Expired entries of committed objects whose release never ran are rewritten once. Their bytes are
  protected by the reference set.
- A pass that loses a lease and reclaims nothing answers `Partial`, as one that loses an intent does.
- Not fixed, already on the base: an entry whose fragments were all deleted by a pass that died
  before removing it stays in the ledger. No bytes are involved.

## Changes beyond the brief's list

- **Only the chunk's own key counts as its lease** (patched `expired_pending_chunks`). `pending:07`
  parses to chunk 7, so on the base an expired entry under that spelling let GC delete a chunk whose
  real lease, `pending:7`, was live. Revoking the odd key would stop no writer, so the invariant needs
  this. The entry is skipped and named through the existing `emit_unreadable_pending`.
- **Comments the change made false**: `ExpiredPendingPolicy` (`gc.rs`),
  `crates/server/src/cli/custodian_role.rs:178-180` and `crates/server/src/custodian.rs:648-649` said
  the writer then commits over missing bytes. It is now refused. Comment-only; the `Defer` default and
  the flag are untouched, and so is the `#1276` "yet" wording.

## Refuting my own tests

- **(a) Genuine red?** Yes. `run-verify.sh` reverts production and keeps the test: (a)-(e) fail with
  "the writer was answered `Committed` and GC deleted its bytes". (f), (g), (h) pass on both sides, as
  the brief asks. The DST property on the unpatched GC fails in the campaign leg, the reach leg and
  the regression-seed replay, for the create and for the renewal.
- **(b) Production path?** Yes. The tests drive `reconcile_step`, `create_leased`, both overwrites and
  `renew_pending`. Only the stores are test doubles, at the trait seams.
- **(c) Fixture includes the fault?** Yes. The writer's batch really commits inside the pass, and a
  leg whose cut is never reached panics instead of passing. The DST reach leg asserts, for each batch,
  a win by the writer, a win by GC, a win after GC had read the lease as expired, and an answer
  between two deletes. The store fault in (f) is injected into the pass that is judged.

Extra legs in the same file: both overwrites at all three cuts, an unknown commit result (landed and
lost), a chunk held over several passes, more leases than one commit may carry, and the odd key.
Not covered: the audit line for a lost revocation (`emit_lease_changed`) has no assertion.
