# Result — issue 1294 / refuse-unserved-write-conditions

## 1. Spec (from brief.md)              ← Check verifies against THIS
- Defect: the S3 gateway ignores a write condition it does not serve. An object PUT carrying
  `If-Match` or `If-None-Match` is stored as if the header were absent, so `If-None-Match: *`
  ("create only, never replace") overwrites an existing object and answers `200`. The PUT arm reads
  the copy source, content type and length from the head and never looks at a condition
  (`crates/gateway-s3/src/dispatch.rs:262-416`). `CompleteMultipartUpload` has the same gap:
  `multipart_response` gets the headers but hands `complete_response` none of them
  (`crates/gateway-s3/src/multipart.rs:318-320`), and neither `multipart.rs` nor
  `multipart_complete.rs` names a condition. `DeleteObject` ignores its conditions too: the DELETE arm
  passes only the key (`dispatch.rs:440`), so a delete meant for one version removes whatever is there.
  Bulk DeleteObjects already refuses its per-object conditions with `501`
  (`crates/gateway-s3/src/bulk_delete.rs:126`, `:234-243`), and CopyObject already refuses these headers with `501`
  (`crates/gateway-s3/src/copy.rs:65`, `:104-117`).
- Success criterion: `crates/server/tests/s3_write_conditions.rs` passes, RED on the base and
  GREEN with the change. Over the loopback HTTP listener with signed requests it shows, for each of
  `if-match`, `if-none-match` and `if-unmodified-since` (and for (f) also
  `x-amz-if-match-last-modified-time` and `x-amz-if-match-size`):
  (a) **PUT:** an object PUT carrying the header answers `501` with S3 code `NotImplemented` and a
  message naming the header. On a key that holds an object, a GET afterwards shows the same bytes,
  ETag, content type and `Last-Modified`; on a key that holds none, a GET still answers
  `404 NoSuchKey`. No chunk directory is added;
  (b) **the condition's outcome does not matter:** the answer is the same for a condition that would
  hold (`if-none-match: *` on an absent key, `if-match` with the current ETag) and one that would not;
  (c) **from the head:** a PUT that declares a `Content-Length` and sends no body byte gets its `501`
  within the test's deadline;
  (d) **every form a client sends:** a signed single-shot PUT, a PUT whose condition header is sent
  outside `SignedHeaders`, and a stock `aws-sdk-s3` `put_object().if_none_match("*")` are all refused;
  (e) **Complete:** a `CompleteMultipartUpload` carrying the header answers the same `501`. The key is
  unchanged and the upload is still usable: ListParts answers `200`, and the same Complete without the
  header then publishes the object. A Complete carrying the header that declares a positive
  `Content-Length` and sends no body byte gets the same `501` within the test's deadline, and the
  upload is usable afterwards in the same way;
  (f) **DELETE:** a DeleteObject carrying the header answers the same `501`, and a GET afterwards still
  returns the object. On a key that holds none the answer is also `501`;
  (g) **controls:** a PUT and a Complete with no condition still answer `200`, and a DELETE with none
  answers `204` and removes the object.
