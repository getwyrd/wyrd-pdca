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
- C4 diff coverage: changed lines executed by the patch's tests: pass — diff coverage 100.0% — 6 of 6 instrumentable changed lines executed (floor 80%); 6 of 42 changed lines were instrumentab
- C5 surviving mutants on the bundle diff (cargo mutants --in-diff): pending — deferred to the settled round (rounds = "settled")

## 4. Conformance (Check — stack)
- T1 Structure: none — (no gate configured)
- T2 Shape: none — (no gate configured)
- T3 Runtime: none — (no gate configured)
- T4 batched multi-pass rubric review (3x codex, union, triaged): pass — review-branch: 0 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_972/review-b
- T4 contribution artifacts complete (user-impact opener + tracker id in both): deferred — pr-description.md not drafted yet — the substantive T4 audit of the contribution artifacts runs at publish
- T4 tikv feature compiles (crate + server selection arms): pass —     Finished `dev` profile [unoptimized + debuginfo] target(s) in 14.93s
- T5 Judgment: none — reviewer + human sign-off
- T5 judgment: → see §5.

## 5. Advisory review (artifact-only, decorrelated)
Reviewer ran without build-notes.md. Summary:

Independent red→green evidence supports the #972 fix: plain `S3Client::get_object` must reject every non-200 2xx instead of reporting a partial or empty response as the whole object.

| Item | Verdict | Basis |
|------|---------|-------|
| C1 Spec | PASS | Whole-object callers need an explicit status contract; the brief specifies rejected statuses, diagnostic fields, valid framing, and unaffected operations (`brief.md:10`; `crates/validate/src/s3.rs:371`). |
| C2 Reproduction (red pre-fix) | PASS | Independent stashing reproduced false whole-object success for 206, 203, 204, 201 and 299; the regression failed while three preservation tests passed (`review-reruns.log:21`; `review-reruns.log:34`). |
| C3 Change | PASS | The six-file patch stays within the requested status rule and expectations, adds exactly one test file, and resolves the previous living-architecture omission (`patch.diff:159`; `crates/validate/tests/s3_client_nonconforming_responses.rs:1584`; `docs/design/architecture/05-building-block-view.md:344`). |
| C4 Verification (red→green) | PASS | Independent restoration produced 4/4 new and 28/28 existing passing tests; frozen full-CI evidence also finishes successfully (`review-reruns.log:68`; `review-reruns.log:102`; `gate-logs/C4-ci.log:6743`). |
| C5 Causal adequacy | PASS | Refusing non-200 success before returning an object removes the erroneous acceptance directly; this is protocol validation, with no optional-capability probe or load-time workaround (`crates/validate/src/s3/response.rs:369`; `crates/validate/tests/s3_client_get_status.rs:243`). |
| T1 Structure | PASS | The existing per-call response/error boundary preserves dependency direction; independent blackbox and shared-state scans pass, with no new clock, crate, or dependency (`crates/validate/src/s3.rs:375`; `review-scanners.log:232`; `review-scanners.log:237`). |
| T2 Shape | PASS | Callers retain the actual status, request ID and explanatory diagnostic; assertions check all three, and public/error/architecture documentation agrees (`crates/validate/src/s3.rs:492`; `crates/validate/src/s3/error.rs:29`; `crates/validate/tests/s3_client_get_status.rs:243`; `docs/design/architecture/05-building-block-view.md:344`). |
| T3 Runtime | PASS | Rejection adds no body buffering or external wait; valid 200 streaming, ranged 206, DELETE 204 and PUT 200 remain exercised successfully, with existing framing protections passing (`crates/validate/src/s3/response.rs:374`; `review-reruns.log:63`; `review-reruns.log:102`). |
| T4 Contribution | N/A | Contribution artifacts are intentionally drafted after Check; their substantive audit must rerun at publish, so the deferred row is neither verified green nor a finding (`gate-logs/T4-contribution.log:10`). |
| T5 Judgment | NEEDS-HUMAN | Confirm merged history and closed/rejected work by every affected path before accepting novelty — the brief asserts a path check, but this artifact-only copy contains one synthetic commit and no remote or search records (`brief.md:46`; `review-evidence-audit.log:6`). |
| Validation — fitness-to-purpose | NEEDS-HUMAN | Accept the stricter plain-GET compatibility contract for intended deployments — executable tests establish rejection and preservation behavior, while whether that policy meets operational needs remains the sign-off decision (`crates/validate/src/s3.rs:371`; `docs/design/architecture/05-building-block-view.md:344`). |

