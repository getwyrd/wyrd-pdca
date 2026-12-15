# Adversarial review — #1224 DeleteBucket behind a deletion fence

**Short version:** the red→green evidence holds up. Two safety branches the patch adds have no test, and one of them is the branch behind the failing T4 blocker. I could not build a real failing case for the T4 blocker on TiKV or FoundationDB. A cheap hardening plus one test would settle it either way.

## How I checked

- I re-ran the evidence in a scratch copy of `$PDCA_TARGET`. `cargo test -p wyrd-server --test s3_bucket_delete` passed all 29 tests. The frozen `gate-logs/C4-verify.log` shows the base failing all 29 by assertion: 28 get `400 InvalidRequest` where the test expects an answer, and one times out waiting for a fence. None fails by build error. The tests drive the real gateway over HTTP, on an in-memory redb store wrapped by `Gated` (`crates/server/tests/s3_bucket_delete.rs:213-450`). They exercise the production code, not a copy of it.
- I ran 18 hand-made mutants (deliberate code breakages) against that test file:
  - **Killed (the tests caught them):**
    - the take ignoring the fence epoch (`metadata.rs:308-311`)
    - no void at all
    - removal leaving the epoch behind
    - `read_name` ignoring the fence
    - a take-over with no compare-and-set on the stale bytes (`metadata.rs:314`)
    - a fresh take with no `require_absent` (`metadata.rs:315`); this closes the gap that sent round 5 back
    - CreateBucket writing no creation identity
    - writers not pinning the creation identity
    - the delete run inline rather than on its own task
    - `Completing` not blocking the delete
    - a fence stamped ahead of the clock counted as expired
    - Create pinning only the record bytes
    - Complete or Abort replays skipping the bucket check
  - **Survived:** three, covered below.

## Findings

- NEEDS-HUMAN [impl] — **No test reaches the "void answered `Conflict`" branch, and that branch is the T4 blocker's subject.** At `crates/server/src/container_delete.rs:251`, a void that answers `Conflict` ends cleanup as if the late take could no longer land. Two mutants show the branch is unpinned, and all 29 tests still pass under each:
  - **M1:** treat `Conflict` as unsettled and run another round.
  - **M3:** make the void a blind write with no record or creation precondition (`crates/core/src/metadata.rs:347-350`).

  The safety argument for this branch (`container_delete.rs:60-62`, `metadata.rs:344-346`) assumes `Conflict` means "the record or creation identity changed". The TiKV adapter promises less. It reports any write-write conflict on a conditional batch as `Conflict` (`crates/metadata-tikv/src/lib.rs:934`), and that includes a conflict on a key it only locked with `get_for_update` (`:1391`). That is what T4 points at.

  I tried to build T4's failing order of events and could not. While the take can still land, it holds TiKV locks on `bucket:`, `bucket-creation:` and `bucket-fence-epoch:`, because its preconditions take them at `:1391`. So neither the void nor any third writer pinning the bucket can lock `bucket:` until the take is committed or rolled back. Any spurious `Conflict` therefore arrives after the take's fate is fixed. If the take landed, the release at `container_delete.rs:290` removes its fence. On FoundationDB, the void reads only `bucket:` and `bucket-creation:`, and only CreateBucket and the removal write those keys.

  So the code looks correct, but only because of backend lock behaviour that no doc states and no test pins. **Fix:** on a void `Conflict`, re-read the record and the creation identity. Count the void as settled only if one of them differs from the pin; otherwise run the next round. Then add a `Gated` fault that answers `Ok(Conflict)` to the void without applying it, while a `Fault::Late` take is in flight, and assert that no fence stands after `land_late`. That settles T4 whichever way it is read.
- NEEDS-HUMAN [impl] — **Nothing tests that DeleteObject keeps the first attempt's pin across retries.** The brief asked for this, and the patch moves `container_pin` out of the loop (`crates/server/src/lib.rs:909`). Mutant M6 puts the old per-attempt read back, and all 29 tests still pass. The reason: the (G) test (`s3_bucket_delete.rs:2883-2910`) makes attempt 1 lose *because* the bucket was re-created, so the post-loss check at `lib.rs:930` answers `NoSuchBucket` before any retry happens.

  The case the change guards against, step by step:
  1. Attempt 1 loses to an overwrite of `photos/k`.
  2. The check at `:930` passes, because the bucket is unchanged.
  3. Before attempt 2 reads anything, `photos/k` is deleted, `photos` is deleted and created again, and a new `photos/k` is written.
  4. With a per-attempt read, attempt 2 removes the new bucket's object.

  A test for this needs a hold on a `get`. `Gated` can only hold commits (`s3_bucket_delete.rs:400-449`).
- Not a finding: mutant M15 survives (the Complete lost-flip re-read at `crates/core/src/multipart/complete.rs:1763` comparing only the marker bytes), but it changes nothing observable. A bucket that holds a `Completing` session cannot be deleted (`container_delete.rs:225-229`), so its creation identity cannot change under a flip.
- Not raised, already recorded: if every void round fails, the release can still lose to a take that is in flight (`container_delete.rs:259-270`). Only then can a fence outlive its delete, and the code logs it. The module doc (`:70-73`) states this limit, and the fence expires after the take-over window. It needs a store that fails every round, so I count it as the documented limit, not a refutation of (E).

## What I tried and could not refute

- The route serves DeleteBucket only for `DELETE /{bucket}` with no query key other than `x-id` (`crates/gateway-s3/src/dispatch.rs:198`).
- The request body goes through CreateBucket's bounded, signed `read_intact_body` before the seam is called (`crates/gateway-s3/src/bucket.rs`, `delete_bucket`).
- The emptiness check sees every live session. A Create is refused while the fence stands, and a session can only move from `Open` to a later state.
- Every production namespace writer that lands in a bucket carries `require_bucket`. I checked `commit_create`, `commit_overwrite`, `unlink`, multipart admission and the flip, and the `wyrd put` path through `write_new_object` (`crates/core/src/write.rs:398`, `:466`). Bulk DeleteObjects goes through `delete_object`.
- I found no input that strands an object or removes from a later creation of the bucket.

<!-- pdca:leaf-complete -->
