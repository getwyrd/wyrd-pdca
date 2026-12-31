# Result — issue 972 / plain-get-accepts-only-200

## 1. Spec (from brief.md)              ← Check verifies against THIS
- Defect: the validation client reports a plain GET answered with any 2xx status as the whole object.
  The response guard streams every `is_success()` answer (`crates/validate/src/s3/response.rs:356-364`),
  and `S3Client::get_object` returns it as the object (`crates/validate/src/s3.rs:370-395`). So a `206`
  carrying 100 of 3,000 bytes is a 100-byte "object", and a `204` is an empty one. The module promises
  the opposite: a response is never reported "as a shorter object" (`s3.rs:15-18`).
- Success criterion: `S3Client::get_object`, which never sends a `Range`, returns an object only for
  status `200`. Any other 2xx is `S3Error::Unreadable` carrying that status, the response's request id and
  a detail that names the status. A new test, `crates/validate/tests/s3_client_get_status.rs`, answers
  from a scripted loopback endpoint:
  (a) `206` with `Content-Range: bytes 0-99/3000` and 100 bytes, `203` with 100 bytes, `204` with
  `Content-Length: 0`, `204` with no framing header, and `201` with a body are each `Unreadable`;
  (b) `200` is still the whole object, with a `Content-Length` and chunked, the empty object included;
  (c) a ranged GET answered `206`, a DELETE answered `204` and a PUT answered `200` still succeed.
  `cargo xtask ci` is green.
