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
- C4 per-fix red->green: this patch's test red pre-fix, green post-fix: pass — run-verify.sh: PASS — red without the fix, green with it (19 test(s) ran red).
- C4 diff coverage: changed lines executed by the patch's tests: pass — diff coverage 83.1% — 187 of 225 instrumentable changed lines executed (floor 80%); 225 of 617 changed lines were instru
- C5 surviving mutants on the bundle diff (cargo mutants --in-diff): pending — deferred to the settled round (rounds = "settled")

## 4. Conformance (Check — stack)
- T1 Structure: none — (no gate configured)
- T2 Shape: none — (no gate configured)
- T3 Runtime: none — (no gate configured)
- T4 batched multi-pass rubric review (3x codex, union, triaged): fail — review-branch: 4 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_1224/review-
- T4 contribution artifacts complete (user-impact opener + tracker id in both): deferred — pr-description.md not drafted yet — the substantive T4 audit of the contribution artifacts runs at publish
- T4 tikv feature compiles (crate + server selection arms): pass —     Finished `dev` profile [unoptimized + debuginfo] target(s) in 14.49s
- T5 Judgment: none — reviewer + human sign-off
- T5 judgment: → see §5.

## 5. Advisory review (artifact-only, decorrelated)
Reviewer ran without build-notes.md. Summary:

Review #1224: implement S3 DeleteBucket with a recoverable deletion fence honored by object and multipart writers, while preserving terminal-upload retirement and bucket-name reuse.

Advisory: two correctness defects and one missing required retirement case need builder iteration; the independent red→green rerun and affected validator checks pass. Source citations below are relative to `$PDCA_TARGET`; evidence paths are relative to this review directory.

| Item | Verdict | Basis |
|------|---------|-------|
| C1 Spec | PASS | The requested deletion, contention, recovery and retirement outcomes are explicit and falsifiable, with bounded scope and no declared external dependency; brief.md:19, brief.md:55, brief.md:91, brief.md:134. |
| C2 Reproduction (red pre-fix) | PASS | Removing the tracked fix while retaining the new test produces 19 assertion failures, including the original 400 InvalidRequest response, rather than a compilation failure; reviewer-evidence/red.log:421, crates/server/tests/s3_bucket_delete.rs:864. |
| C3 Change | PASS | The patch addresses the specified container operation and shared writer precondition, and updates the capability declaration and living architecture within the stated scope; crates/server/src/lib.rs:951, crates/core/src/metadata.rs:132, crates/validate/src/matrix.rs:327, docs/design/architecture/06-runtime-view.md:104. |
| C4 Verification (red→green) | PASS | Restoring the identical tracked diff yields 19/19 passing tests; all 138 affected validator tests and pinned-toolchain clippy pass independently; reviewer-evidence/green-restored.log:30, reviewer-evidence/validator-pinned.log:195, reviewer-evidence/clippy.log:249. |
| C5 Causal adequacy | NEEDS-HUMAN [impl] | Prevent writes pinned to a deleted bucket from becoming valid in a later incarnation—repeated creation timestamps can restore both existing preconditions; crates/server/src/container_delete.rs:126, crates/core/src/metadata.rs:135, crates/server/src/lib.rs:932. |
| T1 Structure | PASS | The protocol remains behind the narrow container seam, with one shared commit precondition covering the four writers; crates/gateway-core/src/lib.rs:562, crates/core/src/metadata.rs:132, crates/core/src/multipart/complete.rs:1956. |
| T2 Shape | PASS | Unsupported implementations still refuse explicitly, persisted fence state has a disjoint key, and the changed API/protocol is documented without editing the Accepted ADR; crates/gateway-core/src/lib.rs:567, crates/core/src/metadata.rs:115, docs/design/architecture/06-runtime-view.md:104. |
| T3 Runtime | FAIL | Destructive success is reachable before request integrity is established: DeleteBucket discards the body and payload verifier before invoking metadata deletion; crates/gateway-s3/src/dispatch.rs:197, crates/gateway-s3/src/bucket.rs:486. |
| T4 Contribution | FAIL | The required review disposition remains incomplete: the frozen batch reports four unresolved entries, independently grounded here as two distinct defects; gate-logs/T4-batch-review.log:13. Contribution-artifact auditing is separately N/A until publish. |
| T5 Judgment | NEEDS-HUMAN [impl] | Cover criterion F with actual staged parts—the aborted-upload test currently exercises only an empty upload, so its passing retirement cannot establish cleanup of the required staged-byte case; crates/server/tests/s3_bucket_delete.rs:1673, crates/server/tests/s3_bucket_delete.rs:569, brief.md:55. |
| Validation — fitness-to-purpose | NEEDS-HUMAN | Confirm that empty-bucket deletion, concurrent-delete retry behavior and name reuse meet the intended Alpha deployment needs after the findings are resolved—automated loopback checks do not replace that acceptance decision; docs/design/architecture/06-runtime-view.md:104. |

