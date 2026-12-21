# Build notes — #1224 DeleteBucket behind a deletion fence (iteration 6)

## What this round fixes (the carry-forward)

Round 5's review found no defect in the production code. It found two gaps, both rebuilt here.
**No production code changes this round**: every `.rs` file under `crates/*/src/` is byte-identical
to round 5's patch. The changes are tests in `crates/server/tests/s3_bucket_delete.rs` and three
living docs.

### 1. No test pinned that the fence take is exclusive (ADR-0046 decision 5)

The adversary weakened each half of the take's fence clause to a blind write and all 24 tests
still passed:

- `crates/core/src/metadata.rs:315`, `None => batch.require_absent(key.clone())` (a fresh take
  requires no fence);
- `crates/core/src/metadata.rs:314`, `Some(stale) => batch.require(key.clone(), stale.clone())`
  (a take-over is a compare-and-set on the expired bytes).

The existing legs missed it because each second delete either read the live fence first and
answered `Busy` before committing (`e_a_second_delete_finds_a_live_fence_busy`), or accepted a
`409` from either cause (`e_racing_deletes_answer_exactly_one_204`), or lost to the test's own
rewrite of the fence rather than to the second delete's compare-and-set.

**New tests** (the adversary's own repro, made tests), sharing the helper `two_takes_race`
(`crates/server/tests/s3_bucket_delete.rs:2169`):

- `e_two_deletes_racing_for_a_fresh_fence_land_one_take` (`:2141`). The later delete reads no
  fence and its take is held **before** it reaches the store (`hold(When::Before, puts(FENCE))`).
  The first delete then reads no fence, lands its take, and is held (`hold_fence`). The later
  take is released. It must answer `409 OperationAborted` and leave the first's fence bytes, the
  record and the creation key unchanged. The first, resumed, answers `204`.
- `e_two_deletes_racing_for_an_expired_fence_land_one_take_over` (`:2153`). The same race over a
  fence planted a day old: both deletes read the expired fence and take it over.

### 2. The living architecture doc was wrong in three places (Docs currency)

`docs/design/architecture/05-building-block-view.md:137`, one paragraph, three edits:

- "`ContainerGateway` creates, heads and lists a container" → now "creates, heads, deletes and
  lists". Added the `#1224` clause: `delete_container`, its fence key, its four answers, the
  detached task, and the `Unsupported` default. CreateBucket's clause now names the
  `bucket-creation:{name}` key its commit writes.
- "PUT reads it before the body and DELETE before each attempt, and each commits under `require`
  on the record's exact bytes" → PUT reads the record, the creation identity and the fence before
  the body. DELETE reads them once, on its first attempt, and keeps that creation on every retry.
  Each commit requires the record and the creation as read and the fence absent, through
  `require_bucket`. A write refused by a fence answers `GatewayError::NoSuchContainer`.
- "The buffered `Gateway::put_object` is made in no container and carries none" → the buffered
  PUT, and `wyrd put` through `write_new_object`, commit under the same precondition. When the
  name has no bucket, they require the record and the creation absent.

I grepped every other living doc for the same claims (`docs/**/*.md` for `DeleteBucket`,
`delete_container`, "before each attempt", "carries none"). The rest are either already right
or drafts/ADRs:

- `06-runtime-view.md:100-102` was already updated in round 5.
- The validator paragraph (`05-building-block-view.md:309`) describes the probe names, which are
  unchanged.
- Proposal 0017 is a draft, and ADR-0046 is frozen.

### 3. Also taken from round 5's advisory reviews

- **Threat model currency** (security advisory). `docs/design/architecture/14-threat-model.md`
  gains one §14.5 catalog row (`:119`) and one §14.7 test-map row (`:159`), both for "a write
  racing a bucket's deletion". They name the fence, the creation key and the epoch, point at
  `s3_bucket_delete`, and say seeded DST is #1226. Owned by ADR-0046 decisions 2 and 5, section 6.7.
- **Coverage of a record with no creation key** (adversary, coverage note). The diff-coverage log
  marked `remove_bucket`'s `None` arm (`metadata.rs:327-330`) as MISS. New test
  `b_a_bucket_recorded_without_a_creation_identity_is_judged_and_deleted_as_any_other` (`:1674`).
  It plants a bare record, then:
  - `PUT /photos/k` answers `200`;
  - `DELETE /photos` answers `409 BucketNotEmpty`, and nothing changes (no creation key or fence
    is written);
  - after `DELETE /photos/k`, `DELETE /photos` answers `204` and no key naming `photos` is left.

  This holds the brief's "keeps working unchanged, with no backfill" promise.

### 4. The same gap class, found by me: three more clauses no test pinned

Finding 1 was "a precondition the protocol depends on that can be dropped with no test noticing".
So I went through every clause of the fence commits (`metadata.rs:300-359`) asking the same
question. Three more were unpinned. For each, I first proved the mutation went unnoticed, then
added a test:

- **The fence clause in the removal** (`metadata.rs:326`) **and in the release** (`:356`).
  `e_a_live_delete_that_crosses_the_window_loses_its_fence` resumes the first delete only after
  the second has deleted `photos` and the bucket was created again. So the first's removal
  already loses on the record and creation clauses, and the fence clause never decides anything.
  New test `e_a_delete_that_lost_its_fence_completes_no_step_while_the_new_holder_holds_it`
  (`:2324`). The first delete is held after its fence lands. The test ages the fence. A second
  delete takes it over and is held. The first resumes **while the second still holds the bucket**,
  which is the same creation both read. It must answer `409 OperationAborted` and change nothing.
  Two cases:
  - empty bucket: the removal step;
  - an object in the bucket: the release step.

  This is the Invariant's "only the fence's holder can remove the bucket or release the fence".
- **The creation clause in the take** (`metadata.rs:307`, `require_creation` in `take`). New test
  `g_a_delete_pinned_to_the_deleted_bucket_never_fences_the_new_one` (`:2941`):
  1. A delete reads `photos` and its take is held before the store.
  2. Another DELETE removes `photos`, it is created again, and the new record is overwritten
     with the old bytes (as the (G) writer legs do).
  3. The held take is released.

  It must answer `409 OperationAborted` and leave no fence, and a PUT then succeeds. Without the
  creation clause, the take fences the new bucket. Its removal then loses on the creation clause,
  and the fence is left refusing every write for the 5-minute window.

What I left unpinned, and why:
- The record and creation clauses in `remove_bucket` (`metadata.rs:325`). While this delete holds
  the fence, the record cannot change: CreateBucket requires it absent, and only the fence holder
  removes it. So no interleaving reaches a removal whose fence clause holds and whose record
  clause fails. The clause is defence in depth, and no test can tell it apart.
- `void`'s creation clause (`metadata.rs:349-350`). Dropping it can only leave a stray epoch key
  on a bucket deleted under a failed take. That needs a take with an unknown outcome *and* a
  concurrent delete and re-create inside its cleanup. It is a key leak, not a safety loss, and it
  is part of the composition that #1226's seeded DST is deferred to.

## Base, test, RED/GREEN

- **Base:** `ee3a0114b11cca13b36c9a99eff0b6b85645e466` (`pdca-integrate: issue_1223`, stack base
  `pdca-integration/main-r3814915cfd73`). Every `path:line` here is on the patched tree unless it
  says "base".
- **Test:** `crates/server/tests/s3_bucket_delete.rs` (new), now 29 `#[tokio::test]`s (24 from
  round 5, 5 new). They are served in-process through `wyrd_server::cli::serve_s3` over a real
  `Gateway` on in-memory redb. The test spells the keys and the fence encoding raw and calls no
  symbol this patch adds.
- **RED on the base**: I removed the fix with `git apply -R` of everything but the test, and kept
  the test. Result: **0 passed, 29 failed, all by assertion**. The binary built and ran all 29.
  - 17 fail on the DELETE's answer (`left: (400, Some("InvalidRequest"))`), the bare-record
    test included;
  - 10 fail at a held-commit wait whose message names the base's answer (`answered before its
    commit was held: Ok(400 … InvalidRequest …)`). Four of these are new this round: both race
    tests, the lost-fence test and the delete-pin test;
  - the racing-deletes leg fails on `unexpected answer 400 … InvalidRequest`;
  - the hang-up leg fails at its fence wait (`Elapsed`).

  I then re-applied the fix. `git diff ee3a011` (new files added with `git add -N`) was
  byte-identical to `patch.diff`.
- **GREEN on the fix:** 29 passed, 0 failed (`cargo test -p wyrd-server --test s3_bucket_delete`
  under `timeout`, about 0.2 s).
- **Whole-tree gate:** `./engine/xtask.sh ci` (→ `cargo xtask ci` in the worktree), on the final
  tree: **`xtask ci: all checks passed`, exit 0.** It ran:
  - typos, docs lint, render and link audit;
  - the three guards, fmt and clippy;
  - build, and `cargo test --workspace`: 3,122 passed, 0 failed (summed from that stage's
    `test result` lines), with `s3_bucket_delete` at 29 passed;
  - cargo-machete, cargo deny (both configs), statics and deploy-guard;
  - DST clippy and DST tests.

  After the gate I reworded one doc comment in the test. `cargo fmt --all -- --check` and `typos`
  on the three touched files are clean, and the file is still 29/29 green.

## The negations (each applied alone to the final tree, then restored byte for byte)

The brief's four, re-run on this tree. Each was applied alone, then restored with `cp` and
checked with `cmp`:

| # | What I changed | Result |
|---|---|---|
| 1 | Dropped the fence's `require_absent` from the writers' commit (`metadata.rs:195-198`, `require_bucket` keeps only `require_creation`), keeping every read of the fence | 28 pass, **1 fails: (D2)** `d2_a_writer_held_before_its_commit_publishes_nothing_once_the_fence_lands`, `Put resumed under the fence: left (200, None)`. **Both (D1) tests pass.** |
| 2 | Left the creation identity out of the writers' pin (`require_bucket` requires the record and the fence only) | 28 pass, **1 fails: (G)** `g_a_re_created_bucket_never_revives_an_old_writers_pin`, `Put, pinned to the deleted photos, resumed: left (200, None)` |
| 3 | `FENCE_TAKEOVER_MILLIS = 0` (`container_delete.rs:100`) | 28 pass, **1 fails: (E) live-fence leg** `e_a_second_delete_finds_a_live_fence_busy`, `left: (204, None)` |
| 4 | Pinned `cluster_store_put` alone: the pinned body moved to a new `write_new_object_pinned` that only `cluster_store_put` calls (`cli/store.rs:397`); `write_new_object`, which the local path and the test call, commits with no pin and reads no fence, as on the base | 24 pass, **5 fail, each on its `LocalPut` leg** (the `ClusterPut` leg before it passes): both (D2) tests (`LocalPut resumed under the fence: the write landed`; `LocalPut, read with no bucket, resumed under the fence: the write landed`), (G) (`LocalPut, pinned to the deleted photos, resumed: the write landed`), and both (D1) tests (`LocalPut while a delete holds photos: the write landed`) |

Round 5's own (5–9, the void and epoch legs) are unchanged in code and test. They are not re-run
here; see `iteration-v5/build-notes.md`.

This round's own, one per new test. Under each, every one of round 5's 24 tests still passes
(only the new test fails in each run below), so round 5's legs did not pin these clauses. The
adversary found 10 and 11; I found 12–15.

| # | What I changed | Result |
|---|---|---|
| 10 | Fresh take blind: `None => batch` (`metadata.rs:315`) | 26 pass (27-test file at the time), **1 fails**: `e_two_deletes_racing_for_a_fresh_fence_land_one_take`, `over no fence: the later delete … left: (204, None)` |
| 11 | Take-over blind: `Some(_) => batch` (`metadata.rs:314`) | 26 pass (27-test file at the time), **1 fails**: `e_two_deletes_racing_for_an_expired_fence_land_one_take_over`, `over a day-old fence: … left: (204, None)` |
| 12 | Removal without the fence clause (`metadata.rs:326` removed) | 28 pass, **1 fails**: `e_a_delete_that_lost_its_fence_completes_no_step_while_the_new_holder_holds_it`, `left: (204, None)` |
| 13 | Release without the fence clause (`metadata.rs:356` removed) | 28 pass, **1 fails**: the same test, object case, `left: (409, Some("BucketNotEmpty"))`, the new holder's fence removed |
| 14 | Take requires the record's bytes but not the creation (`metadata.rs:307`) | 28 pass, **1 fails**: `g_a_delete_pinned_to_the_deleted_bucket_never_fences_the_new_one`, a `bucket-deleting:photos` fence left on the re-created bucket |
| 15 | `read_held` answers no bucket for a record with no creation key | 26 pass, **1 fails** (27-test file at the time): `b_a_bucket_recorded_without_a_creation_identity_…`, `left: (404, Some("NoSuchBucket"))` |

A probe I ran and did **not** add a test for: the writers' pin without the record clause
(`require_bucket` requiring the creation and the fence only). For a bucket with no creation key,
only the record clause stops a held writer landing after the bucket goes. `s3_bucket_delete`
stays green (29/29), but #1223's `crates/server/tests/s3_bucket_existence.rs` fails 4 tests
(`c1_…`, `c2_…`, both `c3_…`). The clause is already pinned, so I did not repeat it.

## Self-refutation (forced)

- **(a) Genuine red?** Yes. With the whole fix reverted and the test kept, the file is red by
  assertion (counts above). Each of the five new tests goes red under the mutation it exists for
  (negations 10–15), while every other test stays green.
- **(b) Production path?** Yes. Every S3 leg goes over the wire:
  `serve_s3` → the production router (`crates/gateway-s3/src/dispatch.rs`) → `delete_bucket`
  (`crates/gateway-s3/src/bucket.rs`) → `Gateway::delete_container` →
  `container_delete::delete` → the production `bucket_fence` batches (`metadata.rs:300-359`).
  The wrapper `Gated` only forwards, holds or fails calls. A held commit is applied by the redb
  store's own `commit`, so the store checks every precondition at the moment the commit lands.
  The direct writers are the production functions. (F) runs the deployed custodian loop.
- **(c) Fixture includes the fault?** Yes. The two race tests hold the *real* second take batch
  (`puts(FENCE)`) after its reads and release it only after the first take has landed. That is
  the interleaving in which a blind take overwrites a live fence, and it is not filtered out:
  the later delete has truly read no fence (or the expired one) when it commits. The lost-fence
  test lets a real take-over land before the first delete resumes. The delete-pin test re-creates
  the bucket with the old record's exact bytes, which is the case the creation clause exists for.
  - Gap carried from round 4: in (D2) the Complete leg's single small part leaves
    `segments_written` at 0, so the `retire:records:` branch is asserted only conditionally.
    `release_batch` is unchanged by this patch.
  - Gap carried from round 5: no leg makes every void round fail. That residual is logged
    (`container_delete.rs:259-271`), not prevented.

## Design choices kept from rounds 4 and 5 (round 5's review did not reopen them)

- **"Orphaned" read as "expired"**: a fence older than 5 minutes on the clock that stamped it
  (`now_millis`) is taken over by a compare-and-set on its exact bytes. A younger fence, or one
  stamped ahead of the clock, answers `409 OperationAborted`. A holder that outlives the window
  gets `409` and removes and releases nothing.
- **Creation identity**: a 128-bit random token under `bucket-creation:{name}`, written in
  CreateBucket's commit.
- **Fence epoch** `bucket-fence-epoch:{name}` and **void before release**, for a take whose
  outcome is unknown (round 5's fix, unchanged).
- **Writers' pin** in one home: `require_bucket` / `BucketPin` (`metadata.rs:195-284`). The
  `// deferred: #511` marker is gone.
- **Retired validator tests** (`crates/validate/tests/smoke_loopback.rs`, base lines):
  - `d_delete_bucket_answered_2xx_is_unexpected_support_on_a_forbidden_name` (base `:3776-3778`);
  - its helper `bucket_probe_answered_2xx` (base `:3734`), which nothing else used;
  - the module doc clause naming them.

  Smoke sends that probe only for an `Unsupported` row (`crates/validate/src/smoke.rs:974`).
  These were retired, not weakened.
- Matrix row: `Row::not_checked(Op::DeleteBucket, 735, …)`. The `invalid` helper is removed,
  and the capability-matrix tests use `CopyObject` as their unsupported example.

## Departures from ADR-0046 decision 5 (for the human)

None change how the fence and the writes interact. These fill in decision 5's sketch:
1. "Orphaned by a crash" is implemented as **expiring ownership**. A live delete past the window
   loses its answer (`409`), never the bucket's contents. Real orphan detection would need a new ADR.
2. The fence value is `{token, taken_millis}`. The stamp is what lets a later delete judge expiry.
3. The take also requires the per-creation identity, and every writer does too.
4. A fourth per-bucket key, the fence epoch (round 5), exists only so a take whose outcome is
   unknown can be voided. It is per-bucket state under a key of its own, as decision 2 asks.
5. Terminal uploads (`Aborting`, `Completed`) do not block the delete and outlive the record.
   Their replays answer `404 NoSuchBucket`. A replay into a re-created bucket is #1234.

Round 5's adversary also raised a design note, untagged, that I did not act on. Suppose a fence
is stamped by a gateway whose clock had jumped forward, and its delete then dies before cleanup.
That fence is "ahead of the clock" until real time catches up, so for that long no later DELETE
takes it over. The brief requires this answer (a fence ahead of the clock is never taken over),
and #1235 tracks clearing orphaned fences.

## Self-review against the repo's review rubric

- **One clock**: no new clock read this round. The tests stamp planted fences with `wall_millis`,
  the gateway's clock (`s3_bucket_delete.rs:1085-1096`, exempt comment kept).
- **Narrow seams**: no seam change this round.
- **Docs currency**: the port's doc in `05-building-block-view.md:137` now matches the code (the
  finding). `06-runtime-view.md:100-102` was already current. The threat model now lists the
  defended race.
- **Absent entries / count-based assertions**: the new tests check exact answers and full key
  snapshots (`snapshot(&[])`, `bucket_keys()`), not counts.
- **Test fidelity**: every new leg runs the production delete over HTTP. Seeded Tier-0 DST stays
  deferred to #1226 (markers unchanged).
- **No new statics, no new crate root, no `unsafe`.**

No NEEDS-HUMAN external dependency: nothing outside the brief's (empty) list was needed.