No implementation defect was found. Source citations above resolve against `$PDCA_TARGET`; bundle and review-log citations resolve against this report's directory. The supplied target compiled successfully and showed no stale-base caveat. Its tracked diff and status were restored exactly after the temporary stash (`review-reruns.log:105`).

Independent verification used the real Rust toolchain and production client over loopback. `cargo test --offline --locked -p wyrd-validate --test s3_client_get_status` failed on the base with the precise shortened-object outcomes, then passed with the patch. The patched run also included `--test s3_client_nonconforming_responses`. Formatting, spelling, docs lint, Clippy with warnings denied, blackbox dependency checking and the shared-state scanner all passed (`review-scanners.log:1`; `review-scanners.log:228`). The loopback fixture demonstrably exhibits the forbidden failure; it is not a substitute for an unexercised external dependency. The brief requires none (`brief.md:39`).

The remaining gate judgments use the supplied frozen logs; they are not claimed as independent full reruns:

- **C4-ci — PASS:** captured output contains docs lint/render, formatting, Clippy, build, tests, dependency scans, conformance and DST, ending successfully (`gate-logs/C4-ci.log:13`; `gate-logs/C4-ci.log:6013`; `gate-logs/C4-ci.log:6743`).
- **C4-verify — PASS:** the recorded 3-pass/1-fail base and 4-pass patched result agrees with the independent reproduction (`gate-logs/C4-verify.log:14`; `gate-logs/C4-verify.log:42`).
- **C4-diff-cov — PASS:** coverage reports 6/6 instrumentable changed lines executed; its 36 unscored lines are not counted as coverage (`gate-logs/C4-diff-cov.log:81`).
- **T4-batch-review — PASS:** the log records three clean passes and zero blocking findings (`gate-logs/T4-batch-review.log:10`). **host-tikv — PASS:** both requested feature builds finish (`gate-logs/host-tikv.log:114`; `gate-logs/host-tikv.log:213`).
- **T4-contribution — N/A:** deferred to the required publish audit (`gate-logs/T4-contribution.log:10`). **C5-mutants — N/A this round:** scheduled for the settled round; no mutation result is claimed (`check-gates.json:73`).

The standing rubric's docs-currency concern is resolved at `docs/design/architecture/05-building-block-view.md:344`. The status rule does not reach the separate ranged/conditional capture path (`crates/validate/src/s3/verbs.rs:274`; `crates/validate/src/s3/verbs.rs:297`). Existing 204 expectations are strengthened to require the correct refusal reason. The tracked #1165 deferral remains settled and outside scope.

Prior-art confirmation remains specifically limited by the supplied evidence: the affected-path history query returned only synthetic base `3581a2d`, and the remote query returned nothing (`review-evidence-audit.log:1`). A human must confirm the merged and closed/rejected searches for the six paths listed in `review-evidence-audit.log:6`; this is an evidence/sign-off question, not builder-fixable code work.

<!-- pdca:leaf-complete -->

### Advisory — adversary

# Adversarial review: issue 972

**Verdict: the fix itself is not refuted.** I found one hole in the tests, which the patch opened, and one doc nit.

- NEEDS-HUMAN [impl] — `crates/validate/tests/s3_client_nonconforming_responses.rs:1583-1590`: the patch removes the only test that a `204` framing a body is refused as `BodyError::Framing` on a GET. `get_object` now stops at the status, so its cases no longer reach the `204` arm of `Framing::of` (`crates/validate/src/s3/response.rs:143`). Ranged and conditional GETs still depend on that arm, and the patch documents the behaviour for them at `crates/validate/src/s3/error.rs:185-187`, with no test behind it.
  - **Failing case:** I changed the arm to `204 => !get && !matches!(framing, …)`, which stops refusing these responses on GETs. With the patch, the whole `wyrd-validate` suite passes. On the base source and tests, the same change fails `a_204_with_body_framing_is_refused` (`204-chunked-nothing-sent [GET]: accepted as a 0-byte object of 5`).
  - **Not covered elsewhere:** the HEAD `204` case (`crates/validate/tests/s3_client_smoke_verbs.rs:4278`) sends `gzip, chunked`, which is untrusted whatever the status. The deferred `C5-mutants` gate works on the diff, and this line is not in it.
  - **Severity:** low. Behaviour is correct today: `get_object_range` answered `204` with `Content-Length: 5`, or with `Transfer-Encoding: chunked`, returns `BodyError::Framing`.
  - **Fix:** add a ranged GET answered `204` with `Transfer-Encoding: chunked` and nothing after the head, expecting `BodyError::Framing`.
