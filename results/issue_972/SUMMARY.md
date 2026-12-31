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
- C4 per-fix red->green: this patch's test red pre-fix, green post-fix: pass — run-verify.sh: PASS — red without the fix, green with it (3 test(s) ran, 1 red without the fix).
- C4 diff coverage: changed lines executed by the patch's tests: pass — diff coverage 100.0% — 6 of 6 instrumentable changed lines executed (floor 80%); 6 of 48 changed lines were instrumentab
- C5 surviving mutants on the bundle diff (cargo mutants --in-diff): pass — 4 mutants tested in 2m: 3 caught, 1 unviable

## 4. Conformance (Check — stack)
- T1 Structure: none — (no gate configured)
- T2 Shape: none — (no gate configured)
- T3 Runtime: none — (no gate configured)
- T4 batched multi-pass rubric review (3x codex, union, triaged): pass — review-branch: 0 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_972/review-b
- T4 contribution artifacts complete (user-impact opener + tracker id in both): deferred — pr-description.md not drafted yet — the substantive T4 audit of the contribution artifacts runs at publish
- T4 tikv feature compiles (crate + server selection arms): pass —     Finished `dev` profile [unoptimized + debuginfo] target(s) in 14.85s
- T5 Judgment: none — reviewer + human sign-off
- T5 judgment: → see §5.

## 5. Advisory review (artifact-only, decorrelated)
Reviewer ran without build-notes.md. Summary:

The #972 fix preventing plain GETs from treating non-200 2xx responses as whole objects passes technical review; prior-art confirmation and fitness-to-purpose remain human decisions.

| Item | Verdict | Basis |
|------|---------|-------|
| C1 Spec | PASS | The acceptance contract is falsifiable and preserves valid empty objects and other verbs; required status, request-id and diagnostic evidence is explicit (`brief.md:10`; `crates/validate/src/s3.rs:374`). |
| C2 Reproduction (red pre-fix) | PASS | Independently stashing production changes exposes all 12 negative cases, including a 100-byte partial object reported as complete, while both positive tests stay green (`reviewer-red.log:17`; `crates/validate/tests/s3_client_get_status.rs:350`). |
| C3 Change | PASS | A non-200 success can no longer escape as the whole object, and the existing error boundary retains the response status and request id (`crates/validate/src/s3/response.rs:375`; `crates/validate/src/s3.rs:493`). |
| C4 Verification (red→green) | PASS | Independent red→green succeeds; the pinned compiler also passes all 31 relevant tests, and frozen CI reports its full suite green (`reviewer-red.log:36`; `reviewer-green-after.log:12`; `reviewer-pinned-tests.log:295`; `gate-logs/C4-ci.log:6742`). |
| C5 Causal adequacy | PASS | The overly broad success predicate is corrected at the response boundary; this is request validation, not a capability probe masking a load-time cause, and refusal also works when the response body never arrives (`crates/validate/src/s3/response.rs:377`; `crates/validate/tests/s3_client_get_status.rs:454`). |
| T1 Structure | PASS | Request-specific acceptance stays within the existing interceptor/error seam, without changing dependencies or the separate response-capture path used by ranged and conditional GETs (`crates/validate/src/s3.rs:378`; `crates/validate/src/s3/verbs.rs:274`; `crates/validate/src/s3/verbs.rs:297`). |
| T2 Shape | PASS | The six-file patch stays within the brief, adds exactly one test file, and synchronizes the public contract with the required living architecture description (`crates/validate/tests/s3_client_get_status.rs:1`; `crates/validate/src/s3/error.rs:26`; `docs/design/architecture/05-building-block-view.md:344`). |
| T3 Runtime | PASS | Invalid statuses are refused without waiting for a held-back body; valid framing, empty objects and other verbs retain passing coverage, and test exchanges have bounded completion with owned tasks (`crates/validate/tests/s3_client_get_status.rs:172`; `crates/validate/tests/s3_client_get_status.rs:454`; `reviewer-pinned-tests.log:257`; `reviewer-pinned-tests.log:291`). |
| T4 Contribution | PASS | The docs-currency obligation and both carry-forward corrections are satisfied; the frozen three-pass review is clean, while the publish-artifact audit is N/A until publish (`docs/design/architecture/05-building-block-view.md:344`; `crates/validate/tests/s3_client_nonconforming_responses.rs:1635`; `gate-logs/T4-batch-review.log:10`; `gate-logs/T4-contribution.log:10`). |
| T5 Judgment | NEEDS-HUMAN | Confirm the affected-file prior-art search covered merged history and closed/rejected work — the brief asserts it, but this single-commit snapshot has no remotes or historical query evidence, so duplication or a previously rejected approach cannot be independently ruled out (`brief.md:46`; `reviewer-prior-art.log:2`; `reviewer-prior-art.log:14`). |
| Validation — fitness-to-purpose | NEEDS-HUMAN | Accept the strict plain-GET contract for the validator's intended endpoints — executable tests establish the specified behavior, while compatibility and fitness for the intended use remain a sign-off decision (`brief.md:10`; `brief.md:31`; `docs/design/architecture/05-building-block-view.md:344`). |

