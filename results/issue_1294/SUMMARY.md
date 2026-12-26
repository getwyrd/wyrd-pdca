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
- C4 per-fix red->green: this patch's test red pre-fix, green post-fix: pass — run-verify.sh: PASS — red without the fix, green with it (8 test(s) ran red).
- C4 diff coverage: changed lines executed by the patch's tests: pass — diff coverage 96.8% — 30 of 31 instrumentable changed lines executed (floor 80%); 31 of 96 changed lines were instrument
- C5 surviving mutants on the bundle diff (cargo mutants --in-diff): fail — 14 mutants tested in 52s: 4 missed, 10 caught

## 4. Conformance (Check — stack)
- T1 Structure: none — (no gate configured)
- T2 Shape: none — (no gate configured)
- T3 Runtime: none — (no gate configured)
- T4 batched multi-pass rubric review (3x codex, union, triaged): pass — review-branch: 0 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_1294/review-
- T4 contribution artifacts complete (user-impact opener + tracker id in both): deferred — pr-description.md not drafted yet — the substantive T4 audit of the contribution artifacts runs at publish
- T4 tikv feature compiles (crate + server selection arms): pass —     Finished `dev` profile [unoptimized + debuginfo] target(s) in 14.80s
- T5 Judgment: none — reviewer + human sign-off
- T5 judgment: → see §5.

## 5. Advisory review (artifact-only, decorrelated)
Reviewer ran without build-notes.md. Summary:

The #1294 patch correctly refuses unserved conditions on object PUT, CompleteMultipartUpload and DeleteObject before data changes; the DELETE-only scope and the stopgap's fitness remain human decisions.

| Item | Verdict | Basis |
|------|---------|-------|
| C1 Spec | NEEDS-HUMAN | Confirm that the approved DeleteObject scope includes `x-amz-if-match-last-modified-time` and `x-amz-if-match-size` — these additionally refused headers are explicitly Plan's interpretation of approval, rather than named in #1300 (`brief.md:61`; `crates/gateway-s3/src/write_condition.rs:27`). |
| C2 Reproduction (red pre-fix) | PASS | Both trees compile, and retaining the regression suite while stashing production changes exposes actual unconditional writes/deletes and withheld-body timeouts: seven failures, one passing control (`reviewer-red.log:18`, `reviewer-red.log:72`; `crates/server/tests/s3_write_conditions.rs:268`). |
| C3 Change | PASS | The promised refusal protects all three affected operations before their write seam or body read, preserves CopyObject's existing answer, and has the required living architecture update (`crates/gateway-s3/src/dispatch.rs:331`, `crates/gateway-s3/src/dispatch.rs:450`, `crates/gateway-s3/src/multipart.rs:305`, `docs/design/architecture/05-building-block-view.md:141`). |
| C4 Verification (red→green) | PASS | Independent stash/restore verification changes seven failures to eight passes; the CopyObject destination-condition regression also passes, and the frozen full CI log records completion (`reviewer-restored-green.log:16`; `reviewer-copy-compatibility.log:8`; `gate-logs/C4-ci.log:6231`). |
| C5 Causal adequacy | PASS | The existing server regression suite detects removal of every refusal represented by the four surviving mutants once that suite is selected; the scanner's package scope explains the survivors (`reviewer-mutants-regression.log:3`; `crates/gateway-s3/src/write_condition.rs:30`; `crates/gateway-s3/src/multipart.rs:305`). |
| T1 Structure | PASS | A single shared condition definition keeps the four operations consistent without widening gateway traits or introducing backend coupling (`crates/gateway-s3/src/write_condition.rs:23`; `crates/gateway-s3/src/copy.rs:107`). |
| T2 Shape | PASS | Presence-only classification prevents unreadable or repeated values from silently bypassing refusal; formatting, spelling, documentation lint and whitespace checks pass (`crates/gateway-s3/src/write_condition.rs:33`; `crates/server/tests/s3_write_conditions.rs:481`; `reviewer-static-checks.log:1`). |
| T3 Runtime | PASS | Refusal adds no body wait or backend work; real HTTP tests bound the withheld-body cases and confirm the upload remains usable afterwards (`crates/gateway-s3/src/multipart.rs:305`; `crates/server/tests/s3_write_conditions.rs:321`, `crates/server/tests/s3_write_conditions.rs:615`; `reviewer-restored-green.log:14`). |
| T4 Contribution | N/A | Contribution artifacts are intentionally absent during Check; their substantive audit remains mandatory at publish once they are drafted (`gate-logs/T4-contribution.log:10`). |
| T5 Judgment | PASS | The previous task-ownership defect is fixed by abort-on-drop; assertions compare object metadata/bytes and chunk identities, and affected-path history plus closed/rejected-work searches found no competing prior attempt (`crates/server/tests/s3_write_conditions.rs:87`, `crates/server/tests/s3_write_conditions.rs:471`; `reviewer-prior-art.json:3`). |
| Validation — fitness-to-purpose | NEEDS-HUMAN | Accept unconditional `501 NotImplemented` as the temporary client contract — even satisfiable conditions are refused, so clients requiring create-only writes or conditional replacement/deletion remain unable to use those operations until #1300 (`docs/design/architecture/05-building-block-view.md:141`; `crates/server/tests/s3_write_conditions.rs:459`). |

