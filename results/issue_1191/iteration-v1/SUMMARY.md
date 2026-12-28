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
- C4 per-fix red->green: this patch's test red pre-fix, green post-fix: pass — run-verify.sh: PASS — red without the fix, green with it (4 test(s) ran, 1 red without the fix).
- C4 diff coverage: changed lines executed by the patch's tests: pass — diff coverage 96.2% — 77 of 80 instrumentable changed lines executed (floor 80%); 80 of 276 changed lines were instrumen
- C5 surviving mutants on the bundle diff (cargo mutants --in-diff): pending — deferred to the settled round (rounds = "settled")

## 4. Conformance (Check — stack)
- T1 Structure: none — (no gate configured)
- T2 Shape: none — (no gate configured)
- T3 Runtime: none — (no gate configured)
- T4 batched multi-pass rubric review (3x codex, union, triaged): pass — review-branch: 0 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_1191/review-
- T4 contribution artifacts complete (user-impact opener + tracker id in both): deferred — pr-description.md not drafted yet — the substantive T4 audit of the contribution artifacts runs at publish
- T4 tikv feature compiles (crate + server selection arms): pass —     Finished `dev` profile [unoptimized + debuginfo] target(s) in 14.98s
- T5 Judgment: none — reviewer + human sign-off
- T5 judgment: → see §5.

## 5. Advisory review (artifact-only, decorrelated)
Reviewer ran without build-notes.md. Summary:

The #1191 patch meets the reviewed requirement to bound silent S3 request-body reads at 30 seconds with `400 RequestTimeout`, preserve application state, and permit clients that keep sending; no implementation defect was found.

