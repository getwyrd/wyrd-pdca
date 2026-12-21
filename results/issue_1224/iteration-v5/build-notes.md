# Build notes — #1224 DeleteBucket behind a deletion fence (iteration 5)

## What this round fixes (the carry-forward)

Round 4's review found one defect, reported three times: **a fence take whose outcome the store
cannot report can land after the delete's cleanup has finished, and then nobody removes it.**
The take could return `Err(CommitUnknownResult { may_still_commit: true })`. The trait says a batch
in that state may be applied *after* the error (`crates/traits/src/lib.rs:240-247`); TiKV reports
every unknown result that way and FoundationDB does for 1031. Round 4's cleanup sent one release.
The release required the fence's exact bytes, found no fence yet, got `Ok(Conflict)` (not logged),
and returned. The take then landed. The bucket stayed, but every write into it was refused until
someone sent another DELETE after the 5-minute window. Three docs claimed a release was enough.

### Why a release alone can never settle this

The first take requires the fence key **absent**. Every release returns the key to absent. So
whatever the cleanup does to the fence key, the in-flight take's precondition can hold again
later. The multipart code settles a held commit by waiting until "a read finds the session off
the bytes a batch that may still land requires" (`crates/core/src/multipart/complete.rs:232-233`,
`expire.rs:403-426`). That works there because session bytes never repeat. The fence key's
"absent" repeats. And criterion (B) requires a normal not-empty delete to leave every key unchanged,
so the store goes back to exactly the state the take was conditioned on. To stop the take for good,
the cleanup has to change, permanently, something the take requires and no writer requires.

### The fix: a fence epoch key, and void before release

- **New key `bucket-fence-epoch:{name}`** (`crates/core/src/metadata.rs:130`). Every fence take
  requires it as read: absent, or the bytes read (`metadata.rs:300-316`, the `epoch` argument,
  clause at `:307-310`). Writers do not read it, so it refuses no write. It is absent until a delete
  first voids a take, and it is removed with the record (`remove_bucket`, `metadata.rs:324-335`).
  Its prefix is added to `no_key_prefix_is_a_prefix_of_another`
  (`crates/core/tests/multipart_keys.rs:608`). It does not share `bucket:`, so ListBuckets never
  reads it.
- **`bucket_fence::void`** (`metadata.rs:347-350`): one commit requiring the record and the creation
  identity as read, putting a fresh random value (`random_token()`, 128 bits) as the epoch.
  - `Committed`: the take required a value the key never holds again, so it cannot land.
  - `Conflict`: the record or creation identity changed. The record is removed only with its
    creation identity, and a creation draws a fresh random identity, so the take, which requires
    both, cannot land either.
- **The delete** reads the epoch before the take (`crates/server/src/container_delete.rs:129`).
  On any take error it calls `void_then` (`:165`, `:239-276`): send the void (up to
  `CLEANUP_ROUNDS = 3`, `:105`). Once a void returns `Committed` or `Conflict`, the take can no
  longer land, and only then is the fence released. If every void round fails, it logs that the
  take may still land and still sends the release, because the take may have landed already.
  It voids on **every** `Err`, not just `may_still_commit: true`: the contract says "An `Err` from
  `commit` does not mean nothing was written" (`crates/traits/src/lib.rs:1301-1305`).
- **`release_then`** (`container_delete.rs:279-317`) now retries too. A release that errs is
  followed by a read of the fence (`:294-301`). If the fence is no longer this delete's bytes, the
  cleanup is done. Otherwise the release is sent again, up to 3 rounds. A release that lands late is
  harmless: it removes only these bytes, which no fence holds again. `Ok(Conflict)` now ends the
  cleanup correctly, because by then the take has either landed or been voided.
- **Docs fixed**, the three that claimed the opposite:
  - the module doc's new *A step that fails* section and the protocol table
    (`container_delete.rs:5-13`, `:49-73`);
  - the seam doc of `ContainerGateway::delete_container` (`crates/gateway-core/src/lib.rs:567-576`);
  - the DeleteBucket paragraph in `docs/design/architecture/06-runtime-view.md:102`, which also
    names the epoch key in the take and the removal.

  The bucket record is unchanged: name and creation time only. ADR-0046 is not edited.

### What I ruled out, with the cost

