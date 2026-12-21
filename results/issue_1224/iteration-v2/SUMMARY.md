# Result — issue 1224 / s3-delete-bucket-fence

## 1. Spec (from brief.md)              ← Check verifies against THIS
- Defect: `DELETE /b` answers `400 InvalidRequest` (`crates/gateway-s3/src/dispatch.rs:150-159`),
  so `aws s3 rb` fails, and no deletion fence exists: multipart Create records the gap with a
  `// deferred: #511` marker (`crates/core/src/multipart/create.rs:700-706`), and Complete's flip
  pins the bucket record by hand (`crates/core/src/multipart/complete.rs:1924-1926`) with nothing
  that would stop it in a bucket being deleted. A delete built as scan-then-commit would strand an
  object written between the emptiness scan and the marker delete (ADR-0046 decision 5).
- Success criterion: the NEW file `crates/server/tests/s3_bucket_delete.rs` passes, served
  in-process as #1221's test is. Bucket names are ones S3 allows (`photos`; `no-bucket` never
  exists). Exact status and exact S3 code on every answer with a body; a HEAD answer by status
  and an empty body:
  - **(A) Empty bucket.** `DELETE /photos` on an empty bucket → `204`; afterwards
    `HEAD /photos` → `404`, empty body, `PUT /photos/k` → `404 NoSuchBucket`, and the store holds
    neither the record nor any fence key. The bucket can then be created again.
  - **(B) Not empty.** With one object in `photos`: `DELETE /photos` → `409 BucketNotEmpty`; the
    record is unchanged, no fence remains, and `PUT /photos/k2` then succeeds. The same with an
    `Open` multipart session in `photos` and no object: `409 BucketNotEmpty`.
  - **(C) Absent.** `DELETE /no-bucket` → `404 NoSuchBucket`.
  - **(D) No write slips into a bucket being deleted — both orders.**
    - **(D1) Delete first.** With the delete paused after it holds the fence and before it removes
      the record (a store wrapper hook, as in #1223's test): an object PUT, a DeleteObject, a
      multipart Create and a multipart Complete of a session opened before the delete, all in
      `photos`, each answer `404 NoSuchBucket` and commit nothing. Resumed, the delete answers
      what (A) or (B) says for what `photos` held when it checked emptiness — `204` when empty,
      `409 BucketNotEmpty` (fence released) when it held the session or an object — and after a
      `409` the same writes succeed.
    - **(D2) Writer first.** Each of the same four writers is paused **after its reads and before
      its own publishing or removing commit** (the wrapper hook holds that commit); the delete
      then acquires the fence and is held there; the writer is resumed. Its commit must not land:
      the PUT and DeleteObject answer `404 NoSuchBucket` with the store unchanged, multipart
      Create answers `404 NoSuchBucket` with no session written, and a Complete held just before
      its flip loses the flip and is classified by the lost-flip re-read
      (`crates/core/src/multipart/complete.rs:1752-1760`) as a fenced bucket — `404 NoSuchBucket`,
      the session not `Completed`, no object published. A writer that only *reads* the fence
      before committing passes (D1) and fails (D2); that is what (D2) is for. The multipart legs serve the gateway with
    `WYRD_S3_MULTIPART_REAPER_DEPLOYED=true` (`crates/gateway-s3/src/lib.rs:148`), every start in
    the file under one file-local lock held across `set_var` and the start, as the existing
    `crates/server/tests/s3_multipart_*.rs` files do.
  - **(E) Exclusive and recoverable.** Two concurrent `DELETE /b`: at most one removes the bucket,
    the other gets a defined S3 answer (`409 OperationAborted` or `404 NoSuchBucket`) and never
    removes a fence it does not hold. A fence left by a delete that stopped part-way (the test
    plants the fence bytes, or stops a delete after acquiring) is taken over by a later `DELETE /b`,
    which completes; the stale attempt's later steps then fail their precondition.
  - **(F) A deleted bucket's retiring uploads still finish, and the name can be reused.** In
    `photos`, open an upload and abort it (the session is `Aborting`, holding staged bytes and an
    admission slot until the reaper's terminal delete, `crates/core/src/multipart/abort.rs:8-17`),
    with no object: `DELETE /photos` → `204` (only `Open` and `Completing` sessions block it).
    Then run the multipart reaper in process (as leg L of
    `crates/server/tests/multipart_reaper_tombstone.rs` does): the session's record is deleted and
    `mpuctl`'s count drops by exactly one, with no bucket record present. Re-create `photos`: its
    `GET /photos?uploads` lists nothing and the old upload id answers `404 NoSuchUpload`. The same
    for a `Completed` session whose object was then deleted, once its tombstone window has passed
    (`crates/custodian/src/reaper.rs:77-80`).
- Repo + branch target: getwyrd/wyrd @ main
- Scope: DeleteBucket over the container seam (a delete method beside #1221's, in container
  vocabulary) and its composition-root implementation, settling ADR-0046's first [OPEN] item:
  decision 5's token-fenced two-phase delete under a separate fence key, or an equivalent that
  keeps the marker immutable and the write-fence interaction. Every write that pins the bucket
  record — object PUT and DeleteObject (#1223's precondition site), multipart Create
  (`require_bucket`, which #1223 moved out of `crates/core/src/multipart/create.rs:700-706`; remove its `// deferred: #511` marker) and
  multipart Complete's flip (`crates/core/src/multipart/complete.rs:1924-1926`, routed through
  the same helper by #1223; the lost-flip re-read near `:1752-1760` must read a fenced bucket as
  lost) — also requires the fence absent. A bucket is empty only with no object and no **live**
  (`Open` or `Completing`) multipart session naming it. **Terminal sessions are not live:** an
  `Aborting` session (staged bytes and an admission slot held until the reaper's terminal delete)
  and a `Completed` one (kept for its tombstone window) do not block the delete and may outlive
  the bucket record; (F) pins that their existing retirement and slot release still finish
  without it. The reaper does not read the bucket record today, so (F) should need no custodian
  change; if it does, the change is in scope only as far as (F) needs, and no new custodian
  algorithm. The S3 route: `DELETE /{bucket}` → DeleteBucket. **Where the mechanism is written
  down:** ADR-0046 is `status: Accepted` and frozen (`AGENTS.md:61-65`, the `docs-immutability`
  workflow), so do **not** edit it. Describe the chosen fence and delete protocol in the living
  architecture docs — `docs/design/architecture/06-runtime-view.md`, beside the bucket verbs
  #1221 adds there — naming ADR-0046 decision 5 and this issue. If the mechanism departs from
  decision 5 rather than filling in its sketch, say so in `build-notes.md` for the human (a
  superseding ADR is theirs to call; not part of this slice). **Capability matrix and validator
  tests, as #1221 does them:** move the `DeleteBucket` row (`crates/validate/src/matrix.rs:332`)
  to `Row::not_checked(Op::DeleteBucket, 735, …)` — `supported, not checked (#735)`, never
  `Row::required`; update the exact-row assertions (`crates/validate/tests/capability_matrix.rs:282-333`)
  and the `DeleteBucket` case of the probe-answer table in
  `crates/validate/tests/s3_client_smoke_verbs.rs` (`:1178-1186`, and the row listings near
  `:1216-1220`, `:5244`) to the gateway's new answer; **retire**
  `crates/validate/tests/smoke_loopback.rs`'s
  `d_delete_bucket_answered_2xx_is_unexpected_support_on_a_forbidden_name` (`:3772-3775`) and the
  `bucket_probe_answered_2xx` helper (`:3724-3765`) if nothing else uses it — smoke no longer sends
  the probe for a row that is not `Unsupported` (`crates/validate/src/smoke.rs:969-976`), and
  `unexpected-support` is a verdict only an unsupported row can get
  (`crates/validate/src/matrix.rs:914-921`, `:945-950`). Retire, never weaken; list each retired
  test in `build-notes.md`. No new smoke check (that is #735's). **Deferred (marker required):**
  seeded Tier-0 DST of the deletion fence (`AGENTS.md:203-205`, *Test fidelity*; the server
  composition root is not a `crates/dst` dependency). Owner: #1226. Put `// deferred: #1226 — seeded Tier-0 DST of the bucket deletion
  fence` at the fence's composition and at DeleteBucket's implementation. / out of scope: CreateBucket/HeadBucket/ListBuckets/
  GetBucketLocation (#1221–#1222); deleting a non-empty bucket's contents (S3 does not); a new
  custodian algorithm for terminal sessions in a deleted bucket (the existing retirement covers
  them; (F) proves it); editing ADR-0046.

## 2. Disposition claimed               ← sign-off confirms or overrides
- Outcome: likely-fix
- Confidence: medium
- Recommendation: (set by Do)

## 3. Correctness (Check — chain)
- C1 Spec: none — brief.md
- C2 Reproduction (red pre-fix): none — (no gate configured)
- C3 Change: none — patch.diff
- C4 Wyrd gate: cargo xtask ci (fmt/clippy/build/test/deny/conformance): pass — xtask ci: all checks passed
- C4 per-fix red->green: this patch's test red pre-fix, green post-fix: pass — run-verify.sh: PASS — red without the fix, green with it (25 test(s) ran red).
- C4 diff coverage: changed lines executed by the patch's tests: pass — diff coverage 91.6% — 239 of 261 instrumentable changed lines executed (floor 80%); 261 of 819 changed lines were instru
- C5 surviving mutants on the bundle diff (cargo mutants --in-diff): pending — deferred to the settled round (rounds = "settled")

## 4. Conformance (Check — stack)
- T1 Structure: none — (no gate configured)
- T2 Shape: none — (no gate configured)
- T3 Runtime: none — (no gate configured)
- T4 batched multi-pass rubric review (3x codex, union, triaged): fail — review-branch: 2 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_1224/review-
- T4 contribution artifacts complete (user-impact opener + tracker id in both): deferred — pr-description.md not drafted yet — the substantive T4 audit of the contribution artifacts runs at publish
- T4 tikv feature compiles (crate + server selection arms): pass —     Finished `dev` profile [unoptimized + debuginfo] target(s) in 14.56s
- T5 Judgment: none — reviewer + human sign-off
- T5 judgment: → see §5.

## 5. Advisory review (artifact-only, decorrelated)
Reviewer ran without build-notes.md. Summary:

DeleteBucket with a fence honored by every bucket writer (#1224) needs another implementation pass: the regression suite reproduces red→green, but two uncovered writer paths still violate bucket isolation.

| Item | Verdict | Basis |
|------|---------|-------|
| C1 Spec | PASS | Empty/nonempty deletion, both race orders, exclusive recovery and upload retirement have observable acceptance criteria; brief.md:19 and brief.md:74. |
| C2 Reproduction (red pre-fix) | PASS | With production changes stashed and the added test retained, all 25 tests compiled and failed by assertion, including the original 400 InvalidRequest response; reviewer-red.log:40 and reviewer-red.log:220. |
| C3 Change | PASS | The container seam, commit preconditions, incarnation identity and living-doc updates address the authorized deletion lifecycle and carry-forward work; crates/gateway-core/src/lib.rs:544, crates/core/src/metadata.rs:216 and docs/design/architecture/06-runtime-view.md:104. |
| C4 Verification (red→green) | PASS | Restoring the patch gives 25/25 passing tests; 138 affected validator tests and seven metadata tests also pass independently; reviewer-restored-green.log:36, reviewer-validator.log:195 and reviewer-metadata.log:103. |
| C5 Causal adequacy | NEEDS-HUMAN [impl] | Close the unfenced buffered/CLI publication paths and preserve DeleteObject's original bucket identity across retries—otherwise deletion can strand objects or a stale delete can remove a replacement bucket's object; crates/server/src/lib.rs:310, crates/core/src/write.rs:390 and crates/server/src/lib.rs:874. |
| T1 Structure | PASS | Protocol-neutral container vocabulary and the shared metadata precondition preserve dependency direction; crates/gateway-core/src/lib.rs:494, crates/server/src/container_delete.rs:82 and crates/core/src/metadata.rs:216. |
| T2 Shape | PASS | Legacy records omit the absent incarnation and present values decode strictly, with byte-round-trip coverage; crates/core/src/metadata.rs:111 and crates/core/src/metadata/tests.rs:118; pinned-toolchain formatting passes. |
| T3 Runtime | PASS | The delete adds no clock lifecycle or retry loop, and emptiness reads use a one-entry page plus the store's capped session scan; crates/server/src/container_delete.rs:159 and crates/server/src/multipart.rs:806; the body deadline remains explicitly deferred to #1191 at crates/gateway-s3/src/bucket.rs:503. |
| T4 Contribution | NEEDS-HUMAN | Confirm prior art by affected path across merged and closed/rejected work—the supplied history has only a synthetic base, no remote, and no parent brief, so that check cannot be established; reviewer-prior-art.log:1 and brief.md:147. |
| T5 Judgment | NEEDS-HUMAN [impl] | Extend regression coverage to buffered/CLI publication and DeleteObject across bucket recreation—the green tests omit both counter-cases, and explicitly dismiss the latter incorrectly; crates/server/tests/s3_bucket_delete.rs:2569 and crates/server/tests/s3_bucket_delete.rs:1851. |
| Validation — fitness-to-purpose | NEEDS-HUMAN | Decide whether the repaired deletion semantics and persisted incarnation format meet Alpha requirements, including ADR-0046's name/time-only record description; automated races establish behavior, not product/design acceptance; docs/design/adr/0046-bucket-model-real-namespace.md:73 and crates/core/src/metadata.rs:107. |

Two implementation concerns remain, both independently grounded in the supplied target and consistent with the frozen batch-review findings:

- **Bucket publication still has unfenced entry points.** Buffered `Gateway::put_object` calls `commit_written` with `None` at crates/server/src/lib.rs:310. That path writes the same root/key namespace as fenced S3 writes. The cluster CLI reaches `write_new_object` at crates/server/src/cli/store.rs:397, whose publication likewise passes no bucket pin at crates/core/src/write.rs:390. DeleteBucket's removal at crates/server/src/container_delete.rs:130 protects only its record and fence; it therefore cannot exclude publications through these entry points after its emptiness read. Ensure every writer into a bucket namespace carries its pin and fence precondition, or enforce namespace separation. Calling these writes container-free does not isolate their keys. This is a new deletion-lifecycle interaction, not a request to change unrelated CLI clock behavior.
- **A DeleteObject retry can target a different bucket incarnation.** The retry loop reacquires `container_pin` at crates/server/src/lib.rs:874 instead of retaining the request's original pin. After an intervening removal and recreation, a conflicting attempt can resolve a replacement object and retry with the replacement bucket's identity. The incarnation field cannot protect a request that discards its original identity. Keep the original pin across retries and classify an identity change before retrying or returning idempotent success. The test rationale at crates/server/tests/s3_bucket_delete.rs:2569 overlooks a concurrent removal of the old object; the D2 test keeps the original bucket fenced and does not cover recreation. These are source-derived findings; the supplied suite's passing result does not reproduce or disprove them.

The independent checks confirm the implemented cases, with explicit limits:

- **Red→green reproduced in place.** The disposable target's synthetic base is `29a540f`, identifying source base `ee3a0114b11cca13b36c9a99eff0b6b85645e466`. `git stash push --include-untracked` excluded the new regression file; `cargo test -p wyrd-server --test s3_bucket_delete` produced 25 assertion failures. After `git stash pop`, the same command passed all 25. The final reverse-application check succeeds, and the original patch remains applied. Evidence: reviewer-stash.log, reviewer-red.log:220, reviewer-restored-green.log:36.
- **Validator and scanner reruns pass.** `capability_matrix`, `s3_client_smoke_verbs`, and `smoke_loopback` passed 30, 58 and 50 tests respectively; metadata unit tests passed seven. `cargo +1.96.0 fmt --all -- --check`, docs lint, and `git diff --check` passed. `xtask ci-dry-run` actually ran the gitlink, unsafe-root and blackbox guards; its displayed build/test commands were dry runs. `xtask statics` also passed. Local compilation/tests used installed Rust 1.96.1; formatting used the repository's pinned 1.96.0. Evidence: reviewer-validator.log:75, reviewer-validator.log:139, reviewer-validator.log:195, reviewer-metadata.log:103, reviewer-docs.log:1 and reviewer-guards.log:19.
- **Earlier test gaps were repaired.** The suite now stages a nonempty part before abort and checks retirement obligations, orphan handoff and slot return without a bucket record (crates/server/tests/s3_bucket_delete.rs:2402); it tests a `Completing` upload retaining its bucket (crates/server/tests/s3_bucket_delete.rs:1384). Request integrity is checked before invoking deletion (crates/gateway-s3/src/bucket.rs:504). The new fence reads enforce protocol state, not an optional-capability fallback; the C5 symptom-guard trigger does not apply. Explicit deferrals #1226, #1191 and #513 remain settled.

Frozen gate adjudication is separate from the independent reruns:

- **C4-ci: PASS from captured execution**, ending in “all checks passed” after the workspace and DST runs (gate-logs/C4-ci.log:5882). The complete CI job was not independently repeated.
- **C4-verify: PASS**, corroborated by the independent red→green above (gate-logs/C4-verify.log:231).
- **C4-diff-cov: PASS from captured execution**, 239/261 instrumentable changed lines, 91.6%; 558 changed lines were unscored. Coverage was not independently remeasured and does not settle the missing cases (gate-logs/C4-diff-cov.log:1579).
- **host-tikv: PASS for compilation/clippy**, with the selected server and metadata feature builds finishing; this does not establish a live TiKV deployment test (gate-logs/host-tikv.log:213). No external dependency is named by the brief (brief.md:134).
- **T4-batch-review: FAIL**, with two findings and no recorded rejection; both are grounded above rather than inferred solely from its status (gate-logs/T4-batch-review.log:13).
- **T4-contribution: N/A**, because the contribution artifacts are drafted later and their substantive audit reruns at publish; no human clearance is owed for their deliberate absence (gate-logs/T4-contribution.log:10).
- **C5-mutants: N/A for this round**, scheduled for the settled round and currently pending; no mutation result is claimed (check-gates.json:69).

Source citations resolve under `$PDCA_TARGET`; bundle and reviewer-log citations resolve in the review cwd. The target is usable and the patch is restored. The affected-path history investigation returned one synthetic commit and no remote; neither merged-history coverage nor closed/rejected-work coverage can be inferred from that result. No `INTEGRATION.md` is present in the supplied target. This report is advisory and does not gate acceptance.

<!-- pdca:leaf-complete -->

### Advisory — adversary

# Adversarial review — #1224 DeleteBucket behind a deletion fence

## What I re-ran

I copied the patched tree into scratch and ran `cargo test -p wyrd-server --test s3_bucket_delete`: 25/25 pass. The gate's RED run (`gate-logs/C4-verify.log`) fails only because the base answers `DELETE /photos` with `400 InvalidRequest`. That proves the route is new, but it does not prove the fence works. So I ran the brief's negation and 18 more mutants (small deliberate code breaks) against the production code. Each one was applied to the scratch copy, tested, then reverted.

- **The brief's negation (D2 vs D1).** I removed `.require_absent(bucket_fence_key(bucket))` from `require_bucket` (`crates/core/src/metadata.rs:216`) and kept the read-side check. Exactly the four D2 tests failed and every D1 test passed. The tests do tell an in-commit fence from a read-only one.
- **Mutants the tests caught:**
  - Counting only `Open` sessions as live (`crates/server/src/multipart.rs:817`).
  - Skipping the upload check.
  - Removing the takeover of a stale fence.
  - Removing the token from step 3a, and from the release.
  - Making the error-path release a no-op.
  - Swapping `NoSuchContainer` and `Superseded` in `lost()`.
  - Dropping the `/` from the dirent prefix and from the session prefix.
  - Dropping the fence check from `BucketPin::read` (`metadata.rs:238`), from Create's view (`create.rs:414`), from Complete's `validate`, and from the lost-flip re-read (`complete.rs:1787`).
  - Dropping the incarnation (G fails).
  - Dropping the record precondition from step 1.
  - Skipping the body check.
- I attempted to refute the core claim (no write lands between the emptiness check and the record removal, across all four writers and across delete then re-create) and could not. Other writers that touch the bucket's records (UploadPart, Abort, reaper rollback) need a live session or only make sessions terminal, so they can't strand anything. The reaper never publishes.

## Findings

- NEEDS-HUMAN [impl] — **A client that hangs up mid-delete leaves the fence standing, and a non-empty bucket then refuses writes indefinitely.** The cause: `delete_container` awaits `container_delete::delete` directly in the request future (`crates/server/src/lib.rs:964-965`). When a client disconnects, the request future is dropped, and so is everything between step 1's fence commit and step 3. The repo's own rule for multi-commit work is that "a commit once sent is never abandoned": run it on a spawned task the request only awaits (`crates/server/src/multipart.rs:13-24`). This delete does not, and its module doc lists "a dropped request" as an accepted way to leave a fence (`crates/server/src/container_delete.rs:39`). I confirmed it with a scratch probe test. It puts `photos/k`, holds the delete just after its fence lands, aborts the client, then releases the hold. The result: `bucket-deleting:photos` is still there. `PUT /photos/k2` gets `404 NoSuchBucket` and so does `POST /photos/m?uploads`, while `HEAD /photos` gets `200` and `PUT /photos` gets `409 BucketAlreadyOwnedByYou`. The only way out is someone sending `DELETE /photos` to a bucket they never meant to delete. The fix is in-tree practice: spawn the delete as the multipart verbs do. Add a test that aborts a held DELETE and checks that the fence is gone. Crash-stranded fences stay, as brief (E) accepts.
- NEEDS-HUMAN [human] — **The answer a fenced write gets is the brief's choice, but it is a false "bucket is gone" signal.** Every write in a fenced bucket answers `404 NoSuchBucket` (`metadata.rs:238`, `create.rs:414`, `complete.rs:1787`), even when the delete then finds the bucket non-empty and answers `409`. S3 clients treat `NoSuchBucket` as final. Combined with the stranded fence above (and with crashes, which nothing sweeps: `container_delete.rs:57`, "no step reads a clock or ages a fence"), clients see `HEAD` 200, `CreateBucket` 409 and `PUT` 404 for the same bucket. Brief (D1)/(D2) asks for 404, so this is a fitness question, not a builder defect. Should a fenced write answer a retryable `409 OperationAborted` or `503 SlowDown` instead, and should anything clear an old fence on a non-empty bucket?
- NEEDS-HUMAN [impl] — **The fail-closed claim for damaged session records has no test.** `upload_in_progress` returns an error for an undecodable `mpu:` record instead of skipping it (`crates/server/src/multipart.rs:808-813`), and the docs say so. But `C4-diff-cov` lists `:808-813` as never executed. My mutant that turns both `?`s into `continue` (silent skip) leaves all 25 tests green. That is the rubric's *absent or unsupported entries* class: a skipped record could be `photos`' live upload, and the bucket would then be deleted under it. Add a test that plants a torn `mpu:` record and asserts `DELETE /photos` is `500` with the record and no fence left.
- NEEDS-HUMAN [human] — **T4 blocking finding 1 (buffered `Gateway::put_object` and `wyrd put --key photos/k` skip the fence) is real but outside this diff's scope.** Neither path ever pinned the bucket record. `Gateway::put_object` passes `None` (`crates/server/src/lib.rs:308-310`) and is only called by `wyrd demo` on its own in-memory store (`crates/server/src/cli/demo.rs:17`). `wyrd put` writes through `cluster_store_put` → `write::write_new_object` with no bucket check at all (`crates/server/src/cli/put_get.rs:230-240`, `crates/server/src/cli/store.rs:397`), so on a shared TiKV/FDB store it could already write into a bucket that never existed, before this diff. The brief's invariant covers "every write that pins the bucket record". The rubric says out-of-scope findings get a decline with an issue reference. Recommend: decline, and file an issue for the CLI writer.
- NEEDS-HUMAN [human] — **T4 blocking finding 2 (DeleteObject retries take a fresh bucket pin) looks like a false positive.** Each attempt's own commit is pinned to the record it read (`crates/server/src/lib.rs:874-875`), and a new incarnation's bytes never match an old pin, so a paused attempt cannot land in the re-created bucket. Only a *new* attempt, which re-reads the bucket, the dirent and the inode, can remove the new object. That removal happens inside the request's own time window, after the new PUT, which is a legal ordering: S3's DeleteObject carries no bucket-identity precondition, and a client that races DELETE against delete-bucket, re-create and PUT cannot expect any order. Pinning the first incarnation across retries would turn a legal 204 into a 404. Recommend: reject, with this reason recorded.

<!-- pdca:leaf-complete -->

### Advisory — code-review

- NEEDS-HUMAN [impl] — **DeleteBucket's fence does not cover every writer of its namespace.** `crates/server/src/container_delete.rs:130` removes the bucket based on the earlier emptiness scan, but buffered `Gateway::put_object` passes no bucket pin (`crates/server/src/lib.rs:310`). CLI writes likewise reach `commit_create` with `None` (`crates/server/src/cli/store.rs:397`, `crates/core/src/write.rs:390`). These writers use the same root dirents, so a write to `photos/k` can commit after the scan while the deletion fence stands; DeleteBucket then returns 204 with an object stranded under the removed bucket. Apply the bucket/fence preconditions to every writer of that namespace and add coverage for the buffered and CLI paths alongside the streaming PUT race.

- NEEDS-HUMAN [impl] — **DeleteObject retries can delete from a replacement bucket.** `crates/server/src/lib.rs:874` obtains a fresh bucket pin on each retry. A pending removal can lose its original commit after another request removes the old object and bucket, then retry against an object published in the recreated bucket and delete it successfully. Retain the original bucket incarnation across retries and refuse an incarnation change. The recreation test explicitly excludes DeleteObject (`crates/server/tests/s3_bucket_delete.rs:2569`), overlooking concurrent removal of its original object; extend it to assert that the replacement object survives.

Both findings were confirmed by tracing the target source and agree with the frozen T4 review log. Build/test results were taken from the supplied gate evidence; no tests were rerun. No additional reuse, simplification, or efficiency findings.

<!-- pdca:leaf-complete -->

### Advisory — security-review

Assets: metadata/namespace, commit integrity, multipart retirement/admission state and request authenticity; boundaries: Internet → S3 gateway (L1), gateway/CLI → metadata commit authority, and multipart → custodian retirement.

- NEEDS-HUMAN [impl] — **Supported writers can bypass the deletion fence.** The new bucket removal at `crates/server/src/container_delete.rs:130` relies on every writer respecting its fence. Buffered `Gateway::put_object` passes no bucket pin (`crates/server/src/lib.rs:310`); the CLI composition likewise uses an unpinned write (`crates/server/src/cli/store.rs:397`, `crates/core/src/write.rs:390`). These paths share the bucket's dirent namespace and can invalidate the emptiness check, leaving an object under a removed bucket record. This undermines **§14.5 Object or upload stranded in a deleted bucket** (ADR-0046 decisions 4–5). Apply the bucket preconditions to these writers when they address that namespace. Add regression coverage asserting that concurrent supported writers cannot leave objects in a deleted bucket; the S3-only writer tests do not establish this property (**§14.6–§14.7**).

- NEEDS-HUMAN [impl] — **DeleteObject retries discard the original bucket incarnation.** `crates/server/src/lib.rs:874` obtains a fresh pin on every retry, and the conflict branch at `crates/server/src/lib.rs:891` continues whenever the object name exists again. A delayed request can consequently cross a bucket deletion/recreation and remove an object belonging to the replacement bucket, despite the new incarnation field. This weakens namespace integrity under **§14.4 core Tampering** and the incarnation defence in **§14.5 Object or upload stranded in a deleted bucket** (ADR-0046 decisions 2, 4–5). Retain the original bucket identity across retries and refuse an incarnation change. Add a held-DeleteObject regression spanning replacement of both bucket and object, asserting that the replacement survives; the current recreation test explicitly excludes this case (`crates/server/tests/s3_bucket_delete.rs:2569`; **§14.6–§14.7**).

Reading review only; no builds or tests run. Frozen evidence reports 25 passing DeleteBucket tests, and T4 independently records both findings. The request-body validation and its refusal assertions address the earlier integrity finding. No additional security findings; the explicit #1191 and #1226 deferrals are not reopened.
<!-- pdca:leaf-complete -->

### Finding triage — shadow mode, does not route (docs/finding-triage.md)

Triage unavailable this round: ModuleNotFoundError: No module named 'anthropic'

## 6. NEEDS-HUMAN — items the human must clear before sign-off
- [ ] C5 Causal adequacy — Close the unfenced buffered/CLI publication paths and preserve DeleteObject's original bucket identity across retries—otherwise deletion can strand objects or a stale delete can remove a replacement bucket's object; crates/server/src/lib.rs:310, crates/core/src/write.rs:390 and crates/server/src/lib.rs:874.
- [ ] T4 Contribution — Confirm prior art by affected path across merged and closed/rejected work—the supplied history has only a synthetic base, no remote, and no parent brief, so that check cannot be established; reviewer-prior-art.log:1 and brief.md:147.
- [ ] T5 Judgment — Extend regression coverage to buffered/CLI publication and DeleteObject across bucket recreation—the green tests omit both counter-cases, and explicitly dismiss the latter incorrectly; crates/server/tests/s3_bucket_delete.rs:2569 and crates/server/tests/s3_bucket_delete.rs:1851.
- [ ] Validation — fitness-to-purpose — Decide whether the repaired deletion semantics and persisted incarnation format meet Alpha requirements, including ADR-0046's name/time-only record description; automated races establish behavior, not product/design acceptance; docs/design/adr/0046-bucket-model-real-namespace.md:73 and crates/core/src/metadata.rs:107.
- [ ] **A client that hangs up mid-delete leaves the fence standing, and a non-empty bucket then refuses writes indefinitely.** The cause: `delete_container` awaits `container_delete::delete` directly in the request future (`crates/server/src/lib.rs:964-965`). When a client disconnects, the request future is dropped, and so is everything between step 1's fence commit and step 3. The repo's own rule for multi-commit work is that "a commit once sent is never abandoned": run it on a spawned task the request only awaits (`crates/server/src/multipart.rs:13-24`). This delete does not, and its module doc lists "a dropped request" as an accepted way to leave a fence (`crates/server/src/container_delete.rs:39`). I confirmed it with a scratch probe test. It puts `photos/k`, holds the delete just after its fence lands, aborts the client, then releases the hold. The result: `bucket-deleting:photos` is still there. `PUT /photos/k2` gets `404 NoSuchBucket` and so does `POST /photos/m?uploads`, while `HEAD /photos` gets `200` and `PUT /photos` gets `409 BucketAlreadyOwnedByYou`. The only way out is someone sending `DELETE /photos` to a bucket they never meant to delete. The fix is in-tree practice: spawn the delete as the multipart verbs do. Add a test that aborts a held DELETE and checks that the fence is gone. Crash-stranded fences stay, as brief (E) accepts.
- [ ] **The answer a fenced write gets is the brief's choice, but it is a false "bucket is gone" signal.** Every write in a fenced bucket answers `404 NoSuchBucket` (`metadata.rs:238`, `create.rs:414`, `complete.rs:1787`), even when the delete then finds the bucket non-empty and answers `409`. S3 clients treat `NoSuchBucket` as final. Combined with the stranded fence above (and with crashes, which nothing sweeps: `container_delete.rs:57`, "no step reads a clock or ages a fence"), clients see `HEAD` 200, `CreateBucket` 409 and `PUT` 404 for the same bucket. Brief (D1)/(D2) asks for 404, so this is a fitness question, not a builder defect. Should a fenced write answer a retryable `409 OperationAborted` or `503 SlowDown` instead, and should anything clear an old fence on a non-empty bucket?
- [ ] **The fail-closed claim for damaged session records has no test.** `upload_in_progress` returns an error for an undecodable `mpu:` record instead of skipping it (`crates/server/src/multipart.rs:808-813`), and the docs say so. But `C4-diff-cov` lists `:808-813` as never executed. My mutant that turns both `?`s into `continue` (silent skip) leaves all 25 tests green. That is the rubric's *absent or unsupported entries* class: a skipped record could be `photos`' live upload, and the bucket would then be deleted under it. Add a test that plants a torn `mpu:` record and asserts `DELETE /photos` is `500` with the record and no fence left.
- [ ] **T4 blocking finding 1 (buffered `Gateway::put_object` and `wyrd put --key photos/k` skip the fence) is real but outside this diff's scope.** Neither path ever pinned the bucket record. `Gateway::put_object` passes `None` (`crates/server/src/lib.rs:308-310`) and is only called by `wyrd demo` on its own in-memory store (`crates/server/src/cli/demo.rs:17`). `wyrd put` writes through `cluster_store_put` → `write::write_new_object` with no bucket check at all (`crates/server/src/cli/put_get.rs:230-240`, `crates/server/src/cli/store.rs:397`), so on a shared TiKV/FDB store it could already write into a bucket that never existed, before this diff. The brief's invariant covers "every write that pins the bucket record". The rubric says out-of-scope findings get a decline with an issue reference. Recommend: decline, and file an issue for the CLI writer.
- [ ] **T4 blocking finding 2 (DeleteObject retries take a fresh bucket pin) looks like a false positive.** Each attempt's own commit is pinned to the record it read (`crates/server/src/lib.rs:874-875`), and a new incarnation's bytes never match an old pin, so a paused attempt cannot land in the re-created bucket. Only a *new* attempt, which re-reads the bucket, the dirent and the inode, can remove the new object. That removal happens inside the request's own time window, after the new PUT, which is a legal ordering: S3's DeleteObject carries no bucket-identity precondition, and a client that races DELETE against delete-bucket, re-create and PUT cannot expect any order. Pinning the first incarnation across retries would turn a legal 204 into a 404. Recommend: reject, with this reason recorded.
- [ ] **DeleteBucket's fence does not cover every writer of its namespace.** `crates/server/src/container_delete.rs:130` removes the bucket based on the earlier emptiness scan, but buffered `Gateway::put_object` passes no bucket pin (`crates/server/src/lib.rs:310`). CLI writes likewise reach `commit_create` with `None` (`crates/server/src/cli/store.rs:397`, `crates/core/src/write.rs:390`). These writers use the same root dirents, so a write to `photos/k` can commit after the scan while the deletion fence stands; DeleteBucket then returns 204 with an object stranded under the removed bucket. Apply the bucket/fence preconditions to every writer of that namespace and add coverage for the buffered and CLI paths alongside the streaming PUT race.
- [ ] **DeleteObject retries can delete from a replacement bucket.** `crates/server/src/lib.rs:874` obtains a fresh bucket pin on each retry. A pending removal can lose its original commit after another request removes the old object and bucket, then retry against an object published in the recreated bucket and delete it successfully. Retain the original bucket incarnation across retries and refuse an incarnation change. The recreation test explicitly excludes DeleteObject (`crates/server/tests/s3_bucket_delete.rs:2569`), overlooking concurrent removal of its original object; extend it to assert that the replacement object survives.
- [ ] **Supported writers can bypass the deletion fence.** The new bucket removal at `crates/server/src/container_delete.rs:130` relies on every writer respecting its fence. Buffered `Gateway::put_object` passes no bucket pin (`crates/server/src/lib.rs:310`); the CLI composition likewise uses an unpinned write (`crates/server/src/cli/store.rs:397`, `crates/core/src/write.rs:390`). These paths share the bucket's dirent namespace and can invalidate the emptiness check, leaving an object under a removed bucket record. This undermines **§14.5 Object or upload stranded in a deleted bucket** (ADR-0046 decisions 4–5). Apply the bucket preconditions to these writers when they address that namespace. Add regression coverage asserting that concurrent supported writers cannot leave objects in a deleted bucket; the S3-only writer tests do not establish this property (**§14.6–§14.7**).
- [ ] **DeleteObject retries discard the original bucket incarnation.** `crates/server/src/lib.rs:874` obtains a fresh pin on every retry, and the conflict branch at `crates/server/src/lib.rs:891` continues whenever the object name exists again. A delayed request can consequently cross a bucket deletion/recreation and remove an object belonging to the replacement bucket, despite the new incarnation field. This weakens namespace integrity under **§14.4 core Tampering** and the incarnation defence in **§14.5 Object or upload stranded in a deleted bucket** (ADR-0046 decisions 2, 4–5). Retain the original bucket identity across retries and refuse an incarnation change. Add a held-DeleteObject regression spanning replacement of both bucket and object, asserting that the replacement survives; the current recreation test explicitly excludes this case (`crates/server/tests/s3_bucket_delete.rs:2569`; **§14.6–§14.7**).
- [ ] C5 surviving mutants on the bundle diff (cargo mutants --in-diff) NEVER RAN — deferred to the settled round, which did not run on this patch; `pdca run <id>` runs it
- [ ] T4 batched multi-pass rubric review (3x codex, union, triaged) FAILED (gating) — review-branch: 2 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_1224/review-
- [ ] **Criterion D does not test the race the fix must close.** `brief.md:28-34` starts all writers after the delete holds its fence. An implementation that only reads the fence before writing could pass this scenario while allowing a writer that checked earlier to commit during deletion. The claimed invariant explicitly requires a fence-absence precondition in each commit (`brief.md:49-53`); the store contract says correctness rests on the in-commit re-check (`crates/traits/src/lib.rs:1262-1269`), and Complete's current flip pins only the session and bucket marker (`crates/core/src/multipart/complete.rs:1923-1926`). Add the opposite interleaving: pause each writer after its reads but before its publishing/removal commit, acquire and hold the deletion fence, then resume the writer and assert its mutation cannot land. Include Complete already approaching its flip, so the required lost-flip classification is exercised too.
- [ ] **The capability update conflicts with the required smoke-test behavior and hides a validator decision.** `brief.md:71-73` requires moving DeleteBucket to supported while keeping `d_delete_bucket_answered_2xx_…` green. The smoke runner sends this probe only for `Expected::Unsupported` rows (`crates/validate/src/smoke.rs:969-976`). The named test requires that request to reach its relay and report `fatal: unexpected-support` (`crates/validate/tests/smoke_loopback.rs:3740-3747`, `:3773-3774`); marking the row supported skips the request. The classifier also reserves that verdict for the unsupported branch (`crates/validate/src/matrix.rs:914-921`, `:945-950`). Specify whether to preserve a separate invalid-name safety probe or replace the obsolete unsupported-operation assertion, and explicitly include the corresponding validator/test changes.
- [ ] **The required ADR edit violates the target's immutability rule.** `brief.md:70-71` says to mark ADR-0046's first `[OPEN]` item resolved in that document. Its frontmatter is already `status: Accepted` (`docs/design/adr/0046-bucket-model-real-namespace.md:4`). The immutability workflow forbids body changes to frozen documents even under its supersession exception (`.github/workflows/docs-immutability.yml:9-24`), consistent with `AGENTS.md:61-65`. Revise the destination to a living architecture document describing the selected implementation; use a new ADR if the decision itself changes.
- [ ] **The justification for excluding post-delete session handling is false.** `brief.md:69-76` blocks deletion only for `Open`/`Completing` sessions, then claims no sessions can remain in a deleted bucket. Abort retains an `Aborting` session, staged bytes and an admission slot until terminal cleanup (`crates/core/src/multipart/abort.rs:10-17`); `Completed` records also survive until their tombstone window and outstanding obligations permit deletion (`crates/custodian/src/reaper.rs:77-80`). An aborted upload with no object therefore satisfies this brief's emptiness rule while retaining a session. Distinguish live sessions from terminal retirement records in the scope, and require a deletion/recreation scenario demonstrating that existing retirement and admission-slot release still finish without the old bucket marker. This need not introduce a new custodian algorithm, but the case cannot be dismissed as impossible.
- [ ] **A dropped DELETE request leaves the bucket unable to take writes, and nothing clears it.** `container_delete::delete` (`crates/server/src/container_delete.rs:75-134`) is a plain future, and the server drops it when the client goes away. Probe: hold the delete right after its fence lands, then abort the client connection. The server's handler future was dropped (the hold's receiver was gone), and the fence stayed. After that:
- [ ] **The take-over rule departs from ADR-0046 decision 5.** `container_delete.rs:96` takes over *any* fence it finds, including a live one, so the *earlier* holder loses. The ADR's sketch says that for overlapping attempts "the loser's acquisition conflicts" (`0046-bucket-model-real-namespace.md:111-112`), and keeps take-over for a fence "orphaned by a crash" (`:118`). I could not break exclusivity: the token CAS on steps 3a and 3b holds, mutants M7–M9 are caught, and 8 racing deletes give exactly one `204`. The brief asks for any departure to be raised with the human. `06-runtime-view.md:104` explains the rule but does not call it a departure, and `build-notes.md` is withheld from me, so I cannot tell whether it was flagged. A human should confirm it counts as an "equivalent" under the ADR's [OPEN] item (`:158-160`).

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
- Iteration delta (if iterating): Auto-iterate (round 2): rebuilding for the implementation-level findings — C5 Causal adequacy — Close the unfenced buffered/CLI publication paths and preserve DeleteObject's original bucket identity across retries—otherwise deletion can strand objects or a stale delete can remove a replacement bucket's object; crates/server/src/lib.rs:310, crates/core/src/write.rs:390 and crates/server/src/lib.rs:874.; T4 Contribution — Confirm prior art by affected path across merged and closed/rejected work—the supplied history has only a synthetic base, no remote, and no parent brief, so that check cannot be established; reviewer-prior-art.log:1 and brief.md:147.; T5 Judgment — Extend regression coverage to buffered/CLI publication and DeleteObject across bucket recreation—the green tests omit both counter-cases, and explicitly dismiss the latter incorrectly; crates/server/tests/s3_bucket_delete.rs:2569 and crates/server/tests/s3_bucket_delete.rs:1851.; **A client that hangs up mid-delete leaves the fence standing, and a non-empty bucket then refuses writes indefinitely.** The cause: `delete_container` awaits `container_delete::delete` directly in the request future (`crates/server/src/lib.rs:964-965`). When a client disconnects, the request future is dropped, and so is everything between step 1's fence commit and step 3. The repo's own rule for multi-commit work is that "a commit once sent is never abandoned": run it on a spawned task the request only awaits (`crates/server/src/multipart.rs:13-24`). This delete does not, and its module doc lists "a dropped request" as an accepted way to leave a fence (`crates/server/src/container_delete.rs:39`). I confirmed it with a scratch probe test. It puts `photos/k`, holds the delete just after its fence lands, aborts the client, then releases the hold. The result: `bucket-deleting:photos` is still there. `PUT /photos/k2` gets `404 NoSuchBucket` and so does `POST /photos/m?uploads`, while `HEAD /photos` gets `200` and `PUT /photos` gets `409 BucketAlreadyOwnedByYou`. The only way out is someone sending `DELETE /photos` to a bucket they never meant to delete. The fix is in-tree practice: spawn the delete as the multipart verbs do. Add a test that aborts a held DELETE and checks that the fence is gone. Crash-stranded fences stay, as brief (E) accepts.; **The fail-closed claim for damaged session records has no test.** `upload_in_progress` returns an error for an undecodable `mpu:` record instead of skipping it (`crates/server/src/multipart.rs:808-813`), and the docs say so. But `C4-diff-cov` lists `:808-813` as never executed. My mutant that turns both `?`s into `continue` (silent skip) leaves all 25 tests green. That is the rubric's *absent or unsupported entries* class: a skipped record could be `photos`' live upload, and the bucket would then be deleted under it. Add a test that plants a torn `mpu:` record and asserts `DELETE /photos` is `500` with the record and no fence left.; **DeleteBucket's fence does not cover every writer of its namespace.** `crates/server/src/container_delete.rs:130` removes the bucket based on the earlier emptiness scan, but buffered `Gateway::put_object` passes no bucket pin (`crates/server/src/lib.rs:310`). CLI writes likewise reach `commit_create` with `None` (`crates/server/src/cli/store.rs:397`, `crates/core/src/write.rs:390`). These writers use the same root dirents, so a write to `photos/k` can commit after the scan while the deletion fence stands; DeleteBucket then returns 204 with an object stranded under the removed bucket. Apply the bucket/fence preconditions to every writer of that namespace and add coverage for the buffered and CLI paths alongside the streaming PUT race.; **DeleteObject retries can delete from a replacement bucket.** `crates/server/src/lib.rs:874` obtains a fresh bucket pin on each retry. A pending removal can lose its original commit after another request removes the old object and bucket, then retry against an object published in the recreated bucket and delete it successfully. Retain the original bucket incarnation across retries and refuse an incarnation change. The recreation test explicitly excludes DeleteObject (`crates/server/tests/s3_bucket_delete.rs:2569`), overlooking concurrent removal of its original object; extend it to assert that the replacement object survives.; **Supported writers can bypass the deletion fence.** The new bucket removal at `crates/server/src/container_delete.rs:130` relies on every writer respecting its fence. Buffered `Gateway::put_object` passes no bucket pin (`crates/server/src/lib.rs:310`); the CLI composition likewise uses an unpinned write (`crates/server/src/cli/store.rs:397`, `crates/core/src/write.rs:390`). These paths share the bucket's dirent namespace and can invalidate the emptiness check, leaving an object under a removed bucket record. This undermines **§14.5 Object or upload stranded in a deleted bucket** (ADR-0046 decisions 4–5). Apply the bucket preconditions to these writers when they address that namespace. Add regression coverage asserting that concurrent supported writers cannot leave objects in a deleted bucket; the S3-only writer tests do not establish this property (**§14.6–§14.7**).; **DeleteObject retries discard the original bucket incarnation.** `crates/server/src/lib.rs:874` obtains a fresh pin on every retry, and the conflict branch at `crates/server/src/lib.rs:891` continues whenever the object name exists again. A delayed request can consequently cross a bucket deletion/recreation and remove an object belonging to the replacement bucket, despite the new incarnation field. This weakens namespace integrity under **§14.4 core Tampering** and the incarnation defence in **§14.5 Object or upload stranded in a deleted bucket** (ADR-0046 decisions 2, 4–5). Retain the original bucket identity across retries and refuse an incarnation change. Add a held-DeleteObject regression spanning replacement of both bucket and object, asserting that the replacement survives; the current recreation test explicitly excludes this case (`crates/server/tests/s3_bucket_delete.rs:2569`; **§14.6–§14.7**).; T4 batched multi-pass rubric review (3x codex, union, triaged) FAILED (gating) — review-branch: 2 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_1224/review-. Deferred, not addressed here: 7 finding(s) that need human judgment, held in deferred-findings.json for the human at handover — not build work
- By / date: auto-iterate / 2026-12-13

## 10. Act candidates (hints for the next Act review)
- Plan advisory: 4 finding(s); brief revised: yes (plan-advisory-*.md)
- (empty is the common case)
