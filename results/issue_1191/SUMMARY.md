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
- C4 diff coverage: changed lines executed by the patch's tests: pass — diff coverage 97.5% — 79 of 81 instrumentable changed lines executed (floor 80%); 81 of 263 changed lines were instrumen
- C5 surviving mutants on the bundle diff (cargo mutants --in-diff): fail — 45 mutants tested in 12m: 5 missed, 24 caught, 14 unviable, 2 timeouts

## 4. Conformance (Check — stack)
- T1 Structure: none — (no gate configured)
- T2 Shape: none — (no gate configured)
- T3 Runtime: none — (no gate configured)
- T4 batched multi-pass rubric review (3x codex, union, triaged): pass — review-branch: 0 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_1191/review-
- T4 contribution artifacts complete (user-impact opener + tracker id in both): deferred — pr-description.md not drafted yet — the substantive T4 audit of the contribution artifacts runs at publish
- T4 tikv feature compiles (crate + server selection arms): pass —     Finished `dev` profile [unoptimized + debuginfo] target(s) in 15.19s
- T5 Judgment: none — reviewer + human sign-off
- T5 judgment: → see §5.

## 5. Advisory review (artifact-only, decorrelated)
Reviewer ran without build-notes.md. Summary:

No implementation defect found in #1191’s fix for S3 request bodies that stall beyond 30 seconds; fitness to purpose remains for human sign-off.

| Item | Verdict | Basis |
|------|---------|-------|
| C1 Spec | PASS | The acceptance contract distinguishes transport inactivity from total transfer duration, requires unchanged published state, and explicitly excludes the separate chunk-lease problem (`brief.md:21`, `brief.md:40`, `brief.md:70`). |
| C2 Reproduction (red pre-fix) | PASS | Independently stashing the tracked fix while retaining the new regression produced two assertion failures: all 13 route/payload cases and the PUT stalled after a stored chunk remained unanswered; slow and torn controls passed (`reviewer-rerun.log:278`, `reviewer-rerun.log:288`, `reviewer-rerun.log:307`). |
| C3 Change | PASS | The change stays within the approved body-read surface and preserves caps and existing torn-body responses; all 14 target file contents match the supplied patch (`crates/gateway-s3/src/bulk_delete.rs:99`, `crates/gateway-s3/src/dispatch.rs:565`, `reviewer-grounding.log:17`). |
| C4 Verification (red→green) | PASS | Restoring the fix independently made all four socket regressions pass; 158 gateway unit tests, 21 UploadPart tests, clippy, formatting, docs lint, statics and conformance also passed (`reviewer-rerun.log:349`, `reviewer-checks.log:193`, `reviewer-checks.log:224`, `reviewer-checks.log:474`, `reviewer-checks.log:482`). |
| C5 Causal adequacy | PASS | The previously unbounded transport wait now shares UploadPart’s rule before buffering or decoding; unchanged-state and slow-progress assertions establish the intended causal effect, with no capability-probe workaround (`crates/gateway-s3/src/dispatch.rs:54`, `crates/server/tests/s3_request_body_idle.rs:754`, `crates/server/tests/s3_request_body_idle.rs:821`). |
| T1 Structure | PASS | One private request-body abstraction owns the bound across every route, preserving gateway trait boundaries and avoiding independently drifting timers (`crates/gateway-s3/src/multipart_body.rs:108`, `crates/gateway-s3/src/dispatch.rs:54`). |
| T2 Shape | PASS | Buffered routes distinguish inactivity from truncation and oversize input, while the decoder’s direct error source retains the timeout classification (`crates/gateway-s3/src/bulk_delete.rs:91`, `crates/gateway-s3/src/error.rs:264`, `crates/gateway-s3/src/error.rs:348`). |
| T3 Runtime | PASS | The lifecycle uses Tokio’s clock consistently and resets on body progress; real 36-second transfers succeed, and the bound does not surround storage commits (`crates/gateway-s3/src/multipart_body.rs:140`, `crates/gateway-s3/src/multipart_body.rs:197`, `crates/server/tests/s3_request_body_idle.rs:838`, `reviewer-rerun.log:347`). |
| T4 Contribution | PASS | Base history was checked for every affected file and all 28 closed/unmerged PRs were checked by changed path; the rejected total deadline is not repeated, and living architecture states the remaining limits (`reviewer-affected-history.log:1`, `reviewer-closed-paths.log:1`, `reviewer-prior-art.log:11`, `docs/design/architecture/06-runtime-view.md:26`). |
| T5 Judgment | PASS | Earlier fixture-lifetime, unbounded-I/O and loose timing concerns are resolved; literal 30-second unit assertions and a socket upper limit protect the contract (`crates/server/tests/s3_request_body_idle.rs:134`, `crates/server/tests/s3_request_body_idle.rs:425`, `crates/server/tests/s3_request_body_idle.rs:559`, `crates/gateway-s3/src/tests.rs:522`). |
| Validation — fitness-to-purpose | NEEDS-HUMAN | Accept the fixed 30-second body-inactivity policy and the stated head/keep-alive, concurrency and large-upload lease exclusions for Alpha — functional checks pass, but deployment fitness remains a maintainer decision (`brief.md:70`, `docs/design/architecture/06-runtime-view.md:26`). |

