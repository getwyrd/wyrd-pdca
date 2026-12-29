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
- C4 per-fix red->green: this patch's test red pre-fix, green post-fix: pass — run-verify.sh: PASS — red without the fix, green with it (3 test(s) ran, 1 red without the fix).
- C4 diff coverage: changed lines executed by the patch's tests: fail — diff coverage 43.5% — 27 of 62 instrumentable changed lines executed (below the 80% floor); 62 of 240 changed lines were
- C5 surviving mutants on the bundle diff (cargo mutants --in-diff): pending — deferred to the settled round (rounds = "settled")

## 4. Conformance (Check — stack)
- T1 Structure: none — (no gate configured)
- T2 Shape: none — (no gate configured)
- T3 Runtime: none — (no gate configured)
- T4 batched multi-pass rubric review (3x codex, union, triaged): pass — review-branch: 0 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_1105/review-
- T4 contribution artifacts complete (user-impact opener + tracker id in both): deferred — pr-description.md not drafted yet — the substantive T4 audit of the contribution artifacts runs at publish
- T4 tikv feature compiles (crate + server selection arms): pass —     Finished `dev` profile [unoptimized + debuginfo] target(s) in 15.00s
- T5 Judgment: none — reviewer + human sign-off
- T5 judgment: → see §5.

## 5. Advisory review (artifact-only, decorrelated)
Reviewer ran without build-notes.md. Summary:

Issue #1105: distinguish HTTP-parser-refused replies from missing responses throughout the validation client and CLI, retaining INCONCLUSIVE — functional behavior verified, with an advisory coverage-selection caveat.

| Item | Verdict | Basis |
|------|---------|-------|
| C1 Spec | PASS | Acceptance criteria distinguish malformed replies, lost/incomplete connections and ordinary answers, including the whole listing/CLI diagnostic; the smoke verdict is explicitly unchanged (`brief.md:11`, `brief.md:40`). |
| C2 Reproduction (red pre-fix) | PASS | Stashing the tracked fix while retaining the new test reproduced all 15 malformed-reply misclassifications; the connection-loss and ordinary-answer tests remained green (`review-red.log:18`, `review-red.log:40`). |
| C3 Change | PASS | The reporting change stays within the approved client/wrapper scope, adds only the prescribed new integration-test file, and updates the living architecture description (`crates/validate/src/s3/error.rs:47`, `crates/validate/src/s3/answer.rs:370`, `docs/design/architecture/05-building-block-view.md:324`). |
| C4 Verification (red→green) | PASS | Independent red→green, CLI/connector tests and local scanners pass; combined existing tests cover 60/62 changed executable production lines, while the frozen focused-only coverage failure remains recorded below (`review-green.log:13`, `review-smoke.log:10`, `review-coverage-summary.log:26`). |
| C5 Causal adequacy | PASS | The lost distinction is preserved where hyper reports refusal and survives SDK/wrapper conversion; no optional-capability probe or load-time symptom guard was added (`crates/validate/src/s3/wire.rs:147`, `crates/validate/src/s3.rs:492`, `crates/validate/src/smoke/observe.rs:125`). |
| T1 Structure | PASS | Transport evidence reaches the existing shared classifier and matrix without new dependencies, backend coupling or an independent parser (`crates/validate/src/s3/wire.rs:281`, `crates/validate/src/s3.rs:492`, `crates/validate/src/matrix.rs:916`). |
| T2 Shape | PASS | Refused replies carry no invented status, existing no-answer wording remains available for other causes, and the regression compiles against the pre-fix public API (`crates/validate/src/s3/error.rs:47`, `crates/validate/src/s3/answer.rs:373`, `crates/validate/tests/s3_client_refused_reply.rs:252`). |
| T3 Runtime | PASS | Cancellation remains under the operation deadline; the helper signals its driver, reads already-held bytes without waiting on the peer, and aborts on drop; banner/empty-close connector tests pass (`crates/validate/src/s3.rs:188`, `crates/validate/src/s3/wire.rs:236`, `crates/validate/src/s3/wire.rs:262`, `review-wire.log:10`). |
| T4 Contribution | PASS | Merged history was queried for every affected path and all 31 closed/unmerged PR file lists had no overlap; the recorded rubric review is clean, and contribution-artifact auditing is N/A until publish (`review-prior-art.log:1`, `review-prior-art-closed.json:2`, `gate-logs/T4-batch-review.log:13`, `gate-logs/T4-contribution.log:10`). |
| T5 Judgment | PASS | Whole-output assertions and request-record checks substantiate the user-visible distinction without changing verdict policy; no builder-fixable logic or test defect was established (`crates/validate/tests/smoke_loopback.rs:2461`, `crates/validate/tests/smoke_loopback.rs:2480`, `crates/validate/tests/smoke_loopback.rs:2499`). |
| Validation — fitness-to-purpose | NEEDS-HUMAN | Accept the diagnostic distinction while retaining INCONCLUSIVE for an answer with no parsed status — execution proves the stated behavior, but its suitability for operator decisions needs human sign-off (`brief.md:45`, `crates/validate/tests/smoke_loopback.rs:2461`). |

