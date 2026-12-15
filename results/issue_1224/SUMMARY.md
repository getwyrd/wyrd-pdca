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
- C4 per-fix red->green: this patch's test red pre-fix, green post-fix: pass — run-verify.sh: PASS — red without the fix, green with it (29 test(s) ran red).
- C4 diff coverage: changed lines executed by the patch's tests: pass — diff coverage 93.4% — 356 of 381 instrumentable changed lines executed (floor 80%); 381 of 1075 changed lines were instr
- C5 surviving mutants on the bundle diff (cargo mutants --in-diff): pending — deferred to the settled round (rounds = "settled")

## 4. Conformance (Check — stack)
- T1 Structure: none — (no gate configured)
- T2 Shape: none — (no gate configured)
- T3 Runtime: none — (no gate configured)
- T4 batched multi-pass rubric review (3x codex, union, triaged): fail — review-branch: 1 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_1224/review-
- T4 contribution artifacts complete (user-impact opener + tracker id in both): deferred — pr-description.md not drafted yet — the substantive T4 audit of the contribution artifacts runs at publish
- T4 tikv feature compiles (crate + server selection arms): pass —     Finished `dev` profile [unoptimized + debuginfo] target(s) in 14.57s
- T5 Judgment: none — reviewer + human sign-off
- T5 judgment: → see §5.

## 5. Advisory review (artifact-only, decorrelated)
Reviewer ran without build-notes.md. Summary:

Review of #1224's race-safe S3 DeleteBucket: the 29-test red→green is reproduced, but cleanup's interpretation of metadata conflicts still needs an implementation correction.

| Item | Verdict | Basis |
|------|---------|-------|
| C1 Spec | PASS | Empty/non-empty deletion, writer races, recreation and recovery have observable acceptance criteria; the ownership-expiry policy is explicitly reserved for sign-off (brief.md:39, brief.md:96, brief.md:297). |
| C2 Reproduction (red pre-fix) | PASS | With tracked changes stashed and the added regression test retained, all 29 tests failed at runtime; the empty-bucket request returned 400 InvalidRequest instead of 204 (review-red-green.log:4, review-red-green.log:258). |
| C3 Change | PASS | No additional scope decision is needed for the coupled fence, writer, validator and documentation changes: the brief expressly keeps them together, including both CLI compositions (brief.md:181, crates/core/src/write.rs:398). |
| C4 Verification (red→green) | PASS | Restoring the patch produced 29/29 passing tests; frozen CI and coverage evidence support their recorded passes, with the independent full-CI snapshot caveat detailed below (review-red-green.log:294, review-red-green.log:334, gate-logs/C4-ci.log:5886, gate-logs/C4-diff-cov.log:1585). |
| C5 Causal adequacy | NEEDS-HUMAN [impl] | Resolve R1 before treating uncertain acquisition as settled — a contention Conflict does not prove that the bucket generation changed or the pending take was invalidated (crates/server/src/container_delete.rs:251, crates/metadata-tikv/src/lib.rs:1391). |
| T1 Structure | PASS | The container seam and shared core precondition preserve dependency direction, so the protocol gateway does not acquire metadata authority (crates/gateway-core/src/lib.rs:541, crates/gateway-s3/src/bucket.rs:453, crates/core/src/metadata.rs:195). |
| T2 Shape | PASS | The immutable bucket-record contract and living documentation remain aligned; the validator correctly leaves deployment checking to #735 (crates/core/src/metadata.rs:170, docs/design/architecture/05-building-block-view.md:137, docs/design/architecture/06-runtime-view.md:102, crates/validate/src/matrix.rs:327). |
| T3 Runtime | FAIL | Recoverable contention can leave the delete's own fence standing because finalization and cleanup equate Conflict with lost ownership; the bucket can continue refusing writes (R1; crates/server/src/container_delete.rs:186, crates/server/src/container_delete.rs:290). |
| T4 Contribution | FAIL | The frozen required review still records one unresolved finding, independently grounded as R1; contribution-artifact auditing is separately N/A until publish (gate-logs/T4-batch-review.log:13, gate-logs/T4-contribution.log:10). |
| T5 Judgment | NEEDS-HUMAN [impl] | Extend recovery coverage to contention with unchanged compared values — the redb wrapper's faults exercise errors and delayed application, but cannot expose R1's premature Conflict exits (crates/server/tests/s3_bucket_delete.rs:183, crates/server/tests/s3_bucket_delete.rs:2593). |
| Validation — fitness-to-purpose | NEEDS-HUMAN | Approve the five-minute expiring-ownership interpretation and deployment fitness — a stalled live delete may lose ownership, and production TiKV contention was not exercised; runtime evidence rests on redb plus scripted faults, while both independent TiKV checks establish compilation (brief.md:297, crates/server/src/container_delete.rs:100, crates/server/tests/s3_bucket_delete.rs:255, review-tikv-compile.log:1, review-tikv-compile.log:108). |