The independent evidence supports the fix. The red run compiled and exercised the base over real loopback TCP, redb and filesystem chunks, then failed after 65.07 seconds. After `git stash pop`, the same four tests passed in 36.07 seconds. They assert `400 RequestTimeout`, connection closure, unchanged metadata for all 13 stalled cases, preservation of an existing object after a larger stalled PUT, successful slow transfers, and unchanged torn-body responses. The gateway unit suite also passed the precise 30-second timer assertion. No external dependency named in the brief remains unexercised (`brief.md:79`; `reviewer-rerun.log:307`; `reviewer-rerun.log:349`; `reviewer-checks.log:108`).

The frozen gates have the following dispositions. Instance-scoped wrappers and their original worktrees were not used; the full supplied logs were read, with independent reruns distinguished above.

- **C4-ci — PASS, frozen evidence:** the log records formatting, lint/build/tests, documentation checks, dependency checks, conformance and DST, ending with all checks passed (`gate-logs/C4-ci.log:6618`). The complete workspace CI was not independently repeated.
- **C4-verify — PASS, independently corroborated:** the captured two failing pre-fix tests and four passing post-fix tests agree with the independent rerun (`gate-logs/C4-verify.log:14`, `gate-logs/C4-verify.log:60`).
- **C4-diff-cov — PASS, frozen evidence:** 79 of 81 instrumentable changed lines executed, 97.5%; 182 other changed production lines were unscored. This is not a claim of complete changed-line coverage (`gate-logs/C4-diff-cov.log:210`, `gate-logs/C4-diff-cov.log:225`).
- **C5-mutants — FAIL, advisory campaign result:** 5 missed, 24 caught, 14 unviable and 2 timeouts among 45 mutants (`gate-logs/C5-mutants.log:58`). The five misses replace CreateBucket, DeleteBucket or `read_intact_body` with unconditional results (`gate-logs/C5-mutants.log:15`, `gate-logs/C5-mutants.log:34`). Those operations are exercised by the server regression’s setup, stalled-route assertions and whole-request controls (`crates/server/tests/s3_request_body_idle.rs:175`, `crates/server/tests/s3_request_body_idle.rs:664`, `crates/server/tests/s3_request_body_idle.rs:748`, `crates/server/tests/s3_request_body_idle.rs:759`). The campaign’s one-second baseline does not include that 36-second regression. No production defect follows from these misses; the individual mutations were not independently rerun or claimed killed.
- **T4-batch-review — PASS, frozen evidence:** three recorded review passes report no findings (`gate-logs/T4-batch-review.log:10`).
- **T4-contribution — N/A:** publication artifacts are absent by design; their substantive audit is deferred to the mandatory publish rerun (`gate-logs/T4-contribution.log:10`).
- **host-tikv — PASS, frozen evidence:** the log records successful clippy compilation with the TiKV and server TiKV/etcd feature selections; it does not establish a live TiKV integration run, which this fix does not require (`gate-logs/host-tikv.log:2`, `gate-logs/host-tikv.log:213`).

