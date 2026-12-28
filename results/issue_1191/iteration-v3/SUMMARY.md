# Result — issue 1191 / s3-request-body-idle-bound

## 1. Spec (from brief.md)              ← Check verifies against THIS
- Defect: an S3 client that sends a request head and then stops sending its body holds a handler, a
  connection and its buffers until it disconnects. Nothing at the front door bounds that wait
  (`axum::serve`, `crates/gateway-s3/src/lib.rs:347-349`, has no timeout). Only UploadPart has a bound:
  `PartBody` (`crates/gateway-s3/src/multipart_body.rs`) fails a body that sends nothing for 30 s with
  `400 RequestTimeout`. Every other route that reads a body waits forever:
  - **PutObject**, all three payload forms: the raw stream at `crates/gateway-s3/src/dispatch.rs:374-378`.
    An `aws-chunked` PUT that declares more than it sends waits at the end too
    (`streaming.rs:474-479`).
  - **DeleteObjects**: `buffer_capped` at `bulk_delete.rs:175`.
  - **CopyObject**'s empty-body check: `copy.rs:408`.
  - **CreateBucket** and **DeleteBucket**: `read_intact_body` at `bucket.rs:356` and `:449`.
  - **CreateMultipartUpload, AbortMultipartUpload, ListParts, ListMultipartUploads**: `intact_body` at
    `multipart.rs:337`.
  - **CompleteMultipartUpload**: `read_capped` in `multipart_complete.rs:234`.
- Success criterion: on each of those ten operations, a signed client that sends the head and part
  of the declared body and then goes silent, keeping its connection open, is answered
  `400 RequestTimeout` once it has sent nothing for 30 s, and the request changes nothing: no object
  published or replaced, no key deleted, no bucket created or removed, no upload created, aborted or
  completed. A client that keeps sending, with gaps shorter than 30 s but a total longer than 30 s,
  is never cut off **by this bound**: shown by a slow PutObject whose body is smaller than one storage
  chunk, and a slow request on one buffered route, both of which succeed.
  RED on `origin/main` for all ten (no answer ever comes), GREEN with the fix.