The coverage failure is a test-selection limitation, not evidence of an untested wrapper implementation. I independently reproduced the frozen measurement: `s3_client_refused_reply` alone covers 27/62 lines (43.5%). Accumulating the patch's existing `smoke_loopback not_http` tests and `s3::wire::tests` covers 60/62 of those same lines (96.8%); including newly compiled unit-test code gives 84/87 (96.6%). The two remaining production lines format the pre-request-banner explanation (`crates/validate/src/s3/wire.rs:294`). The coverage oracle should include these existing test legs; the frozen result has not been relabeled green (`review-coverage-summary.log:12`, `review-coverage-summary.log:26`).

| Frozen rule | Verdict | Evidence and limits |
|-------------|---------|---------------------|
| C4-ci | PASS | Captured workspace CI includes fmt, clippy, build, tests, dependency checks and DST, ending successfully; this full invocation was adjudicated from its log (`gate-logs/C4-ci.log:6726`). |
| C4-verify | PASS | Independently reproduced one failing regression before the fix and all three passing after restoration (`review-red.log:40`, `review-green.log:13`); agrees with `gate-logs/C4-verify.log:50`. |
| C4-diff-cov | FAIL | Independently reproduced 43.5%, below 80%, for the gate's selected test; the broader existing tests resolve most misses, as explained above (`gate-logs/C4-diff-cov.log:126`, `review-coverage-summary.log:26`). |
| C5-mutants | N/A | Scheduled for the settled round and still pending; no mutation result is claimed for this round (`check-gates.json:69`). |
| T4-batch-review | PASS | The captured three-pass review reports zero findings; this reviewer separately inspected the changed control flow, diagnostic propagation and tests (`gate-logs/T4-batch-review.log:10`). |
| T4-contribution | N/A | Contribution artifacts are intentionally drafted later; the substantive audit must rerun at publish (`gate-logs/T4-contribution.log:10`). |
| host-tikv | PASS | The log shows both requested feature-enabled clippy compilations completing; it establishes compilation, not a live TiKV integration run (`gate-logs/host-tikv.log:114`, `gate-logs/host-tikv.log:213`). |

Independent checks used the actual Rust build, hyper parser and loopback sockets: the three client tests, two CLI tests covering seven malformed-answer scenarios, and five connector tests passed. Formatting, validate-crate all-target clippy, docs lint and typos also passed (`review-format.log:3`, `review-clippy.log:218`, `review-docs.log:2`, `review-typos.log:3`). The brief declares no external dependency, and these checks required no substitute service or tool shim (`brief.md:51`).