| Item | Verdict | Basis |
|------|---------|-------|
| C1 Spec | PASS | The ten operations have falsifiable timeout, state-preservation, and continued-progress criteria, with lease expiry and other transport phases explicitly excluded (`brief.md:21`, `brief.md:35`, `brief.md:70`). |
| C2 Reproduction (red pre-fix) | PASS | Independently stashing the tracked fix while retaining the new regression reproduced all 17 unanswered clients after 60 seconds; the other three tests passed (`reviewer-red.log:18`, `reviewer-red.log:42`). |
| C3 Change | PASS | The changed surfaces match the body-read scope, preserve route-specific torn-body answers, and document the new public behavior (`crates/gateway-s3/src/dispatch.rs:55`, `crates/gateway-s3/src/dispatch.rs:377`, `docs/design/architecture/06-runtime-view.md:26`). |
| C4 Verification (red→green) | PASS | Restoring the identical patch turned the failing regression green: all four new tests and all 21 existing UploadPart tests passed; the gateway suite and validators also passed independently (`reviewer-restored-tests.log:29`, `reviewer-restored-tests.log:39`, `reviewer-validator-checks.log:244`). |
| C5 Causal adequacy | PASS | The real-socket failure disappears with the fix, while whole-request controls establish that the refused requests could otherwise change state and slow-client controls reject a total deadline; no capability-probe workaround was introduced (`crates/server/tests/s3_request_body_idle.rs:764`, `crates/server/tests/s3_request_body_idle.rs:795`, `crates/server/tests/s3_request_body_idle.rs:867`). |
| T1 Structure | PASS | A single transport boundary covers streaming and buffered handlers without widening gateway traits or duplicating the idle rule (`crates/gateway-s3/src/dispatch.rs:47`, `crates/gateway-s3/src/dispatch.rs:552`, `crates/gateway-s3/src/bulk_delete.rs:87`). |
| T2 Shape | PASS | Timeout failures remain distinguishable from torn and oversized input, including through the decoder wrapper; existing byte caps and error compatibility are retained (`crates/gateway-s3/src/bulk_delete.rs:69`, `crates/gateway-s3/src/bulk_delete.rs:100`, `crates/gateway-s3/src/error.rs:348`, `reviewer-restored-tests.log:34`). |
| T3 Runtime | PASS | Waiting reads use one Tokio clock, successful nonempty reads reset the bound, and completed body reads leave commit work outside it; real-socket progress and connection-release assertions pass (`crates/gateway-s3/src/multipart_body.rs:153`, `crates/gateway-s3/src/multipart_body.rs:185`, `crates/server/tests/s3_request_body_idle.rs:713`, `reviewer-restored-tests.log:39`). |
| T4 Contribution | NEEDS-HUMAN | Confirm the recorded affected-path prior-art search covers merged and closed/rejected work — the brief identifies the reverted total deadline, but the supplied target has one base commit, no remote, and none of the cited historical objects, so independent completeness cannot be established (`brief.md:91`, `reviewer-grounding.log:2`, `reviewer-grounding.log:11`). |
| T5 Judgment | PASS | The patch respects the scoped inactivity policy and settled deferrals: lease renewal (#1363), broader typed errors (#1218), concurrency limits (#1332), and non-body deadlines remain separate decisions (`brief.md:70`, `crates/gateway-s3/src/dispatch.rs:377`, `docs/design/architecture/06-runtime-view.md:26`). |
| Validation — fitness-to-purpose | NEEDS-HUMAN | Accept the fixed 30-second body-inactivity policy and its explicit exclusions for Alpha — passing regressions establish behavior, while suitability for deployment and client expectations remains a human decision (`brief.md:21`, `brief.md:70`, `docs/design/architecture/06-runtime-view.md:26`). |

Source citations resolve under `$PDCA_TARGET` (`target/`); brief, gate, and reviewer-log citations resolve in this bundle. The target compiled successfully and accepted the reverse-patch check. All 14 affected files were hash-checked after `git stash pop` and match the supplied patched contents; no source changes remain from review.

Independent evidence supports the behavioral verdict:

- **Red→green — PASS.** Ran `cargo test --offline --locked -p wyrd-server --test s3_request_body_idle` with the patch, then with the tracked patch stashed and the new test retained. The baseline compiled and failed on the expected assertion, with all 17 clients unanswered; its other three tests passed (`reviewer-red.log:17`). After restoring the patch, ran the same target together with `--test s3_multipart_parts`: 4/4 and 21/21 passed (`reviewer-restored-tests.log:29`, `reviewer-restored-tests.log:39`). The assertions check timeout status/code, connection release, unchanged observable state, whole-request effects, and signed/chunked PUT plus buffered DeleteObjects progressing over 32 seconds.
- **Validators/scanners — PASS.** Independently ran the gateway suite (158/158), gateway Clippy with warnings denied, the shared-mutable-state scanner, and conformance (five valid and six invalid vectors); all succeeded (`reviewer-validator-checks.log:244`, `reviewer-validator-checks.log:253`, `reviewer-validator-checks.log:328`, `reviewer-validator-checks.log:331`). Formatting, spelling, docs lint, and whitespace checks also succeeded (`reviewer-static-checks.log:1`).
- **External dependencies — none undischarged for this criterion.** The declared loopback/redb/filesystem topology actually reproduced the failure and passed after the fix; it was not a code-read substitute or a fixture incapable of exhibiting the failure (`brief.md:29`, `brief.md:79`, `crates/server/tests/s3_request_body_idle.rs:102`, `reviewer-red.log:18`).

Frozen gate evidence is distinguished from those independent runs:

- **C4-ci — PASS on captured evidence.** The full CI wrapper was not rerun in this leaf. Its log shows actual formatting, Clippy/build/tests, docs rendering, dependency checks, conformance, statics, and DST execution, ending successfully (`gate-logs/C4-ci.log:6610`). The dependency checks report warnings and successful verdicts, not an unavailable-tool substitution (`gate-logs/C4-ci.log:5844`).
- **C4-verify — PASS, independently corroborated.** The frozen run records 17 expected baseline failures and four post-fix passes (`gate-logs/C4-verify.log:14`, `gate-logs/C4-verify.log:27`, `gate-logs/C4-verify.log:54`).
- **C4-diff-cov — PASS on captured evidence.** Coverage is 77/80 instrumentable changed lines (96.2%); 196 additional changed lines were unscored. This is not a claim that every changed line executed (`gate-logs/C4-diff-cov.log:223`, `gate-logs/C4-diff-cov.log:239`). The instance-scoped coverage wrapper was not rerun.
- **T4-batch-review — PASS on captured evidence.** Three recorded passes reported no findings; this review independently examined routing, error propagation, timing, state assertions, and the standing rubric (`gate-logs/T4-batch-review.log:10`).
- **T4-contribution — N/A.** `pr-description.md` is absent by design at Check; the substantive contribution audit is owed to the mandatory publish rerun, not human clearance (`gate-logs/T4-contribution.log:10`). The T4 human decision above concerns prior art only.
- **host-tikv — PASS on captured evidence.** Both requested feature Clippy checks completed successfully. This log establishes compilation/type checking, not execution against a live TiKV service (`gate-logs/host-tikv.log:2`, `gate-logs/host-tikv.log:213`).
- **C5-mutants — pending, no result claimed.** The matrix explicitly schedules mutation analysis for the settled round; the C5 judgment here rests on the independent behavioral evidence and source review (`check-gates.json:69`).

The prior-art investigation found the precise evidence limitation: the supplied target has only its synthetic base commit and no remote; the three historical commit IDs named in the brief are unavailable (`reviewer-grounding.log:2`). The brief does record a path-based search and the rejection of a total deadline (`brief.md:91`), and the patch conforms to that distinction. A human must confirm the historical search's completeness. No `INTEGRATION.md` was present in the supplied target (`reviewer-grounding.log:20`); the supplied standing rubric was applied, including its settled-deferral and DCO rules.

<!-- pdca:leaf-complete -->

### Advisory — adversary

# Adversarial review: issue 1191, s3-request-body-idle-bound

**Outcome: not refuted.** I re-ran the proof in both directions and found one input the patch's wording does not cover. It is contrived and changes nothing stored. No finding needs a human decision or a rebuild.

## What broke

- **"Never cuts off one that keeps sending" is not literally true for `Transfer-Encoding: chunked`** (`crates/gateway-s3/src/multipart_body.rs:7-10`, `docs/design/architecture/06-runtime-view.md:26`). `RequestBody::of` (`multipart_body.rs:133`) reads above hyper's chunked decoder, so transport framing bytes do not count as sending.
  - Failing case, run against the patched gateway: a signed DeleteObjects sent one data byte, then trickled the next chunk-size line one byte every 8 s. It was refused `400 RequestTimeout`, though it was never silent for more than 8 s. The same request with its framing sent in one write answered `200`.
  - The victim key was still there afterwards, so the request failed closed.
  - Reach is small. Single-shot PutObject requires a `Content-Length`, and `aws-chunked` framing does count as sending. UploadPart measured at the same layer before this patch.
  - Not raised as NEEDS-HUMAN: no ordinary client sends this way. If the text is touched again, "body bytes" is more exact than "bytes".

## What I tried and could not refute

- **Red→green evidence.** In a scratch copy, the new test passed 4 of 4 with the fix (32 s). With only `crates/gateway-s3` reverted it failed by assertion, 17 of 17 silent clients unanswered after 60 s. That matches `gate-logs/C4-verify.log`. The other three tests pass on the base too, as the file says: they are controls, not evidence of the fix.
- **Production path.** The test drives the real router, SigV4 verifier, decoder and write path over loopback sockets (`crates/server/tests/s3_request_body_idle.rs`). `the_same_requests_sent_whole_are_served` shows each mutating request does change state when sent whole, so "nothing changed" is not vacuous.
- **A route that escapes the bound.** `dispatch` wraps the body once, before routing (`crates/gateway-s3/src/dispatch.rs:55`), and every handler takes `RequestBody`. I found no other reader of the raw body in the crate's production code.
- **Other stall shapes, run against the patched gateway.** Both of these answered `400 RequestTimeout` at 30 s and closed the connection:
  - a head with no body byte at all;
  - a chunked body whose last chunk never comes.
- **Requests that never read the body.** A PUT to an absent bucket and a GET that declares a body answered in about 8 ms and closed the connection.
- **A slow store mistaken for a silent client.** `stream_write_data` awaits each read to completion before it stores a chunk (`crates/core/src/write.rs:874`), so no armed bound runs while a chunk is being written.
- **Stalls in the `aws-chunked` trailer section.** By reading, not by a run: every decoder read goes through `fill_bounded`, which wraps the source error where `request_body_error` looks for it (`crates/gateway-s3/src/error.rs:348`).
- **Torn-body answers.** Status and code are pinned per route by `a_torn_body_keeps_each_routes_answer`, which passes before and after the fix. The `aws-chunked` client message is the same text in both classifier arms.
- **Weak unit tests.** `C5-mutants` is still pending, so I ran one narrow sweep over `RequestBody*` and `buffer_capped`: 39 mutants, 12 caught, 27 unviable, none survived. It does not replace the gate's sweep of the whole diff.
- **Leftovers.** No `deferred: #1191` marker remains, and I found no other text still saying the wait is unbounded.

## Limits of this pass

- I did not re-run the full `cargo xtask ci`. The UploadPart results come from `gate-logs/C4-ci.log`, where its stalled and slow-body tests both pass.

<!-- pdca:leaf-complete -->

### Advisory — code-review

No findings. The diff is clean on both review lenses: introduced correctness bugs and actionable reuse, simplification, or efficiency concerns.

Reviewed the source at `$PDCA_TARGET` and the frozen gate evidence. The shared body wrapper preserves the existing idle-timer behavior and route-specific torn-body responses; the new tests exercise stalled requests, unchanged state, complete requests, and slow clients. No tests were rerun in this read-only review.

<!-- pdca:leaf-complete -->

### Advisory — security-review

Assets: gateway availability, object/chunk integrity, metadata/namespace and commit point; boundaries: Internet clients → S3 gateway (L1), and L1 → storage/metadata.

No implementation-level security weakening found. The patch strengthens resistance to silent request bodies while preserving authentication-before-read, size and integrity checks, and failure-before-publication/deletion. It introduces no dependency, unsafe code, or additional sensitive error detail.

- Threat-model currency — `crates/gateway-s3/src/dispatch.rs:55` extends the shared 30-second transport-idle defence to every body-reading route, but `docs/design/architecture/14-threat-model.md:113` (§14.5 Write-path DoS / resource exhaustion) still describes only admission controls, and `docs/design/architecture/14-threat-model.md:141` (§14.7 Threat → test map) omits this defence's coverage. Record the expanded mitigation, link the updated runtime description at `docs/design/architecture/06-runtime-view.md:26`, and map the existing regression at `crates/server/tests/s3_request_body_idle.rs:728`. Describe its body-read scope accurately: this is an inactivity bound, not a total request deadline.

Abuse-case coverage checks timeout responses, released connections and unchanged object/bucket/upload state; successful complete-body and slow-client controls prevent vacuous success. Frozen `gate-logs/C4-verify.log` records all 17 stalled cases failing before the fix and all four tests passing afterward; `gate-logs/C4-ci.log` also records the existing UploadPart and timer regressions passing. Review was read-only; no builds or tests were run.
<!-- pdca:leaf-complete -->

### Finding triage — shadow mode, does not route (docs/finding-triage.md)

**Would:** stop-for-human — 1 HUMAN finding\(s\).  
**Today's rule (auto-iterate, as `pdca flow` applies it) decides:** rebuild.  
**Success criterion met (model's view):** yes.

| Type | Prio | Finding | Where | Source |
|---|---|---|---|---|
| IMPL | P3 | The idle bound counts only decoded body bytes, so a Transfer-Encoding: chunked client that trickles framing bytes without body bytes is refused 400 RequestTimeout, while the docs say a client that keeps sending is never cut off. | crates/gateway-s3/src/multipart\_body.rs:7 | check-advisory-adversary |
| IMPL | P3 | The threat model \(§14.5 write-path DoS and the §14.7 threat-to-test map\) does not record the new 30 s request-body inactivity defence or its regression test. | docs/design/architecture/14-threat-model.md:113 | check-advisory-security-review |
| IMPL | P3 | A torn single-shot PutObject still answers 500 InternalError, kept on purpose through RequestBodyError::untyped\_if\_torn, where 400 IncompleteBody would be the better answer. | crates/gateway-s3/src/dispatch.rs | build-notes |
| IMPL | P3 | The module is still named multipart\_body.rs although it now serves every route, because run-verify.sh cannot revert a patch that renames a source file. | crates/gateway-s3/src/multipart\_body.rs | build-notes |
| HUMAN | P3 | The completeness of the prior-art search \(merged and closed/rejected work on crates/gateway-s3\) cannot be independently confirmed, because the review target has one synthetic base commit, no remote and none of the cited commits. | brief.md:91 | check-review \(T4 Contribution NEEDS-HUMAN\) |

Proposed follow-up issues (IMPL P3):

* Say 'body bytes' rather than 'bytes' where the request-body idle bound is described \(multipart\_body.rs, 06-runtime-view.md:26\)
* Record the S3 request-body idle bound in threat model §14.5 and map s3\_request\_body\_idle in §14.7
* Answer a torn single-shot PutObject with 400 IncompleteBody instead of 500 \(confirm #1218 covers it\)
* Rename gateway-s3 multipart\_body.rs to request\_body.rs \(and teach run-verify.sh to handle renames\)

Notes: The patch meets the success criterion. Every gating gate passes, and the reviewer independently reproduced red \(17/17 silent clients unanswered\) and green \(4/4 new tests, 21/21 UploadPart tests\). C5 mutants is pending for the settled round, and T4-contribution is deferred to publish. The §6 \[human\] row about storage-lease liveness in the slow-client criterion looks already addressed by the current brief: the criterion now says "never cut off by this bound", 'What this does not promise' assigns lease liveness to #1363, and the PutObject control must stay under one storage chunk, which the test honours \(24,000 bytes under a 64 KiB chunk\). The human can likely tick that row, but must still do so before accepting. The only item that needs human authority this round is confirming the prior-art search.

## 6. NEEDS-HUMAN — items the human must clear before sign-off
- [ ] T4 Contribution — Confirm the recorded affected-path prior-art search covers merged and closed/rejected work — the brief identifies the reverted total deadline, but the supplied target has one base commit, no remote, and none of the cited historical objects, so independent completeness cannot be established (`brief.md:91`, `reviewer-grounding.log:2`, `reviewer-grounding.log:11`).
- [ ] Validation — fitness-to-purpose — Accept the fixed 30-second body-inactivity policy and its explicit exclusions for Alpha — passing regressions establish behavior, while suitability for deployment and client expectations remains a human decision (`brief.md:21`, `brief.md:70`, `docs/design/architecture/06-runtime-view.md:26`).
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
- Iteration delta (if iterating): Auto-iterate (round 1): rebuilding for the implementation-level findings — T4 Contribution — Confirm the recorded affected-path prior-art search covers merged and closed/rejected work — the brief identifies the reverted total deadline, but the supplied target has one base commit, no remote, and none of the cited historical objects, so independent completeness cannot be established (`brief.md:91`, `reviewer-grounding.log:2`, `reviewer-grounding.log:11`).. Deferred, not addressed here: 1 finding(s) that need human judgment, held in deferred-findings.json for the human at handover — not build work
- By / date: auto-iterate / 2026-12-27

## 10. Act candidates (hints for the next Act review)
- Plan advisory: 1 finding(s); brief revised: yes (plan-advisory-*.md)
- (empty is the common case)