1. **Request integrity must precede bucket deletion (high).** The new dispatch arm passes neither `body` nor the verified payload mode to `delete_bucket`; the handler explicitly documents ignoring a body and directly calls `delete_container` (`crates/gateway-s3/src/dispatch.rs:197`, `crates/gateway-s3/src/bucket.rs:452`, `crates/gateway-s3/src/bucket.rs:486`). Thus this destructive operation has no application-level check that the declared body arrived intact or matched its signed digest. That violates the standing protocol-input rule (`AGENTS.md:176`). Apply the existing intact-body validation boundary before mutation, as CreateBucket does at `crates/gateway-s3/src/bucket.rs:343`, and cover rejected-input outcomes. This is source-confirmed; no malformed-request reproduction was performed. Three frozen batch entries describe this same defect and are counted once.

2. **Bucket identity can repeat after deletion (high).** The new successful delete removes both the marker and the fence (`crates/server/src/container_delete.rs:126`). Creation serializes only the name and `now_millis()` (`crates/server/src/lib.rs:932`; record shape at `crates/core/src/metadata.rs:96`). Those bytes need not differ between incarnations when the clock repeats a millisecond. The shared write precondition checks those bytes and fence absence, so it cannot distinguish the later incarnation (`crates/core/src/metadata.rs:135`). Preserve an incarnation distinction independent of clock uniqueness and add deterministic coverage of repeated timestamps and outstanding writers. Existing D2 tests hold the deletion fence while the writer resumes (`crates/server/tests/s3_bucket_delete.rs:1257`); they do not cover identity reuse after the fence is removed. This is a source-grounded concurrency defect, not a separately reproduced failure.

3. **Criterion F's staged-byte case is untested (medium).** The aborted-upload leg calls Create immediately followed by Abort, without UploadPart (`crates/server/tests/s3_bucket_delete.rs:1673`). Its helper runs the record-only reconciliation path with no fleet inputs (`crates/server/tests/s3_bucket_delete.rs:552`, `crates/server/tests/s3_bucket_delete.rs:569`). The test genuinely proves session deletion, one admission-slot release and name reuse for that empty upload; it cannot establish the brief's required case with staged bytes (`brief.md:56`). Extend the fixture to retain real staged parts through bucket deletion and exercise their existing retirement path, checking cleanup and exactly one slot release. This is an evidence gap, not a claim that production retirement fails.

The independent verification used the disposable target, whose local base commit is `a6fb709` (its subject records original base `ee3a0114b11cca13b36c9a99eff0b6b85645e466`). Both the red leg and restored green leg ran `cargo test --offline -p wyrd-server --test s3_bucket_delete` from that target on pinned Rust 1.96.0. The tracked diff restored byte-for-byte, and `git apply --reverse --check patch.diff` succeeded against the restored tree, including the added files. No target-state caveat applies. The implementation and submitted tests were not edited.

Additional independent checks passed: the three changed validator suites (30 capability-matrix, 58 client-smoke and 50 loopback tests), clippy with warnings denied across all targets of the five changed Rust crates, workspace formatting, typos and documentation lint. Results are in `reviewer-evidence/validator-pinned.log:75`, `reviewer-evidence/validator-pinned.log:139`, `reviewer-evidence/validator-pinned.log:195`, `reviewer-evidence/clippy.log:249` and `reviewer-evidence/docs-lint.log:1`. An initial formatting invocation outside the target selected a different toolchain without rustfmt; rerunning from the target with its pinned toolchain passed. That invocation error is not a patch defect.

The remaining gate evidence is adjudicated at its actual scope:

- **C4-ci — PASS, frozen evidence:** the log contains the workspace checks, docs render/link audit, dependency audits, conformance and DST execution, ending in all checks passed (`gate-logs/C4-ci.log:5875`). The instance wrapper was not independently rerun.
- **C4-verify — PASS, independently corroborated:** the frozen 19-red/19-green result agrees with the rerun (`gate-logs/C4-verify.log:179`).
- **C4-diff-cov — PASS, frozen evidence:** 187/225 instrumentable changed lines executed, 83.1%; 392 changed lines were unscored. This does not establish coverage of the missing scenarios (`gate-logs/C4-diff-cov.log:1588`).
- **C5-mutants — pending:** scheduled for the settled round; no mutation result or required fence-negation demonstration is credited from the supplied evidence (`check-gates.json:70`, `brief.md:68`).
- **T4-batch-review — FAIL:** its four entries reduce to findings 1 and 2 above, with no recorded rejection (`gate-logs/T4-batch-review.log:13`).
- **T4-contribution — N/A:** publication artifacts are absent by design; the substantive audit must rerun at publish (`gate-logs/T4-contribution.log:10`).
- **host-tikv — PASS, frozen compile evidence:** both requested feature clippy invocations finish successfully; this establishes compilation, not a running TiKV integration test (`gate-logs/host-tikv.log:114`, `gate-logs/host-tikv.log:213`).

