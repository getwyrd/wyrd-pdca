# Result — issue 1224 / s3-delete-bucket-fence

## 1. Spec (from brief.md)              ← Check verifies against THIS
- Defect: `DELETE /{bucket}` answers `400 InvalidRequest` (`crates/gateway-s3/src/dispatch.rs:192-199`),
  so `aws s3 rb` fails, and no deletion fence exists: `require_bucket` records the gap with a
  `// deferred: #511` marker (`crates/core/src/metadata.rs:110-117`). A delete built as
  scan-then-commit would strand an object written between the emptiness scan and the record's
  removal (ADR-0046 decision 5). And once a bucket can be deleted, its name can be created again:
  the record holds only name and creation time (`crates/core/src/metadata.rs:93-102`, written at
  `crates/server/src/lib.rs:896-917`), so a creation in the same millisecond, or after a clock step
  back, writes the deleted bucket's exact bytes, and a writer that pinned the deleted bucket would
  then land in the new one.
- Success criterion: the NEW file `crates/server/tests/s3_bucket_delete.rs` passes, served
  in-process as #1221's `crates/server/tests/s3_bucket_create_head.rs` is. Bucket names are ones
  S3 allows (`photos`; `no-bucket` never exists). Exact status and exact S3 code on every answer
  with a body; a HEAD answer by status and an empty body.
  - **(A) Empty bucket.** `DELETE /photos` on an empty bucket → `204`; afterwards `HEAD /photos`
    → `404`, `PUT /photos/k` → `404 NoSuchBucket`, and the store holds no `bucket:photos` record,
    no fence, and no other key this slice keys by the bucket's name. `PUT /photos` then creates it
    again (`200`). The re-created record's bytes are exactly `{"name":…,"created_millis":…}`: the
    record's shape does not change.
  - **(B) Not empty.** With one object in `photos`: `DELETE /photos` → `409 BucketNotEmpty`; the
    record and every key this slice keys by the name are unchanged, no fence remains, and
    `PUT /photos/k2` then succeeds. The same with an `Open` multipart session and no object, and
    with a `Completing` one: `409 BucketNotEmpty`. A bucket is judged by its own objects and
    uploads only: an object and an `Open` upload in `photos-archive` do not keep `photos`.
  - **(C) Absent, and requests that are not DeleteBucket.** `DELETE /no-bucket` → `404 NoSuchBucket`,
    and so does a `DELETE` of a name S3's rules forbid that has no record (no naming rule applies,
    as for HeadBucket, `crates/gateway-s3/src/bucket.rs:401-404`). A `DELETE /photos` carrying a
    query key other than `x-id` (`?policy`, `?cors`, `?tagging`, an unknown one) is not
    DeleteBucket: it keeps its refusal and `photos` is unchanged. A `DELETE /photos` whose body is
    torn, past a fixed bound (CreateBucket's is 4,096 bytes), fails its signed payload digest, or (as `aws-chunked`) fails its
    framing or a chunk signature is refused as CreateBucket refuses such a body, with the record
    unchanged and no fence written.
  - **(D) No write slips into a bucket being deleted — both orders.** The writers are object PUT,
    DeleteObject, multipart Create, multipart Complete of a session opened before the delete, the
    buffered `Gateway::put_object`, and `wyrd put` against the same store, all naming `photos/…`.
    `wyrd put` has two compositions and the race legs drive both: `cluster_store_put`
    (`crates/server/src/cli/store.rs:387`, with `--endpoints`) and the local path, which is the
    private `local_store_put` (`crates/server/src/cli/put_get.rs:99-120`, without `--endpoints`,
    over redb, TiKV or FDB metadata) and so is driven by calling `wyrd_core::write::write_new_object`
    with the arguments it passes (`put_get.rs:109`); both reach that one function
    (`crates/core/src/write.rs:374`). Every S3 write refused here answers `404 NoSuchBucket`
    (ADR-0046 decisions 4 and 5) and **publishes or removes nothing**; the buffered PUT and both
    `wyrd put` compositions, called directly, return an error (or a non-`Committed` outcome) and
    publish or remove nothing. "Publishes or removes nothing" means: no dirent, inode or object
    under `photos/` is created, changed or removed, no session is created or flipped to
    `Completed`, and the bucket record, the per-creation key and the fence are as the delete left
    them. What a refused write's existing failure path already leaves is allowed, not forbidden:
    the lease intent of bytes it wrote, left for the sweep (`crates/core/src/write.rs:371-372`),
    the `meta:next_inode` counter `wyrd put` advances before it writes (`alloc_inode`,
    `crates/server/src/cli/store.rs:395`),
    and a Complete's session release (D2).
    - **(D1) Delete first.** With the delete held after its fence lands and before it removes the
      record (a hook in a wrapper over the store): each writer is refused. Resumed, the delete
      answers what (A) or (B) says for what `photos` held when it checked emptiness, and after a
      `409` the same writes succeed.
    - **(D2) Writer first.** Each writer is held **after its reads and before its own publishing or
      removing commit**; the delete then takes the fence and is held; the writer is resumed. Its
      commit must not land: it publishes or removes nothing (as defined above), and Create writes
      no session. A Complete held just before its flip loses the flip and is classified by the
      lost-flip re-read (`crates/core/src/multipart/complete.rs:1752-1761`) as a fenced bucket —
      `404 NoSuchBucket`, no object published, the session not `Completed`. That path releases the
      session fence as it does today for a missing bucket (`end_publication`, `:1761`, `:1791-1802`;
      `release_batch`, `:1330-1344`), and the test asserts that release, not an unchanged store:
      the session is back at `Open` with the epoch the release writes, and, when the Complete had
      written segments, its attempt's `retire:records:` obligation exists. A buffered or `wyrd put`
      write (each composition) to a name that had **no** bucket when it read never lands under a
      bucket created and then fenced under it. A writer that only *reads* the fence before committing passes (D1) and fails (D2); that
      is what (D2) is for.
    - The multipart legs serve the gateway with `WYRD_S3_MULTIPART_REAPER_DEPLOYED=true`
      (`crates/gateway-s3/src/lib.rs:149`), every start in the file under one file-local lock held
      across `set_var` and the start, as the existing `crates/server/tests/s3_multipart_*.rs` do.
  - **(E) One delete at a time; only a crash-orphaned fence changes hands (decision 5).**
    - Two concurrent `DELETE /photos` on an empty bucket: exactly one `204`; the other
      `409 OperationAborted` (it found the live fence) or `404 NoSuchBucket` (the first had
      finished). Eight racing deletes: exactly one `204`.
    - With a delete held after its fence lands, a second `DELETE /photos` →
      `409 OperationAborted`, and the fence's bytes and the record are unchanged; the first,
      resumed, completes as (A) or (B) says.
    - A fence **older than the take-over window** (the test writes one with an old stamp, in the
      fence's own encoding, spelled out in the test) is taken over by a later `DELETE /photos`,
      which then answers as (A) or (B) says. **A live delete that crosses the window loses it.**
      Hold a delete after its fence lands, age that fence past the window (rewrite its stamp to an
      old one in the fence's own encoding; its bytes change, as a take-over's would), and let a
      second `DELETE /photos` take it over and finish. The first, resumed, finds every later step
      refused: it removes and releases nothing, never answers `204`, and answers
      `409 OperationAborted`; the bucket is as the second delete left it. Ownership expires, so
      this is the expected result whatever made a live holder cross the window (a stall, a forward
      step of the wall clock): it costs that delete its answer, never a stranded object. The
      container seam's doc states this answer (last round's doc and code disagreed).
    - A fence stamped **ahead** of the clock is not taken over (`409 OperationAborted`); a fence
      whose bytes do not decode answers `500 InternalError` and stays as it is (ADR-0045).
    - A client that hangs up after the fence lands does not stop the delete: the fence is gone
      afterwards, and the bucket removed or kept as (A) or (B) says.
    - A delete that fails part-way (a store error, or a commit whose outcome the store cannot
      report, after the fence lands) leaves no fence it could still remove. A session record the
      delete cannot decode fails it with `500 InternalError`, the record kept and no fence left,
      never skipped.
  - **(F) Terminal uploads outlive the bucket, and say so.** In `photos`, open an upload, stage a
    non-empty part, abort it (the session is `Aborting`, holding staged bytes and an admission slot
    until the reaper's terminal delete, `crates/core/src/multipart/abort.rs:8-17`), no object:
    `DELETE /photos` → `204` (only `Open` and `Completing` sessions block it). **Before the reaper
    runs**, an Abort replay of that upload → `404 NoSuchBucket`. Then run the multipart reaper in
    process (as leg L of `crates/server/tests/multipart_reaper_tombstone.rs:841` does): the staged
    bytes' retirement drains, the session record is deleted and `mpuctl`'s count drops by exactly
    one, with no bucket record present. Re-create `photos`: `GET /photos?uploads` lists nothing and
    the old upload id answers `404 NoSuchUpload`. The same for a `Completed` session whose object
    was then deleted: before the reaper, a Complete replay with the identical part list →
    `404 NoSuchBucket` (today `200`); after its tombstone window
    (`crates/custodian/src/reaper.rs:295`), the reaper ends it as above.
  - **(G) A re-created bucket never revives an old writer's pin.** Hold an object PUT, a multipart
    Create, a buffered PUT and both `wyrd put` compositions after their reads and before their commits; delete
    `photos` and create it again; then overwrite the new `bucket:photos` record with the deleted
    record's exact bytes (two creations in one millisecond, or across a clock step back). Resumed,
    none lands: the PUT answers `409 OperationAborted` (#1223's answer for a bucket re-created under
    a write, `docs/design/architecture/06-runtime-view.md:100`), multipart Create
    `409 OperationAborted` or `404 NoSuchBucket`, the buffered PUT and both `wyrd put`
    compositions (D) return an error or a non-`Committed` outcome, and none publishes anything
    (as (D) defines it). A DeleteObject whose first
    attempt read the deleted bucket and lost its commit never removes an object of the bucket
    created again: the replacement object survives and the DELETE answers `404 NoSuchBucket`.
- Repo + branch target: getwyrd/wyrd @ main
- Scope: DeleteBucket over the container seam (a delete beside #1221's create, in container
  vocabulary, `crates/gateway-core/src/lib.rs:497`) and its composition-root implementation,
  filling in ADR-0046's first [OPEN] item **inside the ADR**, not past it:
  - **The record keeps its shape.** `BucketRecord` stays name and `created_millis`,
    `deny_unknown_fields` (`crates/core/src/metadata.rs:93-102`). What tells one creation of a name
    from the next lives under a key of its own (decision 2: per-bucket state "MUST live under
    separate keys"), written in CreateBucket's own commit (`crates/server/src/lib.rs:896-917`),
    removed with the record, and never repeating between creations whatever the clock does. The
    deletion fence is a key of its own too (decision 5). Neither new key shares the `bucket:`
    prefix ListBuckets scans (`crates/server/src/lib.rs:940`); add each new prefix to
    `no_key_prefix_is_a_prefix_of_another` (`crates/core/tests/multipart_keys.rs:593-611`). A
    bucket record with no per-creation identity (written before this slice, or planted bare by the
    existing core, custodian and DST tests) keeps working unchanged, with no backfill.
  - **Every write that pins the bucket** requires, in its own commit, the record as read, the
    creation it read, and no fence: object PUT and DeleteObject, multipart Create's admission,
    multipart Complete's flip (its validation, `complete.rs:1153`, and the lost-flip re-read,
    `:1752-1760`, read a fenced or re-created bucket as lost), the buffered PUT
    (`crates/server/src/lib.rs:285-310`, pinned to nothing today) and `wyrd put` in both its
    compositions — the pin goes in `write::write_new_object` (`crates/core/src/write.rs:374`,
    whose commit passes no bucket today, `:390`), the one function both call
    (`crates/server/src/cli/store.rs:397` with `--endpoints`, `cli/put_get.rs:109` without), never
    in one caller. The buffered PUT and
    `wyrd put` still write a key as named when its bucket has no record, but such a write lands
    only while the name still has no bucket. DeleteObject keeps the creation its first attempt read
    across its retries (`crates/server/src/lib.rs:830-876` re-reads it per attempt today), so a
    retry never removes from a later creation. Remove the `// deferred: #511` marker
    (`metadata.rs:111-114`).
  - **The delete.** Empty means no object and no **live** (`Open` or `Completing`) session naming
    the bucket. Terminal sessions (`Aborting`, `Completed`) do not block it and may outlive the
    record; their existing retirement still finishes, which (F) pins — the reaper does not read the
    bucket record, so no custodian change is expected, and none beyond what (F) needs is in scope.
    The fence is exclusively held, and every later step requires its exact bytes (decision 5).
    The fence records when it was taken, on the access layer's one wall clock (`now_millis`,
    `crates/server/src/lib.rs:1238`), the clock that also judges its age (ADR-0009, `AGENTS.md`
    "One clock per correctness lifecycle"; say so at the read). A `DELETE` that finds a fence
    younger than a fixed take-over window, or stamped ahead of the clock, answers
    `409 OperationAborted` and changes nothing; one older than the window is taken over by a
    compare-and-set on its exact bytes. This is expiring ownership, and it is this slice's
    reading of decision 5's "orphaned by a crash" (the store cannot tell a crash from a stall);
    the doc and `build-notes.md` say so, and that a holder that outlives the window gets
    `409 OperationAborted` (E). The window is a named constant sized for liveness (a live
    delete is a few commits and one bounded scan), as `W_COMPLETING_MILLIS` is sized
    (`crates/custodian/src/reaper.rs:297-314`). The delete runs on a task of its own that a dropped
    request detaches and never cancels (`crates/server/src/multipart.rs:13-24`). Its request body
    is read whole, bounded, and held to its signature before anything changes. A write refused by a
    standing fence answers `404 NoSuchBucket` (decisions 4 and 5).
  - **Multipart replays.** Complete and Abort answer `404 NoSuchBucket` when the bucket has no
    record (`crates/server/src/multipart.rs:396` and `:434` never read it today), as `list_uploads`
    does (`:729-733`).
  - **The route:** `DELETE /{bucket}` with no query key but `x-id` → DeleteBucket.
  - **Docs.** Do **not** edit ADR-0046 (frozen: `AGENTS.md:61-65`, `:113-118`). Describe the fence,
    the per-creation key, the take-over window and every answer in
    `docs/design/architecture/06-runtime-view.md` beside the bucket verbs (`:100`), naming ADR-0046
    decisions 2 and 5 and this issue, and keep that paragraph's "name and creation time and nothing
    else" true. If anything departs from decision 5's sketch rather than filling it in, say so in
    `build-notes.md` for the human.
  - **Capability matrix and validator tests, as #1221 and #1222 moved theirs**
    (`crates/validate/src/matrix.rs:283-289`): the `DeleteBucket` row (`matrix.rs:338`) becomes
    `Row::not_checked(Op::DeleteBucket, 735, …)`, never `Row::required`; drop the `invalid` helper
    (`:268-277`) if nothing else uses it. Update the exact-row and refusal lists in
    `crates/validate/tests/capability_matrix.rs` (`:325-340`, `:357-362`), and switch the tests that
    use `DeleteBucket` as their example of an unsupported row (`:726`, `:749`, `:777`, `:1091-1108`) to a
    row still unsupported (`CopyObject`). In `crates/validate/tests/s3_client_smoke_verbs.rs` the
    `DeleteBucket` probe case (`:1205-1213`, a name S3 forbids) now expects `404 NoSuchBucket`;
    fix the comment at `:1413` and any row listing that names it. **Retire**
    `crates/validate/tests/smoke_loopback.rs`'s
    `d_delete_bucket_answered_2xx_is_unexpected_support_on_a_forbidden_name` (`:3776-3778`) and
    `bucket_probe_answered_2xx` (`:3734`) if nothing else uses it: smoke sends that probe only for
    an `Unsupported` row (`crates/validate/src/smoke.rs:974`). Retire, never weaken; list each
    retired test in `build-notes.md`. No new smoke check (that is #735's).
  - **Deferral markers** (`AGENTS.md:215-218`, "Deferrals are settled"):
    `// deferred: #1226 — seeded Tier-0 DST of the bucket deletion fence` at the fence's
    composition and at DeleteBucket's implementation (the existing #1226 markers at
    `metadata.rs:115` and `lib.rs:908` stay); `// deferred: #1234 — an upload replayed into a
    re-created bucket` at the Complete and Abort bucket checks; `// deferred: #1235 — clear a
    crash-orphaned fence on a non-empty bucket` at the take-over.
  / out of scope: CreateBucket/HeadBucket/ListBuckets/GetBucketLocation beyond CreateBucket writing
  the per-creation key in its commit (#1221–#1222); deleting a non-empty bucket's contents (S3 does
  not); binding upload sessions to a bucket's creation (#1234); anything that clears an orphaned
  fence without a client `DELETE` (#1235); seeded Tier-0 DST (#1226); a new custodian algorithm;
  editing ADR-0046 or writing a superseding ADR.

## 2. Disposition claimed               ← sign-off confirms or overrides
- Outcome: likely-fix
- Confidence: medium
- Recommendation: (set by Do)

## 3. Correctness (Check — chain)
- C1 Spec: none — brief.md
- C2 Reproduction (red pre-fix): none — (no gate configured)
- C3 Change: none — patch.diff
- C4 Wyrd gate: cargo xtask ci (fmt/clippy/build/test/deny/conformance): pass — xtask ci: all checks passed
- C4 per-fix red->green: this patch's test red pre-fix, green post-fix: pass — run-verify.sh: PASS — red without the fix, green with it (24 test(s) ran red).
- C4 diff coverage: changed lines executed by the patch's tests: pass — diff coverage 93.2% — 355 of 381 instrumentable changed lines executed (floor 80%); 381 of 1075 changed lines were instr
- C5 surviving mutants on the bundle diff (cargo mutants --in-diff): pending — deferred to the settled round (rounds = "settled")

## 4. Conformance (Check — stack)
- T1 Structure: none — (no gate configured)
- T2 Shape: none — (no gate configured)
- T3 Runtime: none — (no gate configured)
- T4 batched multi-pass rubric review (3x codex, union, triaged): pass — review-branch: 0 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_1224/review-
- T4 contribution artifacts complete (user-impact opener + tracker id in both): deferred — pr-description.md not drafted yet — the substantive T4 audit of the contribution artifacts runs at publish
- T4 tikv feature compiles (crate + server selection arms): pass —     Finished `dev` profile [unoptimized + debuginfo] target(s) in 14.46s
- T5 Judgment: none — reviewer + human sign-off
- T5 judgment: → see §5.

## 5. Advisory review (artifact-only, decorrelated)
Reviewer ran without build-notes.md. Summary:

Review of #1224’s fenced S3 DeleteBucket, writer pins, and uncertain-acquisition cleanup: no implementation defect found; fitness-to-purpose requires human sign-off.

| Item | Verdict | Basis |
|------|---------|-------|
| C1 Spec | PASS | Criteria A–G define observable answers, concurrent-write safety, and recovery behavior while preserving the immutable bucket record required by ADR-0046; brief.md:37, docs/design/adr/0046-bucket-model-real-namespace.md:73. |
| C2 Reproduction (red pre-fix) | PASS | The independent pre-fix run compiled and failed all 24 tests, including the original 400 InvalidRequest response and absence of a deletion fence; review-red.log:40, review-red.log:220. |
| C3 Change | PASS | The changes stay within the accepted delete/writer/validator scope, preserve the two-field bucket record, and document the added persistence protocol without editing the Accepted ADR; crates/core/src/metadata.rs:170, docs/design/architecture/06-runtime-view.md:102. |
| C4 Verification (red→green) | PASS | Restoring the identical patch changed 24 failures to 24 passes; 109 core tests, 138 validator tests, and TiKV/server feature compilation also passed independently; review-restored-green.log:38, review-core.log:186, review-validator.log:197, review-server-features.log:166. |
| C5 Causal adequacy | PASS | The previous late-acquisition defect is addressed at the commit precondition: an acquisition applied after cleanup now conflicts, leaving the bucket writable; crates/core/src/metadata.rs:308, crates/server/src/container_delete.rs:248, crates/server/tests/s3_bucket_delete.rs:2392, review-restored-green.log:30. |
| T1 Structure | PASS | The container seam remains protocol-neutral and the shared bucket precondition covers the publishing/removing commits, including both CLI compositions, avoiding divergent writer rules; crates/gateway-core/src/lib.rs:515, crates/core/src/metadata.rs:195, crates/core/src/write.rs:398. |
| T2 Shape | PASS | Legacy buckets without creation identities remain usable, raw record bytes remain the CAS identity, and all three added prefixes are disjoint from existing key families; crates/core/src/metadata.rs:203, crates/core/tests/multipart_keys.rs:592, review-core.log:213. |
| T3 Runtime | PASS | Exercised races preserve exclusive ownership and reject old writers; fence stamping and expiry share the wall clock, and error cleanup has bounded retries with explicit failure logging; crates/server/src/container_delete.rs:135, crates/server/src/container_delete.rs:246, crates/server/tests/s3_bucket_delete.rs:1880, crates/server/tests/s3_bucket_delete.rs:2579. |
| T4 Contribution | PASS | The independent merged-history and closed-PR audit found no competing DeleteBucket implementation; the living architecture and validator classifications match the new behavior; review-prior-art.json:1, docs/design/architecture/06-runtime-view.md:102, crates/validate/src/matrix.rs:327. |
| T5 Judgment | PASS | The tests exercise both commit orders, byte-identical bucket re-creation, terminal-upload retirement, and a genuinely delayed unknown commit, checking stored state as well as responses; crates/server/tests/s3_bucket_delete.rs:1880, crates/server/tests/s3_bucket_delete.rs:2362, crates/server/tests/s3_bucket_delete.rs:2459, crates/server/tests/s3_bucket_delete.rs:2649. |
| Validation — fitness-to-purpose | NEEDS-HUMAN | Accept five-minute expiry as the orphan-recovery policy and the residual outage when every cleanup attempt fails — the exercised CAS safety does not decide whether the resulting client retries and operator recovery suit deployment; brief.md:297, crates/server/src/container_delete.rs:90, crates/server/src/container_delete.rs:259. |

Source citations are relative to `$PDCA_TARGET`; brief, gate, and reviewer-log citations are relative to this review directory. The supplied target contains the integration base `ee3a011` beneath the patch. All 18 patched files match their `patch.diff` blob hashes after verification; the tracked diff is unchanged and no stash remains.

The independent execution supports the implementation verdict. Stashing the tracked fix while retaining the new integration test produced 24 failures, with no compilation failure; restoring it produced 24 passes. The passing suite includes the carried-forward failure: a fence acquisition held in flight until after DELETE returns must conflict, then PUT succeeds and a subsequent DELETE reports BucketNotEmpty. The same test exercises an unsuccessful first invalidation attempt (crates/server/tests/s3_bucket_delete.rs:2363). The additional suites passed 88 multipart-completion tests, 21 key tests, 30 capability-matrix tests, 58 client-verb tests, and 50 smoke tests. Both feature compilation commands passed (review-tikv.log, review-server-features.log).

The independent scanners also passed: formatting, typos, documentation lint/render/link audit, conformance vectors, the DST statics scanner, and the repository hygiene guards. `ci-dry-run` executed its guards; its printed build/test commands are not counted as executed checks (review-repo-guards.log:12). The complete workspace CI verdict is supported separately by the frozen log, including build/tests, dependency checks, and DST execution (gate-logs/C4-ci.log:573, gate-logs/C4-ci.log:5191, gate-logs/C4-ci.log:5881). The frozen coverage log reports 355/381 instrumentable changed lines executed, 93.2%; 694 changed lines were unscored, so this is not coverage of every changed line (gate-logs/C4-diff-cov.log:1581). The frozen batch review records three clean passes (gate-logs/T4-batch-review.log:10).

The prior-art audit covered all 18 affected paths in merged history and compared their paths with every one of the 26 closed, unmerged PRs. Only #647 overlaps, through its segmented-map work; its scope is unrelated to DeleteBucket. Closed DeleteBucket searches found merged ADR #593 and validator-probe PR #1042. Query results and path lists are retained in review-prior-art.json. This corroborates the brief’s path-based check without relying on builder notes.

- **T4-contribution: N/A.** The contribution artifacts are intentionally drafted later; their substantive audit must rerun at publish (gate-logs/T4-contribution.log:10).
- **C5-mutants: pending, not a pass.** This round schedules the mutation gate for the settled round; no mutation result or survivor disposition is claimed here (check-gates.json:69).
- The tracked deferrals for seeded bucket DST (#1226), upload replay into a re-created bucket (#1234), and unattended orphan-fence cleanup (#1235) remain settled and are not raised again (brief.md:257). No unmet external dependency was found for the specified in-process verification; the brief declares none (brief.md:270). The fault wrapper can exhibit the forbidden late-commit failure, rather than excluding it by construction (crates/server/tests/s3_bucket_delete.rs:413).

<!-- pdca:leaf-complete -->

### Advisory — adversary

# Adversarial review — #1224 DeleteBucket behind a deletion fence

I could not break the safety core. In a scratch copy I ran the 24 tests green on the patch, checked their red run in `gate-logs/C4-verify.log`, and re-ran two of the brief's negations plus a removal of this round's epoch check. All of them hold. Two findings need another build: the take's one-delete-at-a-time property has no test, and one living doc is now wrong.

- NEEDS-HUMAN [impl] — **No test pins that the fence take is exclusive.** This is the ADR-0046 decision 5 property the previous build was rejected for. `crates/core/src/metadata.rs:315` (`None => batch.require_absent(key)`, a fresh take requires no fence) and `crates/core/src/metadata.rs:314` (`Some(stale) => batch.require(key, stale)`, a take-over is a compare-and-set on the expired bytes) can each be weakened to a blind `batch`, and all 24 tests in `crates/server/tests/s3_bucket_delete.rs` still pass (5 runs and 3 runs). The reasons:
  - `e_a_second_delete_finds_a_live_fence_busy` (`s3_bucket_delete.rs:2045`) only sends the second DELETE after it can read the live fence. So it answers `Busy` at `crates/server/src/container_delete.rs:138` and never commits.
  - `e_racing_deletes_answer_exactly_one_204` (`:2021`) accepts `409` from either cause.
  - `e_a_live_delete_that_crosses_the_window_loses_its_fence` (`:2121`) has the test itself rewrite the first fence's bytes. The first delete then loses to that rewrite, not to the second delete's compare-and-set.

  **Concrete failing case, which I ran.** DELETE #2 reads no fence, and its take is held before it reaches the store (`hold(When::Before, puts(FENCE))`). DELETE #1 lands its fence and is held (`hold_fence`). Then #2 is released.
  - The real patch answers `409 OperationAborted` and leaves #1's fence bytes unchanged. Correct.
  - With `:315` weakened, #2 overwrites #1's live fence, deletes the bucket and answers `204`.
  - With a day-old fence planted first and `:314` weakened, the same sequence gives `204` instead of `409`.

  Fix: add these two tests. `cargo mutants` is unlikely to generate these mutants on its own, so C5 will probably not catch this.

- NEEDS-HUMAN [impl] — **The living architecture doc is now wrong in three places** (rubric: "Docs currency"; the patch alters a port). `docs/design/architecture/05-building-block-view.md:137` is untouched by the patch and still says:
  - "`ContainerGateway` creates, heads and lists a container". The seam now also deletes (`crates/gateway-core/src/lib.rs:580`, `delete_container`).
  - DELETE reads the record "before each attempt" and commits "under `require` on the record's exact bytes". DeleteObject now reads the bucket once, on its first attempt, and every commit also pins the creation key and requires the fence absent (`crates/server/src/lib.rs` `delete_object`, `metadata::require_bucket`).
  - "The buffered `Gateway::put_object` is made in no container and carries none". It is now pinned (`crates/server/src/lib.rs:297`, `name_pin`).

  Only `06-runtime-view.md` was updated.

- Not a refutation, coverage only: deleting a bucket whose record has no creation key (made before this patch, or planted bare) runs in no test. The diff-coverage log marks `crates/core/src/metadata.rs:330` (the `remove_bucket` arm for that case) as MISS. I ran it in scratch: a bare record plus an object gives `409 BucketNotEmpty`; after the object is removed, DELETE gives `204` and no key naming `photos` is left. It works. A test would hold the brief's "keeps working unchanged" promise.

- Design note, not tagged, because the brief requires this behaviour and #1235 tracks clearing orphaned fences: a fence stamped by a gateway whose wall clock ran ahead (say a bad forward step of one day), whose delete then dies before cleanup, cannot be taken over until real time catches up plus the 5-minute window (`crates/server/src/container_delete.rs:194-197`). Until then every write to the bucket answers `404 NoSuchBucket` and every DELETE `409`.

**What I tried that did not break it:**
- **Red→green evidence.** All 24 tests go red by assertion on the base's `400 InvalidRequest`, not by a build error (`gate-logs/C4-verify.log`). The tests drive the real served `Gateway` over HTTP, and the store wrapper forwards to the real redb store. `land_late` re-checks the late batch's preconditions through `inner.commit` (`s3_bucket_delete.rs:283-296`), so the late-take test is not a tautology.
- **This round's fix: the void on the fence epoch.** Removing the take's epoch precondition turns `e_a_fence_take_that_lands_late_leaves_no_fence` red. A late take can't land after the void on either distributed backend: TiKV locks every precondition key with `get_for_update` (`crates/metadata-tikv/src/lib.rs:1383-1405`), and FoundationDB puts it in the read-conflict range. A void that answers `Conflict` needs the record or the creation key to change, and neither comes back.
- **Brief negations (1) and (4), re-run.**
  - Dropping the fence's absence from writers' commits while keeping the read turns `d2_a_writer_held…` red.
  - Committing `write_new_object` with no pin turns both D2 tests and the G test red.
- **Writer coverage.** Every production dirent publisher goes through pinned commits: `commit_create`, `commit_overwrite`, `create_leased` and the Complete flip. Bulk DeleteObjects calls `delete_object` (`crates/gateway-s3/src/bulk_delete.rs:275`).
- **DeleteObject.** It keeps its first-read pin across retries. The G test catches a per-attempt re-read, because the replacement object changes the dirent bytes.
- **Emptiness prefix.** The emptiness scan's prefix `dirent:0/photos/` does not match `photos-archive`.
- **New key prefixes.** No production code scans the whole keyspace and would trip on the three new prefixes.
<!-- pdca:leaf-complete -->

### Advisory — code-review

No findings. This diff is clean on both advisory lenses: introduced correctness bugs and actionable reuse, simplification, or efficiency issues.

Reviewed the affected source at `$PDCA_TARGET`, the brief, and the frozen gate evidence. No builds or tests were rerun; explicit tracked deferrals were respected.

<!-- pdca:leaf-complete -->

### Advisory — security-review

Assets: metadata/namespace, bucket creation identities and deletion fences, upload sessions, and commit integrity; boundaries: Internet → S3 gateway (L1) → metadata authority (§14.1–§14.2).

- Threat-model currency — `crates/core/src/metadata.rs:195` adds creation-identity and deletion-fence preconditions, and `crates/server/src/container_delete.rs:239` invalidates uncertain fence acquisitions before cleanup. These extend the namespace-integrity mitigation beyond the generic atomicity entry in §14.5 “Torn write / half-commit observable” (`docs/design/architecture/14-threat-model.md:102`). Add the bucket-deletion/write race, stale-owner and delayed-acquisition protections, owned by ADR-0046, to the catalog and §14.7 test map (`docs/design/architecture/14-threat-model.md:148`). Reference the new `s3_bucket_delete` regressions, including `crates/server/tests/s3_bucket_delete.rs:2362`, and preserve the agreed seeded-DST deferral to #1226.

No implementation-level security weakening identified. Authentication, bounded body verification, commit-time fencing, fail-closed error handling, and multipart restore gating remain intact; no dependency or CI trust expansion appears in this diff. Explicitly deferred work is not raised again.

Reading review only. Frozen `gate-logs/C4-ci.log` reports all 24 new bucket-deletion tests passing; no build or tests were run for this review.

<!-- pdca:leaf-complete -->

### Finding triage — shadow mode, does not route (docs/finding-triage.md)

Triage unavailable this round: ModuleNotFoundError: No module named 'anthropic'

## 6. NEEDS-HUMAN — items the human must clear before sign-off
- [ ] Validation — fitness-to-purpose — Accept five-minute expiry as the orphan-recovery policy and the residual outage when every cleanup attempt fails — the exercised CAS safety does not decide whether the resulting client retries and operator recovery suit deployment; brief.md:297, crates/server/src/container_delete.rs:90, crates/server/src/container_delete.rs:259.
- [ ] **No test pins that the fence take is exclusive.** This is the ADR-0046 decision 5 property the previous build was rejected for. `crates/core/src/metadata.rs:315` (`None => batch.require_absent(key)`, a fresh take requires no fence) and `crates/core/src/metadata.rs:314` (`Some(stale) => batch.require(key, stale)`, a take-over is a compare-and-set on the expired bytes) can each be weakened to a blind `batch`, and all 24 tests in `crates/server/tests/s3_bucket_delete.rs` still pass (5 runs and 3 runs). The reasons:
- [ ] **The living architecture doc is now wrong in three places** (rubric: "Docs currency"; the patch alters a port). `docs/design/architecture/05-building-block-view.md:137` is untouched by the patch and still says:
- [ ] C5 surviving mutants on the bundle diff (cargo mutants --in-diff) NEVER RAN — deferred to the settled round, which did not run on this patch; `pdca run <id>` runs it
- [ ] **Age alone does not establish that a fence is crash-orphaned.** `brief.md:5-10` makes avoiding live-owner takeover the reason for this re-plan, and `brief.md:126-129` promises “never while its holder may be live”; nevertheless `brief.md:184-189` requires takeover solely after a fixed age. The cited precedent explicitly permits this: `crates/custodian/src/reaper.rs:304-310` says “A Complete still running past it is rolled back too”. A paused live delete, or a forward wall-clock step, therefore defeats the promised distinction; exact-token CAS prevents stale mutations but does not prove a crash. Even `brief.md:81-84` tests takeover of an attempt that later resumes. Revise the brief to choose between expiring ownership and actual orphan detection, reconcile that choice with ADR-0046 decision 5 (`docs/design/adr/0046-bucket-model-real-namespace.md:108-120`), and specify the expected result when a live owner crosses the window. Increasing the constant cannot satisfy the current invariant.
- [ ] **D2's “store is unchanged” criterion conflicts with Complete's required cleanup.** `brief.md:53-64` requires refused writers to commit nothing and specifically sends a lost Complete flip through the existing lost-flip classification. That path calls `end_publication` for `NoSuchBucket` (`crates/core/src/multipart/complete.rs:1759-1761`), which releases its session fence (`:1801`). The release commits a changed session at `Open@E+2`, and, if segments were written, a retirement obligation (`:1330-1343`, `:1414-1415`). Thus a correctly rejected publication still changes metadata; forbidding that cleanup would change the existing multipart lifecycle. Revise D2 to identify the publication/removal records that must remain unchanged and explicitly assert the permitted session-fence release and retirement state.
- [ ] **The “every writer” criterion covers only one of two CLI write paths.** `brief.md:54-55` tests `cluster_store_put` as `wyrd put`, and `brief.md:170-171` cites only that composition. Without `--endpoints`, however, the CLI calls `local_store_put`, including with shared TiKV/FDB metadata (`crates/server/src/cli/put_get.rs:60-89`). That separate caller invokes `write_new_object` (`:99-109`), whose publication currently passes no bucket pin (`crates/core/src/write.rs:390`). Protecting only the named cluster caller can satisfy the prescribed CLI test while this writer still bypasses the fence. Explicitly include both CLI compositions in scope and require race coverage that proves both reach the fenced publication path, including the absent-bucket and re-creation cases.
- [ ] **A dropped DELETE request leaves the bucket unable to take writes, and nothing clears it.** `container_delete::delete` (`crates/server/src/container_delete.rs:75-134`) is a plain future, and the server drops it when the client goes away. Probe: hold the delete right after its fence lands, then abort the client connection. The server's handler future was dropped (the hold's receiver was gone), and the fence stayed. After that:
- [ ] **The take-over rule departs from ADR-0046 decision 5.** `container_delete.rs:96` takes over *any* fence it finds, including a live one, so the *earlier* holder loses. The ADR's sketch says that for overlapping attempts "the loser's acquisition conflicts" (`0046-bucket-model-real-namespace.md:111-112`), and keeps take-over for a fence "orphaned by a crash" (`:118`). I could not break exclusivity: the token CAS on steps 3a and 3b holds, mutants M7–M9 are caught, and 8 racing deletes give exactly one `204`. The brief asks for any departure to be raised with the human. `06-runtime-view.md:104` explains the rule but does not call it a departure, and `build-notes.md` is withheld from me, so I cannot tell whether it was flagged. A human should confirm it counts as an "equivalent" under the ADR's [OPEN] item (`:158-160`).
- [ ] **Criterion D does not test the race the fix must close.** `brief.md:28-34` starts all writers after the delete holds its fence. An implementation that only reads the fence before writing could pass this scenario while allowing a writer that checked earlier to commit during deletion. The claimed invariant explicitly requires a fence-absence precondition in each commit (`brief.md:49-53`); the store contract says correctness rests on the in-commit re-check (`crates/traits/src/lib.rs:1262-1269`), and Complete's current flip pins only the session and bucket marker (`crates/core/src/multipart/complete.rs:1923-1926`). Add the opposite interleaving: pause each writer after its reads but before its publishing/removal commit, acquire and hold the deletion fence, then resume the writer and assert its mutation cannot land. Include Complete already approaching its flip, so the required lost-flip classification is exercised too.
- [ ] **The capability update conflicts with the required smoke-test behavior and hides a validator decision.** `brief.md:71-73` requires moving DeleteBucket to supported while keeping `d_delete_bucket_answered_2xx_…` green. The smoke runner sends this probe only for `Expected::Unsupported` rows (`crates/validate/src/smoke.rs:969-976`). The named test requires that request to reach its relay and report `fatal: unexpected-support` (`crates/validate/tests/smoke_loopback.rs:3740-3747`, `:3773-3774`); marking the row supported skips the request. The classifier also reserves that verdict for the unsupported branch (`crates/validate/src/matrix.rs:914-921`, `:945-950`). Specify whether to preserve a separate invalid-name safety probe or replace the obsolete unsupported-operation assertion, and explicitly include the corresponding validator/test changes.
- [ ] **The required ADR edit violates the target's immutability rule.** `brief.md:70-71` says to mark ADR-0046's first `[OPEN]` item resolved in that document. Its frontmatter is already `status: Accepted` (`docs/design/adr/0046-bucket-model-real-namespace.md:4`). The immutability workflow forbids body changes to frozen documents even under its supersession exception (`.github/workflows/docs-immutability.yml:9-24`), consistent with `AGENTS.md:61-65`. Revise the destination to a living architecture document describing the selected implementation; use a new ADR if the decision itself changes.
- [ ] **The justification for excluding post-delete session handling is false.** `brief.md:69-76` blocks deletion only for `Open`/`Completing` sessions, then claims no sessions can remain in a deleted bucket. Abort retains an `Aborting` session, staged bytes and an admission slot until terminal cleanup (`crates/core/src/multipart/abort.rs:10-17`); `Completed` records also survive until their tombstone window and outstanding obligations permit deletion (`crates/custodian/src/reaper.rs:77-80`). An aborted upload with no object therefore satisfies this brief's emptiness rule while retaining a session. Distinguish live sessions from terminal retirement records in the scope, and require a deletion/recreation scenario demonstrating that existing retirement and admission-slot release still finish without the old bucket marker. This need not introduce a new custodian algorithm, but the case cannot be dismissed as impossible.
- [ ] **The answer a fenced write gets is the brief's choice, but it is a false "bucket is gone" signal.** Every write in a fenced bucket answers `404 NoSuchBucket` (`metadata.rs:238`, `create.rs:414`, `complete.rs:1787`), even when the delete then finds the bucket non-empty and answers `409`. S3 clients treat `NoSuchBucket` as final. Combined with the stranded fence above (and with crashes, which nothing sweeps: `container_delete.rs:57`, "no step reads a clock or ages a fence"), clients see `HEAD` 200, `CreateBucket` 409 and `PUT` 404 for the same bucket. Brief (D1)/(D2) asks for 404, so this is a fitness question, not a builder defect. Should a fenced write answer a retryable `409 OperationAborted` or `503 SlowDown` instead, and should anything clear an old fence on a non-empty bucket?
- [ ] **T4 blocking finding 1 (buffered `Gateway::put_object` and `wyrd put --key photos/k` skip the fence) is real but outside this diff's scope.** Neither path ever pinned the bucket record. `Gateway::put_object` passes `None` (`crates/server/src/lib.rs:308-310`) and is only called by `wyrd demo` on its own in-memory store (`crates/server/src/cli/demo.rs:17`). `wyrd put` writes through `cluster_store_put` → `write::write_new_object` with no bucket check at all (`crates/server/src/cli/put_get.rs:230-240`, `crates/server/src/cli/store.rs:397`), so on a shared TiKV/FDB store it could already write into a bucket that never existed, before this diff. The brief's invariant covers "every write that pins the bucket record". The rubric says out-of-scope findings get a decline with an issue reference. Recommend: decline, and file an issue for the CLI writer.
- [ ] **T4 blocking finding 2 (DeleteObject retries take a fresh bucket pin) looks like a false positive.** Each attempt's own commit is pinned to the record it read (`crates/server/src/lib.rs:874-875`), and a new incarnation's bytes never match an old pin, so a paused attempt cannot land in the re-created bucket. Only a *new* attempt, which re-reads the bucket, the dirent and the inode, can remove the new object. That removal happens inside the request's own time window, after the new PUT, which is a legal ordering: S3's DeleteObject carries no bucket-identity precondition, and a client that races DELETE against delete-bucket, re-create and PUT cannot expect any order. Pinning the first incarnation across retries would turn a legal 204 into a 404. Recommend: reject, with this reason recorded.

## 7. Proven / not proven
- Proven by which oracle: gates overall = pass (stub oracles).
- Unproven / needs manual run: anything flagged in §6.

## 8. Ready-to-ship attachments
- patch.diff
- tracker-comment.md     (ALWAYS, every tracker item)
- build-notes.md         (builder rationale — for the human, not the reviewer)

## 9. Check sign-off                     ← human completes Check here
- Disposition confirmed / overridden:
- Outcome: iterated-to-Do
- Iteration delta (if iterating): Auto-iterate (round 4): rebuilding for the implementation-level findings — **No test pins that the fence take is exclusive.** This is the ADR-0046 decision 5 property the previous build was rejected for. `crates/core/src/metadata.rs:315` (`None => batch.require_absent(key)`, a fresh take requires no fence) and `crates/core/src/metadata.rs:314` (`Some(stale) => batch.require(key, stale)`, a take-over is a compare-and-set on the expired bytes) can each be weakened to a blind `batch`, and all 24 tests in `crates/server/tests/s3_bucket_delete.rs` still pass (5 runs and 3 runs). The reasons:; **The living architecture doc is now wrong in three places** (rubric: "Docs currency"; the patch alters a port). `docs/design/architecture/05-building-block-view.md:137` is untouched by the patch and still says:. Deferred, not addressed here: 3 finding(s) that need human judgment, held in deferred-findings.json for the human at handover — not build work
- By / date: auto-iterate / 2026-12-13

## 10. Act candidates (hints for the next Act review)
- Plan advisory: 3 finding(s); brief revised: yes (plan-advisory-*.md)
- (empty is the common case)