No builder-fixable defect was found. The two previous implementation findings are resolved: the architecture now distinguishes plain GET acceptance from responses whose status the caller judges, and ranged plus conditional GETs explicitly retain their `204` framing refusal coverage (`docs/design/architecture/05-building-block-view.md:344`; `crates/validate/tests/s3_client_nonconforming_responses.rs:1638`). The tracked `Content-Length`/`Transfer-Encoding` deferral remains settled and outside this patch (`brief.md:35`; `crates/validate/src/s3/response.rs:104`).

Independent verification exercised the production client over loopback. The red leg stashed only the three production-source changes, retained the regression tests, and failed on the expected behavior with exit 101; the restored patch passed all three tests with exit 0. All six patch files were restored byte-for-byte, and reverse-application checking confirms that the supplied target matches the patch (`reviewer-stash.log:18`). This first red→green run used the host Rust 1.96.1; the subsequent two-test-target run used repository-pinned Rust 1.96.0 and passed 3 status tests plus 28 nonconforming-response tests (`reviewer-pinned-tests.log:261`; `reviewer-pinned-tests.log:295`).

The test and scanner checks can be repeated from the disposable target with:

```sh
export CARGO_TARGET_DIR="$PDCA_TARGET/../reviewer-build"
cargo test --offline --locked -p wyrd-validate --test s3_client_get_status
cargo test --offline --locked -p wyrd-validate --test s3_client_get_status --test s3_client_nonconforming_responses
cargo fmt --all -- --check
python3 docs/publishing/tools/lint_docs.py
git diff --check
# typos was also run over all six affected files.
```

Formatting, documentation lint, changed-file spelling and whitespace checks all passed (`reviewer-scanners.log:1`). The scripted endpoint is adequate for this defect: it demonstrably produces the forbidden result before the fix, uses the actual client, and requires no external service or substituted build tool. The brief declares no external dependencies (`brief.md:39`).

The remaining gate conclusions use the supplied frozen logs; full workspace CI, LLVM coverage, TiKV feature compilation and the batched review were not independently repeated. Harness wrappers are outside the supplied target, as expected. Their evidence supports these limited conclusions:

| Gate | Verdict | Evidence |
|------|---------|----------|
| C4-ci | PASS | Frozen output shows fmt, clippy, build, tests, dependency checks, conformance and DST completion, ending in all checks passed (`gate-logs/C4-ci.log:30`; `gate-logs/C4-ci.log:6012`; `gate-logs/C4-ci.log:6742`). |
| C4-verify | PASS | Frozen output shows the same 12 incorrect pre-fix outcomes and 3 green post-fix tests; independently reproduced (`gate-logs/C4-verify.log:14`; `gate-logs/C4-verify.log:26`; `gate-logs/C4-verify.log:48`). |
| C4-diff-cov | PASS | Frozen measurement covers 6 of 6 instrumentable changed lines; the other 42 changed production lines were unscored, not claimed covered (`gate-logs/C4-diff-cov.log:36`; `gate-logs/C4-diff-cov.log:49`). |
| C5-mutants | N/A | Not scheduled for this round: the row is pending for the settled round; no mutation result is claimed (`check-gates.json:70`; `check-gates.json:73`). |
| T4-batch-review | PASS | Frozen output records three clean passes and zero blocking findings (`gate-logs/T4-batch-review.log:10`). |
| T4-contribution | N/A | Contribution artifacts are drafted after Check; the substantive artifact audit must run at publish (`gate-logs/T4-contribution.log:10`). |
| host-tikv | PASS | Frozen output shows both requested feature compilations completing successfully; this establishes compilation, not a live TiKV integration run (`gate-logs/host-tikv.log:2`; `gate-logs/host-tikv.log:114`; `gate-logs/host-tikv.log:213`). |

Prior-art confirmation remains the evidence gap. Path-specific history queries for every affected file returned only the harness's synthetic base commit, or no entry for the new file; no remote or closed/rejected-work records were supplied (`reviewer-prior-art.log:2`). At sign-off, confirm the brief's prior-art claim against actual merged history and closed/rejected work for those six paths. No source-state or toolchain caveat prevents evaluating this patch, and no acceptance gate is imposed by this advisory report.

