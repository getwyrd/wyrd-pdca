# Result — issue 1105 / refused-reply-is-not-no-response

## 1. Spec (from brief.md)              ← Check verifies against THIS
- Defect: when an endpoint answers with something that is not HTTP, the validation client says it did
  not answer. The client's connector turns every failure of `send_request` that is not the caller's into
  the same I/O error (`crates/validate/src/s3/wire.rs:131-137`), so a reply that the HTTP parser refuses (a
  malformed status line or header) ends as `S3Error::NoResponse`, "no response from the endpoint"
  (`crates/validate/src/s3.rs:479-491`, `s3/error.rs:40-45`, `:185`). That is the same error as for a
  refused connection.
- Success criterion: a reply that arrived and was refused by the HTTP parser is reported as that, apart
  from `NoResponse`. A new test, `crates/validate/tests/s3_client_refused_reply.rs`, answers from a
  scripted loopback endpoint, on GET, PUT, DELETE, HEAD and one listing page:
  (a) `NOT HTTP` and a blank line, a status line whose status is not a number, and a header line with an
  invalid name each give an error that is **not** `NoResponse`, `RequestNotBuilt` or `Timeout`, and whose
  text says that the endpoint answered and why the parser refused it. This is judged on the **whole**
  public error as the caller prints it: for a listing page, the `ListingError`. Nowhere may that text
  also say "no answer" or "no response";
  (b) a refused connection, a connection closed or reset before any byte, and one closed part-way through
  a response head stay `NoResponse`;
  (c) an ordinary answer is unaffected.
  A leg in `crates/validate/tests/smoke_loopback.rs` shows the same through the binary: a sweep listing
  answered `NOT HTTP` stays INCONCLUSIVE, and the printed reason says that the endpoint answered and does
  not say "no answer" or "no response".
  The docs of `NoResponse` (`s3/error.rs:40`), of the hooks (`s3/answer.rs:36-49`) and of
  `NoResult::NoAnswer` (`s3/answer.rs:355`, "No answer arrived") state the distinction.
  `cargo xtask ci` is green.
