# s3: DeleteBucket, behind a deletion fence every bucket write honours (511.4)

> Do reads ONLY this file. Last of four children of #511, split along the S3 verbs on
> 2026-12-13; it builds on #1223 (object verbs require the bucket record). **Read first:**
> ADR-0046 decisions 2, 4 and 5 and its first [OPEN] item
> (`docs/design/adr/0046-bucket-model-real-namespace.md`), and the #1008 follow-up on #511
> (multipart Complete's flip pins the bucket by hand). Line numbers are getwyrd/wyrd @ `origin/main`
> `6a34d54`; re-locate them on your base.

- **Slug:** s3-delete-bucket-fence
- **Track:** alpha
- **Kind:** enhancement
- **Defect:** `DELETE /b` answers `400 InvalidRequest` (`crates/gateway-s3/src/dispatch.rs:150-159`),
  so `aws s3 rb` fails, and no deletion fence exists: multipart Create records the gap with a
  `// deferred: #511` marker (`crates/core/src/multipart/create.rs:700-706`), and Complete's flip
  pins the bucket record by hand (`crates/core/src/multipart/complete.rs:1924-1926`) with nothing
  that would stop it in a bucket being deleted. A delete built as scan-then-commit would strand an
  object written between the emptiness scan and the marker delete (ADR-0046 decision 5).
- **Success criterion:** the NEW file `crates/server/tests/s3_bucket_delete.rs` passes, served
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
- **Falsifiability:** assertion-red, in-process, on a base carrying #1223: `DELETE /{bucket}`
  answers `400`, so (A)–(C), (E) and (F) fail by assertion (each needs the delete to succeed or
  answer as stated); (D1) and (D2) fail because no delete and no fence exist for the writes to
  honour. Beyond the base, (D2) is the leg that tells an in-commit fence from a read-before-commit
  one: Do demonstrates that once (drop the fence's `require_absent` from the object PUT's batch,
  keep a read of it, see (D2) fail and (D1) pass, restore) and records it in `build-notes.md`. The test drives the race with a wrapper over the store on the base's public
  `MetadataStore` trait, never a symbol this child adds, so RED is never a build error. The C4
  verify gate classifies the new file as an added test in crate `crates/server`. Record the base
  commit, #1223's commit on it, and the RED counts in `build-notes.md`.
- **Invariant to restore:** once a delete holds a bucket, no object or upload can be published or
  removed in it until that delete releases it; only the holder of the fence can remove the bucket
  or release the fence; the bucket record itself never changes (ADR-0046 decisions 2 and 5). Every
  write that pins the bucket record carries the fence's absence in its own commit, so the
  property holds over every writer, not over one module.
- **Repo + branch target:** getwyrd/wyrd @ main
- **Depends on:** 1223
- **Conflicts with:** 1222
- **Ordering note:** last of the chain: the fence precondition sits beside the marker `require`
  #1223 adds to the object write paths. Shares the bucket route in
  `crates/gateway-s3/src/dispatch.rs`, `crates/validate/src/matrix.rs`,
  `crates/validate/tests/capability_matrix.rs` and `crates/validate/tests/s3_client_smoke_verbs.rs`
  with #1222, so the two never share a wave. Plan-cap override recorded on the parent's split
  proposal. DST follow-up of #511 (owner of the deferred seeded Tier-0 DST in Scope): #1226.
- **Surfaces:** data
- **Difficulty:** high
- **Do model:** opus
- **Scope:** DeleteBucket over the container seam (a delete method beside #1221's, in container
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
- **Repro instruction:** on a base with #1223, `PUT /photos` then `DELETE /photos` →
  `400 InvalidRequest`.
- **External dependencies:** none
- **Test file:** `crates/server/tests/s3_bucket_delete.rs` (new)
- **Citations expected:** Do must cite path:line on the target branch for every change. Peer
  callsites: `require_bucket` (`crates/core/src/multipart/create.rs:700-706`) is the one place
  multipart Create composes the bucket precondition — add the fence there. After #1223 the helper
  has moved out of `multipart/create.rs`, and object PUT, DeleteObject, multipart Create and
  Complete's flip (`complete.rs:1924-1926`) all call it, so the fence lands once and covers all
  four; if your base shows Complete still pinning by hand, route it through the helper rather than
  adding a second copy. For (D2)'s held commit and (F)'s reaper run: the store wrapper `Watched`
  (`crates/server/tests/s3_multipart_sessions.rs:352`) and leg L of
  `crates/server/tests/multipart_reaper_tombstone.rs`. Multipart's fenced, token-checked session protocol (the `require(mpu:<id> == the fence's
  bytes)` steps in `crates/core/src/multipart/complete.rs`, table at `:15-30`) is the in-tree
  pattern for "every later step preconditions on the exact fence bytes".
- **Prior-art check (triage cycles):** see the parent brief.
- **Disposition hint:** likely-fix

Plan-review response: all four findings accepted and the brief revised (2026-12-13). (1) (D) is
now (D1) delete-first and (D2) writer-first, with each writer held before its own commit and
Complete held before its flip so the lost-flip classification runs; a demonstrated negation
shows (D2) catches a read-only fence. (2) The row goes to `supported, not checked (#735)`, and
the `DeleteBucket` smoke probe test is retired, not kept green — it tests a verdict only an
unsupported row can get. (3) ADR-0046 is Accepted and frozen; the mechanism is now written up in
`06-runtime-view.md`, and a departure from decision 5 is flagged for the human. (4) Scope now
separates live sessions from terminal ones, and new leg (F) pins that an aborted (and a
completed-then-emptied) upload's retirement and slot release finish after the bucket is gone,
and that the name can be reused. Also: `Conflicts with: 1222` added (shared route, matrix and
validate test files), bucket names S3 allows, seeded Tier-0 DST deferred with a marker to #1226.

## Iteration 1 — carry-forward (from the previous attempt)
- Sign-off rationale: Auto-iterate (round 1): rebuilding for the implementation-level findings — C5 Causal adequacy — Prevent writes pinned to a deleted bucket from becoming valid in a later incarnation—repeated creation timestamps can restore both existing preconditions; crates/server/src/container_delete.rs:126, crates/core/src/metadata.rs:135, crates/server/src/lib.rs:932.; T5 Judgment — Cover criterion F with actual staged parts—the aborted-upload test currently exercises only an empty upload, so its passing retirement cannot establish cleanup of the required staged-byte case; crates/server/tests/s3_bucket_delete.rs:1673, crates/server/tests/s3_bucket_delete.rs:569, brief.md:55.; **Nothing tests that a `Completing` upload keeps the bucket.** The check is at `crates/server/src/multipart.rs:817`. If it is changed to count only `Open` sessions as live, all 19 shipped tests still pass. I showed the concrete failure with a scratch probe:; **Three surviving mutants, all untested paths in the new protocol.** Each leaves all 19 tests green:; **The trait contract does not match the implementation.** `crates/gateway-core/src/lib.rs:551-554` says an earlier delete that was taken over answers `Superseded` or `NoSuchContainer`. But `container_delete.rs:116` answers `NotEmpty` in that case, and `e_a_stopped_delete_is_taken_over_and_its_release_fails` asserts `409 BucketNotEmpty`. Fix the doc so it lists `NotEmpty` too.; **DeleteBucket can mutate before validating the request body.** `crates/gateway-s3/src/dispatch.rs:197` drops both `body` and the verified payload mode when dispatching DELETE; `crates/gateway-s3/src/bucket.rs:486` then immediately calls the destructive seam. Consequently, an incomplete declared body, invalid chunk framing, or a payload digest mismatch can still remove the bucket. Pass the body and payload mode through and reuse `read_intact_body` (`crates/gateway-s3/src/multipart.rs:544`) with a bounded size before changing metadata. Add refusal tests that also assert the bucket and fence remain unchanged. This confirms and consolidates the duplicate body-validation findings in the frozen T4 log.; **Delete/recreate can restore a stale writer's preconditions.** `crates/server/src/container_delete.rs:126` removes the record and fence, while `crates/core/src/metadata.rs:135` identifies the bucket solely by its marker bytes and an absent fence. The marker contains only name and `created_millis` (`crates/core/src/metadata.rs:96`, populated at `crates/server/src/lib.rs:932`). Recreating the same name at the same millisecond, or after a wall-clock rollback, can restore identical bytes. A PUT or multipart Create paused before its commit can then publish into the replacement bucket using its old pin. Ensure bucket incarnation identity cannot repeat and cover delete/recreate while a writer is held. This independently confirms the identity finding in the frozen T4 log.; **The aborted-upload retirement test never creates the staged-byte obligation it is meant to cover.** `crates/server/tests/s3_bucket_delete.rs:1673` creates an upload and immediately aborts it without uploading any part. The subsequent session deletion and admission-count assertion therefore exercise empty-session cleanup; they can pass even if retirement of an aborted upload's bytes stalls after its bucket disappears. Stage a nonempty part before aborting, verify that retirement work exists when DeleteBucket succeeds, and assert that it drains before the session disappears and its admission slot is returned, with the bucket record still absent.; **DeleteBucket mutates before validating request integrity.** `crates/gateway-s3/src/dispatch.rs:197` discards the body and the payload-verification mode returned by SigV4, and `crates/gateway-s3/src/bucket.rs:486` immediately invokes deletion. Signature verification authenticates the claimed payload hash, not the delivered bytes (`crates/gateway-s3/src/sigv4.rs:45`). Consequently, a request with valid signed headers but a mismatched payload, incomplete declared body, or invalid streaming framing can reach the destructive operation. This weakens the Internet → L1 input boundary in **§14.2**, Gateway tampering protection in **§14.4**, and the SigV4 defence in **§14.5 External-principal impersonation**; it does not bypass header authentication. Validate the complete body with bounded size and waiting before mutation, using the existing payload-validation path. Add rejection tests asserting that malformed or unverifiable bodies leave both the bucket record and fence unchanged (**§14.6**); the new tests currently send correctly framed and signed requests (`crates/server/tests/s3_bucket_delete.rs:670`).; **Bucket recreation can revive an old writer's existence pin.** The new removal deletes both marker and fence (`crates/server/src/container_delete.rs:126`), while creation serializes only the name and millisecond wall-clock timestamp (`crates/server/src/lib.rs:932`). Reusing a creation timestamp therefore restores identical marker bytes and an absent fence: `crates/core/src/metadata.rs:132` cannot distinguish the replacement bucket from the original, so a previously pinned PUT or multipart Create can publish into the replacement namespace. This becomes reachable with this diff's delete/recreate lifecycle and affects **§14.1 Metadata / namespace**, **§14.4 core Tampering**, and the commit-integrity defence in **§14.5 Torn write / half-commit observable** (ADR-0015; bucket-specific preconditions are owned by ADR-0046 decisions 4–5). Bind writers to a non-repeating bucket incarnation independent of display time. Add a regression asserting that an old pin remains invalid across recreation with an identical creation timestamp; the current writer-first tests exercise only a fence that remains present (`crates/server/tests/s3_bucket_delete.rs:1252`, `crates/server/tests/s3_bucket_delete.rs:1333`).; T4 batched multi-pass rubric review (3x codex, union, triaged) FAILED (gating) — review-branch: 4 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_1224/review-. Deferred, not addressed here: 6 finding(s) that need human judgment, held in deferred-findings.json for the human at handover — not build work
- Failing gate: T4 batched multi-pass rubric review (3x codex, union, triaged) — review-branch: 4 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_1224/review-
- Full previous attempt preserved in `iteration-v1/` (patch.diff, build-notes.md, SUMMARY.md, check-*).
- Address the above; do NOT re-attempt the rejected approach unchanged. Satisfy the brief's Success criterion (the end result).

## Iteration 2 — carry-forward (from the previous attempt)
- Sign-off rationale: Auto-iterate (round 2): rebuilding for the implementation-level findings — C5 Causal adequacy — Close the unfenced buffered/CLI publication paths and preserve DeleteObject's original bucket identity across retries—otherwise deletion can strand objects or a stale delete can remove a replacement bucket's object; crates/server/src/lib.rs:310, crates/core/src/write.rs:390 and crates/server/src/lib.rs:874.; T4 Contribution — Confirm prior art by affected path across merged and closed/rejected work—the supplied history has only a synthetic base, no remote, and no parent brief, so that check cannot be established; reviewer-prior-art.log:1 and brief.md:147.; T5 Judgment — Extend regression coverage to buffered/CLI publication and DeleteObject across bucket recreation—the green tests omit both counter-cases, and explicitly dismiss the latter incorrectly; crates/server/tests/s3_bucket_delete.rs:2569 and crates/server/tests/s3_bucket_delete.rs:1851.; **A client that hangs up mid-delete leaves the fence standing, and a non-empty bucket then refuses writes indefinitely.** The cause: `delete_container` awaits `container_delete::delete` directly in the request future (`crates/server/src/lib.rs:964-965`). When a client disconnects, the request future is dropped, and so is everything between step 1's fence commit and step 3. The repo's own rule for multi-commit work is that "a commit once sent is never abandoned": run it on a spawned task the request only awaits (`crates/server/src/multipart.rs:13-24`). This delete does not, and its module doc lists "a dropped request" as an accepted way to leave a fence (`crates/server/src/container_delete.rs:39`). I confirmed it with a scratch probe test. It puts `photos/k`, holds the delete just after its fence lands, aborts the client, then releases the hold. The result: `bucket-deleting:photos` is still there. `PUT /photos/k2` gets `404 NoSuchBucket` and so does `POST /photos/m?uploads`, while `HEAD /photos` gets `200` and `PUT /photos` gets `409 BucketAlreadyOwnedByYou`. The only way out is someone sending `DELETE /photos` to a bucket they never meant to delete. The fix is in-tree practice: spawn the delete as the multipart verbs do. Add a test that aborts a held DELETE and checks that the fence is gone. Crash-stranded fences stay, as brief (E) accepts.; **The fail-closed claim for damaged session records has no test.** `upload_in_progress` returns an error for an undecodable `mpu:` record instead of skipping it (`crates/server/src/multipart.rs:808-813`), and the docs say so. But `C4-diff-cov` lists `:808-813` as never executed. My mutant that turns both `?`s into `continue` (silent skip) leaves all 25 tests green. That is the rubric's *absent or unsupported entries* class: a skipped record could be `photos`' live upload, and the bucket would then be deleted under it. Add a test that plants a torn `mpu:` record and asserts `DELETE /photos` is `500` with the record and no fence left.; **DeleteBucket's fence does not cover every writer of its namespace.** `crates/server/src/container_delete.rs:130` removes the bucket based on the earlier emptiness scan, but buffered `Gateway::put_object` passes no bucket pin (`crates/server/src/lib.rs:310`). CLI writes likewise reach `commit_create` with `None` (`crates/server/src/cli/store.rs:397`, `crates/core/src/write.rs:390`). These writers use the same root dirents, so a write to `photos/k` can commit after the scan while the deletion fence stands; DeleteBucket then returns 204 with an object stranded under the removed bucket. Apply the bucket/fence preconditions to every writer of that namespace and add coverage for the buffered and CLI paths alongside the streaming PUT race.; **DeleteObject retries can delete from a replacement bucket.** `crates/server/src/lib.rs:874` obtains a fresh bucket pin on each retry. A pending removal can lose its original commit after another request removes the old object and bucket, then retry against an object published in the recreated bucket and delete it successfully. Retain the original bucket incarnation across retries and refuse an incarnation change. The recreation test explicitly excludes DeleteObject (`crates/server/tests/s3_bucket_delete.rs:2569`), overlooking concurrent removal of its original object; extend it to assert that the replacement object survives.; **Supported writers can bypass the deletion fence.** The new bucket removal at `crates/server/src/container_delete.rs:130` relies on every writer respecting its fence. Buffered `Gateway::put_object` passes no bucket pin (`crates/server/src/lib.rs:310`); the CLI composition likewise uses an unpinned write (`crates/server/src/cli/store.rs:397`, `crates/core/src/write.rs:390`). These paths share the bucket's dirent namespace and can invalidate the emptiness check, leaving an object under a removed bucket record. This undermines **§14.5 Object or upload stranded in a deleted bucket** (ADR-0046 decisions 4–5). Apply the bucket preconditions to these writers when they address that namespace. Add regression coverage asserting that concurrent supported writers cannot leave objects in a deleted bucket; the S3-only writer tests do not establish this property (**§14.6–§14.7**).; **DeleteObject retries discard the original bucket incarnation.** `crates/server/src/lib.rs:874` obtains a fresh pin on every retry, and the conflict branch at `crates/server/src/lib.rs:891` continues whenever the object name exists again. A delayed request can consequently cross a bucket deletion/recreation and remove an object belonging to the replacement bucket, despite the new incarnation field. This weakens namespace integrity under **§14.4 core Tampering** and the incarnation defence in **§14.5 Object or upload stranded in a deleted bucket** (ADR-0046 decisions 2, 4–5). Retain the original bucket identity across retries and refuse an incarnation change. Add a held-DeleteObject regression spanning replacement of both bucket and object, asserting that the replacement survives; the current recreation test explicitly excludes this case (`crates/server/tests/s3_bucket_delete.rs:2569`; **§14.6–§14.7**).; T4 batched multi-pass rubric review (3x codex, union, triaged) FAILED (gating) — review-branch: 2 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_1224/review-. Deferred, not addressed here: 7 finding(s) that need human judgment, held in deferred-findings.json for the human at handover — not build work
- Failing gate: T4 batched multi-pass rubric review (3x codex, union, triaged) — review-branch: 2 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_1224/review-
- Full previous attempt preserved in `iteration-v2/` (patch.diff, build-notes.md, SUMMARY.md, check-*).
- Address the above; do NOT re-attempt the rejected approach unchanged. Satisfy the brief's Success criterion (the end result).

## Iteration 3 — carry-forward (from the previous attempt)
- Sign-off rationale: Core fence protocol is solid (31 tests red->green, mutations caught, three reviewers could not break it); the blocker is design, not code. 1. ADR-0046 conflict (gating T4 fail): the persisted `incarnation` field breaks decision 2 ("name and creation time, nothing else"), and taking over any fence (including a live one) departs from decision 5. The brief put a superseding ADR out of scope, so no code round can clear this. Re-plan must choose: (a) keep the record shape and put per-creation identity under a separate key that writers also require (decision 2 says new per-bucket state MUST live under separate keys), or (b) a first slice that carries a superseding ADR for the incarnation and take-over rule. 2. Size: 179 KB/12 prod files -> 250 KB/14 -> 296 KB/18, past the 15-file threshold. Consider the planner's own fallback split: bucket identity (+ its ADR or separate key) first, then DeleteBucket. 3. Carry into the next brief: Complete/Abort replays after the bucket is deleted answer 200/204 instead of 404 NoSuchBucket (gateway never reads the bucket record there) - add the bucket check and a test before the reaper runs. Decide whether upload sessions bind to the bucket identity (replay into a re-created bucket), or leave it as a follow-up. 4. Revisit whether writes hitting a bucket mid-delete should get a retryable answer (409 OperationAborted) instead of the final-looking 404 NoSuchBucket. 5. Keep from this round: spawned delete task (hang-up safe), buffered PUT and `wyrd put` honouring the fence, DeleteObject pinning the first bucket read across retries, D2 reverse-race tests.
- Sign-off session carry-forward (captured live, before §9 flattened it):
  Core fence protocol is solid (31 tests red->green, mutations caught, three reviewers could not break it); the blocker is design, not code.
  1. ADR-0046 conflict (gating T4 fail): the persisted `incarnation` field breaks decision 2 ("name and creation time, nothing else"), and taking over any fence (including a live one) departs from decision 5. The brief put a superseding ADR out of scope, so no code round can clear this. Re-plan must choose: (a) keep the record shape and put per-creation identity under a separate key that writers also require (decision 2 says new per-bucket state MUST live under separate keys), or (b) a first slice that carries a superseding ADR for the incarnation and take-over rule.
  2. Size: 179 KB/12 prod files -> 250 KB/14 -> 296 KB/18, past the 15-file threshold. Consider the planner's own fallback split: bucket identity (+ its ADR or separate key) first, then DeleteBucket.
  3. Carry into the next brief: Complete/Abort replays after the bucket is deleted answer 200/204 instead of 404 NoSuchBucket (gateway never reads the bucket record there) - add the bucket check and a test before the reaper runs. Decide whether upload sessions bind to the bucket identity (replay into a re-created bucket), or leave it as a follow-up.
  4. Revisit whether writes hitting a bucket mid-delete should get a retryable answer (409 OperationAborted) instead of the final-looking 404 NoSuchBucket.
  5. Keep from this round: spawned delete task (hang-up safe), buffered PUT and `wyrd put` honouring the fence, DeleteObject pinning the first bucket read across retries, D2 reverse-race tests.
- Failing gate: T4 batched multi-pass rubric review (3x codex, union, triaged) — review-branch: 1 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_1224/review-
- Full previous attempt preserved in `iteration-v3/` (patch.diff, build-notes.md, SUMMARY.md, check-*).
- Address the above; do NOT re-attempt the rejected approach unchanged. Satisfy the brief's Success criterion (the end result).