Prior-art checking ran by all 16 affected file paths against merged `main` history, exhausting each path's history page, and against changed-file lists for the closed/unmerged PR search results (`reviewer-evidence/prior-art.json:1`). The only overlapping rejected work was [PR #647](https://github.com/getwyrd/wyrd/pull/647#issuecomment-5137104571), closed because its segmented-chunk-map change needed splitting; its overlap does not implement bucket deletion. No duplicate DeleteBucket implementation was identified. The local synthetic history alone was not treated as sufficient prior-art evidence.

The explicit seeded-DST deferral to #1226 remains settled (`crates/core/src/metadata.rs:133`, `crates/server/src/container_delete.rs:79`), as do the existing #513 header deferrals. The C5 capability-probe smell does not apply: fence checks enforce deletion state in the commit itself, rather than masking an eager capability-dependent side effect. No external build/service dependency was substituted with a shim; the rerun exercised the actual redb-backed gateway. The untested staged-byte fixture is the builder-fixable gap in finding 3.

<!-- pdca:leaf-complete -->

### Advisory — adversary

# Adversarial review — issue #1224 (DeleteBucket behind a deletion fence)

I rebuilt the patched tree in scratch and re-ran `crates/server/tests/s3_bucket_delete.rs`: 19/19 pass. Then I ran 12 hand mutations against that test file, plus two throwaway probe tests (scratch only, never written to the target).

- **The red→green evidence holds where it matters.** The gate's "19 tests ran red" (gate-logs/C4-verify.log) only shows the route answered `400` before the fix, so on its own it proves little. The mutations are stronger evidence. Removing `.require_absent(bucket_fence_key(bucket))` at `crates/core/src/metadata.rs:136` turns exactly the four (D2) tests red while (D1) stays green, which is the negation the brief asked for. The test also goes through the real gateway, using a store wrapper that holds commits (`crates/server/tests/s3_bucket_delete.rs:281-303`). Seven more mutants are caught:
  - dropping the fence check in Complete's validation (`complete.rs:1161`) or in its lost-flip re-read (`complete.rs:1787`);
  - Create ignoring the fence (`create.rs:414`);
  - the pin read skipping the fence (`metadata.rs:158`);
  - no take-over (`container_delete.rs:96`);
  - no token check on the removal step (3a) or on the release step (3b).

- NEEDS-HUMAN [impl] — **Nothing tests that a `Completing` upload keeps the bucket.** The check is at `crates/server/src/multipart.rs:817`. If it is changed to count only `Open` sessions as live, all 19 shipped tests still pass. I showed the concrete failure with a scratch probe:
  1. Hold a Complete just before its flip, so the session is `Completing`.
  2. Send `DELETE /photos`.
  3. On the real code the delete answers `409 BucketNotEmpty`, and the Complete then publishes.
  4. On the mutant the delete answers `204` and removes the record. The resumed Complete answers `404`, and its session is left `Open` with no bucket record: staged parts and an admission slot stranded, and the upload reappears if the name is created again.

  The brief says only `Open` and `Completing` block the delete, but (B) tests only `Open`. Add a (B) leg with a `Completing` session (the (D2) Complete hold already reaches that state).