Prior-art checking included default-branch commit history by all 12 affected paths and changed-file lists for every returned closed/unmerged PR. In particular, `wire.rs` history contains the original strict-response work and the later hyper/TE+CL update, rather than a prior fix for this classification; the linked precursor is [PR #1034](https://github.com/getwyrd/wyrd/pull/1034) (`review-prior-art.log:78`, `review-prior-art-closed.json:2`).

Source citations resolve inside the supplied `$PDCA_TARGET`; evidence citations resolve in this review directory. All 11 changed Rust files exactly match the patch's postimages. The architecture document has a different base blob, but both added paragraphs are present verbatim at target lines 324 and 326: this is a target-state caveat, not a patch defect. The original tracked diff was restored after the red leg, `git diff --check` passes, and the stash is empty (`review-target-state.log:1`, `review-target-state.log:12`).

<!-- pdca:leaf-complete -->

### Advisory — adversary

# Adversarial review: issue 1105

I ran the patch in a scratch copy of `$PDCA_TARGET`, with a throwaway loopback probe (300 calls per case). Two refutations landed.

- NEEDS-HUMAN [impl] — **A PUT answered with garbage is still reported as "no response" when the endpoint hangs up without reading the whole request.** `crates/validate/src/s3/wire.rs:160` turns every error that is neither a parse error nor a cancellation into a plain I/O error, and so into `NoResponse`. When the endpoint closes early, hyper's body write fails first (`BodyWrite`, broken pipe or reset) and hyper never parses the reply.
  - **Failing case:** the listener does one `read` of up to 8192 bytes, writes `NOT HTTP\r\n\r\n` and closes. A 5-byte PUT gave "no response from the endpoint: … error writing a body to connection" in 300 of 300 calls. A 64 KiB and a 16 MiB PUT, after a 1024-byte read, also gave it in 300 of 300. With no read at all, the 5-byte PUT gave it in 56 of 300. GET with the same 8192-byte read was correct in 300 of 300.
  - **The reply had arrived.** In the scratch copy I made that arm call the patch's own `task.held()` (100 calls per case). It returned `Some(12)`, the exact length of the reply, for every `NOT HTTP` case that reached the arm. This contradicts the patch's own doc at `wire.rs:126` ("bytes that arrived are never reported as none") and the brief's invariant.
  - **Why the evidence missed it:** the scripted endpoint always drains the whole request before answering (`crates/validate/tests/s3_client_refused_reply.rs:207`), so the PUT case in (a) passes only for an endpoint that reads the body.
  - **Fix direction:** ask `held()` in this arm too, except when `is_incomplete_message()` is true, so that (b) still holds. Add a PUT case whose endpoint does not read the body. The held bytes may be a valid HTTP reply: an early `503` hit the same arm with `Some(74)`. So the text must not say they were refused as HTTP.

- NEEDS-HUMAN [impl] — **A valid HTTP reply that arrives before the request is sent is reported as not being HTTP.** `Unparsed::Unasked` (`crates/validate/src/s3/wire.rs:152-155`) covers bytes that no parser looked at, but `crates/validate/src/s3/error.rs:195-199` prefixes every `Unparsed` with "what it sent could not be read as an HTTP response".
  - **Failing case:** an endpoint that sheds load on accept, writing `HTTP/1.1 503 Service Unavailable\r\ncontent-length: 0\r\nconnection: close\r\n\r\n` and closing. GET reported "could not be read as an HTTP response: at least 74 bytes arrived before the request was sent" in 297 of 300 calls, and `HTTP 503` in the other 3, on timing alone.
  - The base was also wrong here (`NoResponse`), but the new claim is false and introduced by this patch. The client only measured that bytes came early. The unit test uses only an SSH banner, so it does not catch this.
  - **Fix direction:** word this case as what was measured, without saying the bytes are not HTTP.
  - **Related doc slip:** `crates/validate/src/s3/answer.rs:47-50` still says that a call which reached the connector and sent nothing stays `NoResponse`. `Unasked` is such a call, and it is now `Unparsed`.

Attempted and could not refute:

- **Red→green for the new test file.** Green in my copy. `gate-logs/C4-verify.log` shows all 15 cases of (a) as `NoResponse` with production reverted, while (b) and (c) pass. The test drives the public `S3Client`, not a copy of it.
- **Red→green for the smoke legs.** `C4-verify` does not run them, so I did. Both new `smoke_loopback.rs` tests pass with the patch and fail with `crates/validate/src` reverted, each with a report that says "no answer: no response from the endpoint". The six-case test stops at its first case (the guard listing) when reverted, so red is shown for that case only.
- **The `C4-diff-cov` failure (43.5%).** Not evidence against the fix: the gate measures only `s3_client_refused_reply.rs`. The missed `smoke`, `matrix` and `observe` lines belong to paths the smoke legs drive, and the `Unasked` lines to the unit test in `wire.rs`. `gate-logs/C4-ci.log` shows all three passing.
- **The wrappers named in the brief.** The listing error, the report line, the probe listing, the claim `HEAD` and GET, and the follow-up `HEAD` all keep "no answer" for other causes and drop it for a refused reply.

`C5-mutants` was deferred to the settled round, and I ran no mutation sweep.

<!-- pdca:leaf-complete -->

### Advisory — code-review

No findings on either advisory lens: no introduced correctness bugs or actionable reuse, simplification, or efficiency issues found in this diff.

Reviewed error classification and task cleanup (`crates/validate/src/s3/wire.rs:141`), reuse of `source_of` (`crates/validate/src/s3.rs:492`), and propagation through listing errors, the matrix, and smoke reporting. The regression assertions check the whole public error (`crates/validate/tests/s3_client_refused_reply.rs:255`); smoke also checks that no further request follows (`crates/validate/tests/smoke_loopback.rs:2476`).

Validation uses the frozen gate evidence, without rerunning builds. CI and red/green verification passed. The non-gating 43.5% diff-coverage measurement ran only `s3_client_refused_reply`; the separate wire and smoke regressions passed in CI.

<!-- pdca:leaf-complete -->

### Advisory — security-review

Assets: object data and namespace, indirectly through validation stop/cleanup decisions (§14.1); boundary: external validation client ↔ S3 gateway, on the response/error path (§14.2).

- No security findings. This diff has no security effect beyond more accurate error reporting: parser refusals remain errors (`crates/validate/src/s3/wire.rs:147`), remain unproved (`crates/validate/src/matrix.rs:916`), and stop the run and delete follow-ups (`crates/validate/src/smoke.rs:1212`, `crates/validate/src/smoke.rs:1231`). The new cancellation check remains inside the operation deadline and retains abort-on-drop (`crates/validate/src/s3.rs:188`, `crates/validate/src/s3/wire.rs:262`, `crates/validate/src/s3/wire.rs:270`). Its diagnostic carries the parser's reason or a byte count, without adding raw response contents (`crates/validate/src/s3/wire.rs:290`). No §14.5 mitigation is weakened; no dependency, transport-policy, authority, or threat-model change is introduced.
- Abuse-case review (§14.6–§14.7): no missing regression identified for the changed behaviour. Malformed replies must fail across all five exercised verbs (`crates/validate/tests/s3_client_refused_reply.rs:229`); unsolicited bytes remain an error (`crates/validate/src/s3/wire.rs:522`); binary tests require INCONCLUSIVE, no subsequent request, and preservation of objects after a refused listing (`crates/validate/tests/smoke_loopback.rs:2445`, `crates/validate/tests/smoke_loopback.rs:2485`). The catalog's storage-security test surfaces are unchanged.

Read-only review against the target's threat model and SECURITY.md; no build or tests run. Frozen `gate-logs/C4-ci.log` records these regressions passing, and `gate-logs/C4-verify.log` records red→green. The advisory diff-coverage result is 43.5%; its command measures only `s3_client_refused_reply`, excluding the added smoke and unit tests.
<!-- pdca:leaf-complete -->

### Finding triage — shadow mode, does not route (docs/finding-triage.md)

**Would:** rebuild — 2 IMPL P0-P2 finding\(s\).  
**Today's rule (auto-iterate, as `pdca flow` applies it) decides:** rebuild.  
**Success criterion met (model's view):** yes.

| Type | Prio | Finding | Where | Source |
|---|---|---|---|---|
| IMPL | P1 | A PUT answered with non-HTTP bytes is still reported as "no response" when the endpoint replies and closes without reading the whole request body. | crates/validate/src/s3/wire.rs:160 | check-advisory-adversary |
| IMPL | P2 | A valid HTTP reply such as an early 503 that arrives before the request is sent is now reported as "could not be read as an HTTP response" \(Unparsed::Unasked\), and the hook docs still say a call that sent nothing stays NoResponse. | crates/validate/src/s3/wire.rs:152-155 | check-advisory-adversary |
| IMPL | P3 | The C4 diff-coverage gate reports 43.5% \(27 of 62 lines\), below the 80% floor, because it measures only s3\_client\_refused\_reply.rs. | crates/validate/src/s3/wire.rs:294 | C4-diff-cov |
| IMPL | P3 | The new tests match hyper's parser reasons on single words \("version", "status", "header"\), which hyper does not promise to keep stable. | crates/validate/tests/s3\_client\_refused\_reply.rs | build-notes |

Proposed follow-up issues (IMPL P3):

* Include smoke\_loopback and s3::wire unit tests in the diff-coverage oracle for validate-crate bundles
* Decouple refused-reply test assertions from hyper's error wording

Notes: The criterion as written holds: gating CI passes, red→green is verified, the reviewer and adversary confirmed the listing, wrapper and smoke texts, and three review passes found nothing. The adversary did show the brief's invariant still fails for an early-closing PUT endpoint \(IMPL P1\), and the patch's own speaks-first addition makes a false claim about valid early replies \(IMPL P2\), so a rebuild is warranted. The \[human\] row already in §6 \(listing criterion vs the NoResult "no answer" wrapper\) was answered by the brief revision, and the reviewers confirm the patch drops "no answer" for refused replies; I did not re-list it, but it still needs ticking at sign-off. C5 mutants \(pending\) and T4-contribution \(deferred\) are not findings.

## 6. NEEDS-HUMAN — items the human must clear before sign-off
- [ ] Validation — fitness-to-purpose — Accept the diagnostic distinction while retaining INCONCLUSIVE for an answer with no parsed status — execution proves the stated behavior, but its suitability for operator decisions needs human sign-off (`brief.md:45`, `crates/validate/tests/smoke_loopback.rs:2461`).
- [ ] **A PUT answered with garbage is still reported as "no response" when the endpoint hangs up without reading the whole request.** `crates/validate/src/s3/wire.rs:160` turns every error that is neither a parse error nor a cancellation into a plain I/O error, and so into `NoResponse`. When the endpoint closes early, hyper's body write fails first (`BodyWrite`, broken pipe or reset) and hyper never parses the reply.
- [ ] **A valid HTTP reply that arrives before the request is sent is reported as not being HTTP.** `Unparsed::Unasked` (`crates/validate/src/s3/wire.rs:152-155`) covers bytes that no parser looked at, but `crates/validate/src/s3/error.rs:195-199` prefixes every `Unparsed` with "what it sent could not be read as an HTTP response".
- [ ] C5 surviving mutants on the bundle diff (cargo mutants --in-diff) NEVER RAN — deferred to the settled round, which did not run on this patch; `pdca run <id>` runs it
- [ ] **The listing criterion can pass while the public error still says the endpoint did not answer.** `brief.md:13-16` includes a listing page but requires only exclusion of three `S3Error` variants and text saying the endpoint answered; `brief.md:20-21` names only the `NoResponse` and hook docs. On the target, `crates/validate/src/s3/verbs.rs:742` wraps every uncaptured listing failure in `NoResult::NoAnswer`; `crates/validate/src/s3/answer.rs:367` unconditionally renders that as `no answer: {e}`, and `crates/validate/src/s3/document.rs:62` preserves it in the public `ListingError`. Changing the inner classification alone therefore yields `listing page 1: no answer: <the endpoint answered ...>`, which can satisfy the planned assertions while retaining the misleading claim. The omitted `NoResult::NoAnswer` documentation also says “No answer arrived” (`s3/answer.rs:355`). This conflicts with the tracker's ask to report “the endpoint answered, and the answer was refused by the HTTP parser” (`notes.json`, body) and the brief's “for every verb” scope (`brief.md:34`). Revise the criterion to check the complete public listing error and reject the contradictory absence claim; explicitly include the wrapper's display/documentation in scope. This does not require changing smoke's verdict.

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
- Iteration delta (if iterating): Auto-iterate (round 1): rebuilding for the implementation-level findings — **A PUT answered with garbage is still reported as "no response" when the endpoint hangs up without reading the whole request.** `crates/validate/src/s3/wire.rs:160` turns every error that is neither a parse error nor a cancellation into a plain I/O error, and so into `NoResponse`. When the endpoint closes early, hyper's body write fails first (`BodyWrite`, broken pipe or reset) and hyper never parses the reply.; **A valid HTTP reply that arrives before the request is sent is reported as not being HTTP.** `Unparsed::Unasked` (`crates/validate/src/s3/wire.rs:152-155`) covers bytes that no parser looked at, but `crates/validate/src/s3/error.rs:195-199` prefixes every `Unparsed` with "what it sent could not be read as an HTTP response".. Deferred, not addressed here: 1 finding(s) that need human judgment, held in deferred-findings.json for the human at handover — not build work
- By / date: auto-iterate / 2026-12-28

## 10. Act candidates (hints for the next Act review)
- Plan advisory: 1 finding(s); brief revised: yes (plan-advisory-*.md)
- (empty is the common case)