- Doc nit, no action needed for acceptance: `crates/validate/src/s3/answer.rs:208-211` still says framing is refused "as `S3Client::get_object` refuses it" and lists a `204` that frames a body. `get_object` now refuses that `204` for its status. The patch corrected the same statement in `s3/error.rs` but not here.

## Attempted and not refuted

- **Red→green evidence:** reproduced in a scratch copy. With `crates/validate/src` reverted, `s3_client_get_status` has 1 failure and 3 passes: six of the seven 2xx cases come back as whole objects, and the unframed `204` as `LengthUndeclared`. With the fix, 4 of 4 pass, as do all 28 tests in `s3_client_nonconforming_responses`. The tests drive the production `S3Client` over loopback, and they match the client's own wording, not a bare status number that the SDK's report would quote anyway.
- **Other inputs to the status check** (`crates/validate/src/s3/response.rs:374`): each of these is `Unreadable` with the right status, request id and wording:
  - `205`, `226`, and a `206` with no reason phrase;
  - a `206` whose `Content-Range` covers the whole object;
  - a `206` with a valid or malformed `x-amz-checksum-crc32`, or a malformed `Last-Modified`;
  - a `206` with `gzip, chunked`, with no framing header, or cut short;
  - a `204` followed by stray bytes.
- **A `200` carrying `Content-Range: bytes 0-99/3000`:** still returned as a 100-byte object. This is not a defect in the patch: the brief's criterion is the status alone, and RFC 9110 §14.4 gives `Content-Range` no meaning on a `200`.
- **Spill-over to other verbs:** none found. `ResponseGuard::streaming_success` is used only by `get_object`; `smoke`'s whole GET uses `get_object_fetched` (`crates/validate/src/s3/verbs.rs:249`), which the brief leaves out of scope.
- **Iteration 1 carry-forward:** addressed. `docs/design/architecture/05-building-block-view.md:344` now separates the plain GET's `200` rule from the other GETs, and it matches the code.

<!-- pdca:leaf-complete -->

### Advisory — code-review

No findings. No patch-introduced correctness bugs or actionable reuse, simplification, or efficiency issues found.

Reviewed the status guard (`crates/validate/src/s3/response.rs:374`), error propagation (`crates/validate/src/s3.rs:491`), regression assertions (`crates/validate/tests/s3_client_get_status.rs:243`), revised 204 expectations (`crates/validate/tests/s3_client_nonconforming_responses.rs:1584`), and architecture update (`docs/design/architecture/05-building-block-view.md:344`) against the read-only target. All 17 diff hunks match the target source.

Validation relied on the frozen gate logs: CI passed, the four new tests passed with the fix, the rejection test failed without it, and all six instrumentable changed production lines were covered. Tests were not rerun.

<!-- pdca:leaf-complete -->

### Advisory — security-review

Assets and boundaries: object-data integrity (§14.1), at the S3 endpoint → external validation-client response boundary (§14.2 Internet/access layer).

- No security findings. `crates/validate/src/s3/response.rs:374` strengthens response validation: a plain GET's non-200 2xx is refused before an object body is returned. `crates/validate/src/s3.rs:385` propagates that refusal; the existing framing checks and body deadlines remain in force. No weakening of a §14.5 mitigation, new disclosure, or supply-chain expansion was identified. The effect is confined to the validation client, with no change to Wyrd's storage trust boundaries or authorities (§14.2).
- No missing abuse-case regression identified for this change (§14.6–§14.7). `crates/validate/tests/s3_client_get_status.rs:242` requires the unexpected statuses to produce `Unreadable` with the original status, request ID, and status-specific detail. `crates/validate/tests/s3_client_nonconforming_responses.rs:1584` preserves rejection of malformed 204 responses, and `crates/validate/tests/s3_client_get_status.rs:259` retains valid full-object acceptance checks.

Read-only review of the supplied diff, brief, frozen gate evidence, and target source/security documentation. Frozen logs report the four new tests passing, the rejection test failing without the fix, and all 28 nonconforming-response tests passing. No build or tests were run for this review.
<!-- pdca:leaf-complete -->