**R1 — Conflict is not proof that cleanup has finished.** The new cleanup assumes a failed conditional commit proves the compared bytes are gone. TiKV also returns `Conflict` on a locking-read or write-lock race, before establishing a value mismatch (`crates/metadata-tikv/src/lib.rs:928`, `crates/metadata-tikv/src/lib.rs:1391`, `crates/metadata-tikv/src/lib.rs:1413`). The existing TiKV model makes the distinction explicit: it returns a lock-conflict outcome before evaluating the byte preconditions (`crates/dst/tests/support/mod.rs:322`, `crates/dst/tests/support/mod.rs:333`).

This leaves three exits with insufficient evidence of settlement: `void_then` accepts a conflict without proving its invalidating epoch was written or the pinned creation disappeared (`crates/server/src/container_delete.rs:251`); `release_then` accepts a conflict without checking whether its own fence remains (`crates/server/src/container_delete.rs:290`); and ordinary finalization returns `Busy` without settling a fence it may still own (`crates/server/src/container_delete.rs:186`). Consequently an uncertain acquisition may remain capable of landing, or an already-acquired fence may survive a recoverable conflict. The documented recovery guarantee therefore does not hold for the shipped backend semantics. This is the same defect class as the frozen review's finding, consolidated here, not the crash-recovery work deferred to #1235.

Re-read the relevant ownership and generation state after conflicts and retry within the existing bounded policy when ownership is unchanged; do not conclude that an uncertain acquisition is invalidated without positive settlement evidence. Cover these branches with a backend-faithful contention outcome, including a pending acquisition. The present `Fault` variants have no such outcome, and the late-acquisition cases use either successful invalidation or an injected error followed by successful invalidation (`crates/server/tests/s3_bucket_delete.rs:183`, `crates/server/tests/s3_bucket_delete.rs:2594`). This finding is grounded in the adapter and model source; no live-TiKV reproduction is claimed.

**The earlier exclusivity and documentation findings are addressed.** Fresh-fence and expired-fence races now hold both attempts before acquisition can settle and assert that the later attempt cannot replace the winning fence (`crates/server/tests/s3_bucket_delete.rs:2141`, `crates/server/tests/s3_bucket_delete.rs:2153`, `crates/server/tests/s3_bucket_delete.rs:2169`). The building-block view, runtime view and threat model are updated. The accepted ADR is unchanged. The explicit deferrals to #1226, #1234, #1235, #1191 and #513 remain settled; this review does not reopen them. No capability-probe/load-time symptom guard was added.

**Verification evidence is bounded to what actually ran.** Source citations above are relative to `$PDCA_TARGET`; evidence-file citations are relative to this review directory. The disposable target identifies its base as `ee3a0114b11cca13b36c9a99eff0b6b85645e466`, and the restored tree passes `git apply --reverse --check ../patch.diff`. No implementation changes were retained.