- Repo + branch target: getwyrd/wyrd @ main
- Scope: object PUT, `CompleteMultipartUpload` and `DeleteObject` carry out a write whose
  `If-Match`, `If-None-Match` or `If-Unmodified-Since` was ignored; they must refuse it. `DeleteObject`
  also refuses the two conditions S3 defines for it alone, `x-amz-if-match-last-modified-time` and
  `x-amz-if-match-size`. (The issue names only PUT and Complete. The maintainer approved adding
  DeleteObject when asked in the Plan session of 2026-12-24, and #1300, filed right after, records it:
  "A plain PUT, CompleteMultipartUpload and DeleteObject ignore it, and #1294 makes them refuse it with
  `501` too." The two DELETE-only headers are Plan's reading of that approval, reported to the
  maintainer in the same session; #1300 does not name them.) The three common headers, the status
  and the S3 code are the ones CopyObject already uses. Presence alone decides: an empty, repeated,
  malformed or unsigned value is refused too, never parsed. The set of common headers has one
  definition that all four verbs share, and CopyObject's answer does not change. State the rule in the living
  architecture doc in the same PR (`AGENTS.md:169`): a short paragraph in
  `docs/design/architecture/05-building-block-view.md` after the CopyObject one (`:139`), covering all
  four verbs. The refusal is a stopgap, not the design: ADR-0042 R3 commits Wyrd to real `If-Match`,
  and ADR-0047:112-114 has conditional requests build on its ETag model. So the paragraph and the code
  comments say a write condition is **not served yet** and name #1300, never that Wyrd does not support
  them by design. Put `// deferred: #1300` at the shared definition. / out of scope: **honouring** a condition at the commit (`412`), which needs the gateway
  seam, core's PUT commit and core's multipart Complete to take a condition, and is tracked in
  #1300; bulk DeleteObjects, which already refuses its conditions; AbortMultipartUpload's (#1208); `UploadPart` and
  `CreateMultipartUpload`, for which S3 defines none of these headers; `If-Modified-Since`, which RFC
  9110 §13.1.3 tells a server to ignore on a method other than GET and HEAD; GET and HEAD, which
  already evaluate their conditions; `06-runtime-view.md`.

## 2. Disposition claimed               ← sign-off confirms or overrides
- Outcome: likely-fix
- Confidence: medium
- Recommendation: (set by Do)

## 3. Correctness (Check — chain)
- C1 Spec: none — brief.md
- C2 Reproduction (red pre-fix): none — (no gate configured)
- C3 Change: none — patch.diff
- C4 Wyrd gate: cargo xtask ci (fmt/clippy/build/test/deny/conformance): pass — xtask ci: all checks passed
- C4 per-fix red->green: this patch's test red pre-fix, green post-fix: pass — run-verify.sh: PASS — red without the fix, green with it (7 test(s) ran red).
- C4 diff coverage: changed lines executed by the patch's tests: pass — diff coverage 96.8% — 30 of 31 instrumentable changed lines executed (floor 80%); 31 of 96 changed lines were instrument
- C5 surviving mutants on the bundle diff (cargo mutants --in-diff): pending — deferred to the settled round (rounds = "settled")

## 4. Conformance (Check — stack)
- T1 Structure: none — (no gate configured)
- T2 Shape: none — (no gate configured)
- T3 Runtime: none — (no gate configured)
- T4 batched multi-pass rubric review (3x codex, union, triaged): fail — review-branch: 3 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_1294/review-
- T4 contribution artifacts complete (user-impact opener + tracker id in both): deferred — pr-description.md not drafted yet — the substantive T4 audit of the contribution artifacts runs at publish
- T4 tikv feature compiles (crate + server selection arms): pass —     Finished `dev` profile [unoptimized + debuginfo] target(s) in 14.79s
- T5 Judgment: none — reviewer + human sign-off
- T5 judgment: → see §5.

## 5. Advisory review (artifact-only, decorrelated)
Reviewer ran without build-notes.md. Summary:

Review #1294: refusing unserved S3 write conditions before PUT, CompleteMultipartUpload or DeleteObject changes data passes independent red→green verification; one test-task cleanup defect remains.

| Item | Verdict | Basis |
|------|---------|-------|
| C1 Spec | PASS | The no-mutation contract is falsifiable across present/absent objects, condition outcomes, signed/unsigned headers, withheld bodies and unconditional controls; evaluating conditions is expressly deferred (`brief.md:17`, `brief.md:58`). |
| C2 Reproduction (red pre-fix) | PASS | With production stashed and the regression test retained, the base compiled: six tests failed on unconditional success or a 15-second wait, while the unconditional control passed (`pdca-reviewer-1294-rerun/red.log:264`, `pdca-reviewer-1294-rerun/red.log:323`). |
| C3 Change | PASS | The seven-file patch stays within the written gateway/test/documentation scope and preserves CopyObject's existing refusal; the living architecture explains the client-visible restriction (`crates/gateway-s3/src/copy.rs:107`, `docs/design/architecture/05-building-block-view.md:141`). |
| C4 Verification (red→green) | PASS | Restoring the exact patch produced seven passing regressions; independent gateway/CopyObject tests and focused scanners also passed, consistent with the frozen CI evidence (`pdca-reviewer-1294-rerun/green.log:17`, `gate-logs/C4-ci.log:6232`). |
| C5 Causal adequacy | PASS | Rejecting these requests before body consumption and mutation removes the silent-write behavior; this is an input boundary, not a probe masking a load-time cause, and commit-time evaluation remains settled under #1300 (`crates/gateway-s3/src/dispatch.rs:331`, `crates/gateway-s3/src/dispatch.rs:450`, `crates/gateway-s3/src/multipart.rs:305`, `crates/gateway-s3/src/write_condition.rs:22`). |
| T1 Structure | PASS | The refusal policy remains inside the protocol adapter and introduces no concrete backend dependency or wider trait seam (`crates/gateway-s3/src/write_condition.rs:14`, `crates/gateway-s3/src/multipart.rs:265`). |
| T2 Shape | PASS | Presence-only rejection handles empty, malformed and repeated values without inventing parser semantics; the shared header set keeps the four operations consistent (`crates/gateway-s3/src/write_condition.rs:23`, `crates/server/tests/s3_write_conditions.rs:474`). |
| T3 Runtime | FAIL | Fixture teardown removes its chunk directory without cancelling the detached listener task; runtime shutdown eventually cleans it up, but fixture lifetime does not own task lifetime as required (`crates/server/tests/s3_write_conditions.rs:80`, `crates/server/tests/s3_write_conditions.rs:100`, `AGENTS.md:196`). |
| T4 Contribution | FAIL | The batch gate's three entries identify one grounded, unresolved cleanup defect; definition of done requires its fix or recorded disposition. Contribution-artifact auditing is separately N/A until publish (`gate-logs/T4-batch-review.log:13`, `gate-logs/T4-contribution.log:10`, `AGENTS.md:221`). |
| T5 Judgment | NEEDS-HUMAN [impl] | Repair the fixture's task ownership before accepting its lifecycle discipline — retain the server handle and abort it on drop so cleanup is tied to the fixture (`crates/server/tests/s3_write_conditions.rs:100`, `AGENTS.md:197`). |
| Validation — fitness-to-purpose | NEEDS-HUMAN | Confirm that temporary 501 refusals meet client needs, including Plan's interpretation of the two DELETE-only headers — legitimate conditional writes remain unavailable until #1300 implements evaluation (`brief.md:61`, `docs/design/architecture/05-building-block-view.md:141`). |

One implementation finding remains: the new test fixture discards its server `JoinHandle`. `Served` owns only the address and temporary directory, and has no teardown hook. Keep the handle in the fixture and abort it on drop, including assertion-failure unwinding. This is a test-lifecycle convention defect, not evidence of a production data-loss regression. The three batch-review entries are duplicates of this finding, not three separate defects. No recorded rejection or tracked-issue deferral for it appears in the supplied evidence.

The requested behavior is independently reproduced. In the disposable target, I stashed the tracked production changes while keeping the new test, ran `cargo test --offline --locked -p wyrd-server --test s3_write_conditions`, restored the stash, and reran the same command. The first run failed six tests; the second passed all seven, including Complete with its body withheld and the subsequent successful completion. The unconditional control passed both times. The restored tracked diff was byte-identical, and reverse-applicability of the complete supplied patch passed. There is no target-state or unmet external-dependency caveat.

Independent follow-up checks all passed:

- Gateway unit suite: 157 tests; CopyObject integration suite: 16 tests (`pdca-reviewer-1294-rerun/gateway-tests.log:185`, `pdca-reviewer-1294-rerun/copy-tests.log:24`).
- Formatting, typos, and clippy for gateway-s3/server with all targets (`pdca-reviewer-1294-rerun/format.log:3`, `pdca-reviewer-1294-rerun/typos.log:3`, `pdca-reviewer-1294-rerun/clippy.log:226`).
- Documentation lint and rendered-site link audit, conformance's 5 valid/6 invalid vectors, and the shared-mutable-state scanner (`pdca-reviewer-1294-rerun/docs-lint.log:2`, `pdca-reviewer-1294-rerun/docs-render.log:4`, `pdca-reviewer-1294-rerun/conformance.log:2`, `pdca-reviewer-1294-rerun/statics.log:4`).

Frozen gate evidence remains distinct from those reruns:

| Gate | Verdict | Basis |
|------|---------|-------|
| C4-ci | PASS | The captured full CI run ends successfully, including dependency checks and DST; I reran the focused checks above, not the entire CI command (`gate-logs/C4-ci.log:5500`, `gate-logs/C4-ci.log:6232`). |
| C4-verify | PASS | Its seven-green/six-red result agrees with the independent rerun (`gate-logs/C4-verify.log:14`, `gate-logs/C4-verify.log:76`). |
| C4-diff-cov | PASS | Captured coverage executed 30/31 instrumentable changed lines, using the new tests plus the existing gateway suite; 65 non-instrumented lines are not scored (`gate-logs/C4-diff-cov.log:472`, `gate-logs/C4-diff-cov.log:487`). |
| C5-mutants | N/A | Scheduled for the settled round and pending in this round; no mutation result is asserted (`check-gates.json:69`). |
| T4-batch-review | FAIL | All three entries name the same source-grounded fixture cleanup defect above (`gate-logs/T4-batch-review.log:13`). |
| T4-contribution | N/A | PR artifacts are drafted after Check; the substantive audit must rerun at publish (`gate-logs/T4-contribution.log:10`). |
| host-tikv | PASS | The captured commands compile the real TiKV crate and server feature selection; this establishes compilation, not a live-service run (`gate-logs/host-tikv.log:2`, `gate-logs/host-tikv.log:213`). |

Prior-art checking ran by every affected file path against history at base `478d1256670d5aae50b80c2f5ad9a0db06f12892` and closed PR searches. The relevant predecessor is [merged CopyObject PR #1286](https://github.com/getwyrd/wyrd/pull/1286); conditional GET/HEAD is separate. I also compared the file lists of all 28 results returned by the closed/unmerged query against the seven affected paths: none overlapped. The two new paths had no prior history or closed-PR matches. Queries and comparisons are retained in `pdca-reviewer-1294-rerun/prior-art.json:1` and `pdca-reviewer-1294-rerun/prior-art.json:1086`.

<!-- pdca:leaf-complete -->

### Advisory — adversary

# Adversarial review: issue 1294 (refuse-unserved-write-conditions)

**Result: could not refute.** I re-ran the evidence in a scratch clone of the target and attacked
the fix. No finding needs a human or a rebuild beyond the T4 row that is already red. No bullet
below is tagged NEEDS-HUMAN.

## The evidence

- **Red to green reproduced.** With production reverted, 6 of the 7 tests in
  `crates/server/tests/s3_write_conditions.rs` fail by assertion or deadline, with the values the
  brief predicts: `200` for PUT and Complete, `204` for DELETE, and "no answer within 15s" for the
  withheld PUT body. With the patch, 7 of 7 pass. The tests drive the real listener, SigV4 and
  dispatch (`s3_write_conditions.rs:85-112`), not a copy of the logic.
- **One gate claim is overstated.** The C4-verify row says "7 test(s) ran red". Its own log says
  `1 passed; 6 failed`. The one that passes is the control
  (`crates/server/tests/s3_write_conditions.rs:630`), which the brief says is green on both sides.
  This does not weaken the proof.
- **The base run never reaches the withheld-body Complete.** That test stops at its first case, so the
  red leg says nothing about `crates/server/tests/s3_write_conditions.rs:584-586`. I checked it by
  mutation instead: draining the body before the refusal at `crates/gateway-s3/src/multipart.rs:306`
  fails the test at its deadline, on the withheld case.
- **Two more hand mutations were caught.** Draining the body before the PUT refusal
  (`crates/gateway-s3/src/dispatch.rs:331`) fails test (c). Letting the two `x-amz-if-match-*` headers
  through on DELETE (`dispatch.rs:450`) fails two tests. C5-mutants is still pending, so these three
  mutations do not replace its sweep.

## The fix

- **Other request forms, all refused.** I tried a Complete with an empty, unsigned condition for each
  common header, and a stock `aws-sdk-s3` `complete_multipart_upload().if_none_match("*")` and
  `delete_object().if_match(..)`. The patch's tests do not cover these. Each answered
  `501 NotImplemented`, and the upload still completed afterwards.
- **Bypass by route.** I read every object-write route in `dispatch.rs` and `multipart.rs`. A PUT
  reaches `put_object_streaming` only after the copy branch or the check at `dispatch.rs:331`, and
  Complete reaches the seam only after `multipart.rs:306`. CopyObject keeps its status, code and
  message (`crates/gateway-s3/src/copy.rs:107-114`). I found no route around the check.
- **Large SDK bodies can lose the S3 error code (not caused by this patch, for information).** The PUT
  is refused from the head while the client is still sending. With a stock Rust SDK
  `put_object().if_none_match("*")` over loopback:
  - up to 1 MiB, every call saw `501 NotImplemented`;
  - at 8 MiB, 16 of 20 saw the `501` status with no code;
  - at 64 MiB, 17 of 20 saw the status with no code, and 1 of 20 got a broken pipe and no response.

  Nothing was stored in any run. The existing `KeyTooLongError` refusal
  (`dispatch.rs:305-312`) also lost its code at 8 and 64 MiB, so this is how the gateway already
  refuses from the head, which criterion (c) requires. The SDK test uses a 15-byte body
  (`s3_write_conditions.rs:547`), so it does not show this. If it matters, it belongs in its own issue
  covering every refusal from the head.

## The verdict

- **The red T4 row is one finding reported three times, and it is not a product defect.** It concerns
  the discarded `JoinHandle` at `crates/server/tests/s3_write_conditions.rs:100`. Each
  `#[tokio::test]` drops its runtime when it ends, which cancels the server task, and every request
  has been awaited by then. The rig the brief told Do to mirror does the same
  (`crates/server/tests/s3_copy_object.rs:95`). Still, the rubric's text does say spawned helper tasks
  are aborted on drop, and newer rigs do it
  (`crates/server/tests/s3_multipart_complete.rs:564-568`,
  `crates/server/tests/s3_bucket_create_head.rs:273-277`). The gate already carries the finding, so I
  do not raise it again. Keeping the handle and adding that `Drop` clears it, as would a recorded
  rejection.
- **Docs and scope hold.** The paragraph at
  `docs/design/architecture/05-building-block-view.md:141` matches what I observed. Honouring the
  conditions is deferred to #1300, marked at `crates/gateway-s3/src/write_condition.rs:22-27`, so I
  treat it as settled.

<!-- pdca:leaf-complete -->

### Advisory — code-review

- NEEDS-HUMAN [impl] — `crates/server/tests/s3_write_conditions.rs:100`: Retain the spawned server's `JoinHandle` in `Served` and abort it in `Drop`. Discarding the handle detaches the task, so dropping the fixture removes its chunk-store directory while the server remains runnable until the per-test Tokio runtime shuts down, including on assertion failures. This violates the standing abort-on-drop convention. The three entries in the frozen batch-review log describe this same issue, counted here once.

No additional production correctness bugs or actionable reuse, simplification, or efficiency findings in this diff. Reviewed the target source and frozen gate evidence; no build was rerun. The recorded CI and red/green checks pass (seven tests pass with the fix; six fail without it, while the control passes).

<!-- pdca:leaf-complete -->

### Advisory — security-review

Assets: bulk object/chunk data, metadata/namespace and commit integrity; boundaries: Internet → S3 gateway (L1) → storage/metadata, including multipart restore fencing (§14.1–14.2).

No security findings. This diff strengthens refusal of unsupported conditional writes; no weakened defence or required threat-model update was identified.

- `crates/gateway-s3/src/dispatch.rs:331`, `crates/gateway-s3/src/dispatch.rs:450` and `crates/gateway-s3/src/multipart.rs:305` refuse conditional writes before body consumption or storage calls. Authentication still precedes routing at `crates/gateway-s3/src/dispatch.rs:59`. The shared check tests header presence without interpreting or reflecting values (`crates/gateway-s3/src/write_condition.rs:30`); CopyObject retains its existing refusal (`crates/gateway-s3/src/copy.rs:107`). These changes preserve the gateway boundary and introduce no credential or object-data disclosure (§14.4 Gateway: Tampering, Information disclosure; §14.5 External-principal impersonation).
- Complete's new early return performs no publication. Requests continuing toward completion still pass the reaper and restore gates (`crates/gateway-s3/src/multipart.rs:312`). The existing restore regression still asserts refusal and no session/storage activity beyond the fence read (`crates/server/tests/s3_multipart_complete.rs:2283`, `crates/server/tests/s3_multipart_complete.rs:2369`), and the frozen CI log records its pass (§14.5 Multipart publication from a restored metadata image; §14.7).
- Regression assertions cover unchanged object bytes and metadata, no added PUT chunks, malformed/repeated/unsigned headers, refusal with withheld bodies, and continued multipart usability (`crates/server/tests/s3_write_conditions.rs:438`, `:470`, `:501`, `:568`, `:609`). Existing CopyObject protection remains asserted at `crates/server/tests/s3_copy_object.rs:1270`. No missing abuse-case test warrants a finding for this diff (§14.6–14.7).

Read-only review of the target source, SECURITY.md, threat model, relevant ADRs and frozen gate evidence. No builds or tests were run. C4-verify records seven tests passing with the fix; without it, six refusal tests fail and the unconditional-write control passes. This advisory does not override the separately recorded T4 gate failure.
<!-- pdca:leaf-complete -->

### Finding triage — shadow mode, does not route (docs/finding-triage.md)

**Would:** rebuild — 1 IMPL P0-P2 finding\(s\); gating gate red: T4 batched multi-pass rubric review \(3x codex, union, triaged\); 1 HUMAN finding\(s\) held for the handover.  
**Today's rule (auto-iterate, as `pdca flow` applies it) decides:** rebuild.  
**Success criterion met (model's view):** yes.

| Type | Prio | Finding | Where | Source |
|---|---|---|---|---|
| IMPL | P0 | The new test fixture \`Served\` discards the spawned server's JoinHandle, so dropping it removes the chunk directory while the server task keeps running; this keeps the gating T4 batch review red. | crates/server/tests/s3\_write\_conditions.rs:100 | T4 batched multi-pass rubric review \(gating\); also check-review T3/T4/T5 and the advisory code review |
| HUMAN | P2 | DeleteObject's two DELETE-only conditions \(\`x-amz-if-match-last-modified-time\`, \`x-amz-if-match-size\`\) rest on Plan's reading of the maintainer's approval; #1300 does not name them. | brief.md:58-61 | open-items §6 \(plan review\); reviewer Validation row |
| IMPL | P3 | With a large stock-SDK PUT body \(8–64 MiB\), a refusal from the head often loses its S3 error code, and sometimes all of its response; this is pre-existing and shared with KeyTooLongError. | crates/gateway-s3/src/dispatch.rs:305-312 | advisory adversary |
| IMPL | P3 | The patch's tests do not cover a Complete with an empty or unsigned condition, or the stock SDK \`complete\_multipart\_upload\(\).if\_none\_match\` and \`delete\_object\(\).if\_match\` forms; the adversary found them all refused by hand. | crates/server/tests/s3\_write\_conditions.rs | advisory adversary |
| IMPL | P3 | The C4-verify gate row says '7 test\(s\) ran red', but its log shows 1 passed and 6 failed; the passing one is the control, which is green by design. | — | advisory adversary \(about the C4-verify gate\) |

Proposed follow-up issues (IMPL P3):

* S3 gateway: head-time refusals lose the error code on large in-flight request bodies
* Add SDK and unsigned-header cases for Complete and DeleteObject to s3\_write\_conditions
* run-verify.sh: report failing tests, not all tests run, as the red count

Notes: The red→green proof was reproduced independently by the reviewer and the adversary: 6 of 7 tests fail on the base and 7 of 7 pass with the patch. Security review found nothing. The only gating failure is the test fixture's JoinHandle convention, reported three times by the batch gate and repeated by T3/T5 and the code review; it is one finding here. The §6 human item on Complete's withheld-body ordering appears resolved: brief criterion \(e\) now includes that case, and the adversary confirmed by mutation that the test catches a body read before the refusal. The human can tick it at sign-off. C5 mutants is pending and T4-contribution is deferred to publish; neither is a finding.

## 6. NEEDS-HUMAN — items the human must clear before sign-off
- [ ] T5 Judgment — Repair the fixture's task ownership before accepting its lifecycle discipline — retain the server handle and abort it on drop so cleanup is tied to the fixture (`crates/server/tests/s3_write_conditions.rs:100`, `AGENTS.md:197`).
- [ ] Validation — fitness-to-purpose — Confirm that temporary 501 refusals meet client needs, including Plan's interpretation of the two DELETE-only headers — legitimate conditional writes remain unavailable until #1300 implements evaluation (`brief.md:61`, `docs/design/architecture/05-building-block-view.md:141`).
- [ ] `crates/server/tests/s3_write_conditions.rs:100`: Retain the spawned server's `JoinHandle` in `Served` and abort it in `Drop`. Discarding the handle detaches the task, so dropping the fixture removes its chunk-store directory while the server remains runnable until the per-test Tokio runtime shuts down, including on assertion failures. This violates the standing abort-on-drop convention. The three entries in the frozen batch-review log describe this same issue, counted here once.
- [ ] C5 surviving mutants on the bundle diff (cargo mutants --in-diff) NEVER RAN — deferred to the settled round, which did not run on this patch; `pdca run <id>` runs it
- [ ] T4 batched multi-pass rubric review (3x codex, union, triaged) FAILED (gating) — review-branch: 3 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_1294/review-
- [ ] **Complete's success criterion does not establish rejection before reading the body.** `brief.md:99-100` requires refusal before any body read or gateway-seam call, but criterion (e), `brief.md:31-33`, checks only the response, unchanged object and reusable upload; the withheld-body check at `brief.md:27-28` covers only PUT. In the target, `crates/gateway-s3/src/multipart_complete.rs:169` reads the body before the seam calls at `:176` and `:183`. A refusal inserted after that body read could satisfy every listed Complete assertion while violating the promised ordering. Extend criterion (e) with an authenticated Complete declaring a positive Content-Length and withholding its body: require a bounded `501 NotImplemented` response, then verify the upload remains usable.
- [ ] **The DeleteObject scope extension rests on an approval absent from the supplied tracker record.** `brief.md:58-59` says “the maintainer added DeleteObject at Plan, 2026-12-24.” In `notes.json:1`, the expected behavior names only “A PUT or `CompleteMultipartUpload`”, and the sole supplied comment is automated triage by `github-actions`; no `sources/` directory was supplied. The target does support the additional defect (`crates/gateway-s3/src/dispatch.rs:440` calls deletion with only the key), but that does not substantiate the claimed maintainer decision to add another operation and its two dedicated headers. Revise the brief to cite the recorded scope decision, or identify DeleteObject as a proposed expansion for human adjudication instead of treating approval as established.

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
- Iteration delta (if iterating): Auto-iterate (round 1): rebuilding for the implementation-level findings — T5 Judgment — Repair the fixture's task ownership before accepting its lifecycle discipline — retain the server handle and abort it on drop so cleanup is tied to the fixture (`crates/server/tests/s3_write_conditions.rs:100`, `AGENTS.md:197`).; `crates/server/tests/s3_write_conditions.rs:100`: Retain the spawned server's `JoinHandle` in `Served` and abort it in `Drop`. Discarding the handle detaches the task, so dropping the fixture removes its chunk-store directory while the server remains runnable until the per-test Tokio runtime shuts down, including on assertion failures. This violates the standing abort-on-drop convention. The three entries in the frozen batch-review log describe this same issue, counted here once.; T4 batched multi-pass rubric review (3x codex, union, triaged) FAILED (gating) — review-branch: 3 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_1294/review-. Deferred, not addressed here: 2 finding(s) that need human judgment, held in deferred-findings.json for the human at handover — not build work
- By / date: auto-iterate / 2026-12-23

## 10. Act candidates (hints for the next Act review)
- Plan advisory: 2 finding(s); brief revised: yes (plan-advisory-*.md)
- (empty is the common case)