### Finding triage — shadow mode, does not route (docs/finding-triage.md)

**Would:** rebuild — 1 IMPL P0-P2 finding\(s\); 1 HUMAN finding\(s\) held for the handover.  
**Today's rule (auto-iterate, as `pdca flow` applies it) decides:** rebuild.  
**Success criterion met (model's view):** yes.

| Type | Prio | Finding | Where | Source |
|---|---|---|---|---|
| IMPL | P2 | The patch leaves no test that a GET answered 204 with body framing is refused as BodyError::Framing; ranged and conditional GETs still rely on that arm of Framing::of. | crates/validate/tests/s3\_client\_nonconforming\_responses.rs:1583-1590 | advisory adversary \(also in §6 open-items as \[impl\]\) |
| HUMAN | P2 | Prior-art and closed/rejected-work search by affected path cannot be confirmed: the artifact copy has one synthetic commit and no remote. | brief.md:46 | reviewer T5 Judgment \(also deferred from an earlier round in §6\) |
| IMPL | P3 | A doc comment still says framing is refused 'as S3Client::get\_object refuses it' and lists a body-framing 204, which get\_object now refuses for its status instead. | crates/validate/src/s3/answer.rs:208-211 | advisory adversary |

Proposed follow-up issues (IMPL P3):

* Update answer.rs framing doc to reflect get\_object's 200-only status rule

Notes: All gating gates pass, including xtask ci, T4 batch review and host-tikv. Red→green was reproduced independently by the reviewer and the adversary, and the iteration-1 architecture-doc finding is resolved. C5 mutants is pending for the settled round, and the contribution check is deferred to publish. The adversary's own fix for the test gap is to add a ranged GET answered 204 with Transfer-Encoding: chunked, expecting BodyError::Framing, in the existing nonconforming-responses file; this keeps the brief's one-new-test-file rule. The T5 prior-art item appears twice in §6 \(this round and deferred from an earlier one\) and is listed once here.

## 6. NEEDS-HUMAN — items the human must clear before sign-off
- [ ] T5 Judgment — Confirm merged history and closed/rejected work by every affected path before accepting novelty — the brief asserts a path check, but this artifact-only copy contains one synthetic commit and no remote or search records (`brief.md:46`; `review-evidence-audit.log:6`).
- [ ] Validation — fitness-to-purpose — Accept the stricter plain-GET compatibility contract for intended deployments — executable tests establish rejection and preservation behavior, while whether that policy meets operational needs remains the sign-off decision (`crates/validate/src/s3.rs:371`; `docs/design/architecture/05-building-block-view.md:344`).
- [ ] `crates/validate/tests/s3_client_nonconforming_responses.rs:1583-1590`: the patch removes the only test that a `204` framing a body is refused as `BodyError::Framing` on a GET. `get_object` now stops at the status, so its cases no longer reach the `204` arm of `Framing::of` (`crates/validate/src/s3/response.rs:143`). Ranged and conditional GETs still depend on that arm, and the patch documents the behaviour for them at `crates/validate/src/s3/error.rs:185-187`, with no test behind it.
- [ ] C5 surviving mutants on the bundle diff (cargo mutants --in-diff) NEVER RAN — deferred to the settled round, which did not run on this patch; `pdca run <id>` runs it
- [ ] T5 Judgment — Confirm the affected-path search across merged history and closed/rejected work — the brief asserts prior art was checked, but the available target has one synthetic commit and no remotes, so prior decisions cannot be independently established (`brief.md:46`; `reviewer-prior-art.log:5`).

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
- Iteration delta (if iterating): Auto-iterate (round 2): rebuilding for the implementation-level findings — `crates/validate/tests/s3_client_nonconforming_responses.rs:1583-1590`: the patch removes the only test that a `204` framing a body is refused as `BodyError::Framing` on a GET. `get_object` now stops at the status, so its cases no longer reach the `204` arm of `Framing::of` (`crates/validate/src/s3/response.rs:143`). Ranged and conditional GETs still depend on that arm, and the patch documents the behaviour for them at `crates/validate/src/s3/error.rs:185-187`, with no test behind it.. Deferred, not addressed here: 1 finding(s) that need human judgment, held in deferred-findings.json for the human at handover — not build work
- By / date: auto-iterate / 2026-12-28

## 10. Act candidates (hints for the next Act review)
- Plan advisory: 0 finding(s); brief revised: no (plan-advisory-*.md)
- (empty is the common case)
