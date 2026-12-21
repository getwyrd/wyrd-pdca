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
- C4 per-fix red->green: this patch's test red pre-fix, green post-fix: pass — run-verify.sh: PASS — red without the fix, green with it (23 test(s) ran red).
- C4 diff coverage: changed lines executed by the patch's tests: pass — diff coverage 94.2% — 311 of 330 instrumentable changed lines executed (floor 80%); 330 of 923 changed lines were instru
- C5 surviving mutants on the bundle diff (cargo mutants --in-diff): pending — deferred to the settled round (rounds = "settled")

## 4. Conformance (Check — stack)
- T1 Structure: none — (no gate configured)
- T2 Shape: none — (no gate configured)
- T3 Runtime: none — (no gate configured)
- T4 batched multi-pass rubric review (3x codex, union, triaged): fail — review-branch: 3 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_1224/review-
- T4 contribution artifacts complete (user-impact opener + tracker id in both): deferred — pr-description.md not drafted yet — the substantive T4 audit of the contribution artifacts runs at publish
- T4 tikv feature compiles (crate + server selection arms): pass —     Finished `dev` profile [unoptimized + debuginfo] target(s) in 14.42s
- T5 Judgment: none — reviewer + human sign-off
- T5 judgment: → see §5.

## 5. Advisory review (artifact-only, decorrelated)
Reviewer ran without build-notes.md. Summary:

Review #1224: add S3 DeleteBucket with a shared deletion fence and creation identity; one confirmed cleanup defect requires implementation follow-up.

| Item | Verdict | Basis |
|------|---------|-------|
| C1 Spec | PASS | The empty-bucket, concurrent-writer, takeover and recreation requirements are falsifiable and consistent with the accepted record/seam constraints; brief.md:35, brief.md:96, docs/design/adr/0046-bucket-model-real-namespace.md:73. |
| C2 Reproduction (red pre-fix) | PASS | Reverting production while retaining the new test yields 23 failures, including empty DELETE answering 400 InvalidRequest instead of 204; review-red.log:39, review-red.log:208. |
| C3 Change | PASS | The change stays within the approved bucket lifecycle scope, preserves the record shape and updates the living architecture and validator classification; crates/core/src/metadata.rs:148, crates/validate/src/matrix.rs:327, docs/design/architecture/06-runtime-view.md:102. |
| C4 Verification (red→green) | PASS | Restoring the patch gives 23/23 passing regressions; 138 affected validator tests and the local checks below also pass, establishing the tested cases rather than the missing late-commit case R1; review-green-restored.log:34, review-validator.log:195. |
| C5 Causal adequacy | NEEDS-HUMAN [impl] | Resolve R1 before considering failure cleanup adequate — an acquisition still in flight can install its fence after cleanup returns and strand a writable bucket; crates/server/src/container_delete.rs:130, crates/server/src/container_delete.rs:210, review-late-commit.log:3. |
| T1 Structure | PASS | The protocol remains behind the container seam and all publishing commits share the bucket precondition, preserving dependency direction and ownership boundaries; crates/gateway-core/src/lib.rs:574, crates/core/src/metadata.rs:173, crates/core/src/write.rs:398. |
| T2 Shape | PASS | Exact stored bytes govern identity and fence ownership, new prefixes remain disjoint, and the bounded signed-body reader precedes mutation; crates/core/src/metadata.rs:181, crates/core/tests/multipart_keys.rs:594, crates/gateway-s3/src/bucket.rs:448. |
| T3 Runtime | FAIL | R1 causes an availability failure after a recoverable store timeout: a subsequent PUT gets 404 while the bucket record still exists, until a later DELETE takes over; crates/server/src/container_delete.rs:210, review-late-commit.log:4. |
| T4 Contribution | FAIL | The frozen review gate has one distinct unresolved defect reported three times, independently reproduced as R1; contribution-artifact audit is N/A until publish, and TiKV compilation passed; gate-logs/T4-batch-review.log:13, gate-logs/T4-contribution.log:10, gate-logs/host-tikv.log:213. |
| T5 Judgment | NEEDS-HUMAN [impl] | Extend criterion E's fault coverage to delayed acquisition — its current injector always sets may_still_commit=false, so the passing cleanup test cannot establish the distributed-store contract; crates/server/tests/s3_bucket_delete.rs:227, crates/server/tests/s3_bucket_delete.rs:380, crates/traits/src/lib.rs:240. |
| Validation — fitness-to-purpose | NEEDS-HUMAN | Decide whether five-minute expiry-based takeover and its client-visible OperationAborted behavior meet deployment needs after R1 is addressed; this is the brief's explicit interpretation of crash-orphan ownership, not actual crash detection; brief.md:297, crates/server/src/container_delete.rs:69. |