- Independent regression run: `cargo test --offline --locked -p wyrd-server --test s3_bucket_delete`; 29 runtime failures without the tracked fix, successful stash restoration, then 29 passes (`review-red-green.log:258`, `review-red-green.log:293`, `review-red-green.log:334`).
- Independent full CI: `cargo xtask ci` finished with exit 1 and two reported failures caused by the disposable snapshot's missing `.github/advisory-db` gitlink: the advisory-index test and advisory preparation (`review-ci.log:4544`, `review-ci.log:5230`). Formatting, documentation lint/render, workspace clippy/build, the executed application and validator tests, conformance, statics and the DST run passed; the workspace test command stopped at the failing advisory-index test. This is a target-copy caveat, not a C4 patch defect. The frozen original-worktree log contains the actual pinned database, passing dependency checks and overall CI success (`gate-logs/C4-ci.log:5173`, `gate-logs/C4-ci.log:5196`, `gate-logs/C4-ci.log:5215`, `gate-logs/C4-ci.log:5886`).
- Independent TiKV feature checks: `cargo clippy --offline --locked -p wyrd-metadata-tikv --features tikv --tests` and `cargo clippy --offline --locked -p wyrd-server --features tikv,etcd --tests` both exited 0 (`review-tikv-compile.log:107`, `review-tikv-compile.log:208`). They compiled the actual feature paths; they did not exercise a live TiKV service.
- Frozen changed-line coverage: 356 of 381 instrumentable changed lines executed, 93.4%; 694 additional changed lines were unscored. This is log evidence, not an independently regenerated coverage measurement (`gate-logs/C4-diff-cov.log:1585`).
- `T4-contribution`: **N/A**. The report artifacts are absent by design at Check, and the substantive audit re-runs at publish (`gate-logs/T4-contribution.log:10`). `C5-mutants` remains pending for the settled round; no mutation result is claimed.
- Prior art was independently checked by affected path in merged history and in closed/unmerged work. All 26 PRs returned by the closed/unmerged search had their actual changed-file lists compared with all 20 patch paths. Only #647 overlapped; its subject is segmented chunk maps, not DeleteBucket. The additional DeleteBucket search returned the known ADR and validator-probe PRs #593 and #1042 (`review-prior-art.log:4`, `review-prior-art.log:24`).

<!-- pdca:leaf-complete -->

### Advisory — adversary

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

### Advisory — code-review

- NEEDS-HUMAN [impl] — `crates/server/src/container_delete.rs:251`: **A conflicting cleanup commit does not prove an unknown fence acquisition was invalidated.** `void_then` treats `Conflict` like a committed epoch change and immediately releases the fence. TiKV also maps transaction-level locking/write conflicts to this outcome (`crates/metadata-tikv/src/lib.rs:935`, `crates/metadata-tikv/src/lib.rs:1391`, `crates/metadata-tikv/src/lib.rs:1413`); it does not establish that the bucket record or creation identity changed, as `crates/core/src/metadata.rs:344` assumes. If the void conflicts while the original take's preconditions still hold, the release can find no fence and return, followed by the unknown take landing after cleanup. The surviving bucket then refuses writes until a later DELETE takes over the expired fence. Re-read the pinned creation and fence epoch after a conflict, and retry within the cleanup budget unless the observed state proves the take cannot land. Extend the late-acquisition test at `crates/server/tests/s3_bucket_delete.rs:2593` to cover this outcome: its fault injector currently supplies unknown results and scan errors, but no transaction conflict with unchanged values (`crates/server/tests/s3_bucket_delete.rs:184`). This is the same defect recorded in the frozen T4 review, consolidated here rather than an additional finding.

No separate reuse, simplification, or efficiency findings. Assessment used the read-only target and frozen gate evidence; no tests were rerun.

<!-- pdca:leaf-complete -->

### Advisory — security-review

Assets: metadata/namespace, commit atomicity, bucket fencing state and multipart fragment retention; boundaries: Internet → gateway (L1), gateway → metadata (L2/L4), and custodian retirement (L4).