- **Rewriting the creation identity to void the take** (no new key; the take already requires
  `bucket-creation:`). Diff size is about the same as the epoch (one put instead of one put), but it
  breaks meaning. Every in-flight writer pinned to that creation would lose its commit and read the
  bucket as re-created. An object PUT would answer `409 OperationAborted` and a Complete
  `404 NoSuchBucket` for a bucket nobody re-created. The brief also defines the key as "what tells
  one creation of a name from the next".
- **Leaving a "released" tombstone in the fence key** instead of deleting it. This contradicts (B):
  after a not-empty delete, "every key this slice keys by the name [is] unchanged, no fence
  remains". And if releases restore the tombstone, the same ABA problem (a value returning to one
  it held before, so an old precondition holds again) comes back one level up.
- **Waiting out the in-flight window.** The trait gives no bound on how late a
  `may_still_commit: true` batch may land, so a bounded wait proves nothing. It is the approach the
  review rejected.
- **Voiding only on `may_still_commit: true`.** This saves one put on a definite failure, but the
  trait does not let a caller treat any other `Err` as "not applied" (`traits/src/lib.rs:1301`).

### New test legs (in the named file)

- `e_a_fence_take_that_lands_late_leaves_no_fence` (`crates/server/tests/s3_bucket_delete.rs:2362`).
  This is the reviewer's repro made a test. The wrapper's new `Fault::Late` (`:195`, handled at
  `:405-416`) answers `CommitUnknownResult { may_still_commit: true }` without applying the take and
  keeps the batch in flight. After the DELETE has answered `500`, `land_late` (`:283`) applies the
  take against the store as it is then. The test asserts:
  - the late take loses (`Conflict`);
  - no fence; `HEAD /photos` → `200`; `PUT /photos/k` → `200`;
  - a second DELETE → `409 BucketNotEmpty`, not `OperationAborted`, so no fence stood;
  - after `DELETE /photos/k`, `DELETE /photos` → `204` with no key naming `photos` left, so the
    epoch went with the record.

  A second case also makes the first void doubtful and not applied, so the retry is what saves it.
- `e_a_delete_that_fails_part_way_leaves_no_fence` gains two cases (`:2262`):
  - the take applied with `may_still_commit: true`;
  - the object read fails, then the release's outcome is unknown and not applied, which proves the
    release retry.

  `unknown()` now takes `may_still_commit`, since the old helper always passed `false` (review
  finding T5).

## Base, test, RED/GREEN

- **Base:** `ee3a0114b11cca13b36c9a99eff0b6b85645e466` (`pdca-integrate: issue_1223`, stack base
  `pdca-integration/main-r3814915cfd73`). Every `path:line` here is on the patched tree unless it
  says "base".
- **Test:** `crates/server/tests/s3_bucket_delete.rs` (new), 24 `#[tokio::test]`s. They are served
  in-process through `wyrd_server::cli::serve_s3` over a real `Gateway` on in-memory redb. The keys
  and the fence encoding are spelled raw in the test (`RECORD`, `CREATION`, `FENCE`, `EPOCH`,
  `fence_bytes`), and the test calls no symbol this patch adds.