- Repo + branch target: getwyrd/wyrd @ main
- Scope: how the client reports a reply its HTTP parser refused, for every verb. No status can be
  claimed for such a reply: none was parsed. The places that wrap the error are in scope, because each
  adds its own claim that nothing answered: `NoResult`'s text (`s3/answer.rs:367`, "no answer: {e}", which
  `ListingError` passes on, `s3/document.rs:62`), and in `smoke` the report line (`smoke.rs:1590`), the
  probe listing (`:604`), the follow-up HEAD (`:1306`) and the matrix's own (`matrix.rs:1417`). For every
  other cause those texts stay as they are: `smoke_loopback.rs:2417` pins one. / out of scope: `smoke`'s verdict, which stays INCONCLUSIVE
  for a reply with no readable head, with a reason that now says the endpoint answered (making it a FAIL
  needs a rule for an answer without a status, which the capability matrix does not have); a bad
  `--endpoint` (#873); a `Content-Length` beside a `Transfer-Encoding` (#1165).

## 2. Disposition claimed               ← sign-off confirms or overrides
- Outcome: likely-fix
- Confidence: medium
- Recommendation: (set by Do)

## 3. Correctness (Check — chain)
- C1 Spec: none — brief.md
- C2 Reproduction (red pre-fix): none — (no gate configured)
- C3 Change: none — patch.diff
- C4 Wyrd gate: cargo xtask ci (fmt/clippy/build/test/deny/conformance): pass — xtask ci: all checks passed
- C4 per-fix red->green: this patch's test red pre-fix, green post-fix: pass — run-verify.sh: PASS — red without the fix, green with it (8 test(s) ran, 4 red without the fix).
- C4 diff coverage: changed lines executed by the patch's tests: pass — diff coverage 90.1% — 100 of 111 instrumentable changed lines executed (floor 80%); 111 of 458 changed lines were instru
- C5 surviving mutants on the bundle diff (cargo mutants --in-diff): pass — 60 mutants tested in 12m: 30 caught, 30 unviable

## 4. Conformance (Check — stack)
- T1 Structure: none — (no gate configured)
- T2 Shape: none — (no gate configured)
- T3 Runtime: none — (no gate configured)
- T4 batched multi-pass rubric review (3x codex, union, triaged): pass — review-branch: 0 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_1105/review-
- T4 contribution artifacts complete (user-impact opener + tracker id in both): deferred — pr-description.md not drafted yet — the substantive T4 audit of the contribution artifacts runs at publish
- T4 tikv feature compiles (crate + server selection arms): pass —     Finished `dev` profile [unoptimized + debuginfo] target(s) in 15.41s
- T5 Judgment: none — reviewer + human sign-off
- T5 judgment: → see §5.

## 5. Advisory review (artifact-only, decorrelated)
Reviewer ran without build-notes.md. Summary:

Issue #1105: distinguish received but unusable S3 endpoint replies from `NoResponse`, including listing and smoke output, while preserving INCONCLUSIVE outcomes.

| Item | Verdict | Basis |
|------|---------|-------|
| C1 Spec | PASS | The distinction is observable across five verbs and the binary, with explicit controls for silence, incomplete heads and ordinary replies; smoke verdict changes are excluded (`brief.md:11`, `brief.md:40`). |
| C2 Reproduction (red pre-fix) | PASS | Independently reverting production reproduces four assertion failures, including garbage reported as `NoResponse`; the four control tests still pass (`review-red.log:9`, `review-red.log:23`, `review-red.log:48`). |
| C3 Change | PASS | The scoped public diagnostics now distinguish received replies throughout the client and smoke wrappers; the early-response cases address the explicit carry-forward findings, and living architecture documentation is current (`crates/validate/src/s3.rs:493`, `crates/validate/src/smoke/observe.rs:126`, `docs/design/architecture/05-building-block-view.md:344`, `brief.md:74`). |
| C4 Verification (red→green) | PASS | Independently restored production passes 8/8 focused tests and all 320 validator tests; the frozen full CI passes, while the independent full CI fails only the two missing-gitlink checks detailed below (`review-green-restored.log:18`, `review-validate.log:394`, `gate-logs/C4-ci.log:6739`, `review-ci.log:5150`). |
| C5 Causal adequacy | PASS | Parser rejection and replies hidden by upload write failure are distinguished from silence without mislabelling valid early HTTP as malformed; incomplete-head controls remain green, and no capability/load-time symptom guard was added (`crates/validate/src/s3/wire.rs:227`, `crates/validate/tests/s3_client_refused_reply.rs:429`, `crates/validate/tests/s3_client_refused_reply.rs:443`, `crates/validate/tests/s3_client_refused_reply.rs:473`). |
| T1 Structure | PASS | HTTP grammar remains hyper's responsibility and typed connector evidence reaches callers without violating the validator's blackbox dependency boundary (`crates/validate/src/s3/wire.rs:253`, `crates/validate/src/s3/error.rs:73`, `review-scanners.log:13`). |
| T2 Shape | PASS | Public error documentation, wrapper wording and architecture agree; the only added integration-test file is the permitted regression, and formatting, Clippy and prose checks pass (`crates/validate/src/s3/answer.rs:357`, `crates/validate/src/s3/answer.rs:372`, `crates/validate/tests/s3_client_refused_reply.rs:28`, `review-scanners.log:3`, `review-scanners.log:238`). |
| T3 Runtime | PASS | Recovery reads a bounded amount of already-received data, helper tasks are aborted on drop, and existing operation deadlines still bound the call; early replies, caller-body failure and recovery-buffer limits execute successfully (`crates/validate/src/s3/wire.rs:101`, `crates/validate/src/s3/wire.rs:325`, `crates/validate/src/s3/wire.rs:357`, `review-validate.log:15`, `review-validate.log:23`, `review-validate.log:26`). |
| T4 Contribution | N/A | Commit/PR text is absent by design at Check; the substantive contribution audit is owed to the mandatory publish rerun, not human clearance now (`gate-logs/T4-contribution.log:10`). |
| T5 Judgment | NEEDS-HUMAN | Confirm prior-art clearance by every affected path across merged and closed/rejected work — the brief records #955/#1034, but supplies no search results, and this one-commit snapshot has no earlier history or remote to independently settle that check (`brief.md:59`, `review-grounding.log:5`, `review-grounding.log:8`, `review-grounding.log:11`). |
| Validation — fitness-to-purpose | NEEDS-HUMAN | Accept the revised operator diagnostic and retained INCONCLUSIVE outcome — automated CLI/gateway behavior is proven, but whether that distinction is sufficient for operators remains the sign-off decision (`brief.md:45`, `crates/validate/tests/smoke_loopback.rs:2450`, `review-validate.log:382`). |

No builder-fixable implementation defect was found. The remaining human decisions are prior-art confirmation and fitness-to-purpose; this review is advisory.

- **The failure and repair were independently exercised.** In the disposable target, `git stash push` retained the new regression file while reverting tracked production, and `cargo test --offline --locked -p wyrd-validate --test s3_client_refused_reply` produced four failures and four passes. After `git stash pop`, the same command passed all eight tests. The tracked diff was identical before and after restoration; the full supplied patch also passes a reverse applicability check (`review-red.log:48`, `review-green-restored.log:18`, `review-grounding.log:15`).
- **The public behavior and runtime controls pass.** `cargo test --offline --locked -p wyrd-validate --lib --tests` passed 320 tests with none failed or ignored, including 46 real-gateway smoke tests. The new smoke test covers listing, bulk delete and post-delete HEAD, verifies the diagnostic and INCONCLUSIVE exit, checks that no later request occurs, and checks retained-key reporting. Unit tests also cover an unsolicited valid response and the bounded recovery path (`review-validate.log:28`, `review-validate.log:382`, `review-validate.log:394`; `crates/validate/tests/smoke_loopback.rs:2450`). Independent fmt, Clippy, typos, docs lint, blackbox and statics scans passed (`review-scanners.log:1`).
- **The independent full CI has a harness-metadata caveat, not a patch defect.** `cargo xtask ci` reaches a failing repository-index test because `.github/advisory-db` is absent as a gitlink, then cannot prepare the pinned advisory database. A direct `git ls-files -s -- .github/advisory-db` also returns no entry. The patch changes neither that metadata nor its checker (`review-ci.log:5149`, `review-ci.log:5168`, `review-grounding.log:13`; `xtask/tests/advisory_db.rs:65`). The run finished with exit 1 and exactly those two failed checks; its DST tests completed without failures (`review-ci.log:5899`). Consequently this rerun does not independently verify the dependency-advisory audit. The frozen original-worktree log does show the pin, dependency audits and complete CI success (`gate-logs/C4-ci.log:5956`, `gate-logs/C4-ci.log:5963`, `gate-logs/C4-ci.log:6003`, `gate-logs/C4-ci.log:6739`). This does not leave the fix dependent on an unexercised service or a substitute tool: the actual Rust client, parser, TCP reset cases and binary ran here.

The other frozen rows were read rather than inferred from their status: differential coverage measured 100/111 instrumentable changed lines, 90.1%, with 347 unscored lines disclosed (`gate-logs/C4-diff-cov.log:41`, `gate-logs/C4-diff-cov.log:65`); the three review passes reported no findings (`gate-logs/T4-batch-review.log:10`); the TiKV crate and server feature configurations actually compiled under Clippy (`gate-logs/host-tikv.log:113`, `gate-logs/host-tikv.log:212`). These are frozen results, not claimed independent reruns. The mutation row is pending for the settled round, so no mutation outcome is asserted (`check-gates.json:69`). The contribution row is N/A until its publish audit.

Source citations resolve under the supplied `$PDCA_TARGET`; evidence and brief citations resolve in the review directory. The supplied root review rubric was applied. No `INTEGRATION.md` was present in the supplied target (`review-grounding.log:17`). No implementation files were edited beyond the authorized temporary stash/restore.

<!-- pdca:leaf-complete -->

### Advisory — adversary

# Adversarial review: issue 1105 (refused-reply-is-not-no-response)

**I could not refute the fix for the brief's defect.** I rebuilt it in a scratch copy and attacked it there. One finding needs a human decision. It concerns whole HTTP answers, which the brief does not cover, not refused replies.

## Finding

- NEEDS-HUMAN [human] — **A valid, readable S3 refusal sent during an upload is classed as an "unusable reply", its error code is dropped, and `smoke` would call it INCONCLUSIVE instead of FAIL.**
  - **Where:** `crates/validate/src/s3/wire.rs:238` (`ReplyFault::RequestCut`), mapped at `crates/validate/src/smoke/observe.rs:126`.
  - **Failing case:** an endpoint reads the head of a PUT, answers `403 Forbidden` with `<Error><Code>AccessDenied</Code></Error>`, and closes.
    - 1 MiB and 4 MiB PUTs: 300 of 300 each gave `the endpoint answered HTTP 403, but the connection failed before the client had sent its whole request: … Connection reset by peer`. `AccessDenied` is lost, although the client has read those bytes.
    - 64 KiB PUT in 16 KiB pieces: 298 of 300 gave `S3 error response: HTTP 403, code AccessDenied` and 2 gave the text above. The same answer is classified by a race.
  - **Why it is not settled by the brief:** the brief keeps `smoke` INCONCLUSIVE "for a reply with no readable head", because the matrix has no rule for "an answer without a status". This reply has a readable head and a status.
  - **The patch's own reason is false here:** `crates/validate/src/matrix.rs:547` says an `UnusableReply` "has no status to judge, so it is judged as" no answer, and `observe.rs:103` says it "has no head either". `BeforeRequest` and `RequestCut` both carry a parsed status. The invariant at `matrix.rs:9` is that the verdict never claims less than the answers prove.
  - **How much it matters today:** little for `smoke`. Its objects stop at 64 KiB, and at that size in one 64 KiB piece all 300 PUTs gave the proper `403 AccessDenied`. I did not get the INCONCLUSIVE verdict out of the binary; it follows from the mapping. It will matter to any later scenario with larger objects. It is not a regression: the base says `NoResponse` for this case.
  - **Decision:** either accept it, and have those two comments corrected (a follow-up issue could cover the rest), or require a whole 4xx/5xx head to be reported as the S3 error it is.

## Attempted, could not refute

- **Red→green evidence.** Reproduced independently. With the fix, 8 of 8 pass. On the base commit with only the test added, 4 of 8 fail, each because the error is `NoResponse` or the text says "no answer". The (b) and (c) tests pass on both sides, as the brief predicts. The test drives the production `S3Client` and the real binary over loopback TCP, with no parallel re-implementation, and names no variant the patch adds.
- **Iteration 1, finding 1: a PUT hung up on with garbage** (`wire.rs:227`). Fixed. 4 MiB uploads answered `NOT HTTP` and then closed or reset were reported as answered, with the parser's reason, in 300 of 300 runs. With nothing sent, 300 of 300 stayed `NoResponse`.
- **Iteration 1, finding 2: a valid reply before the request called "not HTTP"** (`wire.rs:235`). Fixed. Over 800 calls to an endpoint that sends a 503 on accept, none was called unreadable or `NoResponse`. Over 800 calls to one that sends a `220 mail ready` banner, all gave the parser's reason.
- **Other replies, on every verb.** A TLS alert, `HTTP/2.0`, a lone NUL, two bytes of garbage with no newline, status `099`, a bad or conflicting `Content-Length`, a refused header followed by a cut, garbage after `100 Continue`, and a head too large to hold: none was reported as `NoResponse` while the connection stayed up long enough to deliver the refused bytes. For HEAD, a bad `Content-Length` is reported as an answer with a framing fault. A non-UTF-8 header value is not turned into `NoResponse` either.
- **Weak tests.** `C5-mutants` is still pending, so I hand-mutated the new arms. Three mutants compiled and all were killed: `UnusableReply` dropped from `ends_the_run` (`smoke.rs:1209`), the `is_canceled` guard disabled (`wire.rs:235`), and the follow-up text put back to "no answer" (`matrix.rs:1434`). A fourth, ignoring the method in `parsed`, did not compile, so it shows nothing.
- **Flakiness.** The hang-up tests rely on a 200 ms wait. The new test file passed 60 of 60 runs with 48 busy loops on 32 cores.

## Note, no action needed

- An endpoint that sends only `100 Continue` and then closes is still "no response from the endpoint". `wire.rs:218` documents this and a unit test pins it. The public doc at `crates/validate/src/s3/error.rs:40` does not mention interim heads.

<!-- pdca:leaf-complete -->

### Advisory — code-review

- No introduced correctness defects found in the changed reply recovery and error propagation: `crates/validate/src/s3/wire.rs:160`, `crates/validate/src/s3.rs:493`, and `crates/validate/src/smoke.rs:1601`.
- No actionable reuse, simplification, or efficiency findings. The fallback reuses hyper's parser (`crates/validate/src/s3/wire.rs:253`) and existing error-chain helpers (`crates/validate/src/s3/wire.rs:230`, `crates/validate/src/s3.rs:493`).

Reviewed the supplied diff against the read-only target and frozen gate evidence. CI passed; the regression suite reports eight green tests, four failing before the fix; instrumentable diff coverage is 90.1%. Builds and tests were not rerun in this review.

<!-- pdca:leaf-complete -->

### Advisory — security-review

Assets/boundaries: tenant-object integrity as observed by the validator (§14.1); external validation client ↔ S3 endpoint (§14.2 Internet/L1); dependency supply chain (§14.5).

No security findings. No adverse security effect on the current threat model's defences was identified.

- Untrusted replies remain errors: recovery uses hyper's parser, bounds additional socket reads to 512 KiB, retains operation deadlines and abort-on-drop, and does not promote a recovered status into success (`crates/validate/src/s3/wire.rs:160`, `:253`, `:325`, `:357`; `crates/validate/src/s3.rs:186`). No weakening of the input boundary or §14.5 mitigations was found.
- Abuse-case coverage preserves refusal and stopping: malformed replies fail across verbs, recovered HTTP 200 after an interrupted PUT remains an error, and smoke stops INCONCLUSIVE while retaining unresolved keys (`crates/validate/tests/s3_client_refused_reply.rs:350`, `:443`; `crates/validate/tests/smoke_loopback.rs:2490`, `:2508`). The added read-limit test checks bounded consumption (`crates/validate/src/s3/wire.rs:706`). No missing abuse-case coverage requiring a finding under §14.6–§14.7 was identified.
- The dependency change enables existing Tokio's `io-util` feature (`crates/validate/Cargo.toml:51`); it adds no package, build script or CI action. No weakening of §14.5 Supply-chain compromise protections was found. The frozen CI log records successful dependency checks.

Reading-only review of the target, patch and frozen gate evidence. `C4-ci` records the relevant tests passing; `C4-verify` records eight passing tests with the fix and four failures without it. No build or test suite was run for this review.

<!-- pdca:leaf-complete -->

### Finding triage — shadow mode, does not route (docs/finding-triage.md)

**Would:** stop-for-human — 2 HUMAN finding\(s\).  
**Today's rule (auto-iterate, as `pdca flow` applies it) decides:** stop-for-human.  
**Success criterion met (model's view):** yes.

| Type | Prio | Finding | Where | Source |
|---|---|---|---|---|
| HUMAN | P2 | Prior-art clearance for every affected path across merged and closed or rejected work is not independently confirmed: the brief cites #955/#1034 but gives no search results. | brief.md:59 | check-review \(T5 Judgment\) |
| HUMAN | P2 | An endpoint can send a valid, readable S3 refusal during a large PUT \(e.g. 403 AccessDenied\) and then close; this is classed as UnusableReply/RequestCut, so the error code is dropped and smoke would report INCONCLUSIVE instead of FAIL. | crates/validate/src/s3/wire.rs:238 | check-advisory-adversary |
| IMPL | P3 | Two comments justify how UnusableReply is judged by claiming it has no status or no head, but BeforeRequest and RequestCut both carry a parsed status. | crates/validate/src/matrix.rs:547 | check-advisory-adversary |
| IMPL | P3 | The public NoResponse doc does not mention that a 100 Continue \(interim head\) followed by a close is still reported as no response. | crates/validate/src/s3/error.rs:40 | check-advisory-adversary |

Proposed follow-up issues (IMPL P3):

* Correct UnusableReply comments in matrix.rs and smoke/observe.rs: RequestCut/BeforeRequest carry a parsed status
* Document interim \(1xx\) heads followed by a close in S3Error::NoResponse docs

Notes: All gating gates pass. Red→green was reproduced independently \(4 of 8 red on base, 8 of 8 green\). Diff coverage is now 90.1%, and both carry-forward implementation findings were verified fixed by the adversary. The third §6 row \(the listing criterion could pass while the error still said 'no answer'\) is a plan-review finding the revised brief already addressed: the criterion now judges the whole public ListingError, and the reviewer confirmed the wrapper text and docs changed. It is not an open finding, but it still needs ticking in §6. The reviewer's independent CI rerun failed only on a missing .github/advisory-db gitlink in the harness snapshot, which is not a patch defect, so the dependency audit is evidenced only by the frozen C4-ci log. The patch adds variants to public enums \(S3Error, Answer, RowResult, Unproved\) that are not #\[non\_exhaustive\]; no reviewer flagged this, but the human may want to weigh the compatibility effect. Bundle 12 of 6 in track alpha runs under a human cap override.

## 6. NEEDS-HUMAN — items the human must clear before sign-off
- [x] T5 Judgment — Confirm prior-art clearance by every affected path across merged and closed/rejected work — the brief records #955/#1034, but supplies no search results, and this one-commit snapshot has no earlier history or remote to independently settle that check (`brief.md:59`, `review-grounding.log:5`, `review-grounding.log:8`, `review-grounding.log:11`).
- [x] Validation — fitness-to-purpose — Accept the revised operator diagnostic and retained INCONCLUSIVE outcome — automated CLI/gateway behavior is proven, but whether that distinction is sufficient for operators remains the sign-off decision (`brief.md:45`, `crates/validate/tests/smoke_loopback.rs:2450`, `review-validate.log:382`).
- [x] **A valid, readable S3 refusal sent during an upload is classed as an "unusable reply", its error code is dropped, and `smoke` would call it INCONCLUSIVE instead of FAIL.**
- [x] **The listing criterion can pass while the public error still says the endpoint did not answer.** `brief.md:13-16` includes a listing page but requires only exclusion of three `S3Error` variants and text saying the endpoint answered; `brief.md:20-21` names only the `NoResponse` and hook docs. On the target, `crates/validate/src/s3/verbs.rs:742` wraps every uncaptured listing failure in `NoResult::NoAnswer`; `crates/validate/src/s3/answer.rs:367` unconditionally renders that as `no answer: {e}`, and `crates/validate/src/s3/document.rs:62` preserves it in the public `ListingError`. Changing the inner classification alone therefore yields `listing page 1: no answer: <the endpoint answered ...>`, which can satisfy the planned assertions while retaining the misleading claim. The omitted `NoResult::NoAnswer` documentation also says “No answer arrived” (`s3/answer.rs:355`). This conflicts with the tracker's ask to report “the endpoint answered, and the answer was refused by the HTTP parser” (`notes.json`, body) and the brief's “for every verb” scope (`brief.md:34`). Revise the criterion to check the complete public listing error and reject the contradictory absence claim; explicitly include the wrapper's display/documentation in scope. This does not require changing smoke's verdict.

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
- By / date: Eduard Ralph / 2026-12-28

## 10. Act candidates (hints for the next Act review)
- Plan advisory: 1 finding(s); brief revised: yes (plan-advisory-*.md)
- (empty is the common case)
- Follow-up issue to file: report a whole 4xx/5xx reply to a cut-off upload as the S3 error it is, before the first 24-hour endurance run (getwyrd/wyrd#759, #1305) and after #972 and #1173; correct the comments at `matrix.rs:547` and `smoke/observe.rs:102`.