All source citations above refer to the supplied `$PDCA_TARGET`, `target/` under this review directory. Evidence-log citations refer to files in the review directory. The supplied target's root rubric was applied; no `INTEGRATION.md` was present in that target or the supplied input files.

<!-- pdca:leaf-complete -->

### Advisory — adversary

# Adversarial review — issue 972 (round 3)

**Result: could not refute the fix.** No NEEDS-HUMAN items. I re-ran the evidence in a scratch copy
of `$PDCA_TARGET`; it did not rest on the gate logs alone. The last two bullets are notes, not
requests for work.

## Attempts that failed to refute it

- **Red→green evidence: holds.** With only `crates/validate/src/s3/response.rs` reverted to the base,
  `crates/validate/tests/s3_client_get_status.rs:487` fails with all 12 answers wrongly classified,
  the issue's three as `Ok` (a 100-byte object for the `206` and the `203`, an empty one for the `204`
  with `Content-Length: 0`). With the fix, 3 of 3 pass. This matches `gate-logs/C4-verify.log`. The test
  drives the production `S3Client` over a real loopback socket, with nothing re-implemented or mocked.
- **Round-2 carry-forward (lost `204` framing coverage): really fixed.** I disabled the `204` arm of
  `Framing::of` for GETs only (`crates/validate/src/s3/response.rs:146`), with the fix in place.
  `a_204_with_body_framing_is_refused` then fails at
  `crates/validate/tests/s3_client_nonconforming_responses.rs:1650` (`Overrun` in place of `Framing`).
- **Loosened expectations: none found.** The changed plain-GET cases now require `Unreadable`, status
  204 and the client's own wording. All six fail on the base, so they are not vacuous.
- **Inputs the patch's tests do not send: all refused** at
  `crates/validate/src/s3/response.rs:377`, with the right status, request id and `HTTP <status>`
  detail. Tried: `202`, `205`, `207`, `226`; a `103` interim response before a `206`; and a `206` with a
  wrong `x-amz-checksum-crc32`, a malformed `Last-Modified`, bytes past its `Content-Length`, both
  framing headers, or two request ids. A `103` before a `200` is still the object. `300` and `304`
  still classify as `Service`.
- **`200` carrying `Content-Range: bytes 0-99/3000` and 100 bytes: still `Ok`, 100 bytes**
  (`crates/validate/src/s3/response.rs:377`). Not counted as a refutation: RFC 9110 §14.4 gives
  `Content-Range` no meaning on a `200`, and the brief limits this change to the status rule.
- **`smoke`'s own whole GET as a bypass: no leak.** `get_object_fetched`
  (`crates/validate/src/s3/verbs.rs:249`) sends no `Range` and accepts any 2xx, but the matrix holds
  that row to `200` (`crates/validate/src/matrix.rs:1058`), so a `206` there is a `protocol` finding.
  The brief puts these verbs out of scope.

## Notes, no action required

- **Reach of the fix.** No production code calls `S3Client::get_object`
  (`crates/validate/src/s3.rs:377`) today: its only callers are tests, and `smoke` uses the verb above.
  The change corrects the library contract for later scenarios. It does not change anything the
  shipped binary reports now, so the PR text should not claim that it does.
- **One doc comment is slightly behind.** `crates/validate/src/s3/answer.rs:208-210` says the framing
  cases, "a `204` that frames a body" included, are refused "as `S3Client::get_object` refuses it". That
  method now refuses such a `204` for its status, as `crates/validate/src/s3/error.rs:185-188` says. It
  is still refused, so the comment is imprecise rather than false, and not worth a rebuild on its own.

Not covered: the `C5-mutants` row is still pending (deferred to the settled round). I ran the one
targeted mutant above, not a sweep, and did not re-run `cargo xtask ci`; for that I rely on
`gate-logs/C4-ci.log`, which ends "all checks passed".

<!-- pdca:leaf-complete -->

### Advisory — code-review

No findings. No introduced correctness bugs or actionable reuse, simplification, or efficiency issues were identified in this diff.

Reviewed the status guard (`crates/validate/src/s3/response.rs:375`), its existing error-classification path (`crates/validate/src/s3.rs:493`), the new status assertions (`crates/validate/tests/s3_client_get_status.rs:475`), preserved ranged/conditional framing assertions (`crates/validate/tests/s3_client_nonconforming_responses.rs:1635`), and the architecture update (`docs/design/architecture/05-building-block-view.md:344`). All references were checked against `$PDCA_TARGET`.

Validation evidence: frozen logs show the new suite red before the fix and green afterward, all 28 nonconforming-response tests passing, all six instrumentable changed lines covered, and `cargo xtask ci` passing. Tests were not rerun during this read-only review.

<!-- pdca:leaf-complete -->

### Advisory — security-review