Prior art is independently grounded in repository history. The [reverted total deadline](https://github.com/getwyrd/wyrd/commit/e6a7b0aea59e7fc7f86a1f2b0abf4a9417d5423d) explicitly assigns transport inactivity to #1191; [the earlier decoder fix](https://github.com/getwyrd/wyrd/commit/c8902170262084e028cdfc9a66390de1cfd8d0c9) requires the transport to end before publication. This patch preserves both decisions. The only affected-file overlap among closed/unmerged PRs is #647’s architecture text about segmented chunk maps, unrelated to body inactivity (`reviewer-prior-art.log:11`, `reviewer-closed-paths.log:219`).

Source citations refer to the supplied `$PDCA_TARGET`; artifact and log citations refer to this review directory. Every patch postimage matches the target, and the original uncommitted patch was restored with no remaining review stash (`reviewer-grounding.log:17`, `reviewer-rerun.log:335`). No implementation edits were made.

<!-- pdca:leaf-complete -->

### Advisory — adversary

# Adversarial review — issue 1191 / s3-request-body-idle-bound (round 4)

**Result: not refuted.** I attacked the red→green evidence, the fix and the gate claims, and found
no failing case. There is no NEEDS-HUMAN item. Everything marked "run" below was run in a scratch
copy of the target.

## The evidence

- **Red→green reproduces, and red for the right reason.** Run: with the fix, 4 of 4 pass in 36 s.
  With `crates/gateway-s3` put back to the base and the test kept, 2 of 4 fail by assertion. The
  message at `crates/server/tests/s3_request_body_idle.rs:748` names all 13 legs (ten operations,
  PutObject in four forms) as "not answered and closed within 60s". The two tests that pass on the
  base are the controls (slow client, torn body), as they should be. The test drives the real
  router, SigV4 check, decoder and write path over a socket, not a copy of them.
- **The round 3 finding is closed.** I tried to raise the bound without a test noticing. Run:
  `REQUEST_BODY_IDLE` (`crates/gateway-s3/src/multipart_body.rs:59`) at 31 s fails the
  virtual-clock test at `crates/gateway-s3/src/tests.rs:523`. At 50 s, both quiet-client tests fail
  with "not from 30s to 45s" (`crates/server/tests/s3_request_body_idle.rs:559`).
- **A total deadline would be caught.** This is the approach reverted in `e6a7b0a`. Run: with the
  reset at `crates/gateway-s3/src/multipart_body.rs:197` removed, every leg answers at 25 s and
  fails, and the slow-client control fails too.
- **The kept torn-body answers are really tested.** Run: bypassing `torn_put`
  (`crates/gateway-s3/src/dispatch.rs:565`) turns the single-shot PUT's `500 InternalError` into
  `400 IncompleteBody`, and `crates/server/tests/s3_request_body_idle.rs:886` fails.

## The fix

- **Inputs the patch's tests do not cover; none broke it.** All run over a socket. Each of these
  got `400 RequestTimeout` at about 30 s, and the object did not exist afterwards:
  - a PUT that leases a chunk, trickles for 25 s, then goes silent, so its lease lapses before the
    bound fires; the body's error is returned first (`crates/core/src/write.rs:875`)
  - an `aws-chunked` PUT over `Transfer-Encoding: chunked` whose last HTTP chunk never comes
  - a head with no body byte at all
  - an `aws-chunked` PUT of exactly one storage chunk that waits only for the transport's end
  - a stall on the second request of a keep-alive connection
- **A sender just inside the bound is served.** Run: a small PUT with two 29 s gaps answered `200`
  after 58 s.
- **No route found that reads the body around the bound.** The body is wrapped once, before
  authentication and routing (`crates/gateway-s3/src/dispatch.rs:54`), and `RequestBody::of` is the
  only production use of the raw body stream (`crates/gateway-s3/src/multipart_body.rs:122`). Run: a
  PUT to an absent bucket and a GET with a stalled body, neither of which reads the body, were
  answered and closed in under 0.1 s.
- **No call site still turns a stall into another error.** The four that buffer a body each have a
  `Stalled` arm: `crates/gateway-s3/src/bulk_delete.rs:191`, `copy.rs:409`, `multipart.rs:557` and
  `multipart_complete.rs:240`. None has a wildcard arm, so dropping it would not compile.
- **UploadPart did not regress.** Run: `s3_multipart_parts` 21 of 21, `wyrd-gateway-s3` lib 158 of
  158. This also covers the two lines the diff-coverage gate lists as missed
  (`crates/gateway-s3/src/multipart.rs:447` and `:478`): they are UploadPart's arms, which that gate
  did not run.

## The verdict and the docs

- **The architecture text claims no more than the code does.**
  `docs/design/architecture/06-runtime-view.md:26` says a slow upload may still fail on its leases
  (#1363), and that request heads and idle keep-alive connections have no such bound. The second
  point holds: `axum::serve` 0.8.9 sets no timer on its connection builder. No `deferred: #1191`
  marker is left in `crates/` or `docs/`.
- **Not settled here:** the `C5-mutants` row in `check-gates.json` is still `pending`. I ran four
  hand mutations, not a sweep, so they do not stand in for that gate.

<!-- pdca:leaf-complete -->

### Advisory — code-review

- No findings on either advisory lens: no introduced correctness bugs or actionable reuse, simplification, or efficiency issues identified. Reviewed the shared body wrapper (`crates/gateway-s3/src/dispatch.rs:54`), buffered and decoded error mappings (`crates/gateway-s3/src/multipart.rs:557`, `crates/gateway-s3/src/error.rs:348`), and regression timing assertions (`crates/server/tests/s3_request_body_idle.rs:548`).

Validation assessed from the supplied frozen gate logs: CI passed, all four new integration tests passed, both stalled-request tests failed with production changes reverted, and the existing 21 UploadPart tests passed. No tests were rerun and no target files were modified.

<!-- pdca:leaf-complete -->

### Advisory — security-review

Assets/boundaries: bulk chunk data, metadata/namespace and the commit point (§14.1); Internet → S3 gateway L1 → storage publication (§14.2), including gateway connection and buffer availability.

No weakened defence identified. The shared 30-second body-idle bound strengthens resource-exhaustion protection while preserving authentication before body reads, size and integrity checks, and refusal before publication or deletion. The diff adds no dependencies, features, unsafe code or sensitive disclosures.

- Threat-model currency — `docs/design/architecture/14-threat-model.md:113` (§14.5 **Write-path DoS / resource exhaustion**) still lists only admission quota, rate and failure-domain room; §14.7 has no mapping for the expanded silent-client defence. The patch applies that defence across body-reading routes at `crates/gateway-s3/src/dispatch.rs:54` and adds regression coverage at `crates/server/tests/s3_request_body_idle.rs:737`. Update the catalog and test map to describe the shared idle bound, its fail-closed outcome and its scope: body-read inactivity, excluding request headers, idle keep-alive connections and total transfer time. This is a documentation finding; the abuse-case tests exist.

Read-only verification: the frozen `gate-logs/C4-verify.log` records all four new tests passing and both stalled-request tests failing with production changes reverted. `gate-logs/C4-ci.log` records the existing UploadPart regressions and the new exact-duration unit test passing. No build or tests were run for this review.

<!-- pdca:leaf-complete -->

### Finding triage — shadow mode, does not route (docs/finding-triage.md)

**Would:** stop-for-human — 1 HUMAN finding\(s\).  
**Today's rule (auto-iterate, as `pdca flow` applies it) decides:** stop-for-human.  
**Success criterion met (model's view):** yes.

| Type | Prio | Finding | Where | Source |
|---|---|---|---|---|
| HUMAN | P2 | The slow-client success criterion may still be read as promising storage-lease liveness, which is outside the idle-bound fix; the §6 row still needs the human's confirmation. | brief.md:25-26 | open-items \(§6, deferred human finding\) |
| IMPL | P3 | The C5 mutation campaign missed 5 mutants that replace CreateBucket, DeleteBucket or read\_intact\_body with unconditional results. | gate-logs/C5-mutants.log:15 | C5 surviving mutants \(cargo mutants --in-diff\), non-gating |
| IMPL | P3 | The threat model's §14.5 write-path DoS catalog and §14.7 test map do not describe the new shared body-idle bound. | docs/design/architecture/14-threat-model.md:113 | check-advisory-security-review |
| IMPL | P3 | A torn single-shot \(signed or unsigned\) PutObject still answers 500 InternalError rather than 400 IncompleteBody. | crates/gateway-s3/src/dispatch.rs:565 | build-notes \(builder's 'for your decision'\) |

Proposed follow-up issues (IMPL P3):

* Include the slow socket regression in the mutants baseline, or add fast unit tests killing the bucket body-read mutants
* Document the S3 request-body idle bound in threat model §14.5 and the §14.7 test map
* Answer torn single-shot PutObject bodies with 400 IncompleteBody instead of 500 InternalError

Notes: All gating gates pass, the T4 batch review is clean, and the reviewer and adversary independently reproduced red→green over real sockets. They also confirmed the round-3 upper-bound gap is closed \(30–45 s over the wire, exactly 30 s on a virtual clock\). The only item that needs the human is the long-standing lease-liveness row in §6, which the revised brief text appears to answer and which needs a tick. The contribution check is deferred to publish. The remaining items are follow-ups and do not hold the round.

## 6. NEEDS-HUMAN — items the human must clear before sign-off
- [x] Validation — fitness-to-purpose — Accept the fixed 30-second body-inactivity policy and the stated head/keep-alive, concurrency and large-upload lease exclusions for Alpha — functional checks pass, but deployment fitness remains a maintainer decision (`brief.md:70`, `docs/design/architecture/06-runtime-view.md:26`).
- [x] **The slow-client success criterion includes storage-lease liveness outside the stated fix.** `brief.md:25-26` promises that a client with gaps shorter than 30 s and a total longer than 30 s “still succeeds”; `brief.md:43-46` scopes the work to the gateway's body-idle bound. On the target, PutObject uses a 30 s pending-lease lifetime (`crates/server/src/lib.rs:129`), but renews leases at storage-chunk progress points, not on each transport delivery (`crates/core/src/write.rs:881`, `crates/core/src/write.rs:806`). An expired lease is refused even without a running reaper (`crates/core/src/metadata/pending.rs:287`), yielding `LeaseLapsed` (`crates/core/src/write.rs:807`). Thus an otherwise valid upload can keep sending bytes while taking more than 30 s to fill the next storage chunk after an earlier chunk was staged, and fail despite a correct inactivity bound. Revise the criterion to promise that this bound does not reject ongoing transport progress, and constrain the slow-send control at `brief.md:74` so existing lease expiry cannot decide its result. If unconditional end-to-end success is intended, declare the additional lease-liveness work or prerequisite explicitly.

## 7. Proven / not proven
- Proven by which oracle: gates overall = pass (stub oracles).
- Unproven / needs manual run: anything flagged in §6.

## 8. Ready-to-ship attachments
- patch.diff
- tracker-comment.md     (ALWAYS, every tracker item)
- build-notes.md         (builder rationale — for the human, not the reviewer)

## 9. Check sign-off                     ← human completes Check here
- Disposition confirmed / overridden:
- Outcome: merged-wider
- Iteration delta (if iterating):
- By / date: Eduard Ralph / 2026-12-27

## 10. Act candidates (hints for the next Act review)
- Plan advisory: 1 finding(s); brief revised: yes (plan-advisory-*.md)
- (empty is the common case)
- Follow-up issue: add the 30 s S3 request-body idle limit to the threat model (§14.5 and the §14.7 test map).
- Follow-up issue: have the mutation check run `s3_request_body_idle`, or add fast unit tests that catch the 5 missed bucket / `read_intact_body` mutants.
- Follow-up issue: decide if a single-shot PutObject whose connection breaks should answer `400 IncompleteBody` instead of `500 InternalError` (`torn_put`, `dispatch.rs`).