- Repo + branch target: getwyrd/wyrd @ main
- Scope: the status rule for the plain GET of one object, and the doc text that states what
  `Unreadable` covers (`s3/error.rs:46-50`, the module doc of `s3.rs`). / out of scope: the verbs that
  report the answer whole and let the capability matrix judge its status (ranged and conditional GETs,
  `s3/verbs.rs`); which 2xx a PUT or a DELETE may answer; a `Content-Length` beside a
  `Transfer-Encoding` (#1165).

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
- C4 diff coverage: changed lines executed by the patch's tests: pass — diff coverage 100.0% — 6 of 6 instrumentable changed lines executed (floor 80%); 6 of 36 changed lines were instrumentab
- C5 surviving mutants on the bundle diff (cargo mutants --in-diff): pending — deferred to the settled round (rounds = "settled")

## 4. Conformance (Check — stack)
- T1 Structure: none — (no gate configured)
- T2 Shape: none — (no gate configured)
- T3 Runtime: none — (no gate configured)
- T4 batched multi-pass rubric review (3x codex, union, triaged): fail — review-branch: 3 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_972/review-b
- T4 contribution artifacts complete (user-impact opener + tracker id in both): deferred — pr-description.md not drafted yet — the substantive T4 audit of the contribution artifacts runs at publish
- T4 tikv feature compiles (crate + server selection arms): pass —     Finished `dev` profile [unoptimized + debuginfo] target(s) in 14.88s
- T5 Judgment: none — reviewer + human sign-off
- T5 judgment: → see §5.

## 5. Advisory review (artifact-only, decorrelated)
Reviewer ran without build-notes.md. Summary:

Issue #972: restrict plain whole-object GET success to HTTP 200; the runtime fix reproduces red→green, but the required living-architecture update is missing.

| Item | Verdict | Basis |
|------|---------|-------|
| C1 Spec | PASS | The acceptance boundary and preserved operations are falsifiable and scoped to plain GET; the current contract and regression cases agree (`brief.md:9`; `crates/validate/src/s3.rs:370`; `crates/validate/tests/s3_client_get_status.rs:199`). |
| C2 Reproduction (red pre-fix) | PASS | Independently stashing the production fix reproduced partial/empty objects and the wrong unframed-204 error: one test failed and three controls passed (`reviewer-red.log:268`; `crates/validate/tests/s3_client_get_status.rs:255`). |
| C3 Change | PASS | The functional change stays at the plain-GET response boundary and strengthens existing 204 expectations; the requested test is the only new test file (`crates/validate/src/s3/response.rs:369`; `crates/validate/tests/s3_client_nonconforming_responses.rs:1584`). |
| C4 Verification (red→green) | PASS | Restoring the fix made all four tests pass; independent coverage exercised 6/6 changed instrumentable lines; frozen CI passes, with a local snapshot caveat below (`reviewer-green.log:14`; `reviewer-diff-coverage.log:1`; `gate-logs/C4-ci.log:6745`). |
| C5 Causal adequacy | PASS | Rejecting non-200 success at the response boundary removes the demonstrated misclassification before an object escapes; this is input validation, not a capability probe hiding an eager/load-time cause (`crates/validate/src/s3/response.rs:373`; `crates/validate/src/s3.rs:384`). |
| T1 Structure | PASS | The correction uses the existing per-call interceptor and error classification, preserving dependency direction and keeping ranged/conditional capture separate (`crates/validate/src/s3.rs:374`; `crates/validate/src/s3.rs:488`; `crates/validate/src/s3/verbs.rs:274`). |
| T2 Shape | PASS | A named refusal preserves status, request id and a meaningful diagnostic; assertions check those facts and complete success bytes, with formatting and spelling checks passing (`crates/validate/src/s3/response.rs:203`; `crates/validate/tests/s3_client_get_status.rs:243`; `reviewer-static.log:1`). |
| T3 Runtime | PASS | Rejection adds no body buffering, I/O or clock reads; loopback tests preserve empty/nonempty 200s, ranged 206, DELETE 204 and PUT 200, with bounded waits and task ownership (`crates/validate/tests/s3_client_get_status.rs:93`; `crates/validate/tests/s3_client_get_status.rs:159`; `reviewer-green.log:9`). |
| T4 Contribution | FAIL | Update the living architecture in this patch — the public operation's acceptance contract changes while its architecture description omits the new rule, contrary to the mandatory docs-currency convention (`AGENTS.md:171`; `docs/design/architecture/05-building-block-view.md:344`; `crates/validate/src/s3.rs:370`). |
| T5 Judgment | NEEDS-HUMAN | Confirm the affected-path search across merged history and closed/rejected work — the brief asserts prior art was checked, but the available target has one synthetic commit and no remotes, so prior decisions cannot be independently established (`brief.md:46`; `reviewer-prior-art.log:5`). |
| Validation — fitness-to-purpose | NEEDS-HUMAN | Accept the scoped policy that every non-200 2xx is unreadable for plain GET while range/conditional probes retain their existing semantics — automated evidence proves the behavior, but product fitness remains a sign-off decision (`brief.md:31`; `crates/validate/src/s3.rs:370`). |

Source citations are relative to `$PDCA_TARGET`; evidence-log citations are relative to this review directory. The supplied target is readable and the patch reverse-check succeeds; `s3.rs` hunks have one-line offsets, so citations and coverage use the actual target rather than patch-header line numbers. Stash/pop restored the original tracked diff byte-for-byte; no source fix was made during review.

The single actionable finding is the missing architecture update. Add the plain-GET-only 200 rule, the `Unreadable` outcome for other 2xx responses, and the unchanged ranged/conditional behavior to `docs/design/architecture/05-building-block-view.md:344`. The three entries in `gate-logs/T4-batch-review.log:13` identify this same omission, so they count as one finding. Code-level rustdoc updates do not discharge `AGENTS.md:171`. The tracked #1165 deferral remains settled.

Verification used the real Rust toolchain and production client against a loopback endpoint that exhibits the forbidden behavior before the fix. With production stashed and the regression test retained, `cargo test --locked --offline -p wyrd-validate --test s3_client_get_status` returned 101 with three passes and one failure; after restoration it returned 0 with four passes. The failing cases include 206, 203, both 204 framings, 201 with length/chunked framing, and 299. Independent LLVM coverage reports all six changed instrumentable lines covered (`reviewer-diff-coverage.log:1`). Both TiKV feature clippy commands passed (`reviewer-tikv.log:208`). No external service or substituted tool is needed to reproduce this status-classification defect.

The full local CI rerun passed the new tests and all 28 nonconforming-response tests (`reviewer-ci.log:5024`; `reviewer-ci.log:5058`), but its advisory-db test and advisory preparation fail because this synthetic target has no `.github/advisory-db` gitlink (`reviewer-ci.log:5294`; `reviewer-ci.log:5312`). Direct `git ls-files -s -- .github/advisory-db` returned nothing. This is a target-state caveat, not a C4 patch defect: the frozen gate fetched the pinned database and passed the dependency scans (`gate-logs/C4-ci.log:5968`; `gate-logs/C4-ci.log:5992`; `gate-logs/C4-ci.log:6014`), then ended with all CI checks passed (`gate-logs/C4-ci.log:6745`). The rerun finished with exit 1 and exactly those two failed checks; its remaining simulation checks passed (`reviewer-ci.log:6043`). No patch-dependent test failure was found.

Contribution-artifact audit: **N/A**. The gate intentionally found `pr-description.md` absent; the substantive audit runs at publish (`gate-logs/T4-contribution.log:10`). This is neither a failure nor a human-clearance item. Mutation testing is pending for the settled round, not claimed green (`check-gates.json`, `C5-mutants`).

Prior-art confirmation remains separate from the code finding. The path-scoped `git log --all -- ...` investigation returned only the harness's synthetic base, and the bundle contains no merged/closed/rejected-work evidence beyond the brief's assertion (`reviewer-prior-art.log:5`). Human sign-off must confirm that history and the fitness decision above; the review remains advisory.

<!-- pdca:leaf-complete -->

### Advisory — adversary

# Adversarial review: issue 972, plain GET accepts only 200

I could not refute the code fix or its red→green proof. One finding stands: the living architecture doc is now wrong.

## Findings

- NEEDS-HUMAN [impl] — `docs/design/architecture/05-building-block-view.md:344` still states the old acceptance rule, and the patch does not touch it. It says: "A successful GET is outside the budget: its body streams, and is accepted with a correct `Content-Length` or with complete chunked framing, while a close-delimited body or chunked framing cut short is a body error."
  - Failing case: a plain GET answered `206` with `Content-Length: 100` and 100 bytes meets that sentence, but `crates/validate/src/s3/response.rs:374-375` now refuses it. A `204` with no framing header used to be a body error and is now `Unreadable`.
  - The same paragraph lists what the client reports as unreadable, and the new case is missing from it.
  - Rule: `AGENTS.md:113-114` says to update the living architecture "whenever the system changes", and `AGENTS.md:171-174` makes docs currency a merge requirement. Whether a client library method is an "API operation" is arguable. That the sentence is now false is not.
  - This is what the three blocking `T4-batch-review` findings report, so that red is warranted, not noise. The brief's scope names only the two source doc texts, which probably explains the miss.
  - Fix: say that a plain GET's object is a `200` only and any other 2xx is unreadable. Keep the ranged and conditional GETs as they are, since they still stream any 2xx.

## Attempted, not refuted

- **Red→green evidence.** I re-ran both legs in a scratch copy.
  - With the fix, `s3_client_get_status` passes 4 of 4 and `s3_client_nonconforming_responses` passes 28 of 28.
  - With `crates/validate/src` reverted and the tests kept, `crates/validate/tests/s3_client_get_status.rs:255` fails on all seven cases. Six come back as whole objects, and the `204` with no framing header comes back as `Body(LengthUndeclared)`.
  - The test drives the production `S3Client` over loopback. It matches the client's own sentence, not the bare status number, so the SDK's debug output cannot satisfy it.
- **Edited expectations** (`crates/validate/tests/s3_client_nonconforming_responses.rs:1583-1609`). They are tighter, not looser. The GET cases now pin the status, request id and refusal text, and the PUT and DELETE cases gained a detail check they lacked. All six GET cases are red on the base.
- **Inputs the patch does not test.** I probed the patched client with each of these to a plain GET:
  - Refused as `Unreadable` with the right status: a `206` whose body never arrives on a connection held open (refused in about 2 ms, not at a deadline), a `206` with an unparseable `Last-Modified`, with `Transfer-Encoding: gzip`, with a checksum header or with an `<Error>` body, and a `103` followed by a `206`.
  - A `204` with no request id reports `None` for it.
  - Unchanged: a `100` followed by a `200` is still the object, and a `304` is still a `Service` error.
- **`200` with `Content-Range: bytes 0-2/3000` and 3 bytes.** It is still returned as a 3-byte object. I do not count this against the patch: the brief's criterion is the status alone, and RFC 9110 §14.4 gives `Content-Range` no meaning on a `200`.
- **Spill-over to other verbs.** `ResponseGuard::streaming_success` has one caller, `crates/validate/src/s3.rs:374`. The ranged, conditional and `smoke` GETs use a different interceptor (`crates/validate/src/s3/verbs.rs:249-310`), so the new rule cannot reach them.
- **Panic path.** The `expect` at `crates/validate/src/s3.rs:390` relies on the framing slot being filled. A non-`200` returns an error before the SDK can produce an output, so the slot is always filled when it is read.
- **Flakiness.** The new test binary ran 150 times in sequence and 200 times at 32 in parallel with no failure.

## Context for sign-off

- No scenario calls `S3Client::get_object` today. `smoke` reads whole objects through `get_object_fetched` (`crates/validate/src/smoke.rs:755`), and the capability matrix judges that status. The fix therefore protects the client's contract and later scenarios, and does not change what `smoke` reports. This matches the brief's scope.
- `C5-mutants` is still pending, and I ran no mutation sweep.

<!-- pdca:leaf-complete -->

### Advisory — code-review

No introduced runtime correctness bugs or actionable reuse, simplification, or efficiency issues found in this diff.

- NEEDS-HUMAN [impl] — `crates/validate/src/s3/response.rs:374`: The new 200-only rule changes the public `get_object` acceptance contract, but the required living architecture update is missing. `docs/design/architecture/05-building-block-view.md:344` still describes successful GET acceptance by framing without this status restriction. Update that description to distinguish plain GET's `200` requirement and `Unreadable` result for other 2xx from ranged/conditional GET behavior, satisfying the rubric's docs-currency MUST. The frozen T4 batch review's three entries identify this same omission.

Validation evidence: frozen CI passed, all four new tests passed, and the non-200 regression test failed with production reverted. No tests were rerun against the read-only target.

<!-- pdca:leaf-complete -->

### Advisory — security-review

Assets: object-data integrity (§14.1); boundary: S3 endpoint responses consumed by the external validation client (§14.2 Internet / access-layer interface).

- No security findings or adverse security effect on the modelled defences. `crates/validate/src/s3/response.rs:369` rejects non-200 2xx responses before exposing a whole-object body; accepted 200 responses retain framing validation at `crates/validate/src/s3.rs:391`, and buffered responses retain their limits at `crates/validate/src/s3/response.rs:396`. This strengthens client response validation without weakening a §14.5 mitigation or changing the §14.2 trust boundaries. The diff adds no dependencies, unsafe code, credential handling, or transport-policy changes.
- Rejection coverage is preserved, consistent with §14.6–§14.7: `crates/validate/tests/s3_client_get_status.rs:199` requires unexpected successes to be `Unreadable` with the actual status and request ID; `crates/validate/tests/s3_client_nonconforming_responses.rs:1584` still requires malformed 204 responses to fail. The frozen `C4-verify` log records the new regression failing before the fix and passing afterward; `C4-ci` records all four new tests and all 28 nonconforming-response tests passing. No builds or tests were run for this reading review.

<!-- pdca:leaf-complete -->

### Finding triage — shadow mode, does not route (docs/finding-triage.md)

**Would:** rebuild — 1 IMPL P0-P2 finding\(s\); gating gate red: T4 batched multi-pass rubric review \(3x codex, union, triaged\); 1 HUMAN finding\(s\) held for the handover.  
**Today's rule (auto-iterate, as `pdca flow` applies it) decides:** rebuild.  
**Success criterion met (model's view):** yes.

| Type | Prio | Finding | Where | Source |
|---|---|---|---|---|
| IMPL | P0 | The living architecture doc still describes the old plain-GET acceptance rule \(by framing alone\), and the patch does not update it to say only \`200\` is the whole object and any other 2xx is \`Unreadable\`. | docs/design/architecture/05-building-block-view.md:344 | T4 batched multi-pass rubric review \(gating gate, 3 entries\); reviewer T4 Contribution; advisory adversary; advisory code-review |
| HUMAN | P2 | The brief's prior-art claim cannot be independently confirmed, because the review target has one synthetic commit and no remotes, so merged, closed or rejected work on these paths cannot be searched. | brief.md:46 | reviewer T5 Judgment |

Notes: The code fix meets the success criterion. The new test is red before the fix and green after it. Coverage is 100%. \`cargo xtask ci\` and the tikv gates pass. The security, adversary and code reviewers found no behavioural defect. The only red is the missing architecture-doc update, which all three batch-review entries and every reviewer flag. Count it as one fix; the brief's scope probably omitted it because it named only the two source doc texts. The builder's claim in build-notes that "no architecture doc update is due" is contradicted. The reviewer's local CI rerun failed two advisory-db checks only because the synthetic target lacks the \`.github/advisory-db\` gitlink. The frozen gate passed them, so this is not a patch defect. C5 mutants are still pending. The adversary noted that a \`200\` with a \`Content-Range\` is still accepted, which is outside the status-only criterion and not counted. Conflicts with #1105 on the same classification files.

## 6. NEEDS-HUMAN — items the human must clear before sign-off
- [ ] T5 Judgment — Confirm the affected-path search across merged history and closed/rejected work — the brief asserts prior art was checked, but the available target has one synthetic commit and no remotes, so prior decisions cannot be independently established (`brief.md:46`; `reviewer-prior-art.log:5`).
- [ ] Validation — fitness-to-purpose — Accept the scoped policy that every non-200 2xx is unreadable for plain GET while range/conditional probes retain their existing semantics — automated evidence proves the behavior, but product fitness remains a sign-off decision (`brief.md:31`; `crates/validate/src/s3.rs:370`).
- [ ] `docs/design/architecture/05-building-block-view.md:344` still states the old acceptance rule, and the patch does not touch it. It says: "A successful GET is outside the budget: its body streams, and is accepted with a correct `Content-Length` or with complete chunked framing, while a close-delimited body or chunked framing cut short is a body error."
- [ ] `crates/validate/src/s3/response.rs:374`: The new 200-only rule changes the public `get_object` acceptance contract, but the required living architecture update is missing. `docs/design/architecture/05-building-block-view.md:344` still describes successful GET acceptance by framing without this status restriction. Update that description to distinguish plain GET's `200` requirement and `Unreadable` result for other 2xx from ranged/conditional GET behavior, satisfying the rubric's docs-currency MUST. The frozen T4 batch review's three entries identify this same omission.
- [ ] C5 surviving mutants on the bundle diff (cargo mutants --in-diff) NEVER RAN — deferred to the settled round, which did not run on this patch; `pdca run <id>` runs it
- [ ] T4 batched multi-pass rubric review (3x codex, union, triaged) FAILED (gating) — review-branch: 3 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_972/review-b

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
- Iteration delta (if iterating): Auto-iterate (round 1): rebuilding for the implementation-level findings — `docs/design/architecture/05-building-block-view.md:344` still states the old acceptance rule, and the patch does not touch it. It says: "A successful GET is outside the budget: its body streams, and is accepted with a correct `Content-Length` or with complete chunked framing, while a close-delimited body or chunked framing cut short is a body error."; `crates/validate/src/s3/response.rs:374`: The new 200-only rule changes the public `get_object` acceptance contract, but the required living architecture update is missing. `docs/design/architecture/05-building-block-view.md:344` still describes successful GET acceptance by framing without this status restriction. Update that description to distinguish plain GET's `200` requirement and `Unreadable` result for other 2xx from ranged/conditional GET behavior, satisfying the rubric's docs-currency MUST. The frozen T4 batch review's three entries identify this same omission.; T4 batched multi-pass rubric review (3x codex, union, triaged) FAILED (gating) — review-branch: 3 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_972/review-b. Deferred, not addressed here: 1 finding(s) that need human judgment, held in deferred-findings.json for the human at handover — not build work
- By / date: auto-iterate / 2026-12-28

## 10. Act candidates (hints for the next Act review)
- Plan advisory: 0 finding(s); brief revised: no (plan-advisory-*.md)
- (empty is the common case)