Source citations beginning `crates/`, `docs/` or `AGENTS.md` are relative to `$PDCA_TARGET` (`./target`). Other citations identify this review bundle's inputs or captured evidence. The target is the supplied self-contained snapshot of base `ee3a0114b11cca13b36c9a99eff0b6b85645e466`, with the patch applied; no stale-target caveat was needed.

**R1 — a late acquisition survives successful error handling and blocks subsequent writes (high impact).** The acquisition error path sends one conditional release and then returns (`crates/server/src/container_delete.rs:130`). If acquisition is still in flight, that release sees no matching fence and returns `Conflict`; `release_then` accepts that outcome without invalidating the pending acquisition (`crates/server/src/container_delete.rs:210`). The original batch can subsequently satisfy its absent-fence precondition and commit. The store contract expressly permits this ordering for `CommitUnknownResult { may_still_commit: true }`, including TiKV and FoundationDB timeout cases (`crates/traits/src/lib.rs:240`).

The independently compiled scratch test exercised the unchanged production gateway and real redb preconditions through a wrapper holding the acquisition batch. DELETE answered `500 InternalError`, the cleanup left no fence at that instant, and applying the held acquisition afterward returned `Committed`. A signed PUT then answered `404 NoSuchBucket`; the final no-fence assertion failed (`review-late-commit.log:3`, `review-late-commit.log:7`). There was no process crash or failed cleanup transaction. The #1235 deferral covers crash-orphan maintenance; this trace exposes the active request's recoverable-error path.

The required follow-up is to invalidate or otherwise settle the still-in-flight acquisition before treating cleanup as complete, and retain a regression that releases that batch after the error-handling path. A single absent read or conflicting release cannot prove settlement. The current fault injector applies immediately or never applies and always reports `may_still_commit: false`, excluding this ordering (`crates/server/tests/s3_bucket_delete.rs:180`, `crates/server/tests/s3_bucket_delete.rs:232`, `crates/server/tests/s3_bucket_delete.rs:380`). This is one defect with an associated test gap; the three frozen review entries are duplicates, not three separate defects.

Re-run the retained counterexample from this directory:

```sh
TMPDIR="$PWD" ./pdca-reviewer-1224-late-commit.bin review_late_acquisition_must_not_strand_the_fence --exact --nocapture
```

Its source is `pdca-reviewer-1224-late-commit.rs`; only the scratch copy's fault model and added test differ from the submitted test. It was compiled with the target's pinned Rust 1.96.0 against the freshly built patched libraries. No production fix was made.

**Verification supports the submitted cases and exposes R1.** Independent checks completed:

- `cargo test --offline -p wyrd-server --test s3_bucket_delete`: 23 failures with production stashed and the added test retained, then 23 passes after `git stash pop` (`review-red.log:208`, `review-green-restored.log:34`). The snapshot was restored; `git apply --reverse --check ../patch.diff` succeeds and no review stash remains.
- `cargo test --offline -p wyrd-validate --test capability_matrix --test s3_client_smoke_verbs --test smoke_loopback`: 30 + 58 + 50 passes (`review-validator.log:75`, `review-validator.log:139`, `review-validator.log:195`).
- Formatting, typos and documentation lint passed; server all-target clippy passed, the statics scanner reported no prohibited shared mutable state, and conformance passed 5 valid plus 6 invalid vectors (`review-docs.log:1`, `review-clippy.log:223`, `review-statics.log:3`, `review-conformance.log:1`; formatting/typos logs contain no diagnostics).
- The extra delayed-acquisition test compiled and failed on the asserted retained-fence property (`review-late-commit.log:18`).

The instance-scoped gate wrappers were adjudicated from their frozen logs. Full workspace CI reports all checks passed, including docs rendering, deny checks and DST (`gate-logs/C4-ci.log:5880`). Coverage reports 311/330 instrumentable changed lines executed, 94.2%; 593 other changed lines are unscored, so this is not coverage of every changed line (`gate-logs/C4-diff-cov.log:1541`, `gate-logs/C4-diff-cov.log:1576`). TiKV/server feature compilation completed (`gate-logs/host-tikv.log:114`, `gate-logs/host-tikv.log:213`). These broader runs were read, not claimed as independent local reruns. No missing-tool or shim evidence appears in their logs. C5 mutation testing is pending for the settled round, with no result claimed here (`check-gates.json:69`). **T4-contribution: N/A** — the publication artifacts are absent by design and the substantive audit must run at publish (`gate-logs/T4-contribution.log:10`).