Independent verification establishes behavioral red→green. With the new test file retained, `cargo test --offline --locked -p wyrd-server --test s3_write_conditions` compiled against the stashed production base: PUT and Complete answered `200`, DELETE answered `204`, and both withheld-body cases timed out at 15 seconds. The no-condition control passed. Restoring the stash made all eight tests pass. The existing `s3_copy_object` test `a_copy_with_a_destination_condition_is_refused_and_changes_nothing` also passed. All source citations are relative to `$PDCA_TARGET`; the supplied patch remains applied, its reverse-apply check succeeds, and the review stash has been popped.

The mutation evidence supports the tests' causal adequacy. I reproduced the frozen scanner result with gateway-package tests: 14 mutants, ten caught and four missed (`reviewer-mutants-capped.log:17`). Selecting the existing downstream suite with Cargo arguments `--package=wyrd-server --test=s3_write_conditions` caught all four: removing Complete's refusal arm, returning `None` from either condition classifier, and replacing the refusal response with a default response (`reviewer-mutants-regression.log:7`). These are test-selection misses in the scanner, so they do not justify a builder-fixable test finding. The header checks classify requests for a deliberately unimplemented operation; they do not probe a capability presumed present or conceal a load-time side effect. Commit-time condition evaluation remains the settled #1300 deferral (`crates/gateway-s3/src/write_condition.rs:22`).

The frozen gate evidence has the following limits and outcomes. Full CI, coverage, TiKV feature checks and the batched review were adjudicated from the supplied logs; the independent reruns above cover the regression, CopyObject compatibility, mutation scan and static checks.

- **C4-ci — PASS:** captured fmt/clippy/build/tests/dependency/conformance/static-state/DST checks finish with `xtask ci: all checks passed`; the log contains 267 test-result summaries and no failing summary (`gate-logs/C4-ci.log:6231`).
- **C4-verify — PASS:** captured eight green tests and seven behavioral failures on the production base agree with my rerun (`gate-logs/C4-verify.log:10`, `gate-logs/C4-verify.log:83`).
- **C4-diff-cov — PASS:** 30 of 31 instrumentable changed lines executed, 96.8%; 65 other changed lines were unscored. The uncovered line is the DELETE gateway-error arm (`gate-logs/C4-diff-cov.log:226`; `crates/gateway-s3/src/dispatch.rs:456`).
- **C5-mutants — FAIL at the recorded scan scope:** four survivors are confirmed, with their causal significance discharged by the downstream-suite rerun above (`gate-logs/C5-mutants.log:27`; `reviewer-mutants-regression.log:7`).
- **T4-batch-review — PASS:** three captured review passes report no findings (`gate-logs/T4-batch-review.log:10`).
- **T4-contribution — N/A:** deferred by design to the mandatory publish-time audit (`gate-logs/T4-contribution.log:10`).
- **host-tikv — PASS:** both recorded feature-enabled clippy commands complete; this evidence establishes compilation, without claiming a TiKV service/runtime exercise (`gate-logs/host-tikv.log:2`, `gate-logs/host-tikv.log:213`).