- NEEDS-HUMAN [human] — **A dropped DELETE request leaves the bucket unable to take writes, and nothing clears it.** `container_delete::delete` (`crates/server/src/container_delete.rs:75-134`) is a plain future, and the server drops it when the client goes away. Probe: hold the delete right after its fence lands, then abort the client connection. The server's handler future was dropped (the hold's receiver was gone), and the fence stayed. After that:
  - `HEAD /photos` → `200`
  - `PUT /photos/k` → `404 NoSuchBucket`
  - `CreateBucket` would report that the bucket already exists.

  This lasts until someone sends `DELETE /photos`, which removes the bucket if it is empty. Nothing sweeps the fence, and no log or metric names it. The module doc (`container_delete.rs:39-43`) lists "a dropped request" as accepted, but ADR-0046 framed take-over around crashes (`0046-bucket-model-real-namespace.md:118-120`). A client timeout or Ctrl-C during steps 2–3 is a far more common trigger. The window is short (one dirent page, a full `mpu:` scan and one commit), so this is rare but it does not go away by itself. The ways out are design calls: detach the protocol from the request (which conflicts with the rubric's "spawned helper tasks are aborted on drop"), add a custodian sweep (which needs a clock lifecycle, ADR-0009), or accept it and document the operator remedy.

- NEEDS-HUMAN [human] — **The take-over rule departs from ADR-0046 decision 5.** `container_delete.rs:96` takes over *any* fence it finds, including a live one, so the *earlier* holder loses. The ADR's sketch says that for overlapping attempts "the loser's acquisition conflicts" (`0046-bucket-model-real-namespace.md:111-112`), and keeps take-over for a fence "orphaned by a crash" (`:118`). I could not break exclusivity: the token CAS on steps 3a and 3b holds, mutants M7–M9 are caught, and 8 racing deletes give exactly one `204`. The brief asks for any departure to be raised with the human. `06-runtime-view.md:104` explains the rule but does not call it a departure, and `build-notes.md` is withheld from me, so I cannot tell whether it was flagged. A human should confirm it counts as an "equivalent" under the ADR's [OPEN] item (`:158-160`).

- NEEDS-HUMAN [impl] — **Three surviving mutants, all untested paths in the new protocol.** Each leaves all 19 tests green:
  - (a) `container_delete.rs:196`: making `release_after` skip its release. The error-path cleanup the rubric's *Transactions* class asks for is written but never run. Diff coverage also lists `container_delete.rs:103,109,118,132,188-198` as MISS. A wrapper that fails the step-2 scan once should pin "`500` and no fence left".
  - (b) `container_delete.rs:145`: making `lost()` always answer `Superseded`. No test pins `404 NoSuchBucket` for a step-1 or step-3a loss after the record is gone; (E) accepts either answer.
  - (c) `container_delete.rs:157`: dropping the trailing `/` from the dirent prefix. Then `DELETE /photo` with `photos/x` present would answer `409`.

  (a) is the one worth a test before merge.

- NEEDS-HUMAN [impl] — **The trait contract does not match the implementation.** `crates/gateway-core/src/lib.rs:551-554` says an earlier delete that was taken over answers `Superseded` or `NoSuchContainer`. But `container_delete.rs:116` answers `NotEmpty` in that case, and `e_a_stopped_delete_is_taken_over_and_its_release_fails` asserts `409 BucketNotEmpty`. Fix the doc so it lists `NotEmpty` too.

- **Notes on the T4 blocking findings (gate-logs/T4-batch-review.log), for triage:**
  - *Delete and re-create with identical record bytes* (`container_delete.rs:126`). I tried to turn this into a real violation and could not:
    - A PUT or multipart Create whose commit lands after the re-create linearizes as a write into the new bucket, because its commit comes after the create.
    - A DeleteObject cannot match a new dirent's bytes.
    - A `Completing` session cannot survive a successful delete.

    In my reading this is not a breach of the invariant that no write lands while a delete holds the bucket.
  - *Body ignored on DELETE* (`dispatch.rs:197`, `bucket.rs:486`). The existing object DELETE does the same (`dispatch.rs:426-430`, never reads the body). This repeats an old pattern rather than adding a new defect; the human should decide whether to reject it on that basis or fix both.

- **Attacks I tried that did not succeed:**
  - Another write path skipping the fence. The buffered PUT pins no bucket (`crates/server/src/lib.rs:310`) but is not on the S3 path. Bulk DeleteObjects goes through `delete_object`. The reaper only rolls `Completing` back and never publishes.
  - A fence standing with no record. Every step-1 commit requires the record, and step 3a removes both in one batch.
  - Token collision. Even then, step 3a's record-plus-token CAS keeps "at most one `204`".
  - The lost-flip re-read racing a release. If the fence was already released, the Complete simply retries and publishes into a bucket that still exists.
  - Reads now ignoring the fence (`container_exists`). This matches the doc and the brief.

  The (D1)/(D2) answer of `404 NoSuchBucket` while a delete is checking a bucket that turns out non-empty is mandated by the brief and by ADR-0046 decision 5, so I did not raise it.

<!-- pdca:leaf-complete -->

### Advisory — code-review

- NEEDS-HUMAN [impl] — **DeleteBucket can mutate before validating the request body.** `crates/gateway-s3/src/dispatch.rs:197` drops both `body` and the verified payload mode when dispatching DELETE; `crates/gateway-s3/src/bucket.rs:486` then immediately calls the destructive seam. Consequently, an incomplete declared body, invalid chunk framing, or a payload digest mismatch can still remove the bucket. Pass the body and payload mode through and reuse `read_intact_body` (`crates/gateway-s3/src/multipart.rs:544`) with a bounded size before changing metadata. Add refusal tests that also assert the bucket and fence remain unchanged. This confirms and consolidates the duplicate body-validation findings in the frozen T4 log.

- NEEDS-HUMAN [impl] — **Delete/recreate can restore a stale writer's preconditions.** `crates/server/src/container_delete.rs:126` removes the record and fence, while `crates/core/src/metadata.rs:135` identifies the bucket solely by its marker bytes and an absent fence. The marker contains only name and `created_millis` (`crates/core/src/metadata.rs:96`, populated at `crates/server/src/lib.rs:932`). Recreating the same name at the same millisecond, or after a wall-clock rollback, can restore identical bytes. A PUT or multipart Create paused before its commit can then publish into the replacement bucket using its old pin. Ensure bucket incarnation identity cannot repeat and cover delete/recreate while a writer is held. This independently confirms the identity finding in the frozen T4 log.

- NEEDS-HUMAN [impl] — **The aborted-upload retirement test never creates the staged-byte obligation it is meant to cover.** `crates/server/tests/s3_bucket_delete.rs:1673` creates an upload and immediately aborts it without uploading any part. The subsequent session deletion and admission-count assertion therefore exercise empty-session cleanup; they can pass even if retirement of an aborted upload's bytes stalls after its bucket disappears. Stage a nonempty part before aborting, verify that retirement work exists when DeleteBucket succeeds, and assert that it drains before the session disappears and its admission slot is returned, with the bucket record still absent.

<!-- pdca:leaf-complete -->

### Advisory — security-review

Assets: metadata/namespace, commit integrity, bucket deletion fences, multipart retirement/admission state; boundaries: Internet → S3 gateway (L1) → metadata commit authority, and custodian retirement (L4).

- NEEDS-HUMAN [impl] — **DeleteBucket mutates before validating request integrity.** `crates/gateway-s3/src/dispatch.rs:197` discards the body and the payload-verification mode returned by SigV4, and `crates/gateway-s3/src/bucket.rs:486` immediately invokes deletion. Signature verification authenticates the claimed payload hash, not the delivered bytes (`crates/gateway-s3/src/sigv4.rs:45`). Consequently, a request with valid signed headers but a mismatched payload, incomplete declared body, or invalid streaming framing can reach the destructive operation. This weakens the Internet → L1 input boundary in **§14.2**, Gateway tampering protection in **§14.4**, and the SigV4 defence in **§14.5 External-principal impersonation**; it does not bypass header authentication. Validate the complete body with bounded size and waiting before mutation, using the existing payload-validation path. Add rejection tests asserting that malformed or unverifiable bodies leave both the bucket record and fence unchanged (**§14.6**); the new tests currently send correctly framed and signed requests (`crates/server/tests/s3_bucket_delete.rs:670`).

- NEEDS-HUMAN [impl] — **Bucket recreation can revive an old writer's existence pin.** The new removal deletes both marker and fence (`crates/server/src/container_delete.rs:126`), while creation serializes only the name and millisecond wall-clock timestamp (`crates/server/src/lib.rs:932`). Reusing a creation timestamp therefore restores identical marker bytes and an absent fence: `crates/core/src/metadata.rs:132` cannot distinguish the replacement bucket from the original, so a previously pinned PUT or multipart Create can publish into the replacement namespace. This becomes reachable with this diff's delete/recreate lifecycle and affects **§14.1 Metadata / namespace**, **§14.4 core Tampering**, and the commit-integrity defence in **§14.5 Torn write / half-commit observable** (ADR-0015; bucket-specific preconditions are owned by ADR-0046 decisions 4–5). Bind writers to a non-repeating bucket incarnation independent of display time. Add a regression asserting that an old pin remains invalid across recreation with an identical creation timestamp; the current writer-first tests exercise only a fence that remains present (`crates/server/tests/s3_bucket_delete.rs:1252`, `crates/server/tests/s3_bucket_delete.rs:1333`).

- **Threat-model currency:** `docs/design/architecture/06-runtime-view.md:104` introduces a metadata-held deletion token, takeover protocol and publication barrier, but `docs/design/architecture/14-threat-model.md:93` and `docs/design/architecture/14-threat-model.md:139` do not map this defence to ADR-0046 or its tests. Update **§14.1, §14.5 and §14.7** to describe the new fence and the deletion/publication threat, linking the existing race and takeover tests and retaining the settled seeded-DST deferral to #1226.

Reading review only; no build or tests run. Frozen C4 evidence records all 19 new tests passing and successful red/green verification. No additional weakening found in token-checked release/takeover, fail-closed emptiness reads, or terminal-session retirement; no dependency, TLS, unsafe-code or credential-disclosure change was identified.

<!-- pdca:leaf-complete -->

### Finding triage — shadow mode, does not route (docs/finding-triage.md)

Triage unavailable this round: ModuleNotFoundError: No module named 'anthropic'

## 6. NEEDS-HUMAN — items the human must clear before sign-off
- [ ] C5 Causal adequacy — Prevent writes pinned to a deleted bucket from becoming valid in a later incarnation—repeated creation timestamps can restore both existing preconditions; crates/server/src/container_delete.rs:126, crates/core/src/metadata.rs:135, crates/server/src/lib.rs:932.
- [ ] T5 Judgment — Cover criterion F with actual staged parts—the aborted-upload test currently exercises only an empty upload, so its passing retirement cannot establish cleanup of the required staged-byte case; crates/server/tests/s3_bucket_delete.rs:1673, crates/server/tests/s3_bucket_delete.rs:569, brief.md:55.
- [ ] Validation — fitness-to-purpose — Confirm that empty-bucket deletion, concurrent-delete retry behavior and name reuse meet the intended Alpha deployment needs after the findings are resolved—automated loopback checks do not replace that acceptance decision; docs/design/architecture/06-runtime-view.md:104.
- [ ] **Nothing tests that a `Completing` upload keeps the bucket.** The check is at `crates/server/src/multipart.rs:817`. If it is changed to count only `Open` sessions as live, all 19 shipped tests still pass. I showed the concrete failure with a scratch probe:
- [ ] **A dropped DELETE request leaves the bucket unable to take writes, and nothing clears it.** `container_delete::delete` (`crates/server/src/container_delete.rs:75-134`) is a plain future, and the server drops it when the client goes away. Probe: hold the delete right after its fence lands, then abort the client connection. The server's handler future was dropped (the hold's receiver was gone), and the fence stayed. After that:
- [ ] **The take-over rule departs from ADR-0046 decision 5.** `container_delete.rs:96` takes over *any* fence it finds, including a live one, so the *earlier* holder loses. The ADR's sketch says that for overlapping attempts "the loser's acquisition conflicts" (`0046-bucket-model-real-namespace.md:111-112`), and keeps take-over for a fence "orphaned by a crash" (`:118`). I could not break exclusivity: the token CAS on steps 3a and 3b holds, mutants M7–M9 are caught, and 8 racing deletes give exactly one `204`. The brief asks for any departure to be raised with the human. `06-runtime-view.md:104` explains the rule but does not call it a departure, and `build-notes.md` is withheld from me, so I cannot tell whether it was flagged. A human should confirm it counts as an "equivalent" under the ADR's [OPEN] item (`:158-160`).
- [ ] **Three surviving mutants, all untested paths in the new protocol.** Each leaves all 19 tests green:
- [ ] **The trait contract does not match the implementation.** `crates/gateway-core/src/lib.rs:551-554` says an earlier delete that was taken over answers `Superseded` or `NoSuchContainer`. But `container_delete.rs:116` answers `NotEmpty` in that case, and `e_a_stopped_delete_is_taken_over_and_its_release_fails` asserts `409 BucketNotEmpty`. Fix the doc so it lists `NotEmpty` too.
- [ ] **DeleteBucket can mutate before validating the request body.** `crates/gateway-s3/src/dispatch.rs:197` drops both `body` and the verified payload mode when dispatching DELETE; `crates/gateway-s3/src/bucket.rs:486` then immediately calls the destructive seam. Consequently, an incomplete declared body, invalid chunk framing, or a payload digest mismatch can still remove the bucket. Pass the body and payload mode through and reuse `read_intact_body` (`crates/gateway-s3/src/multipart.rs:544`) with a bounded size before changing metadata. Add refusal tests that also assert the bucket and fence remain unchanged. This confirms and consolidates the duplicate body-validation findings in the frozen T4 log.
- [ ] **Delete/recreate can restore a stale writer's preconditions.** `crates/server/src/container_delete.rs:126` removes the record and fence, while `crates/core/src/metadata.rs:135` identifies the bucket solely by its marker bytes and an absent fence. The marker contains only name and `created_millis` (`crates/core/src/metadata.rs:96`, populated at `crates/server/src/lib.rs:932`). Recreating the same name at the same millisecond, or after a wall-clock rollback, can restore identical bytes. A PUT or multipart Create paused before its commit can then publish into the replacement bucket using its old pin. Ensure bucket incarnation identity cannot repeat and cover delete/recreate while a writer is held. This independently confirms the identity finding in the frozen T4 log.
- [ ] **The aborted-upload retirement test never creates the staged-byte obligation it is meant to cover.** `crates/server/tests/s3_bucket_delete.rs:1673` creates an upload and immediately aborts it without uploading any part. The subsequent session deletion and admission-count assertion therefore exercise empty-session cleanup; they can pass even if retirement of an aborted upload's bytes stalls after its bucket disappears. Stage a nonempty part before aborting, verify that retirement work exists when DeleteBucket succeeds, and assert that it drains before the session disappears and its admission slot is returned, with the bucket record still absent.
- [ ] **DeleteBucket mutates before validating request integrity.** `crates/gateway-s3/src/dispatch.rs:197` discards the body and the payload-verification mode returned by SigV4, and `crates/gateway-s3/src/bucket.rs:486` immediately invokes deletion. Signature verification authenticates the claimed payload hash, not the delivered bytes (`crates/gateway-s3/src/sigv4.rs:45`). Consequently, a request with valid signed headers but a mismatched payload, incomplete declared body, or invalid streaming framing can reach the destructive operation. This weakens the Internet → L1 input boundary in **§14.2**, Gateway tampering protection in **§14.4**, and the SigV4 defence in **§14.5 External-principal impersonation**; it does not bypass header authentication. Validate the complete body with bounded size and waiting before mutation, using the existing payload-validation path. Add rejection tests asserting that malformed or unverifiable bodies leave both the bucket record and fence unchanged (**§14.6**); the new tests currently send correctly framed and signed requests (`crates/server/tests/s3_bucket_delete.rs:670`).
- [ ] **Bucket recreation can revive an old writer's existence pin.** The new removal deletes both marker and fence (`crates/server/src/container_delete.rs:126`), while creation serializes only the name and millisecond wall-clock timestamp (`crates/server/src/lib.rs:932`). Reusing a creation timestamp therefore restores identical marker bytes and an absent fence: `crates/core/src/metadata.rs:132` cannot distinguish the replacement bucket from the original, so a previously pinned PUT or multipart Create can publish into the replacement namespace. This becomes reachable with this diff's delete/recreate lifecycle and affects **§14.1 Metadata / namespace**, **§14.4 core Tampering**, and the commit-integrity defence in **§14.5 Torn write / half-commit observable** (ADR-0015; bucket-specific preconditions are owned by ADR-0046 decisions 4–5). Bind writers to a non-repeating bucket incarnation independent of display time. Add a regression asserting that an old pin remains invalid across recreation with an identical creation timestamp; the current writer-first tests exercise only a fence that remains present (`crates/server/tests/s3_bucket_delete.rs:1252`, `crates/server/tests/s3_bucket_delete.rs:1333`).
- [ ] C5 surviving mutants on the bundle diff (cargo mutants --in-diff) NEVER RAN — deferred to the settled round, which did not run on this patch; `pdca run <id>` runs it
- [ ] T4 batched multi-pass rubric review (3x codex, union, triaged) FAILED (gating) — review-branch: 4 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_1224/review-
- [ ] **Criterion D does not test the race the fix must close.** `brief.md:28-34` starts all writers after the delete holds its fence. An implementation that only reads the fence before writing could pass this scenario while allowing a writer that checked earlier to commit during deletion. The claimed invariant explicitly requires a fence-absence precondition in each commit (`brief.md:49-53`); the store contract says correctness rests on the in-commit re-check (`crates/traits/src/lib.rs:1262-1269`), and Complete's current flip pins only the session and bucket marker (`crates/core/src/multipart/complete.rs:1923-1926`). Add the opposite interleaving: pause each writer after its reads but before its publishing/removal commit, acquire and hold the deletion fence, then resume the writer and assert its mutation cannot land. Include Complete already approaching its flip, so the required lost-flip classification is exercised too.
- [ ] **The capability update conflicts with the required smoke-test behavior and hides a validator decision.** `brief.md:71-73` requires moving DeleteBucket to supported while keeping `d_delete_bucket_answered_2xx_…` green. The smoke runner sends this probe only for `Expected::Unsupported` rows (`crates/validate/src/smoke.rs:969-976`). The named test requires that request to reach its relay and report `fatal: unexpected-support` (`crates/validate/tests/smoke_loopback.rs:3740-3747`, `:3773-3774`); marking the row supported skips the request. The classifier also reserves that verdict for the unsupported branch (`crates/validate/src/matrix.rs:914-921`, `:945-950`). Specify whether to preserve a separate invalid-name safety probe or replace the obsolete unsupported-operation assertion, and explicitly include the corresponding validator/test changes.
- [ ] **The required ADR edit violates the target's immutability rule.** `brief.md:70-71` says to mark ADR-0046's first `[OPEN]` item resolved in that document. Its frontmatter is already `status: Accepted` (`docs/design/adr/0046-bucket-model-real-namespace.md:4`). The immutability workflow forbids body changes to frozen documents even under its supersession exception (`.github/workflows/docs-immutability.yml:9-24`), consistent with `AGENTS.md:61-65`. Revise the destination to a living architecture document describing the selected implementation; use a new ADR if the decision itself changes.
- [ ] **The justification for excluding post-delete session handling is false.** `brief.md:69-76` blocks deletion only for `Open`/`Completing` sessions, then claims no sessions can remain in a deleted bucket. Abort retains an `Aborting` session, staged bytes and an admission slot until terminal cleanup (`crates/core/src/multipart/abort.rs:10-17`); `Completed` records also survive until their tombstone window and outstanding obligations permit deletion (`crates/custodian/src/reaper.rs:77-80`). An aborted upload with no object therefore satisfies this brief's emptiness rule while retaining a session. Distinguish live sessions from terminal retirement records in the scope, and require a deletion/recreation scenario demonstrating that existing retirement and admission-slot release still finish without the old bucket marker. This need not introduce a new custodian algorithm, but the case cannot be dismissed as impossible.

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
- Iteration delta (if iterating): Auto-iterate (round 1): rebuilding for the implementation-level findings — C5 Causal adequacy — Prevent writes pinned to a deleted bucket from becoming valid in a later incarnation—repeated creation timestamps can restore both existing preconditions; crates/server/src/container_delete.rs:126, crates/core/src/metadata.rs:135, crates/server/src/lib.rs:932.; T5 Judgment — Cover criterion F with actual staged parts—the aborted-upload test currently exercises only an empty upload, so its passing retirement cannot establish cleanup of the required staged-byte case; crates/server/tests/s3_bucket_delete.rs:1673, crates/server/tests/s3_bucket_delete.rs:569, brief.md:55.; **Nothing tests that a `Completing` upload keeps the bucket.** The check is at `crates/server/src/multipart.rs:817`. If it is changed to count only `Open` sessions as live, all 19 shipped tests still pass. I showed the concrete failure with a scratch probe:; **Three surviving mutants, all untested paths in the new protocol.** Each leaves all 19 tests green:; **The trait contract does not match the implementation.** `crates/gateway-core/src/lib.rs:551-554` says an earlier delete that was taken over answers `Superseded` or `NoSuchContainer`. But `container_delete.rs:116` answers `NotEmpty` in that case, and `e_a_stopped_delete_is_taken_over_and_its_release_fails` asserts `409 BucketNotEmpty`. Fix the doc so it lists `NotEmpty` too.; **DeleteBucket can mutate before validating the request body.** `crates/gateway-s3/src/dispatch.rs:197` drops both `body` and the verified payload mode when dispatching DELETE; `crates/gateway-s3/src/bucket.rs:486` then immediately calls the destructive seam. Consequently, an incomplete declared body, invalid chunk framing, or a payload digest mismatch can still remove the bucket. Pass the body and payload mode through and reuse `read_intact_body` (`crates/gateway-s3/src/multipart.rs:544`) with a bounded size before changing metadata. Add refusal tests that also assert the bucket and fence remain unchanged. This confirms and consolidates the duplicate body-validation findings in the frozen T4 log.; **Delete/recreate can restore a stale writer's preconditions.** `crates/server/src/container_delete.rs:126` removes the record and fence, while `crates/core/src/metadata.rs:135` identifies the bucket solely by its marker bytes and an absent fence. The marker contains only name and `created_millis` (`crates/core/src/metadata.rs:96`, populated at `crates/server/src/lib.rs:932`). Recreating the same name at the same millisecond, or after a wall-clock rollback, can restore identical bytes. A PUT or multipart Create paused before its commit can then publish into the replacement bucket using its old pin. Ensure bucket incarnation identity cannot repeat and cover delete/recreate while a writer is held. This independently confirms the identity finding in the frozen T4 log.; **The aborted-upload retirement test never creates the staged-byte obligation it is meant to cover.** `crates/server/tests/s3_bucket_delete.rs:1673` creates an upload and immediately aborts it without uploading any part. The subsequent session deletion and admission-count assertion therefore exercise empty-session cleanup; they can pass even if retirement of an aborted upload's bytes stalls after its bucket disappears. Stage a nonempty part before aborting, verify that retirement work exists when DeleteBucket succeeds, and assert that it drains before the session disappears and its admission slot is returned, with the bucket record still absent.; **DeleteBucket mutates before validating request integrity.** `crates/gateway-s3/src/dispatch.rs:197` discards the body and the payload-verification mode returned by SigV4, and `crates/gateway-s3/src/bucket.rs:486` immediately invokes deletion. Signature verification authenticates the claimed payload hash, not the delivered bytes (`crates/gateway-s3/src/sigv4.rs:45`). Consequently, a request with valid signed headers but a mismatched payload, incomplete declared body, or invalid streaming framing can reach the destructive operation. This weakens the Internet → L1 input boundary in **§14.2**, Gateway tampering protection in **§14.4**, and the SigV4 defence in **§14.5 External-principal impersonation**; it does not bypass header authentication. Validate the complete body with bounded size and waiting before mutation, using the existing payload-validation path. Add rejection tests asserting that malformed or unverifiable bodies leave both the bucket record and fence unchanged (**§14.6**); the new tests currently send correctly framed and signed requests (`crates/server/tests/s3_bucket_delete.rs:670`).; **Bucket recreation can revive an old writer's existence pin.** The new removal deletes both marker and fence (`crates/server/src/container_delete.rs:126`), while creation serializes only the name and millisecond wall-clock timestamp (`crates/server/src/lib.rs:932`). Reusing a creation timestamp therefore restores identical marker bytes and an absent fence: `crates/core/src/metadata.rs:132` cannot distinguish the replacement bucket from the original, so a previously pinned PUT or multipart Create can publish into the replacement namespace. This becomes reachable with this diff's delete/recreate lifecycle and affects **§14.1 Metadata / namespace**, **§14.4 core Tampering**, and the commit-integrity defence in **§14.5 Torn write / half-commit observable** (ADR-0015; bucket-specific preconditions are owned by ADR-0046 decisions 4–5). Bind writers to a non-repeating bucket incarnation independent of display time. Add a regression asserting that an old pin remains invalid across recreation with an identical creation timestamp; the current writer-first tests exercise only a fence that remains present (`crates/server/tests/s3_bucket_delete.rs:1252`, `crates/server/tests/s3_bucket_delete.rs:1333`).; T4 batched multi-pass rubric review (3x codex, union, triaged) FAILED (gating) — review-branch: 4 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_1224/review-. Deferred, not addressed here: 6 finding(s) that need human judgment, held in deferred-findings.json for the human at handover — not build work
- By / date: auto-iterate / 2026-12-13

## 10. Act candidates (hints for the next Act review)
- Plan advisory: 4 finding(s); brief revised: yes (plan-advisory-*.md)
- (empty is the common case)
