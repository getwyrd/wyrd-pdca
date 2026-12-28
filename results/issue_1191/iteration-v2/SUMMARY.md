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
- C4 per-fix red->green: this patch's test red pre-fix, green post-fix: pass — run-verify.sh: PASS — red without the fix, green with it (3 test(s) ran, 1 red without the fix).
- C4 diff coverage: changed lines executed by the patch's tests: pass — diff coverage 97.5% — 79 of 81 instrumentable changed lines executed (floor 80%); 81 of 247 changed lines were instrumen
- C5 surviving mutants on the bundle diff (cargo mutants --in-diff): pending — deferred to the settled round (rounds = "settled")

## 4. Conformance (Check — stack)
- T1 Structure: none — (no gate configured)
- T2 Shape: none — (no gate configured)
- T3 Runtime: none — (no gate configured)
- T4 batched multi-pass rubric review (3x codex, union, triaged): fail — review-branch: 3 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_1191/review-
- T4 contribution artifacts complete (user-impact opener + tracker id in both): deferred — pr-description.md not drafted yet — the substantive T4 audit of the contribution artifacts runs at publish
- T4 tikv feature compiles (crate + server selection arms): pass —     Finished `dev` profile [unoptimized + debuginfo] target(s) in 16.00s
- T5 Judgment: none — reviewer + human sign-off
- T5 judgment: → see §5.

## 5. Advisory review (artifact-only, decorrelated)
Reviewer ran without build-notes.md. Summary:

Review of #1191’s 30-second S3 request-body inactivity bound: independent red→green verification passes; two test-harness rubric violations still need builder fixes.

| Item | Verdict | Basis |
|------|---------|-------|
| C1 Spec | PASS | The ten operations, inactivity semantics, unchanged-state requirement, active-transfer controls and exclusions are explicit and falsifiable (`brief.md:21`, `brief.md:52`, `brief.md:79`). |
| C2 Reproduction (red pre-fix) | PASS | With tracked changes stashed and the new test retained, all 13 quiet-client cases across ten operations failed by assertion after 60 seconds; both controls passed (`reviewer-red.log:272`, `reviewer-red.log:293`; `crates/server/tests/s3_request_body_idle.rs:688`). |
| C3 Change | PASS | The supplied patch applies exactly to the disposable target and stays within the body-reading boundary, error preservation, regression tests and living documentation (`reviewer-target-state.log:4`; `crates/gateway-s3/src/dispatch.rs:54`, `crates/gateway-s3/src/dispatch.rs:565`). |
| C4 Verification (red→green) | PASS | Restoring the patch made all three integration tests pass in 36.07 seconds; scoped tests and validators also pass, with full CI supported separately by its frozen output (`reviewer-green.log:11`, `reviewer-checks.log:1`, `gate-logs/C4-ci.log:6613`). |
| C5 Causal adequacy | PASS | The demonstrated unbounded transport wait is addressed at the shared read boundary, with active transfers and commit execution preserved; the capability-probe smell-test does not fire (`crates/gateway-s3/src/multipart_body.rs:138`, `crates/gateway-s3/src/multipart_body.rs:195`, `crates/server/tests/s3_request_body_idle.rs:718`). |
| T1 Structure | PASS | Body-reading routes receive one timed stream before decoding or buffering, preserving the narrow gateway seams and a single Tokio clock for inactivity (`crates/gateway-s3/src/dispatch.rs:54`, `crates/gateway-s3/src/dispatch.rs:546`, `crates/gateway-s3/src/multipart_body.rs:149`). |
| T2 Shape | PASS | The living architecture states the bound and lease limitation; the new test forbids unsafe code, obsolete #1191 deferrals are gone, and formatting, documentation and hygiene checks pass (`docs/design/architecture/06-runtime-view.md:26`, `crates/server/tests/s3_request_body_idle.rs:25`, `reviewer-target-state.log:6`, `reviewer-checks.log:11`). |
| T3 Runtime | PASS | Quiet requests leave metadata unchanged, torn bodies retain their route’s existing answer, and all 21 existing multipart tests pass, including idle and slow-transfer controls (`crates/server/tests/s3_request_body_idle.rs:694`, `crates/server/tests/s3_request_body_idle.rs:776`, `reviewer-uploadpart-regression.log:30`). |
| T4 Contribution | FAIL | The required batch review still has two unique unresolved convention findings among three entries; affected-path merged and closed/rejected prior art is now independently confirmed (`gate-logs/T4-batch-review.log:13`, `AGENTS.md:221`, `reviewer-prior-art.log:3`, `reviewer-prior-art.log:10`). |
| T5 Judgment | NEEDS-HUMAN [impl] | Make the fixture own its server task and bound client connect/write waits — otherwise its lifetime and test deadline guarantees do not meet the standing rubric (`AGENTS.md:196`; `crates/server/tests/s3_request_body_idle.rs:108`, `crates/server/tests/s3_request_body_idle.rs:137`, `crates/server/tests/s3_request_body_idle.rs:424`, `crates/server/tests/s3_request_body_idle.rs:475`). |
| Validation — fitness-to-purpose | NEEDS-HUMAN | Accept the fixed 30-second inactivity policy and the stated head, concurrency and lease exclusions — functional tests establish behavior, while operational suitability remains an owner decision (`brief.md:70`, `docs/design/architecture/06-runtime-view.md:26`). |