- **RED on the base** (the fix reverted with `git apply -R` of everything but the test, test kept):
  **0 passed, 24 failed, all by assertion** (the binary built and ran all 24):
  - 16 fail on the DELETE's answer (`left: (400, Some("InvalidRequest"))`);
  - 6 fail at a held-commit wait whose message names the base's answer (`DELETE /photos: answered
    before its commit was held: Ok(400 … InvalidRequest …)`);
  - the racing-deletes leg fails on `unexpected answer 400 … InvalidRequest`;
  - the hang-up leg fails at its fence wait (`Elapsed`).

  After the run the fix was re-applied, and `git diff ee3a011` was byte-identical to `patch.diff`.
- **GREEN on the fix:** 24 passed, 0 failed (`cargo test -p wyrd-server --test s3_bucket_delete`
  under `timeout`, about 0.15 s).
- **Whole-tree gate:** `./engine/xtask.sh ci` (→ `cargo xtask ci` in the worktree), on the final
  tree: **`xtask ci: all checks passed`, exit 0.** That covers typos, docs lint and render, the
  three guards, fmt, clippy, build, `cargo test --workspace` (3,248 passed, 0 failed),
  cargo-machete, cargo deny (both configs), conformance vectors, statics, deploy-guard, and DST
  clippy and tests. Round 4's `request_capacity_planes.rs` hang (on the base already) did not
  recur this run. An earlier run of this round failed only on clippy `type_complexity` in the new
  test (fixed with `type LateTake`).

## The negations (each applied alone to the fixed tree, then restored byte for byte)

The brief's four, re-run on this tree:

| # | What I changed | Result |
|---|---|---|
| 1 | Dropped the fence's `require_absent` from the writers' commit (`metadata.rs:195-198`), keeping every read of it | 23 pass, **1 fails: (D2)** `d2_a_writer_held_before_its_commit_publishes_nothing_once_the_fence_lands`, `Put resumed under the fence: left (200, None)`. **Both (D1) tests pass.** |
| 2 | Left the creation identity out of the writers' pin | 23 pass, **1 fails: (G)** `g_a_re_created_bucket_never_revives_an_old_writers_pin`, `Put, pinned to the deleted photos, resumed: left (200, None)` |
| 3 | `FENCE_TAKEOVER_MILLIS = 0` (`container_delete.rs:100`) | 23 pass, **1 fails: (E) live-fence leg** `e_a_second_delete_finds_a_live_fence_busy`, `left: (204, None)` |
| 4 | Pinned `cluster_store_put` alone (`write_new_object` commits with no pin) | 19 pass, **5 fail, each on its `LocalPut` leg** (the `ClusterPut` leg before it passes): both (D2) tests (`LocalPut resumed under the fence: the write landed`; `LocalPut, read with no bucket, resumed under the fence: the write landed`), (G) (`LocalPut, pinned to the deleted photos, resumed: the write landed`), and both (D1) tests (`LocalPut while a delete holds photos: the write landed`: the unpinned path no longer reads the fence either) |

This round's own, each binding a new leg:

| # | What I changed | Result |
|---|---|---|
| 5 | Take error → release only, as in round 4 (`container_delete.rs:165` calls `release_then`) | 23 pass, **1 fails**: `e_a_fence_take_that_lands_late_leaves_no_fence`, `left: Committed, right: Conflict` (the late take landed) |
| 6 | Take no longer requires the epoch (`metadata.rs:308-311` removed); the void still runs | 23 pass, **1 fails**: the same leg, `left: Committed` |
| 7 | Void sent once (`for _ in 0..1`) | 23 pass, **1 fails**: the same leg (second case: first void doubtful), `left: Committed` |
| 8 | Release sent once (`for _ in 0..1` in `release_then`) | 23 pass, **1 fails**: `e_a_delete_that_fails_part_way_leaves_no_fence`, a fence `{"token":…,"taken_millis":…}` left |
| 9 | `remove_bucket` no longer deletes the epoch | 23 pass, **1 fails**: the late-take leg's final `assert_deleted`, `left: ["bucket-fence-epoch:photos"]` |

## Self-refutation (forced)

- **(a) Genuine red?** Yes. With the whole fix reverted (test kept), the file is red by assertion
  (counts above). Negations 5–9 show each part of this round's change turns a named leg red while
  the rest of the fix stays in place.
- **(b) Production path?** Yes. Every S3 leg goes over the wire:
  `serve_s3` → the production router (`crates/gateway-s3/src/dispatch.rs`) → `delete_bucket`
  (`crates/gateway-s3/src/bucket.rs`) → `Gateway::delete_container`
  (`crates/server/src/lib.rs:998`) → `container_delete::delete` (`container_delete.rs:108`).
  The late-take leg runs the production `void_then` and `release_then`. The wrapper `Gated` only
  forwards, holds or fails calls. `Fault::Late` keeps a batch unapplied and later applies it with
  the redb store's own `commit`, so the preconditions are checked by the real store at that moment.
  Direct writers are the production functions (`Gateway::put_object`, `cluster_store_put`,
  `write::write_new_object` with `local_store_put`'s arguments). (F) runs the deployed custodian
  loop.
- **(c) Fixture includes the fault?** Yes. The late-commit fault is the exact one the review
  described: the error comes back before the batch is applied, and the batch is applied only after
  the DELETE has answered. The fault fires on the real take batch (`puts(FENCE)`). The faults on
  the void and the release fire on the production batches (`puts(EPOCH)`, `releases()`).
  - One gap carried from round 4: in (D2) the Complete leg's single small part leaves
    `segments_written` at 0, so the `retire:records:` branch is asserted only conditionally and is
    not reached. `release_batch` is unchanged by this patch.
  - One gap this round: no leg makes every void round fail, which leaves the take free to land.
    That residual is logged (`container_delete.rs:259-271`), not prevented: only a store that fails
    six commits in a row reaches it.

## Design choices kept from round 4 (round 4's review did not reopen them)

- **"Orphaned" read as "expired"**: a fence older than 5 minutes on the clock that stamped it
  (`now_millis`) is taken over by a CAS on its exact bytes. A younger fence, or one stamped ahead of
  the clock, → `409 OperationAborted`. A holder that outlives the window gets `409` and removes and
  releases nothing (`e_a_live_delete_that_crosses_the_window_loses_its_fence`).
- **Creation identity**: a 128-bit random token under `bucket-creation:{name}`, written in
  CreateBucket's commit (`crates/server/src/lib.rs:987`).
- **Writers' pin** in one home: `require_bucket` / `BucketPin` (`metadata.rs:195-284`). The
  `// deferred: #511` marker is gone.