Assets/boundaries touched: object-data integrity as observed by the validation client (§14.1), at its external S3 client/endpoint interface (§14.2); no internal storage or control-plane boundary changes.

- No security findings. `crates/validate/src/s3/response.rs:375` rejects non-200 plain-GET successes before exposing an object body, preserving the existing framing checks and buffering limits. This hardens response validation without weakening any §14.5 mitigation or introducing new credential disclosure, unsafe code, dependencies, or transport fallback. The contract is reflected in `docs/design/architecture/05-building-block-view.md:344`; no threat-model update is needed.
- Abuse-case coverage is preserved (§14.6–§14.7). `crates/validate/tests/s3_client_get_status.rs:351` requires non-200 successes to be `Unreadable`, including when the endpoint withholds the body. `crates/validate/tests/s3_client_nonconforming_responses.rs:1638` retains exact framing-error assertions for malformed 204 responses to both ranged and conditional GETs. No missing abuse-case test was identified for this diff.

Reading review only; no build or tests run. Frozen `gate-logs/C4-verify.log` records the new regression failing without the fix and passing with it; `gate-logs/C4-ci.log` records the updated framing test passing and CI completing successfully. This advisory does not gate acceptance.

<!-- pdca:leaf-complete -->

### Finding triage — shadow mode, does not route (docs/finding-triage.md)

**Would:** stop-for-human — 1 HUMAN finding\(s\).  
**Today's rule (auto-iterate, as `pdca flow` applies it) decides:** stop-for-human.  
**Success criterion met (model's view):** yes.

| Type | Prio | Finding | Where | Source |
|---|---|---|---|---|
| HUMAN | P2 | The brief's prior-art claim \(merged history and closed/rejected work for every affected path\) cannot be independently confirmed: the snapshot has one synthetic commit and no remotes. | brief.md:46 | check-review.md T5 Judgment \(NEEDS-HUMAN\); also carried as three duplicate rows in the §6 open-items list |
| IMPL | P3 | A doc comment in answer.rs says \`get\_object\` refuses a body-framing \`204\` by its framing, but the method now refuses that \`204\` for its status. | crates/validate/src/s3/answer.rs:208-210 | check-advisory-adversary.md |

Proposed follow-up issues (IMPL P3):

* Update answer.rs doc comment: get\_object now refuses a 204 by status, not framing

Notes: All gating gates pass, including the T4 batch review \(three clean passes\) and \`cargo xtask ci\`. Both earlier carry-forward findings are confirmed fixed: the architecture doc now states the 200-only rule, and the ranged/conditional \`204\` framing coverage is restored. The adversary showed that coverage binds with a targeted mutant. The three §6 T5 rows are the same prior-art item and are merged above into one finding. When drafting the PR text at publish, note that no production code calls \`get\_object\` today \(smoke uses \`get\_object\_fetched\`, which the capability matrix judges\). The PR should therefore present this as a library-contract fix, not a change in what the shipped binary reports. A \`200\` carrying \`Content-Range\` is still accepted; this is by design, because the brief limits the rule to status. The reviewer's C5-mutants row says 'pending', but check-gates shows it passed: 3 caught, 1 unviable.

## 6. NEEDS-HUMAN — items the human must clear before sign-off
- [x] T5 Judgment — Confirm the affected-file prior-art search covered merged history and closed/rejected work — the brief asserts it, but this single-commit snapshot has no remotes or historical query evidence, so duplication or a previously rejected approach cannot be independently ruled out (`brief.md:46`; `reviewer-prior-art.log:2`; `reviewer-prior-art.log:14`).
- [x] Validation — fitness-to-purpose — Accept the strict plain-GET contract for the validator's intended endpoints — executable tests establish the specified behavior, while compatibility and fitness for the intended use remain a sign-off decision (`brief.md:10`; `brief.md:31`; `docs/design/architecture/05-building-block-view.md:344`).
- [x] T5 Judgment — Confirm the affected-path search across merged history and closed/rejected work — the brief asserts prior art was checked, but the available target has one synthetic commit and no remotes, so prior decisions cannot be independently established (`brief.md:46`; `reviewer-prior-art.log:5`).
- [x] T5 Judgment — Confirm merged history and closed/rejected work by every affected path before accepting novelty — the brief asserts a path check, but this artifact-only copy contains one synthetic commit and no remote or search records (`brief.md:46`; `review-evidence-audit.log:6`).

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
- Plan advisory: 0 finding(s); brief revised: no (plan-advisory-*.md)
- (empty is the common case)
- Follow-up issue: update the `BodyFailure::Framing` doc comment (`crates/validate/src/s3/answer.rs:208-210`): `get_object` now refuses a 204 by status, not framing (#972).