Two implementation findings remain; neither establishes a production timeout defect:

- **P2 — Own the serving task through fixture teardown.** `start` discards its `JoinHandle`, while `Served` owns only the address, store and temporary directory. Dropping `Served` therefore cannot abort the helper before its chunk directory is removed. Retain an abort-on-drop task owner that also covers setup failure. This violates the explicit helper-task lifetime rule (`crates/server/tests/s3_request_body_idle.rs:108`, `crates/server/tests/s3_request_body_idle.rs:137`; `AGENTS.md:196`). The two batch findings at line 137 are one finding, counted once here.
- **P2 — Bound the client’s complete I/O lifecycle.** `send_paced` and `send_part` await connects and writes before `read_reply` starts its timeout, so a stalled setup or write can prevent the test’s bounded response check from being reached. Bound those operations while allowing the intentional 36-second pacing control to finish (`crates/server/tests/s3_request_body_idle.rs:424`, `crates/server/tests/s3_request_body_idle.rs:433`, `crates/server/tests/s3_request_body_idle.rs:476`, `crates/server/tests/s3_request_body_idle.rs:486`; `AGENTS.md:196`).

Independent evidence and gate accounting:

- **Behavior was executed with real loopback sockets.** Ran `cargo test --offline -p wyrd-server --test s3_request_body_idle` with production changes stashed, then again after `git stash pop`: 2 passed/1 failed before; 3 passed after. The test checks all 13 quiet-client cases, exact metadata snapshots, successful whole-request controls, 36-second active uploads and buffered deletion, and existing torn-body responses. The target was restored with the supplied patch still applied; there is no stale-target caveat (`reviewer-red.log:272`, `reviewer-green.log:11`, `reviewer-target-state.log:4`).
- **Scoped checks were independently rerun.** All 158 gateway tests and 21 multipart tests passed, as did gateway/server Clippy, formatting, whitespace, documentation lint/render, typos, cargo-machete, conformance, statics and the real repository guards invoked by `ci-dry-run`. The dry-run’s printed workspace build/test commands are not claimed as executed. An attempted standalone `deploy-guard` command was a reviewer invocation error: that check is internal to `ci`, whose frozen output shows it passing (`reviewer-gateway-unit.log:187`, `reviewer-uploadpart-regression.log:30`, `reviewer-checks.log:3`, `reviewer-checks.log:8`, `gate-logs/C4-ci.log:5895`).
- **Remaining executed gates were adjudicated from their frozen logs.** Full CI reports all checks passed; diff coverage reports 79/81 instrumentable changed lines executed, with 166 changed production lines unscored; both TiKV feature compilations finish successfully. These are frozen results, not independent full reruns (`gate-logs/C4-ci.log:6613`, `gate-logs/C4-diff-cov.log:209`, `gate-logs/C4-diff-cov.log:224`, `gate-logs/host-tikv.log:114`, `gate-logs/host-tikv.log:213`). The instance-scoped gate wrappers are not supplied in this target. No unmet external dependency or toolchain substitution supports the body-timeout evidence.
- **T4-contribution: N/A.** Publication artifacts are absent by design; their substantive audit must rerun at publish (`gate-logs/T4-contribution.log:10`). **C5-mutants remains pending for the settled round**, with no mutation result claimed here (`check-gates.json:69`).
- **Prior-art uncertainty is discharged.** Queried merged history at the exact base by the affected source directory and remaining affected paths, searched closed work by source path, and inspected complete changed-file lists for all 28 closed/unmerged search candidates. The total-deadline commit and its revert both touch `multipart.rs`; the only rejected candidate overlapping another changed path is unrelated segmented-map documentation. The current patch follows the transport-inactivity decision recorded in the [revert](https://github.com/getwyrd/wyrd/commit/e6a7b0aea59e7fc7f86a1f2b0abf4a9417d5423d) (`reviewer-prior-art.log:3`, `reviewer-prior-art.log:10`, `reviewer-prior-art.log:13`).

Source citations are relative to `$PDCA_TARGET`; evidence citations are relative to this review directory. No production or test implementation was edited during review.

<!-- pdca:leaf-complete -->

### Advisory — adversary

# Adversarial review: issue 1191 (advisory)

**Result: I tried to refute the evidence, the fix and the verdict, and could not.** No NEEDS-HUMAN items. The one blocking gate row (T4-batch-review) is about test hygiene, not the fix; see the last section.

I built a scratch copy of `$PDCA_TARGET`, re-ran the red→green proof there, and added a probe test for cases the patch's own test leaves out. Each of my runs is a single run.

## The evidence

- **The red→green proof reproduces.** With the fix, all 3 tests in `crates/server/tests/s3_request_body_idle.rs` pass (36 s). With `crates/gateway-s3` put back to the base and the test kept, `a_client_that_goes_quiet_is_timed_out_on_every_route_and_changes_nothing` (`crates/server/tests/s3_request_body_idle.rs:659`) fails by assertion. It names all 13 legs as "no answer 60s after its last byte". This matches `gate-logs/C4-verify.log`.
- **It tests production code, not a copy.** The requests go over a real socket through the router, SigV4, decoder and write path. The bound is applied once, at `crates/gateway-s3/src/dispatch.rs:54`, before any route is chosen. I found no route that still receives the raw `Body`.
- **The other two tests are controls, not proof of the fix.** `a_slow_client_that_keeps_sending_is_never_cut_off` (`:718`) and `a_torn_body_keeps_the_answer_of_its_route` (`:766`) pass on the base too. That is the right result: the torn-body one shows each route's status and error code are the same before and after the fix.

## The fix: inputs that could have broken it

- **A PutObject that stalls after a storage chunk is written: holds, but the patch does not test it.** Every PutObject leg sends about 1,000 bytes, so none stalls after the write path has leased and stored a chunk (`crates/core/src/write.rs:852`). I sent half of a 3 MiB body over an existing key, then went silent, in the signed, unsigned and `aws-chunked` forms. All three got `400 RequestTimeout` at about 30.0 s, and the old object was still served. The body's error comes back unwrapped (`crates/core/src/write.rs:875`), so the error mapping sees it.
  - Two `pending:` lease records were left in the store. That is the existing design for an abandoned upload, and nothing was published. It does mean the test's "no record in the store changes" holds only for bodies under one chunk. A leg like this would be a cheap addition if the file is reopened.
- **Keep-alive connections: hold.** Every request in the patch's test sends `connection: close`, so it does not show that the connection is released otherwise. Without that header, DeleteObjects and PutObject were answered at about 30.0 s and the server closed the socket straight away.
- **Other ways to stall: hold.** I tried a head with no body bytes, `Expect: 100-continue` with no body, and `Transfer-Encoding: chunked` stopping after one chunk or just before the last chunk. All got `400 RequestTimeout` at about 30.0 s.
- **A slow backend blamed on the client: could not construct it.** The timer starts only when a read finds nothing (`crates/gateway-s3/src/multipart_body.rs`, `poll_next`). `stream_write_data` awaits each read to completion and never leaves one half-polled while it writes a chunk, so a slow chunk write is not counted.
- **Lost error distinctions: none found.** All four callers of `buffer_capped` handle a stalled client separately (`bulk_delete.rs:191`, `copy.rs:409`, `multipart.rs:557`, `multipart_complete.rs:240`). `torn_put` (`dispatch.rs:565`) keeps the existing `500` for a torn single-shot PUT, which the brief asks for and #1218 owns.
- **UploadPart: unchanged.** Its stalled-body and slow-body tests pass in `gate-logs/C4-ci.log` (lines 4679-4680).

## The verdict and the gates

- **T4-batch-review: its findings are true as written, but I found no failure behind them.** They are already on the blocking gate row, so I am not raising them again as separate items.
  - The server task's handle is discarded at `crates/server/tests/s3_request_body_idle.rs:137`. Each `#[tokio::test]` has its own runtime, which cancels the task when the test ends. Of the 15 `s3_*.rs` test files that build an `S3Gateway` directly, only 3 call `abort()`.
  - The connects and writes at `:424` and `:476` have no timeout. The claim that this lets the test hang did not show up: on the base, where no route ever answers, the run still ended by assertion in 65 s. The bodies are about 20 KB at most.
- **C5-mutants has not run.** It is deferred to the settled round, and I ran no sweep of my own, so nothing here speaks to surviving mutants.
- **The 97.5% diff coverage is not hiding a gap.** The two missed lines (`crates/gateway-s3/src/multipart.rs:447` and `:478`) are UploadPart's `aws-chunked` and unsigned arms. The patch only renames their argument, and that gate runs only the patch's own tests.

<!-- pdca:leaf-complete -->

### Advisory — code-review

- NEEDS-HUMAN [impl] — `crates/server/tests/s3_request_body_idle.rs:424`: The new socket helpers leave connection establishment and writes outside any timeout (`send_part` does the same at line 476; shutdown at line 772 is also unbounded). `PROMPT` and `PATIENCE` start only inside `read_reply`, so a stalled setup/write can hang the regression before its bounded response assertion. Bound each exchange or its individual I/O operations, allowing for intentional pacing; the existing `exchange_paced` in `crates/server/tests/s3_multipart_parts.rs:1068` demonstrates the whole-exchange pattern.

- NEEDS-HUMAN [impl] — `crates/server/tests/s3_request_body_idle.rs:137`: Discarding the serving task's `JoinHandle` detaches the indefinite serve loop. Dropping `Served` removes its chunk directory without stopping the listener/gateway, leaving cleanup dependent on eventual runtime teardown and violating the rubric's abort-on-drop requirement. Retain the handle and abort it when the fixture drops, keeping storage alive for the task's lifetime; the existing fixture at `crates/server/tests/s3_multipart_parts.rs:690` already implements abort-on-drop.

No additional production correctness defects or actionable reuse/efficiency findings identified. Reviewed the target source and frozen gate evidence; no builds were rerun. The review gate's three reported findings reduce to the two distinct issues above.

<!-- pdca:leaf-complete -->

### Advisory — security-review

Assets: bulk chunk data, metadata/namespace and commit-point integrity; boundaries: Internet → S3 gateway (L1), and request-body validation → storage/metadata operations; availability surface: gateway handlers, connections and buffers.

- Threat-model currency — `crates/gateway-s3/src/dispatch.rs:54` extends the shared 30-second transport-inactivity bound to every body-reading route, but `docs/design/architecture/14-threat-model.md:113` (§14.5 Write-path DoS / resource exhaustion) still describes only admission quota, rate and failure-domain room. Update that mitigation and §14.7 to include the body-read bound and its regression coverage (`crates/server/tests/s3_request_body_idle.rs:659`, `crates/server/tests/s3_request_body_idle.rs:718`). Preserve the scope stated at `docs/design/architecture/06-runtime-view.md:26`: body reads only, no cancellation of commits, and no request-head or idle keep-alive deadline. This is a documentation finding, not a weakened defence or a missing test.

No defence-weakening finding. The patch strengthens resource-exhaustion protection while preserving authentication before body consumption, byte/declared-length caps, integrity checks, and refusal before publication or destructive operations (§14.4 Gateway tampering/DoS; §14.5 Torn write / half-commit observable). No dependency, feature, build-script, CI-action or unsafe-code expansion was found.

Read-only review; no builds or tests run. Frozen C4 evidence records all three new integration tests passing, the stalled-body test failing on the base across all 13 cases, and the existing UploadPart timeout/slow-body tests passing. The new timeout test compares the complete metadata contents before and after the refused requests (`crates/server/tests/s3_request_body_idle.rs:694`).
<!-- pdca:leaf-complete -->

### Finding triage — shadow mode, does not route (docs/finding-triage.md)

**Would:** rebuild — 3 IMPL P0-P2 finding\(s\); gating gate red: T4 batched multi-pass rubric review \(3x codex, union, triaged\); 1 HUMAN finding\(s\) held for the handover.  
**Today's rule (auto-iterate, as `pdca flow` applies it) decides:** rebuild.  
**Success criterion met (model's view):** yes.

| Type | Prio | Finding | Where | Source |
|---|---|---|---|---|
| IMPL | P0 | The gating T4 batch-review gate is red, with three unchecked convention findings that reduce to the two test-fixture issues listed below. | crates/server/tests/s3\_request\_body\_idle.rs:137 | T4 batched multi-pass rubric review \(gate\) |
| IMPL | P2 | The test fixture discards the serving task's JoinHandle, so dropping \`Served\` removes its chunk directory without aborting the serve loop. | crates/server/tests/s3\_request\_body\_idle.rs:137 | T4 batch review; reviewer T5; advisory code-review |
| IMPL | P2 | The TCP connects, writes and shutdown in \`send\_paced\`/\`send\_part\` run before \`read\_reply\` starts its deadline and have no timeout of their own. | crates/server/tests/s3\_request\_body\_idle.rs:424 | T4 batch review; reviewer T5; advisory code-review |
| IMPL | P3 | The threat model's write-path DoS mitigation \(§14.5\) and §14.7 do not mention the new 30 s request-body inactivity bound or its regression test. | docs/design/architecture/14-threat-model.md:113 | advisory security-review |
| IMPL | P3 | No test leg covers a PutObject that stalls after a storage chunk is staged, or a stalled request on a keep-alive connection. | crates/server/tests/s3\_request\_body\_idle.rs:659 | advisory adversary |
| HUMAN | P3 | Round 1 deferred a §6 human item saying the slow-client success criterion implicitly promised storage-lease liveness outside the fix. | brief.md:25 | open-items §6 \(deferred from round 1\) |

Proposed follow-up issues (IMPL P3):

* Update threat model §14.5/§14.7 for the S3 request-body inactivity bound
* Add multi-chunk PutObject stall and keep-alive legs to s3\_request\_body\_idle

Notes: The reviewer and the adversary each independently reproduced red→green: all 13 quiet-client legs across the ten operations fail by assertion on the base and pass with the fix, and both slow-client controls succeed. Full xtask CI, the TiKV compile check and diff coverage \(97.5%\) pass. C5 mutants is pending and the contribution check is deferred to publish. The only gating failure is test-fixture hygiene, which both P2 IMPL findings cover; the adversary found no failure behind them in practice. Build notes raise a choice for the human: a torn single-shot PutObject keeps today's 500 InternalError, as the brief requires, with #1218 owning any change. The deferred lease-liveness §6 item appears to be settled by the revised brief and only needs the human's tick.

## 6. NEEDS-HUMAN — items the human must clear before sign-off
- [ ] T5 Judgment — Make the fixture own its server task and bound client connect/write waits — otherwise its lifetime and test deadline guarantees do not meet the standing rubric (`AGENTS.md:196`; `crates/server/tests/s3_request_body_idle.rs:108`, `crates/server/tests/s3_request_body_idle.rs:137`, `crates/server/tests/s3_request_body_idle.rs:424`, `crates/server/tests/s3_request_body_idle.rs:475`).
- [ ] Validation — fitness-to-purpose — Accept the fixed 30-second inactivity policy and the stated head, concurrency and lease exclusions — functional tests establish behavior, while operational suitability remains an owner decision (`brief.md:70`, `docs/design/architecture/06-runtime-view.md:26`).
- [ ] `crates/server/tests/s3_request_body_idle.rs:424`: The new socket helpers leave connection establishment and writes outside any timeout (`send_part` does the same at line 476; shutdown at line 772 is also unbounded). `PROMPT` and `PATIENCE` start only inside `read_reply`, so a stalled setup/write can hang the regression before its bounded response assertion. Bound each exchange or its individual I/O operations, allowing for intentional pacing; the existing `exchange_paced` in `crates/server/tests/s3_multipart_parts.rs:1068` demonstrates the whole-exchange pattern.
- [ ] `crates/server/tests/s3_request_body_idle.rs:137`: Discarding the serving task's `JoinHandle` detaches the indefinite serve loop. Dropping `Served` removes its chunk directory without stopping the listener/gateway, leaving cleanup dependent on eventual runtime teardown and violating the rubric's abort-on-drop requirement. Retain the handle and abort it when the fixture drops, keeping storage alive for the task's lifetime; the existing fixture at `crates/server/tests/s3_multipart_parts.rs:690` already implements abort-on-drop.
- [ ] C5 surviving mutants on the bundle diff (cargo mutants --in-diff) NEVER RAN — deferred to the settled round, which did not run on this patch; `pdca run <id>` runs it
- [ ] T4 batched multi-pass rubric review (3x codex, union, triaged) FAILED (gating) — review-branch: 3 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_1191/review-
- [ ] **The slow-client success criterion includes storage-lease liveness outside the stated fix.** `brief.md:25-26` promises that a client with gaps shorter than 30 s and a total longer than 30 s “still succeeds”; `brief.md:43-46` scopes the work to the gateway's body-idle bound. On the target, PutObject uses a 30 s pending-lease lifetime (`crates/server/src/lib.rs:129`), but renews leases at storage-chunk progress points, not on each transport delivery (`crates/core/src/write.rs:881`, `crates/core/src/write.rs:806`). An expired lease is refused even without a running reaper (`crates/core/src/metadata/pending.rs:287`), yielding `LeaseLapsed` (`crates/core/src/write.rs:807`). Thus an otherwise valid upload can keep sending bytes while taking more than 30 s to fill the next storage chunk after an earlier chunk was staged, and fail despite a correct inactivity bound. Revise the criterion to promise that this bound does not reject ongoing transport progress, and constrain the slow-send control at `brief.md:74` so existing lease expiry cannot decide its result. If unconditional end-to-end success is intended, declare the additional lease-liveness work or prerequisite explicitly.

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
- Iteration delta (if iterating): Auto-iterate (round 2): rebuilding for the implementation-level findings — T5 Judgment — Make the fixture own its server task and bound client connect/write waits — otherwise its lifetime and test deadline guarantees do not meet the standing rubric (`AGENTS.md:196`; `crates/server/tests/s3_request_body_idle.rs:108`, `crates/server/tests/s3_request_body_idle.rs:137`, `crates/server/tests/s3_request_body_idle.rs:424`, `crates/server/tests/s3_request_body_idle.rs:475`).; `crates/server/tests/s3_request_body_idle.rs:424`: The new socket helpers leave connection establishment and writes outside any timeout (`send_part` does the same at line 476; shutdown at line 772 is also unbounded). `PROMPT` and `PATIENCE` start only inside `read_reply`, so a stalled setup/write can hang the regression before its bounded response assertion. Bound each exchange or its individual I/O operations, allowing for intentional pacing; the existing `exchange_paced` in `crates/server/tests/s3_multipart_parts.rs:1068` demonstrates the whole-exchange pattern.; `crates/server/tests/s3_request_body_idle.rs:137`: Discarding the serving task's `JoinHandle` detaches the indefinite serve loop. Dropping `Served` removes its chunk directory without stopping the listener/gateway, leaving cleanup dependent on eventual runtime teardown and violating the rubric's abort-on-drop requirement. Retain the handle and abort it when the fixture drops, keeping storage alive for the task's lifetime; the existing fixture at `crates/server/tests/s3_multipart_parts.rs:690` already implements abort-on-drop.; T4 batched multi-pass rubric review (3x codex, union, triaged) FAILED (gating) — review-branch: 3 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_1191/review-. Deferred, not addressed here: 1 finding(s) that need human judgment, held in deferred-findings.json for the human at handover — not build work
- By / date: auto-iterate / 2026-12-27

## 10. Act candidates (hints for the next Act review)
- Plan advisory: 1 finding(s); brief revised: yes (plan-advisory-*.md)
- (empty is the common case)
