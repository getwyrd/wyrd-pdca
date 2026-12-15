# Adversarial review — #1224 DeleteBucket behind a deletion fence

**Verdict: one real hole, and it is the one T4 already blocks on. I tried to break everything else and could not.** I re-ran the proof in a scratch copy at `$PDCA_TARGET`. All 23 tests in `crates/server/tests/s3_bucket_delete.rs` pass with the patch. The RED log (`gate-logs/C4-verify.log`) shows all 23 failing by assertion on the base's `400 InvalidRequest`, never by a build error. That RED is shallow: every leg fails at its first DELETE. So I ran my own negations (a negation here means breaking one piece of the fix on purpose and checking that a test goes red). 13 of 15 were caught; the two that survived are harmless (see the last bullets).

## Findings

- NEEDS-HUMAN [impl] — **A fence commit that lands late leaves a bucket that exists but refuses every write, and the code says this cannot happen.** Location: `crates/server/src/container_delete.rs:129-130`, with `release_then` at `:204-221`. The fence take can return `Err(CommitUnknownResult { may_still_commit: true })`. The trait says this flag means "a re-read that observes nothing does not prove it will never land" (`crates/traits/src/lib.rs:240-247`). TiKV sets it on every unknown result, and FoundationDB sets it on error 1031. In that case `release_then` sends one release. The release requires the fence's exact bytes, finds no fence yet, and gets `Ok(Conflict)`. That result is not logged, because the function only logs on `Err` (`:210`). The take then lands. **Reproduced:** I added a fault to the scratch copy of the test wrapper that returns this error without applying the batch and applies it once the DELETE has answered. Results: DELETE answered `500`. Then `HEAD /photos` answered `200`, `PUT /photos/k` answered `404 NoSuchBucket`, a second `DELETE /photos` answered `409 OperationAborted`, and the fence stayed in place. Writes stay refused until someone sends another DELETE after the 5-minute window. Nothing logs it. Three docs claim the opposite:
  - the trait doc, `crates/gateway-core/src/lib.rs:567-569` ("leaves no fence it could still remove");
  - the module doc, `container_delete.rs:48-52` ("Only a release that itself fails leaves the fence");
  - the architecture doc, `docs/design/architecture/06-runtime-view.md:102` ("the delete releases its fence").

  The tests miss it because the fault model in `s3_bucket_delete.rs:227-233` hard-codes `may_still_commit: false`, and `Fault::Doubt` (`:380-385`) applies the batch either before it answers or never. This is the rubric's *Test fidelity* class: the test's store does not behave the way the TiKV adapter does. **Fix the builder can make:**
  1. Settle the unknown take, for example by re-reading the fence a bounded number of times before answering.
  2. Or, at minimum, do what the house already does for `wyrd mpu abort` (`06-runtime-view.md:124`): log that a commit may still land, correct the three docs, and add a `may_still_commit: true` case to `e_a_delete_that_fails_part_way_leaves_no_fence` that pins down the real behaviour.

  If the leftover risk is accepted rather than closed, record it with a `// deferred:` marker. #1235 is the nearest issue, but it covers crash-orphaned fences on non-empty buckets, and this case also hits empty ones.

- **The writer pins hold — I tried to slip a write past the fence and could not.** Each negation below was caught by its own test:
  - fence checked only on the read, not in the commit (`metadata.rs:175`) → `d2_a_writer_held…` fails;
  - creation identity dropped from the pin (`metadata.rs:186-189`) → `g_a_re_created…` fails;
  - a fixed creation token instead of `random_token()` (`lib.rs:987`) → both G legs fail;
  - `write_new_object` passing `None` (`write.rs:404`) → both D2 legs and G fail on `ClusterPut`;
  - buffered PUT unpinned (`lib.rs:318`) → D2 and G fail on `Buffered`;
  - Complete's flip unpinned (`complete.rs:1931`) → D2 fails with a `200` publication;
  - fence take not requiring the record (`metadata.rs:277`) → `e_racing_deletes…` fails;
  - `Completing` not counted as live (`container_delete.rs:192`) → (B) fails;
  - young fences taken over (`container_delete.rs:160-161`) → (E) live-fence and ahead-of-clock legs fail;
  - no release after an unknown take (`:130`) → (E) part-way leg fails;
  - delete not run on its own task (`:86-92`) → the hang-up leg fails.

  I also looked for other namespace writers that skip `require_bucket`. `metadata::create`/`rename` and `commit_chunk_map_superseding` have no production callers. `unlink`'s only production caller is `lib.rs:911`, and `staged_publication` is reached only through Complete's pinned flip.

- Info (no action) — **Surviving negation 1: DeleteObject re-pinning on each retry (`lib.rs:909`) is not caught.** The post-conflict check at `lib.rs:930` already answers `NoSuchBucket` when the creation changed, so that check, not the single pin, is what the G leg tests. The production code is correct; the brief's "keeps the creation its first attempt read" just has two guards, and only one is tested.

- Info (no action) — **Surviving negation 2: the `None => NotFound` branch after a lost fence take (`container_delete.rs:124-127`) is never asserted.** Answering `Busy` there instead survives, because the brief lets a losing racer answer either `409` or `404`. It is in scope and allowed by the brief, so this is not a defect.

- Checked and settled, not raised:
  - the detached delete task with no abort-on-drop (the brief mandates it);
  - stamping and judging the fence's age on per-host wall clocks (the brief and plan review accepted that a clock step costs a delete its answer; safety rests on the exact-bytes compare-and-set, and I confirmed that);
  - missing Tier-0 DST (deferred to #1226 with markers);
  - Complete/Abort replay into a re-created bucket (#1234).

  The store-wide `scan(MPU_PREFIX)` in `is_empty` (`container_delete.rs:177`) is bounded by `MAX_SESSIONS = 46` (`crates/core/src/multipart/knobs.rs:359`), so the "bounded scan" claim holds.

<!-- pdca:leaf-complete -->