- NEEDS-HUMAN [impl] — **Contention can leave an abandoned deletion fence denying bucket writes.** `crates/server/src/container_delete.rs:251` treats a void's `Conflict` as proof that an uncertain acquisition cannot land. TiKV also returns `Conflict` for transaction write/lock contention (`crates/metadata-tikv/src/lib.rs:934`, `crates/metadata-tikv/src/lib.rs:1393`), without establishing that the pinned bucket record or creation identity changed. Cleanup can therefore finish without invalidating the acquisition, allowing its fence to appear later. The same unsupported inference at `crates/server/src/container_delete.rs:290`, and the final-step conflict return at `crates/server/src/container_delete.rs:186`, can abandon an already-installed fence. Writes then remain refused until a later DELETE takes over after the five-minute window. This defeats **§14.5 “A write racing a bucket's deletion”** (ADR-0046 decision 5) and affects **§14.4 Gateway denial of service**. Re-read the relevant identity/fence after contention and continue bounded cleanup while ownership or acquisition validity remains. Extend `crates/server/tests/s3_bucket_delete.rs:2593` and `crates/server/tests/s3_bucket_delete.rs:2493` with conflicts that leave those values unchanged; assert that cleanup leaves no owned fence, a delayed acquisition cannot install one, and bucket writes resume (**§14.6–§14.7 abuse-case coverage**). This consolidates the availability impact of the frozen T4 finding.

No additional security findings. Read-only review; no builds or tests run. Frozen evidence reports all 29 new tests passing, but their fault injector does not cover the contention case above. Recorded deferrals remain respected.
<!-- pdca:leaf-complete -->

### Finding triage — shadow mode, does not route (docs/finding-triage.md)

Triage unavailable this round: ModuleNotFoundError: No module named 'anthropic'