- **Reads ignore the fence** (GET/HEAD/listings): a delete may find the bucket not empty and release.
- **Retired validator tests** (`crates/validate/tests/smoke_loopback.rs`, base lines):
  - `d_delete_bucket_answered_2xx_is_unexpected_support_on_a_forbidden_name` (base `:3776-3778`);
  - its helper `bucket_probe_answered_2xx` (base `:3734`), which nothing else used;
  - the module doc clause naming them.

  Smoke sends that probe only for an `Unsupported` row (`crates/validate/src/smoke.rs:974`). The
  tests were retired, not weakened.
- Matrix row: `Row::not_checked(Op::DeleteBucket, 735, …)`. The `invalid` helper is removed;
  the capability-matrix tests use `CopyObject` as their unsupported example.

## Departures from ADR-0046 decision 5 (for the human)

None change its write-fence interaction. These fill in its sketch:
1. "Orphaned by a crash" is implemented as **expiring ownership**. A live delete past the window
   loses its answer (`409`), never the bucket's contents. Real orphan detection would need a new ADR.
2. The fence value is `{token, taken_millis}`: the stamp is what lets a later delete judge expiry.
3. The take also requires the per-creation identity, and every writer does too.
4. **New this round: a fourth per-bucket key, the fence epoch.** Decision 5 does not mention it.
   It exists only so a take whose outcome is unknown can be voided. It is per-bucket state under a
   key of its own, which decision 2 asks for. The record keeps its shape.
5. Terminal uploads (`Aborting`, `Completed`) do not block the delete and outlive the record.
   Their replays answer `404 NoSuchBucket`; a replay into a re-created bucket is #1234.

## Self-review against the repo's review rubric

- **One clock**: the fence's stamp and its age both use `now_millis` (`container_delete.rs:136-145`),
  stated at the read. The void and the epoch read no clock.
- **Narrow seams**: no new seam method this round. `ContainerGateway::delete_container`'s doc now
  states the cleanup contract.
- **Validation boundaries / serialization identity**: the epoch is opaque, written as fresh random
  bytes, and only ever compared byte for byte as read. It is never decoded or re-encoded.
- **Absent entries**: a take whose outcome is unknown is never treated as settled by a release's
  `Conflict`. That conflict is accepted only after the void. A void that cannot be sent is logged,
  not skipped silently.
- **Await discipline**: both cleanup loops are bounded (`CLEANUP_ROUNDS = 3`). Each store call is
  ended by the store's own deadlines. The delete still runs on its own detached task.
- **Test fidelity / DST**: `// deferred: #1226 — seeded Tier-0 DST of the bucket deletion fence`
  stays at the fence's composition (`metadata.rs:306`) and at `Gateway::delete_container`
  (`crates/server/src/lib.rs:999`). The void is part of that composition.
- **Docs currency**: a new persisted key → `06-runtime-view.md:102` updated in this patch.
- **No new statics, no new crate root, no `unsafe`.**

No NEEDS-HUMAN external dependency: nothing outside the brief's (empty) list was needed.