**Prior art and standing conventions were checked.** The brief records path-based triage (`brief.md:289`). Independent GitHub REST queries checked main history for `crates/server/src/container_delete.rs`, `crates/gateway-s3/src/dispatch.rs` and `crates/validate/src/matrix.rs`, plus closed PRs by those paths and the DeleteBucket/fence terms (`review-prior-art.json:1`). The new module has no merged history or closed PR hit. The relevant closed DeleteBucket hits are [ADR #593](https://github.com/getwyrd/wyrd/pull/593) and [validator probes #1042](https://github.com/getwyrd/wyrd/pull/1042), both merged; the open DeleteBucket hit is prerequisite [#1233](https://github.com/getwyrd/wyrd/pull/1233). The path-history and closed-work results reveal no earlier rejected DeleteBucket implementation to revisit.

The fence stamp and expiry use the same wall-clock source; accepted ADR-0046 is unchanged. The new guards enforce transactional namespace state and do not conceal an eager optional-capability side effect, so the C5 symptom-guard trigger does not apply. Tracked deferrals #1226, #1234, #1235, #1191 and #513 remain settled under the standing protocol (`AGENTS.md:215`, `brief.md:257`, `crates/gateway-s3/src/bucket.rs:445`). The brief declares no external dependencies; the failing delayed-commit test now exercises the relevant store ordering directly. No additional human-only integration rubric was supplied in the target.

<!-- pdca:leaf-complete -->

### Advisory — adversary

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

### Advisory — code-review

- NEEDS-HUMAN [impl] — `crates/server/src/container_delete.rs:130`, `crates/server/src/container_delete.rs:210`: **Late fence acquisition can escape cleanup.** An acquisition returning `CommitUnknownResult { may_still_commit: true }` may still land after the error (`crates/traits/src/lib.rs:240`). If the sole cleanup release runs first, its exact-fence precondition conflicts; `release_then` ignores that outcome and returns. The acquisition can subsequently install a fence with no remaining owner to release it, refusing bucket writes until another DELETE takes over after the expiry window. Handle the outstanding acquisition without treating this cleanup conflict as settled. Add coverage for late application: the new fault helper always sets `may_still_commit: false` (`crates/server/tests/s3_bucket_delete.rs:232`). This confirms the defect repeated in the frozen T4 review, consolidated here into one finding.

No additional correctness or reuse/simplification findings. Reviewed against the target source and frozen gate evidence; tests were not rerun.

<!-- pdca:leaf-complete -->

### Advisory — security-review

Assets: metadata/namespace, bucket creation identities and deletion fences, the commit point, and object publication/retirement; boundaries: Internet → gateway (L1) → zonal metadata, with custodian retirement interaction (§14.1–§14.2).

- NEEDS-HUMAN [impl] — **An uncertain fence acquisition can leave a surviving bucket unavailable without a crash.** `crates/server/src/container_delete.rs:130` sends acquisition errors to the single release at `crates/server/src/container_delete.rs:210`, which ignores `Conflict`. The store explicitly permits `CommitUnknownResult { may_still_commit: true }` to land later (`crates/traits/src/lib.rs:240`): the release can conflict before acquisition lands, after which the abandoned fence refuses bucket writes until a later DELETE takes it over. This extends a transient backend failure into persistent write denial (§14.4 Gateway denial of service; §14.6 failure-injection coverage; ADR-0046 decision 5). Settle or invalidate the in-flight acquisition before treating cleanup as finished. Add a regression asserting that delayed acquisition cannot leave a fence after cleanup; the current fault helper fixes `may_still_commit` to `false` (`crates/server/tests/s3_bucket_delete.rs:232`). This is the availability consequence of the same defect recorded in the frozen T4 review log, not the deferred crash-recovery work in #1235.

- **Threat-model update:** `crates/core/src/metadata.rs:173` and `crates/server/src/container_delete.rs:117` introduce commit-time bucket fencing, creation-identity protection and exclusive takeover, but `docs/design/architecture/14-threat-model.md:102` and `docs/design/architecture/14-threat-model.md:148` still describe only the general atomicity mitigation and its existing test mapping (§14.5 Torn write / half-commit observable; §14.6–§14.7). Document the bucket-delete/write and recreation races, ADR-0046's mitigation, and the new `s3_bucket_delete` coverage. Record the existing #1226, #1234 and #1235 deferrals without reopening them.

No other diff-scoped weakening found. Reviewed source and frozen gate evidence only; no build or tests run. The frozen verification log reports all 23 new tests green on the patch and red without it; those tests do not cover the late-commit case above. Advisory only; no acceptance decision.
<!-- pdca:leaf-complete -->

### Finding triage — shadow mode, does not route (docs/finding-triage.md)

Triage unavailable this round: ModuleNotFoundError: No module named 'anthropic'

## 6. NEEDS-HUMAN — items the human must clear before sign-off
- [ ] C5 Causal adequacy — Resolve R1 before considering failure cleanup adequate — an acquisition still in flight can install its fence after cleanup returns and strand a writable bucket; crates/server/src/container_delete.rs:130, crates/server/src/container_delete.rs:210, review-late-commit.log:3.
- [ ] T5 Judgment — Extend criterion E's fault coverage to delayed acquisition — its current injector always sets may_still_commit=false, so the passing cleanup test cannot establish the distributed-store contract; crates/server/tests/s3_bucket_delete.rs:227, crates/server/tests/s3_bucket_delete.rs:380, crates/traits/src/lib.rs:240.
- [ ] Validation — fitness-to-purpose — Decide whether five-minute expiry-based takeover and its client-visible OperationAborted behavior meet deployment needs after R1 is addressed; this is the brief's explicit interpretation of crash-orphan ownership, not actual crash detection; brief.md:297, crates/server/src/container_delete.rs:69.
- [ ] **A fence commit that lands late leaves a bucket that exists but refuses every write, and the code says this cannot happen.** Location: `crates/server/src/container_delete.rs:129-130`, with `release_then` at `:204-221`. The fence take can return `Err(CommitUnknownResult { may_still_commit: true })`. The trait says this flag means "a re-read that observes nothing does not prove it will never land" (`crates/traits/src/lib.rs:240-247`). TiKV sets it on every unknown result, and FoundationDB sets it on error 1031. In that case `release_then` sends one release. The release requires the fence's exact bytes, finds no fence yet, and gets `Ok(Conflict)`. That result is not logged, because the function only logs on `Err` (`:210`). The take then lands. **Reproduced:** I added a fault to the scratch copy of the test wrapper that returns this error without applying the batch and applies it once the DELETE has answered. Results: DELETE answered `500`. Then `HEAD /photos` answered `200`, `PUT /photos/k` answered `404 NoSuchBucket`, a second `DELETE /photos` answered `409 OperationAborted`, and the fence stayed in place. Writes stay refused until someone sends another DELETE after the 5-minute window. Nothing logs it. Three docs claim the opposite:
- [ ] `crates/server/src/container_delete.rs:130`, `crates/server/src/container_delete.rs:210`: **Late fence acquisition can escape cleanup.** An acquisition returning `CommitUnknownResult { may_still_commit: true }` may still land after the error (`crates/traits/src/lib.rs:240`). If the sole cleanup release runs first, its exact-fence precondition conflicts; `release_then` ignores that outcome and returns. The acquisition can subsequently install a fence with no remaining owner to release it, refusing bucket writes until another DELETE takes over after the expiry window. Handle the outstanding acquisition without treating this cleanup conflict as settled. Add coverage for late application: the new fault helper always sets `may_still_commit: false` (`crates/server/tests/s3_bucket_delete.rs:232`). This confirms the defect repeated in the frozen T4 review, consolidated here into one finding.
- [ ] **An uncertain fence acquisition can leave a surviving bucket unavailable without a crash.** `crates/server/src/container_delete.rs:130` sends acquisition errors to the single release at `crates/server/src/container_delete.rs:210`, which ignores `Conflict`. The store explicitly permits `CommitUnknownResult { may_still_commit: true }` to land later (`crates/traits/src/lib.rs:240`): the release can conflict before acquisition lands, after which the abandoned fence refuses bucket writes until a later DELETE takes it over. This extends a transient backend failure into persistent write denial (§14.4 Gateway denial of service; §14.6 failure-injection coverage; ADR-0046 decision 5). Settle or invalidate the in-flight acquisition before treating cleanup as finished. Add a regression asserting that delayed acquisition cannot leave a fence after cleanup; the current fault helper fixes `may_still_commit` to `false` (`crates/server/tests/s3_bucket_delete.rs:232`). This is the availability consequence of the same defect recorded in the frozen T4 review log, not the deferred crash-recovery work in #1235.
- [ ] C5 surviving mutants on the bundle diff (cargo mutants --in-diff) NEVER RAN — deferred to the settled round, which did not run on this patch; `pdca run <id>` runs it
- [ ] T4 batched multi-pass rubric review (3x codex, union, triaged) FAILED (gating) — review-branch: 3 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_1224/review-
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
- Proven by which oracle: gates overall = fail (stub oracles).
- Unproven / needs manual run: anything flagged in §6.

## 8. Ready-to-ship attachments
- patch.diff
- tracker-comment.md     (ALWAYS, every tracker item)
- build-notes.md         (builder rationale — for the human, not the reviewer)

## 9. Check sign-off                     ← human completes Check here
- Disposition confirmed / overridden:
- Outcome: iterated-to-Do
- Iteration delta (if iterating): Auto-iterate (round 3): rebuilding for the implementation-level findings — C5 Causal adequacy — Resolve R1 before considering failure cleanup adequate — an acquisition still in flight can install its fence after cleanup returns and strand a writable bucket; crates/server/src/container_delete.rs:130, crates/server/src/container_delete.rs:210, review-late-commit.log:3.; T5 Judgment — Extend criterion E's fault coverage to delayed acquisition — its current injector always sets may_still_commit=false, so the passing cleanup test cannot establish the distributed-store contract; crates/server/tests/s3_bucket_delete.rs:227, crates/server/tests/s3_bucket_delete.rs:380, crates/traits/src/lib.rs:240.; **A fence commit that lands late leaves a bucket that exists but refuses every write, and the code says this cannot happen.** Location: `crates/server/src/container_delete.rs:129-130`, with `release_then` at `:204-221`. The fence take can return `Err(CommitUnknownResult { may_still_commit: true })`. The trait says this flag means "a re-read that observes nothing does not prove it will never land" (`crates/traits/src/lib.rs:240-247`). TiKV sets it on every unknown result, and FoundationDB sets it on error 1031. In that case `release_then` sends one release. The release requires the fence's exact bytes, finds no fence yet, and gets `Ok(Conflict)`. That result is not logged, because the function only logs on `Err` (`:210`). The take then lands. **Reproduced:** I added a fault to the scratch copy of the test wrapper that returns this error without applying the batch and applies it once the DELETE has answered. Results: DELETE answered `500`. Then `HEAD /photos` answered `200`, `PUT /photos/k` answered `404 NoSuchBucket`, a second `DELETE /photos` answered `409 OperationAborted`, and the fence stayed in place. Writes stay refused until someone sends another DELETE after the 5-minute window. Nothing logs it. Three docs claim the opposite:; `crates/server/src/container_delete.rs:130`, `crates/server/src/container_delete.rs:210`: **Late fence acquisition can escape cleanup.** An acquisition returning `CommitUnknownResult { may_still_commit: true }` may still land after the error (`crates/traits/src/lib.rs:240`). If the sole cleanup release runs first, its exact-fence precondition conflicts; `release_then` ignores that outcome and returns. The acquisition can subsequently install a fence with no remaining owner to release it, refusing bucket writes until another DELETE takes over after the expiry window. Handle the outstanding acquisition without treating this cleanup conflict as settled. Add coverage for late application: the new fault helper always sets `may_still_commit: false` (`crates/server/tests/s3_bucket_delete.rs:232`). This confirms the defect repeated in the frozen T4 review, consolidated here into one finding.; **An uncertain fence acquisition can leave a surviving bucket unavailable without a crash.** `crates/server/src/container_delete.rs:130` sends acquisition errors to the single release at `crates/server/src/container_delete.rs:210`, which ignores `Conflict`. The store explicitly permits `CommitUnknownResult { may_still_commit: true }` to land later (`crates/traits/src/lib.rs:240`): the release can conflict before acquisition lands, after which the abandoned fence refuses bucket writes until a later DELETE takes it over. This extends a transient backend failure into persistent write denial (§14.4 Gateway denial of service; §14.6 failure-injection coverage; ADR-0046 decision 5). Settle or invalidate the in-flight acquisition before treating cleanup as finished. Add a regression asserting that delayed acquisition cannot leave a fence after cleanup; the current fault helper fixes `may_still_commit` to `false` (`crates/server/tests/s3_bucket_delete.rs:232`). This is the availability consequence of the same defect recorded in the frozen T4 review log, not the deferred crash-recovery work in #1235.; T4 batched multi-pass rubric review (3x codex, union, triaged) FAILED (gating) — review-branch: 3 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_1224/review-. Deferred, not addressed here: 3 finding(s) that need human judgment, held in deferred-findings.json for the human at handover — not build work
- By / date: auto-iterate / 2026-12-13

## 10. Act candidates (hints for the next Act review)
- Plan advisory: 3 finding(s); brief revised: yes (plan-advisory-*.md)
- (empty is the common case)