- Repo + branch target: getwyrd/wyrd @ main
- Scope: bound how long every S3 route other than UploadPart waits on a client that has stopped
  sending its body, by the rule and the 30 s value UploadPart already uses. Included:
  - **One rule, not two.** The routes and UploadPart must not end up with separate idle-timer
    implementations that can drift. UploadPart's behaviour and its tests stay as they are. Types may be
    renamed now that they serve more than parts.
  - **The answer is `400 RequestTimeout` on every route.** Several call sites turn any read error into
    something else: DeleteObjects answers `MalformedXML` for every `buffer_capped` error
    (`bulk_delete.rs:175-178`), and `BufferError::Read` becomes `IncompleteBody` in `multipart.rs`,
    `copy.rs` and `multipart_complete.rs`. A torn body keeps the answer each route gives today. On the
    `aws-chunked` path the decoder wraps the source's error in `IncompleteBody`. `error::classify`
    already looks inside that wrapper for `PartBodyError` (`error.rs:348-354`); keep that working.
  - **Existing caps stay** as they are: byte caps, declared lengths, decoded lengths.
  - Remove every `deferred: #1191` marker and the sentence beside it: `bucket.rs:352-355`, `:447`,
    `copy.rs:164-166`, `multipart.rs:333-336`, `multipart_complete.rs:235-238`,
    `streaming.rs:47-52`, `:474-477`, `:624-625`.
  - Living architecture: `06-runtime-view.md:26` ends by saying the wait has no deadline and is tracked
    in #1191. Also check the mention at `:106`. State the bound instead, and do not write that a slow
    upload always succeeds. /
  **out of scope:** a deadline on the request **head** or on an idle keep-alive connection; a limit on
  concurrent requests (#1332); keeping a PutObject's leases live between two filled chunks (#1363);
  a minimum transfer rate or a total time limit; making the bound
  configurable; bodies on routes that never read one (GET, HEAD, DeleteObject); the general
  typed-error question in #1218; response-side stalls.

## 2. Disposition claimed               ← sign-off confirms or overrides
- Outcome: likely-fix
- Confidence: medium
- Recommendation: (set by Do)

## 3. Correctness (Check — chain)
- C1 Spec: none — brief.md
- C2 Reproduction (red pre-fix): none — (no gate configured)
- C3 Change: none — patch.diff
- C4 Wyrd gate: cargo xtask ci (fmt/clippy/build/test/deny/conformance): pass — xtask ci: all checks passed
- C4 per-fix red->green: this patch's test red pre-fix, green post-fix: pass — run-verify.sh: PASS — red without the fix, green with it (4 test(s) ran, 2 red without the fix).
- C4 diff coverage: changed lines executed by the patch's tests: pass — diff coverage 97.5% — 79 of 81 instrumentable changed lines executed (floor 80%); 81 of 251 changed lines were instrumen
- C5 surviving mutants on the bundle diff (cargo mutants --in-diff): pending — deferred to the settled round (rounds = "settled")

## 4. Conformance (Check — stack)
- T1 Structure: none — (no gate configured)
- T2 Shape: none — (no gate configured)
- T3 Runtime: none — (no gate configured)
- T4 batched multi-pass rubric review (3x codex, union, triaged): pass — review-branch: 0 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_1191/review-
- T4 contribution artifacts complete (user-impact opener + tracker id in both): deferred — pr-description.md not drafted yet — the substantive T4 audit of the contribution artifacts runs at publish
- T4 tikv feature compiles (crate + server selection arms): pass —     Finished `dev` profile [unoptimized + debuginfo] target(s) in 14.82s
- T5 Judgment: none — reviewer + human sign-off
- T5 judgment: → see §5.

## 5. Advisory review (artifact-only, decorrelated)
Reviewer ran without build-notes.md. Summary:

Review #1191: bound S3 request-body inactivity to 30 seconds without cutting off progressing transfers or publishing incomplete requests — no patch defects found; fitness-to-purpose remains a human decision.

| Item | Verdict | Basis |
|------|---------|-------|
| C1 Spec | PASS | The ten-operation contract distinguishes transport inactivity from total transfer time and independent lease expiry, with observable response and state criteria (`brief.md:21`, `brief.md:35`). |
| C2 Reproduction (red pre-fix) | PASS | Independently stashing the fix produced two assertion failures: every specified route remained unanswered, including a PUT after chunk staging; both controls passed (`reviewer-red.log:22`, `reviewer-red.log:29`, `reviewer-red.log:49`). |
| C3 Change | PASS | All request-body consumers receive the shared bounded stream, and timeout errors retain their identity through buffering and decoding; the supplied patch matches the target (`crates/gateway-s3/src/dispatch.rs:54`, `crates/gateway-s3/src/error.rs:264`, `reviewer-scanners.log:3`). |
| C4 Verification (red→green) | PASS | Restoring the identical patch changed the independent run from two failures to four passes; 158 gateway tests, 21 UploadPart tests, and affected-crate Clippy also passed (`reviewer-green-restored.log:14`, `reviewer-gateway-tests.log:186`, `reviewer-uploadpart.log:29`, `reviewer-clippy.log:224`). |
| C5 Causal adequacy | PASS | Bounding the raw pending read removes the unbounded wait before buffering or decoding, while leaving commits outside the timer; no capability probe or load-time symptom guard was introduced (`crates/gateway-s3/src/multipart_body.rs:118`, `crates/gateway-s3/src/multipart_body.rs:170`). |
| T1 Structure | PASS | Gateway trait boundaries remain narrow, and the idle lifecycle uses one runtime clock without persisted timing state or helper tasks (`crates/gateway-s3/src/dispatch.rs:49`, `crates/gateway-s3/src/multipart_body.rs:37`, `crates/gateway-s3/src/multipart_body.rs:138`). |
| T2 Shape | PASS | The change preserves body caps and route-specific torn-body compatibility, and the living architecture accurately limits the promise for slow uploads (`crates/gateway-s3/src/bulk_delete.rs:99`, `crates/gateway-s3/src/dispatch.rs:565`, `docs/design/architecture/06-runtime-view.md:26`). |
| T3 Runtime | PASS | Real-socket tests establish timeout responses without publication, success with 36-second progressing bodies, and unchanged UploadPart behavior (`crates/server/tests/s3_request_body_idle.rs:745`, `crates/server/tests/s3_request_body_idle.rs:798`, `reviewer-green-restored.log:14`, `reviewer-uploadpart.log:29`). |
| T4 Contribution | PASS | Independent affected-path history and closed/unmerged PR checks confirm the prior total-deadline rejection; the frozen multi-pass review reports no findings (`reviewer-prior-art.json:19`, `reviewer-prior-art.json:1034`, `reviewer-prior-art.json:1367`, `gate-logs/T4-batch-review.log:10`). |
| T5 Judgment | PASS | The regression distinguishes inactivity from slow progress, compares actual stored state, and bounds client I/O while owning server-task lifetime; no builder-fixable concern remains (`crates/server/tests/s3_request_body_idle.rs:131`, `crates/server/tests/s3_request_body_idle.rs:422`, `crates/server/tests/s3_request_body_idle.rs:745`). |
| Validation — fitness-to-purpose | NEEDS-HUMAN | Confirm that a fixed 30-second inactivity policy and the stated exclusions fit intended deployments — passing wire tests cannot decide operational suitability, and separate lease limits remain tracked in #1363 (`brief.md:70`, `docs/design/architecture/06-runtime-view.md:26`). |

Source citations resolve inside `$PDCA_TARGET`; evidence citations resolve in this review directory. The disposable target matched the supplied patch, with no stale-target caveat. Stash/pop restored both the tracked diff and the untracked regression test byte-for-byte (`reviewer-stash.log:27`). No implementation files were edited.

Independent verification used the real Rust toolchain and loopback gateway with redb and FsChunkStore. `cargo test --offline --locked -p wyrd-server --test s3_request_body_idle` failed before the fix in 65.11 seconds and passed after restoration in 36.09 seconds. The fixture exhibits the forbidden failure on the base, so it is not a substitute environment that makes the regression impossible. The brief lists no external dependencies (`brief.md:79`).

Formatting, spelling, documentation lint/render/link checks, repository guards, and the shared-state scanner passed independently (`reviewer-scanners.log:1`, `reviewer-repo-guards.log:17`, `reviewer-statics.log:4`). The repository-guard command was `ci-dry-run`: its guards really ran, but its printed workspace build/test commands are not claimed as executed.

The remaining gate verdicts rest on their captured output, not on rerunning instance-scoped wrappers:

- **C4-ci — PASS:** the frozen log records the full workspace checks and DST suite completing successfully (`gate-logs/C4-ci.log:6614`). The full suite was not independently repeated.
- **C4-verify — PASS:** the captured red/green results agree with the independent rerun (`gate-logs/C4-verify.log:14`, `gate-logs/C4-verify.log:57`).
- **C4-diff-cov — PASS:** 79 of 81 instrumentable changed lines executed, 97.5%; 170 other changed lines were unscored, so this is not whole-diff coverage (`gate-logs/C4-diff-cov.log:210`, `gate-logs/C4-diff-cov.log:224`).
- **T4-batch-review — PASS:** three clean passes, with zero blocking or rejected findings (`gate-logs/T4-batch-review.log:10`).
- **host-tikv — PASS:** both feature-enabled Clippy commands completed; this establishes compilation, not a live TiKV integration run (`gate-logs/host-tikv.log:2`, `gate-logs/host-tikv.log:114`, `gate-logs/host-tikv.log:213`).
- **T4-contribution — N/A:** publication artifacts are intentionally not drafted at Check; their substantive audit must rerun at publish (`gate-logs/T4-contribution.log:10`).

C5-mutants is pending for the settled round and supplies no mutation-testing evidence here (`check-gates.json:73`).

The prior-art investigation checked merged history at the declared base by affected source directory and remaining affected file paths, plus actual changed filenames for all 28 closed/unmerged PRs returned. Only #647 overlaps, through unrelated segmented-map documentation. The recorded deadline introduction and revert confirm that inactivity, rather than total duration, is the required policy (`reviewer-prior-art.json:1216`, `reviewer-prior-art.json:1367`).

<!-- pdca:leaf-complete -->

### Advisory — adversary

# Adversarial review: issue 1191 / s3-request-body-idle-bound

**Result: the fix was not refuted.** One test weakness is worth fixing, and one doc sentence claims slightly too much.

## Findings

- NEEDS-HUMAN [impl] — `crates/server/tests/s3_request_body_idle.rs:556`: no test holds the bound to 30 s from above. The quiet legs only reject an answer that comes *before* `IDLE` (`waited < IDLE`), and otherwise accept anything within `PATIENCE`, 60 s (`:70`). The UploadPart test is also lower-bound only (`crates/server/tests/s3_multipart_parts.rs:2115`, cap 90 s at `:141`). **Concrete case, run:** I set `REQUEST_BODY_IDLE` (`crates/gateway-s3/src/multipart_body.rs:57`) to 55 s in a scratch copy. Everything still passed: gateway-s3 lib 158, server lib 105, `s3_multipart_parts` 21, `s3_request_body_idle` 4. The brief's criterion is an answer "once it has sent nothing for 30 s", so the green run proves "between 30 s and 60 s". An upper limit on `waited` in `Leg::fault` (for example `IDLE` plus 15 s) closes it. Low severity: the shipped constant is correct.

- `crates/gateway-s3/src/multipart_body.rs:13-14` and `docs/design/architecture/06-runtime-view.md:26` say the bound "never cuts off" a client that keeps sending. That is true of body bytes, not of HTTP `Transfer-Encoding: chunked` framing bytes, which hyper does not surface as body data. **Concrete cases, run:** a signed DeleteObjects with `Transfer-Encoding: chunked`, all gaps 12 s or less, was refused `400 RequestTimeout` at 30 s in two forms: (a) whole body, then `0\r\n`, then three trailer lines 12 s apart; (b) a chunk-size line whose extension arrives one byte per 12 s. The same request with its *data* sent in four chunks 12 s apart answered `200`. No rebuild is asked for on this alone: no ordinary client spreads one framing element over 30 s, and it is the rule UploadPart already had, which the brief told Do to reuse. If the file is touched anyway, "keeps sending body bytes" would be exact.

## Attempted, could not refute

- **Red to green, re-run independently.** With the fix: 4 passed in 36 s. With `crates/gateway-s3` put back to the base and the test kept: 2 failed, 2 passed. All 13 route legs were named as never answered, as was the PUT quiet past its first stored chunk (`s3_request_body_idle.rs:739`, `:797`). The failures are the asserted defect, not a compile error. The two that pass on the base are controls (slow client, torn body), so they show unchanged behaviour and not the fix.
- **Production path.** The test drives the real router, SigV4 check, decoder and write path over loopback. It has no mock of the body or the timer.
- **A route that escapes the bound.** `dispatch` wraps the body once, before auth and routing (`crates/gateway-s3/src/dispatch.rs:54`), and I found no other read of a request body in the crate.
- **Silent clients the tests do not cover, run over a socket.** `Expect: 100-continue` with no body byte ever sent: `100 Continue`, then `400 RequestTimeout` and close at 30.0 s. Requests answered without reading the body (bad signature `403`, absent bucket `404`, a listing sent with an unfinished body `200`): answered and closed within 2 ms.
- **A false stall while the gateway is busy.** `stream_write_data` awaits the body and the chunk write in sequence (`crates/core/src/write.rs`), so no read is left waiting, with its timer armed, during a slow chunk write.
- **Error mapping.** `torn_put` (`dispatch.rs:565`) keeps the base's `500 InternalError` for a torn single-shot PUT: the torn-body test passes on base and fix alike. `DeclaredLengthSource` passes the body's error on unwrapped, so its downcast works.
- **Markers.** No `deferred: #1191` is left under `crates/` or `docs/`.

## Limits of this pass

- `C5-mutants` is still `pending` in `check-gates.json`, so no mutation sweep has covered this diff. I ran only the one hand mutation above.
- I did not check an `aws-chunked` PutObject sent with `Transfer-Encoding: chunked` for the framing case in the second finding.
- `$PDCA_SCRATCH` was read-only in my sandbox, so the scratch build went under `$TMPDIR`. It has been removed.

<!-- pdca:leaf-complete -->

### Advisory — code-review

No findings on either lens: no introduced correctness bugs or actionable reuse, simplification, or efficiency issues identified in this diff.

Reviewed the shared body wrapper and routing (`crates/gateway-s3/src/multipart_body.rs:118`, `crates/gateway-s3/src/dispatch.rs:54`), error propagation, and regression assertions (`crates/server/tests/s3_request_body_idle.rs:728`). All source references were checked against `$PDCA_TARGET`.

Validation used the frozen gate evidence: CI passed; all four new tests passed; the two timeout regressions failed with production changes reverted; existing UploadPart tests passed. No builds or tests were rerun.

<!-- pdca:leaf-complete -->

### Advisory — security-review

Assets: gateway availability, bulk object data, metadata/namespace and commit-point integrity (§14.1, §14.4); boundary: untrusted Internet clients → access gateway (L1), before storage/metadata operations (§14.2).

No implementation-level weakening of a defence found. The shared transport-idle bound strengthens resource-exhaustion protection while preserving authentication-before-read, body caps, integrity checks and refusal before publication/deletion. It does not time out commits or change lease/GC rules. No dependency or feature expansion appears in the diff.

- Threat-model update — `crates/gateway-s3/src/dispatch.rs:54` extends the 30-second idle-body defence to every body-reading route, but `docs/design/architecture/14-threat-model.md:113` (§14.5 **Write-path DoS / resource exhaustion**) still describes only admission quota, rate and failure-domain room; its §14.7 test map (`docs/design/architecture/14-threat-model.md:142`) omits this protection. Record the newly generalized bound and link the existing regressions at `crates/server/tests/s3_request_body_idle.rs:728`, `crates/server/tests/s3_request_body_idle.rs:769` and `crates/server/tests/s3_request_body_idle.rs:812`. Preserve the scope documented in `docs/design/architecture/06-runtime-view.md:26`: body-read inactivity only, without promising a total deadline or successful slow uploads. This is a documentation finding, not a missing test or weakened defence.

Read-only review; no builds or tests run. Frozen C4 evidence records all four new integration tests passing, both stalled-body tests failing without the fix, and the existing UploadPart abuse cases passing.

<!-- pdca:leaf-complete -->

### Finding triage — shadow mode, does not route (docs/finding-triage.md)

**Would:** rebuild — 1 IMPL P0-P2 finding\(s\); 1 HUMAN finding\(s\) held for the handover.  
**Today's rule (auto-iterate, as `pdca flow` applies it) decides:** rebuild.  
**Success criterion met (model's view):** yes.

| Type | Prio | Finding | Where | Source |
|---|---|---|---|---|
| IMPL | P2 | No test bounds the timeout answer from above: the quiet legs reject only an answer that comes before 30 s, and they accept anything up to the 60 s PATIENCE cap. | crates/server/tests/s3\_request\_body\_idle.rs:556 | advisory adversary \(also §6 open item\) |
| IMPL | P3 | The module doc and the runtime-view doc say the bound never cuts off a client that keeps sending, but that holds only for body bytes, not for HTTP chunked-framing or trailer bytes. | crates/gateway-s3/src/multipart\_body.rs:13 | advisory adversary |
| IMPL | P3 | The threat model §14.5 \(write-path DoS\) and the §14.7 test map do not record the now-general 30 s request-body idle bound or its regressions. | docs/design/architecture/14-threat-model.md:113 | advisory security review |
| HUMAN | P3 | A deferred finding says the slow-client success promise depends on PutObject lease liveness, which lies outside the body-idle fix. | crates/core/src/write.rs:881 | §6 open items \(deferred finding from an earlier round\) |

Proposed follow-up issues (IMPL P3):

* Say 'keeps sending body bytes' in the idle-bound docs \(multipart\_body.rs, 06-runtime-view.md:26\)
* Record the generalized S3 request-body idle bound in threat model §14.5/§14.7

Notes: Every gating gate passes. The reviewer reproduced red→green on its own \(two failures before the fix, four passes after\), and three T4 review passes were clean. C5 mutants is pending for the settled round, so there is no mutation evidence yet; the adversary's 55 s hand mutation shows that the upper-bound gap is real. The builder flags one judgement call: a torn single-shot PutObject still answers 500 InternalError. That follows the brief's rule that a torn body keeps today's answer, so it is not listed as a finding, but the human may prefer 400 IncompleteBody \(see build-notes for the edit\). The patch is large \(108 KB, 14 files\) after 2 auto-iterations.

## 6. NEEDS-HUMAN — items the human must clear before sign-off
- [ ] Validation — fitness-to-purpose — Confirm that a fixed 30-second inactivity policy and the stated exclusions fit intended deployments — passing wire tests cannot decide operational suitability, and separate lease limits remain tracked in #1363 (`brief.md:70`, `docs/design/architecture/06-runtime-view.md:26`).
- [ ] `crates/server/tests/s3_request_body_idle.rs:556`: no test holds the bound to 30 s from above. The quiet legs only reject an answer that comes *before* `IDLE` (`waited < IDLE`), and otherwise accept anything within `PATIENCE`, 60 s (`:70`). The UploadPart test is also lower-bound only (`crates/server/tests/s3_multipart_parts.rs:2115`, cap 90 s at `:141`). **Concrete case, run:** I set `REQUEST_BODY_IDLE` (`crates/gateway-s3/src/multipart_body.rs:57`) to 55 s in a scratch copy. Everything still passed: gateway-s3 lib 158, server lib 105, `s3_multipart_parts` 21, `s3_request_body_idle` 4. The brief's criterion is an answer "once it has sent nothing for 30 s", so the green run proves "between 30 s and 60 s". An upper limit on `waited` in `Leg::fault` (for example `IDLE` plus 15 s) closes it. Low severity: the shipped constant is correct.
- [ ] C5 surviving mutants on the bundle diff (cargo mutants --in-diff) NEVER RAN — deferred to the settled round, which did not run on this patch; `pdca run <id>` runs it
- [ ] **The slow-client success criterion includes storage-lease liveness outside the stated fix.** `brief.md:25-26` promises that a client with gaps shorter than 30 s and a total longer than 30 s “still succeeds”; `brief.md:43-46` scopes the work to the gateway's body-idle bound. On the target, PutObject uses a 30 s pending-lease lifetime (`crates/server/src/lib.rs:129`), but renews leases at storage-chunk progress points, not on each transport delivery (`crates/core/src/write.rs:881`, `crates/core/src/write.rs:806`). An expired lease is refused even without a running reaper (`crates/core/src/metadata/pending.rs:287`), yielding `LeaseLapsed` (`crates/core/src/write.rs:807`). Thus an otherwise valid upload can keep sending bytes while taking more than 30 s to fill the next storage chunk after an earlier chunk was staged, and fail despite a correct inactivity bound. Revise the criterion to promise that this bound does not reject ongoing transport progress, and constrain the slow-send control at `brief.md:74` so existing lease expiry cannot decide its result. If unconditional end-to-end success is intended, declare the additional lease-liveness work or prerequisite explicitly.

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
- Iteration delta (if iterating): Auto-iterate (round 3): rebuilding for the implementation-level findings — `crates/server/tests/s3_request_body_idle.rs:556`: no test holds the bound to 30 s from above. The quiet legs only reject an answer that comes *before* `IDLE` (`waited < IDLE`), and otherwise accept anything within `PATIENCE`, 60 s (`:70`). The UploadPart test is also lower-bound only (`crates/server/tests/s3_multipart_parts.rs:2115`, cap 90 s at `:141`). **Concrete case, run:** I set `REQUEST_BODY_IDLE` (`crates/gateway-s3/src/multipart_body.rs:57`) to 55 s in a scratch copy. Everything still passed: gateway-s3 lib 158, server lib 105, `s3_multipart_parts` 21, `s3_request_body_idle` 4. The brief's criterion is an answer "once it has sent nothing for 30 s", so the green run proves "between 30 s and 60 s". An upper limit on `waited` in `Leg::fault` (for example `IDLE` plus 15 s) closes it. Low severity: the shipped constant is correct.. Deferred, not addressed here: 1 finding(s) that need human judgment, held in deferred-findings.json for the human at handover — not build work
- By / date: auto-iterate / 2026-12-27

## 10. Act candidates (hints for the next Act review)
- Plan advisory: 1 finding(s); brief revised: yes (plan-advisory-*.md)
- (empty is the common case)