Prior-art checks covered all seven affected paths through GitHub commit history at base `117e94bdee882a7d99abb095a905b7509d93b831` and quoted-path closed-PR searches. Additional closed-unmerged searches for `If-Match`, `If-None-Match` and `write conditions` returned no matches; results are retained in `reviewer-prior-art.json:2`. The relevant predecessor is [CopyObject PR #1286](https://github.com/getwyrd/wyrd/pull/1286). [Issue #1300](https://github.com/getwyrd/wyrd/issues/1300) records DeleteObject in the stopgap and future atomic condition support, but does not name the two DELETE-only headers, leaving the C1 scope decision above.

<!-- pdca:leaf-complete -->

### Advisory — adversary

# Adversarial review: issue 1294

I could not refute the fix. No conditional PUT, Complete or DELETE that I sent stored or removed anything. One finding about how the refusal reaches a real client needs a human decision. The other bullets are notes and ask for no rebuild.

I re-ran the proof in a scratch copy of `$PDCA_TARGET`.

- NEEDS-HUMAN [human] — **For a PUT body of 3 MiB or more, a stock SDK usually gets the refusal without its S3 code or message.** `crates/gateway-s3/src/dispatch.rs:331` answers from the head, as the brief asks. The server then closes the connection with the body unread, and the client loses the error XML.
  - **Failing case:** stock `aws-sdk-s3` `put_object().if_none_match("*")` over loopback. The table counts PUTs that came back with no S3 code (`e.code() == None`), out of 10.

    | Body size | Retries off | Default retries |
    |---|---|---|
    | 1 KiB to 1 MiB | 0 | 0 |
    | 3 MiB | 8 | 6 |
    | 8 MiB | 7 | 7 |
    | 32 MiB | 10 | 8 |

  - **What the client sees:** status `501` with a body-read `connection error`, so the message naming the header is lost. The SDK also treats this as retryable: in a separate 8 MiB run with default retries, some single PUTs reached the server as 2 or 3 requests.
  - **Why the suite misses it:** the SDK test sends 15 bytes (`crates/server/tests/s3_write_conditions.rs:558`). The raw client's comment at `:313` says a small body in one write avoids the reset. So criterion (d), "a stock `aws-sdk-s3` … refused" with a named header, is shown for small bodies only.
  - **Why this is not a refutation:** the object was unchanged after every run. The behaviour also predates this patch: the `KeyTooLongError` refusal in the same PUT arm lost its code in 15 of 20 PUTs at 3 MiB and 20 of 20 at 8 MiB.
  - **Decision:** accept it and file a follow-up for all head refusals (for example, a bounded drain before close), or require it here. A fix belongs in the serving layer, outside this brief's scope.

- **Note: one documented ordering has no test.** `docs/design/architecture/05-building-block-view.md:141` says a conditional Complete "is refused before the two gates below". I moved the check at `crates/gateway-s3/src/multipart.rs:305` to after both the reaper and restore gates, and all 836 tests in `wyrd-gateway-s3` and `wyrd-server` still passed. The code is correct today. The brief only requires the refusal before the body read and before any gateway call, and tests do cover the body read. With the order swapped, an undeclared deployment would answer `503` instead of `501`, and still publish nothing.

- **Note: the red count in `check-gates.json` is loose.** The `C4-verify` row says "8 test(s) ran red". Seven failed and one passed, in `gate-logs/C4-verify.log` and in my re-run. The one that passed is `the_same_writes_without_a_condition_are_served` (`crates/server/tests/s3_write_conditions.rs`), the control the brief says is green on both sides. The red-to-green result stands.

## Tried and could not refute

- **Red to green:** 8 of 8 pass with the fix. With production reverted, the test still compiles and 7 of 8 fail. Five fail on `200`/`204` answers, and the two withheld-body tests fail on the 15 s deadline.
- **Production path:** the tests use a real loopback listener, SigV4 verification, the S3 dispatch, and redb with the fs chunk store. Nothing is mocked.
- **Bypass routes:** by reading `crates/gateway-s3/src/dispatch.rs`, all three payload forms pass the PUT check before the body is taken. A copy is answered by the same shared list in `crates/gateway-s3/src/copy.rs`, with its message unchanged. Presigned-query requests are not supported, so a condition cannot arrive as a query parameter.
- **DELETE:** the check at `crates/gateway-s3/src/dispatch.rs:450` runs before the only `delete_object` call in that arm, and covers the two DELETE-only headers.
- **Round 1 carry-forward:** the fixture now keeps the server's `JoinHandle` and aborts it on drop. Its claim that the aborted task is never polled again holds, because these tests run on a single-threaded runtime.

**Not checked:** `C5-mutants` is still pending in `check-gates.json`. I ran only the one hand-made mutant above, not a sweep.

<!-- pdca:leaf-complete -->

### Advisory — code-review

No findings: the diff is clean on both advisory lenses.

- **Correctness:** the PUT, DELETE and Complete guards refuse unsupported conditions before mutation; PUT and Complete also refuse before reading the body (`crates/gateway-s3/src/dispatch.rs:331`, `crates/gateway-s3/src/dispatch.rs:450`, `crates/gateway-s3/src/multipart.rs:305`). The new tests check preserved object state, withheld bodies and subsequent multipart completion (`crates/server/tests/s3_write_conditions.rs:449`, `crates/server/tests/s3_write_conditions.rs:512`, `crates/server/tests/s3_write_conditions.rs:590`).
- **Reuse / simplification / efficiency:** the shared presence check removes the duplicated condition list and preserves CopyObject's existing response (`crates/gateway-s3/src/write_condition.rs:23`, `crates/gateway-s3/src/copy.rs:107`). No actionable cleanup found.

Validation used the frozen gate logs; no builds or tests were rerun. They record all eight new tests passing with the fix, seven failing without it while the unconditional control passes, and the existing CopyObject suite passing. All patch context and added lines were verified against `$PDCA_TARGET`.

<!-- pdca:leaf-complete -->

### Advisory — security-review

Assets: bulk-data integrity, metadata/namespace, commit visibility and multipart state. Boundaries: Internet → S3 gateway (L1), before downstream publication or deletion (§14.1–§14.2).

No security findings. This diff strengthens fail-closed handling of unsupported write conditions; no weakened defence or required threat-model correction was identified.

- Authentication still precedes the new checks (`crates/gateway-s3/src/dispatch.rs:59`). PUT and DELETE refuse before storage calls (`crates/gateway-s3/src/dispatch.rs:331`, `crates/gateway-s3/src/dispatch.rs:450`); CopyObject retains its existing refusal (`crates/gateway-s3/src/copy.rs:107`). The shared helper checks presence without parsing values and returns only fixed header/operation names (`crates/gateway-s3/src/write_condition.rs:30`, `crates/gateway-s3/src/write_condition.rs:47`). This preserves the L1 boundary and introduces no disclosure or input-dependent allocation in the checks (§14.4 Gateway spoofing/tampering/information disclosure; §14.5 External-principal impersonation).
- Conditional Complete returns before any gateway call (`crates/gateway-s3/src/multipart.rs:305`); accepted requests still pass the reaper and fail-closed restore gates (`crates/gateway-s3/src/multipart.rs:312`). The existing restore regression still asserts refusal and no session mutation (`crates/server/tests/s3_multipart_complete.rs:2283`). The §14.5/§14.7 mitigation for multipart publication from a restored image remains intact.
- The new regressions assert unchanged object state, no added PUT chunks, refusal without receiving a body, and a still-usable multipart upload (`crates/server/tests/s3_write_conditions.rs:449`, `crates/server/tests/s3_write_conditions.rs:512`, `crates/server/tests/s3_write_conditions.rs:590`, `crates/server/tests/s3_write_conditions.rs:629`), consistent with §14.6–§14.7. Frozen evidence records all eight passing; production reversion produces seven failures with the unconditional control passing. Existing CopyObject and restore-gate regressions also pass in the frozen CI log.

Reading review only; no builds or tests were run. No dependency, CI-action, unsafe-code, transport or credential-handling changes appear in the diff.
<!-- pdca:leaf-complete -->

### Finding triage — shadow mode, does not route (docs/finding-triage.md)

**Would:** stop-for-human — 2 HUMAN finding\(s\).  
**Today's rule (auto-iterate, as `pdca flow` applies it) decides:** stop-for-human.  
**Success criterion met (model's view):** yes.

| Type | Prio | Finding | Where | Source |
|---|---|---|---|---|
| HUMAN | P2 | Confirm that the approved DeleteObject scope also covers refusing \`x-amz-if-match-last-modified-time\` and \`x-amz-if-match-size\`, which are Plan's reading of the approval and are not named in #1300. | crates/gateway-s3/src/write\_condition.rs:27 | check-review \(C1 Spec NEEDS-HUMAN\) |
| HUMAN | P2 | With a PUT body of 3 MiB or more, a stock aws-sdk-s3 client usually gets the 501 without its S3 code or message, because the server closes the connection with the body unread. | crates/gateway-s3/src/dispatch.rs:331 | check-advisory-adversary |
| IMPL | P3 | The in-diff mutation scan leaves 4 survivors because it runs only the gateway package's tests, while the downstream s3\_write\_conditions suite catches all four. | crates/gateway-s3/src/write\_condition.rs:30 | C5-mutants gate \(non-gating\) / check-review C5 |
| IMPL | P3 | The documented ordering that a conditional Complete is refused before the reaper and restore gates has no test; moving the check after the gates still passes all 836 tests. | crates/gateway-s3/src/multipart.rs:305 | check-advisory-adversary |
| IMPL | P3 | The C4-verify gate reports '8 test\(s\) ran red', but 7 failed and the 8th is the control that is green by design. | — | check-advisory-adversary |

Proposed follow-up issues (IMPL P3):

* Include downstream wyrd-server suites in the in-diff mutants scan
* Add a test pinning Complete's 501 ahead of the multipart reaper/restore gates
* Make run-verify's red count exclude tests that pass pre-fix

Notes: Gating gates pass: CI, the T4 batch review \(3 clean passes\) and the TiKV compile check. The reviewer independently confirmed red→green \(7 fail pre-fix, the control passes, 8/8 post-fix\) and CopyObject compatibility. Two older §6 rows look stale and could be closed by the human. The row saying Complete's criterion does not test reject-before-body-read is answered: criterion \(e\) now includes the withheld-body Complete, and that is its own test, red on the base. The row questioning the DeleteObject approval is answered too: the brief now cites #1300, and the reviewer confirms #1300 records DeleteObject. What remains of it is the two-header question, listed as the C1 finding. The Validation row \(unconditional 501 as the temporary client contract\) is the standing human check and is left out. The one uncovered changed line is the DELETE gateway-error arm \(dispatch.rs:456\).

## 6. NEEDS-HUMAN — items the human must clear before sign-off
- [x] C1 Spec — Confirm that the approved DeleteObject scope includes `x-amz-if-match-last-modified-time` and `x-amz-if-match-size` — these additionally refused headers are explicitly Plan's interpretation of approval, rather than named in #1300 (`brief.md:61`; `crates/gateway-s3/src/write_condition.rs:27`).
- [x] Validation — fitness-to-purpose — Accept unconditional `501 NotImplemented` as the temporary client contract — even satisfiable conditions are refused, so clients requiring create-only writes or conditional replacement/deletion remain unable to use those operations until #1300 (`docs/design/architecture/05-building-block-view.md:141`; `crates/server/tests/s3_write_conditions.rs:459`).
- [x] **For a PUT body of 3 MiB or more, a stock SDK usually gets the refusal without its S3 code or message.** `crates/gateway-s3/src/dispatch.rs:331` answers from the head, as the brief asks. The server then closes the connection with the body unread, and the client loses the error XML.
- [x] **Complete's success criterion does not establish rejection before reading the body.** `brief.md:99-100` requires refusal before any body read or gateway-seam call, but criterion (e), `brief.md:31-33`, checks only the response, unchanged object and reusable upload; the withheld-body check at `brief.md:27-28` covers only PUT. In the target, `crates/gateway-s3/src/multipart_complete.rs:169` reads the body before the seam calls at `:176` and `:183`. A refusal inserted after that body read could satisfy every listed Complete assertion while violating the promised ordering. Extend criterion (e) with an authenticated Complete declaring a positive Content-Length and withholding its body: require a bounded `501 NotImplemented` response, then verify the upload remains usable.
- [x] **The DeleteObject scope extension rests on an approval absent from the supplied tracker record.** `brief.md:58-59` says “the maintainer added DeleteObject at Plan, 2026-12-24.” In `notes.json:1`, the expected behavior names only “A PUT or `CompleteMultipartUpload`”, and the sole supplied comment is automated triage by `github-actions`; no `sources/` directory was supplied. The target does support the additional defect (`crates/gateway-s3/src/dispatch.rs:440` calls deletion with only the key), but that does not substantiate the claimed maintainer decision to add another operation and its two dedicated headers. Revise the brief to cite the recorded scope decision, or identify DeleteObject as a proposed expansion for human adjudication instead of treating approval as established.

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
- By / date: Eduard Ralph / 2026-12-23

## 10. Act candidates (hints for the next Act review)
- Plan advisory: 2 finding(s); brief revised: yes (plan-advisory-*.md)
- (empty is the common case)
- Follow-up issue (wyrd): a refusal answered from the request head loses its S3 error code when the PUT body is large (10 of 10 stock-SDK PUTs at 3, 8 and 32 MiB, none at 1 MiB or below); older than #1294, `KeyTooLongError` does the same; the fix belongs in the serving layer.
- Follow-up issue (wyrd): add tests that a conditional Complete answers `501` ahead of the reaper and restore gates, and stock-SDK cases for a conditional Complete and DeleteObject.
- Follow-up (gate): the C5 mutation scan runs only the gateway package's tests, so it reports 4 survivors that `s3_write_conditions` in `wyrd-server` catches.
- Follow-up (gate): `run-verify.sh` reports "8 test(s) ran red" when 7 failed and the 8th is the control that passes by design.