## 6. NEEDS-HUMAN — items the human must clear before sign-off
- [x] C5 Causal adequacy — Resolve R1 before treating uncertain acquisition as settled — a contention Conflict does not prove that the bucket generation changed or the pending take was invalidated (crates/server/src/container_delete.rs:251, crates/metadata-tikv/src/lib.rs:1391).
- [x] T5 Judgment — Extend recovery coverage to contention with unchanged compared values — the redb wrapper's faults exercise errors and delayed application, but cannot expose R1's premature Conflict exits (crates/server/tests/s3_bucket_delete.rs:183, crates/server/tests/s3_bucket_delete.rs:2593).
- [x] Validation — fitness-to-purpose — Approve the five-minute expiring-ownership interpretation and deployment fitness — a stalled live delete may lose ownership, and production TiKV contention was not exercised; runtime evidence rests on redb plus scripted faults, while both independent TiKV checks establish compilation (brief.md:297, crates/server/src/container_delete.rs:100, crates/server/tests/s3_bucket_delete.rs:255, review-tikv-compile.log:1, review-tikv-compile.log:108).
- [x] **No test reaches the "void answered `Conflict`" branch, and that branch is the T4 blocker's subject.** At `crates/server/src/container_delete.rs:251`, a void that answers `Conflict` ends cleanup as if the late take could no longer land. Two mutants show the branch is unpinned, and all 29 tests still pass under each:
- [x] **Nothing tests that DeleteObject keeps the first attempt's pin across retries.** The brief asked for this, and the patch moves `container_pin` out of the loop (`crates/server/src/lib.rs:909`). Mutant M6 puts the old per-attempt read back, and all 29 tests still pass. The reason: the (G) test (`s3_bucket_delete.rs:2883-2910`) makes attempt 1 lose *because* the bucket was re-created, so the post-loss check at `lib.rs:930` answers `NoSuchBucket` before any retry happens.
- [x] `crates/server/src/container_delete.rs:251`: **A conflicting cleanup commit does not prove an unknown fence acquisition was invalidated.** `void_then` treats `Conflict` like a committed epoch change and immediately releases the fence. TiKV also maps transaction-level locking/write conflicts to this outcome (`crates/metadata-tikv/src/lib.rs:935`, `crates/metadata-tikv/src/lib.rs:1391`, `crates/metadata-tikv/src/lib.rs:1413`); it does not establish that the bucket record or creation identity changed, as `crates/core/src/metadata.rs:344` assumes. If the void conflicts while the original take's preconditions still hold, the release can find no fence and return, followed by the unknown take landing after cleanup. The surviving bucket then refuses writes until a later DELETE takes over the expired fence. Re-read the pinned creation and fence epoch after a conflict, and retry within the cleanup budget unless the observed state proves the take cannot land. Extend the late-acquisition test at `crates/server/tests/s3_bucket_delete.rs:2593` to cover this outcome: its fault injector currently supplies unknown results and scan errors, but no transaction conflict with unchanged values (`crates/server/tests/s3_bucket_delete.rs:184`). This is the same defect recorded in the frozen T4 review, consolidated here rather than an additional finding.
- [x] **Contention can leave an abandoned deletion fence denying bucket writes.** `crates/server/src/container_delete.rs:251` treats a void's `Conflict` as proof that an uncertain acquisition cannot land. TiKV also returns `Conflict` for transaction write/lock contention (`crates/metadata-tikv/src/lib.rs:934`, `crates/metadata-tikv/src/lib.rs:1393`), without establishing that the pinned bucket record or creation identity changed. Cleanup can therefore finish without invalidating the acquisition, allowing its fence to appear later. The same unsupported inference at `crates/server/src/container_delete.rs:290`, and the final-step conflict return at `crates/server/src/container_delete.rs:186`, can abandon an already-installed fence. Writes then remain refused until a later DELETE takes over after the five-minute window. This defeats **§14.5 “A write racing a bucket's deletion”** (ADR-0046 decision 5) and affects **§14.4 Gateway denial of service**. Re-read the relevant identity/fence after contention and continue bounded cleanup while ownership or acquisition validity remains. Extend `crates/server/tests/s3_bucket_delete.rs:2593` and `crates/server/tests/s3_bucket_delete.rs:2493` with conflicts that leave those values unchanged; assert that cleanup leaves no owned fence, a delayed acquisition cannot install one, and bucket writes resume (**§14.6–§14.7 abuse-case coverage**). This consolidates the availability impact of the frozen T4 finding.
- [x] C5 surviving mutants on the bundle diff (cargo mutants --in-diff) NEVER RAN — deferred to the settled round, which did not run on this patch; `pdca run <id>` runs it
- [x] T4 batched multi-pass rubric review (3x codex, union, triaged) FAILED (gating) — review-branch: 1 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_1224/review-
- [x] **Age alone does not establish that a fence is crash-orphaned.** `brief.md:5-10` makes avoiding live-owner takeover the reason for this re-plan, and `brief.md:126-129` promises “never while its holder may be live”; nevertheless `brief.md:184-189` requires takeover solely after a fixed age. The cited precedent explicitly permits this: `crates/custodian/src/reaper.rs:304-310` says “A Complete still running past it is rolled back too”. A paused live delete, or a forward wall-clock step, therefore defeats the promised distinction; exact-token CAS prevents stale mutations but does not prove a crash. Even `brief.md:81-84` tests takeover of an attempt that later resumes. Revise the brief to choose between expiring ownership and actual orphan detection, reconcile that choice with ADR-0046 decision 5 (`docs/design/adr/0046-bucket-model-real-namespace.md:108-120`), and specify the expected result when a live owner crosses the window. Increasing the constant cannot satisfy the current invariant.
- [x] **D2's “store is unchanged” criterion conflicts with Complete's required cleanup.** `brief.md:53-64` requires refused writers to commit nothing and specifically sends a lost Complete flip through the existing lost-flip classification. That path calls `end_publication` for `NoSuchBucket` (`crates/core/src/multipart/complete.rs:1759-1761`), which releases its session fence (`:1801`). The release commits a changed session at `Open@E+2`, and, if segments were written, a retirement obligation (`:1330-1343`, `:1414-1415`). Thus a correctly rejected publication still changes metadata; forbidding that cleanup would change the existing multipart lifecycle. Revise D2 to identify the publication/removal records that must remain unchanged and explicitly assert the permitted session-fence release and retirement state.
- [x] **The “every writer” criterion covers only one of two CLI write paths.** `brief.md:54-55` tests `cluster_store_put` as `wyrd put`, and `brief.md:170-171` cites only that composition. Without `--endpoints`, however, the CLI calls `local_store_put`, including with shared TiKV/FDB metadata (`crates/server/src/cli/put_get.rs:60-89`). That separate caller invokes `write_new_object` (`:99-109`), whose publication currently passes no bucket pin (`crates/core/src/write.rs:390`). Protecting only the named cluster caller can satisfy the prescribed CLI test while this writer still bypasses the fence. Explicitly include both CLI compositions in scope and require race coverage that proves both reach the fenced publication path, including the absent-bucket and re-creation cases.
- [x] size backstop — this slice is behaving oversized: production logic is 156 KB, tests 128 KB (threshold 150 KB of logic). Recommend answering `iterate-plan` at sign-off and authoring the split in the re-plan (`pdca split`), rather than `iterate-do`: a slice that is too big yields implementation-shaped findings every round, and splitting authors briefs, which is Plan's beat.
- [x] **A dropped DELETE request leaves the bucket unable to take writes, and nothing clears it.** `container_delete::delete` (`crates/server/src/container_delete.rs:75-134`) is a plain future, and the server drops it when the client goes away. Probe: hold the delete right after its fence lands, then abort the client connection. The server's handler future was dropped (the hold's receiver was gone), and the fence stayed. After that:
- [x] **The take-over rule departs from ADR-0046 decision 5.** `container_delete.rs:96` takes over *any* fence it finds, including a live one, so the *earlier* holder loses. The ADR's sketch says that for overlapping attempts "the loser's acquisition conflicts" (`0046-bucket-model-real-namespace.md:111-112`), and keeps take-over for a fence "orphaned by a crash" (`:118`). I could not break exclusivity: the token CAS on steps 3a and 3b holds, mutants M7–M9 are caught, and 8 racing deletes give exactly one `204`. The brief asks for any departure to be raised with the human. `06-runtime-view.md:104` explains the rule but does not call it a departure, and `build-notes.md` is withheld from me, so I cannot tell whether it was flagged. A human should confirm it counts as an "equivalent" under the ADR's [OPEN] item (`:158-160`).
- [x] **Criterion D does not test the race the fix must close.** `brief.md:28-34` starts all writers after the delete holds its fence. An implementation that only reads the fence before writing could pass this scenario while allowing a writer that checked earlier to commit during deletion. The claimed invariant explicitly requires a fence-absence precondition in each commit (`brief.md:49-53`); the store contract says correctness rests on the in-commit re-check (`crates/traits/src/lib.rs:1262-1269`), and Complete's current flip pins only the session and bucket marker (`crates/core/src/multipart/complete.rs:1923-1926`). Add the opposite interleaving: pause each writer after its reads but before its publishing/removal commit, acquire and hold the deletion fence, then resume the writer and assert its mutation cannot land. Include Complete already approaching its flip, so the required lost-flip classification is exercised too.
- [x] **The capability update conflicts with the required smoke-test behavior and hides a validator decision.** `brief.md:71-73` requires moving DeleteBucket to supported while keeping `d_delete_bucket_answered_2xx_…` green. The smoke runner sends this probe only for `Expected::Unsupported` rows (`crates/validate/src/smoke.rs:969-976`). The named test requires that request to reach its relay and report `fatal: unexpected-support` (`crates/validate/tests/smoke_loopback.rs:3740-3747`, `:3773-3774`); marking the row supported skips the request. The classifier also reserves that verdict for the unsupported branch (`crates/validate/src/matrix.rs:914-921`, `:945-950`). Specify whether to preserve a separate invalid-name safety probe or replace the obsolete unsupported-operation assertion, and explicitly include the corresponding validator/test changes.
- [x] **The required ADR edit violates the target's immutability rule.** `brief.md:70-71` says to mark ADR-0046's first `[OPEN]` item resolved in that document. Its frontmatter is already `status: Accepted` (`docs/design/adr/0046-bucket-model-real-namespace.md:4`). The immutability workflow forbids body changes to frozen documents even under its supersession exception (`.github/workflows/docs-immutability.yml:9-24`), consistent with `AGENTS.md:61-65`. Revise the destination to a living architecture document describing the selected implementation; use a new ADR if the decision itself changes.
- [x] **The justification for excluding post-delete session handling is false.** `brief.md:69-76` blocks deletion only for `Open`/`Completing` sessions, then claims no sessions can remain in a deleted bucket. Abort retains an `Aborting` session, staged bytes and an admission slot until terminal cleanup (`crates/core/src/multipart/abort.rs:10-17`); `Completed` records also survive until their tombstone window and outstanding obligations permit deletion (`crates/custodian/src/reaper.rs:77-80`). An aborted upload with no object therefore satisfies this brief's emptiness rule while retaining a session. Distinguish live sessions from terminal retirement records in the scope, and require a deletion/recreation scenario demonstrating that existing retirement and admission-slot release still finish without the old bucket marker. This need not introduce a new custodian algorithm, but the case cannot be dismissed as impossible.
- [x] **The answer a fenced write gets is the brief's choice, but it is a false "bucket is gone" signal.** Every write in a fenced bucket answers `404 NoSuchBucket` (`metadata.rs:238`, `create.rs:414`, `complete.rs:1787`), even when the delete then finds the bucket non-empty and answers `409`. S3 clients treat `NoSuchBucket` as final. Combined with the stranded fence above (and with crashes, which nothing sweeps: `container_delete.rs:57`, "no step reads a clock or ages a fence"), clients see `HEAD` 200, `CreateBucket` 409 and `PUT` 404 for the same bucket. Brief (D1)/(D2) asks for 404, so this is a fitness question, not a builder defect. Should a fenced write answer a retryable `409 OperationAborted` or `503 SlowDown` instead, and should anything clear an old fence on a non-empty bucket?
- [x] **T4 blocking finding 1 (buffered `Gateway::put_object` and `wyrd put --key photos/k` skip the fence) is real but outside this diff's scope.** Neither path ever pinned the bucket record. `Gateway::put_object` passes `None` (`crates/server/src/lib.rs:308-310`) and is only called by `wyrd demo` on its own in-memory store (`crates/server/src/cli/demo.rs:17`). `wyrd put` writes through `cluster_store_put` → `write::write_new_object` with no bucket check at all (`crates/server/src/cli/put_get.rs:230-240`, `crates/server/src/cli/store.rs:397`), so on a shared TiKV/FDB store it could already write into a bucket that never existed, before this diff. The brief's invariant covers "every write that pins the bucket record". The rubric says out-of-scope findings get a decline with an issue reference. Recommend: decline, and file an issue for the CLI writer.
- [x] **T4 blocking finding 2 (DeleteObject retries take a fresh bucket pin) looks like a false positive.** Each attempt's own commit is pinned to the record it read (`crates/server/src/lib.rs:874-875`), and a new incarnation's bytes never match an old pin, so a paused attempt cannot land in the re-created bucket. Only a *new* attempt, which re-reads the bucket, the dirent and the inode, can remove the new object. That removal happens inside the request's own time window, after the new PUT, which is a legal ordering: S3's DeleteObject carries no bucket-identity precondition, and a client that races DELETE against delete-bucket, re-create and PUT cannot expect any order. Pinning the first incarnation across retries would turn a legal 204 into a 404. Recommend: reject, with this reason recorded.

## 7. Proven / not proven
- Proven by which oracle: gates overall = fail (stub oracles).
- Unproven / needs manual run: anything flagged in §6.

## 8. Ready-to-ship attachments
- patch.diff
- tracker-comment.md     (ALWAYS, every tracker item)
- build-notes.md         (builder rationale — for the human, not the reviewer)

## 9. Check sign-off                     ← human completes Check here
- Disposition confirmed / overridden:
- Outcome: merged-wider
- Iteration delta (if iterating):
- By / date: Eduard Ralph / 2026-12-13

## 10. Act candidates (hints for the next Act review)
- Plan advisory: 3 finding(s); brief revised: yes (plan-advisory-*.md)
- (empty is the common case)
- Follow-up (issue_1224): DeleteBucket cleanup treats a store Conflict as settled (container_delete.rs void/release/final step) — re-read fence/creation after Conflict and retry within the bounded rounds (R1).
- Follow-up (issue_1224): add a Gated fault that answers Conflict without applying, with a late take in flight; assert no fence stands afterwards.
- Follow-up (issue_1224): add a test that DeleteObject keeps its first attempt's bucket pin across retries (needs a hold on a get in the Gated wrapper).
