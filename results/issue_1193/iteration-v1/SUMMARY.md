# Result — issue 1193 / multipart-list-uploads

## 1. Spec (from brief.md)              ← Check verifies against THIS
- Defect: after #668 a client can open and abort an upload but cannot list them: `GET
  /b?uploads` answers #667's `501 NotImplemented` (the unserved arm of `served`,
  `crates/gateway-s3/src/multipart.rs:134-142`), and the composition-root body is a placeholder
  (`crates/server/src/lib.rs:914-920`).
- Success criterion: the existing suites Scope lists pass with this verb's rows migrated, and
  the NEW file `crates/server/tests/s3_multipart_uploads_listing.rs` passes, with the gateway served
  in-process through `wyrd_server::cli::serve_s3` (`crates/server/src/cli/s3_role.rs:413`) over
  `RedbMetadataStore::in_memory` (`crates/metadata-redb/src/lib.rs:159`) with a retained store
  handle. Sessions are opened with #668's CreateMultipartUpload; states it cannot reach are planted
  as canonical session-record bytes. Every answer is **exact status + exact S3 code**:
  - **(A) Which sessions.** Lists `Open` **and `Completing`** sessions and never `Completed` or
    `Aborting` ones (`0016:979`; core's `list_uploads_answer`, `crates/core/src/multipart/answers.rs:595`).
    Each entry carries its key and upload id. An aborted upload drops out of the next listing.
    **Only the bucket it names:** with sessions also open in a second bucket `b2` (including one
    on the same key), `b`'s listing is exactly `b`'s `(key, upload id)` set and `b2`'s is exactly
    `b2`'s. Session records are global (`mpu:<upload-id>`, `crates/core/src/multipart/keys.rs:440`;
    the parent lives in the record, `crates/core/src/multipart/session.rs:305`), so the bucket is
    a filter the listing applies, not a key range it reads.
  - **(B) Computed pagination.** With more sessions than `max-uploads`, over several keys with
    several uploads each: `IsTruncated` is true and the `NextKeyMarker` / `NextUploadIdMarker` pair
    resumes without loss or repetition. A constant `IsTruncated=false` fails. A `key-marker`
    **without** `upload-id-marker` resumes after **every** upload of that key (#508's v7 batch found
    `(key, "")` repeating them). **`prefix` filters before paging** (as ListObjects does,
    `crates/gateway-s3/src/listing.rs:100`): over uploads on `logs/a`, `logs/b` (two uploads) and
    `data/c`, `prefix=logs/` lists exactly the three `logs/` uploads, and with `max-uploads=1`
    every page holds one of them and no page names `data/c`; a `prefix` no key starts with →
    `200`, no `<Upload>`, `IsTruncated=false`.
  - **(C) Keys XML cannot carry.** For a key holding a character XML 1.0 cannot carry (e.g.
    U+0001): under `encoding-type=url` the key is listed percent-encoded, and `max-uploads=1` pages
    list it and its neighbours once each, resuming from each `NextKeyMarker`. Without
    `encoding-type=url`, a page that would name it is refused `400 InvalidArgument` asking for
    `encoding-type=url`. Never a page that leaves out a key or its marker while it reports
    `IsTruncated=true` (#669 v1 T4 finding).
  - **(D) Unsupported and absent.** A non-empty `delimiter` → `501 NotImplemented` naming it, never
    silently ignored. An absent bucket → **`404 NoSuchBucket`**, not an empty list (#508 v2 §9 item
    7).
  - **(E) Behind the gate.** ListMultipartUploads answers `503 ServiceUnavailable` (code
    `ServiceUnavailable`, `<Message>` naming `WYRD_S3_MULTIPART_REAPER_DEPLOYED`) on a gateway served
    with the variable unset, and serves with it `true`. Every gateway start in this file goes
    through one helper that holds a file-local lock across `set_var` and the `serve_s3` start.
- Repo + branch target: getwyrd/wyrd @ main
- Scope: replace the ListMultipartUploads body of the composition-root impl
  (`crates/server/src/lib.rs:914-920`) with a listing of the bucket's sessions from the metadata
  store, each judged by core's `list_uploads_answer`. In `crates/gateway-s3/src/multipart.rs`: move
  ListMultipartUploads into `served` (`:116-143`), so it passes #668's reaper gate (`:183-184`); the
  `ListMultipartUploadsResult` XML, its parameters (`max-uploads`, `key-marker`,
  `upload-id-marker`, `prefix`, `encoding-type`, `delimiter` refused) and its pagination. The seam
  returns the whole set and the wire layer pages it (the seam's contract,
  `crates/gateway-core/src/lib.rs:747`), over one sorted view as ListObjects does
  (`crates/gateway-s3/src/listing.rs:73`). Put the listing XML and paging where a sibling child can
  add ListParts' beside it. Docs: the operation in `docs/design/architecture/06-runtime-view.md`
  (the paragraph at `:98-100`). Capability matrix: move the ListMultipartUploads row
  (`crates/validate/src/matrix.rs:320-324`) to `Row::not_checked(…, 750, …)` as #668 moved its two
  (`:311`, `:318`), and update the exact-row assertions (`crates/validate/tests/capability_matrix.rs:304`,
  `:331`, and any row count in `capability_matrix_required.rs`). **Existing assertions this change
  contradicts, migrated here.** Only this verb's expected answer changes: none of these suites
  declares the reaper, so the gate refuses it `503 ServiceUnavailable` naming the variable. Every
  protection stays: the malformed-query `400`s, the encoded selectors, no fall-through to an object
  or listing verb.
  - `crates/server/tests/s3_multipart_routing.rs`: the ListMultipartUploads row of
    `well_formed_multipart_shapes_answer_501_naming_the_operation` (`:716`). The `uploads&%61cl`
    row (`:811`) and the alias row (`:845`) keep their answers.
  - `crates/server/tests/multipart_gateway_seam.rs`: in
    `the_composition_root_answers_every_multipart_verb_typed`, `list_multipart_uploads` on the
    absent container `b` (`:210-217`) answers `Refused(NoSuchContainer)`; the ListMultipartUploads
    row of `MULTIPART_FORMS` (`:117-118`) is `Refused::Gated`, and both counters of
    `every_multipart_form_still_answers_501_without_entering_the_seam` (`:494-520`) stay `0`.
  - `crates/gateway-s3/src/tests/routing.rs`, `the_router_answers_each_query_route_and_reaches_no_write`
    (`:714`): the `uploads` rows (`:722-723`); keep the "a `501` names its selector" check on a row
    that still answers `501`.
  - `crates/validate/tests/s3_client_smoke_verbs.rs`: the `ListMultipartUploads` probe case
    (`:1151-1154`) and its name in the operation list (`:1213`).
  - `crates/server/tests/s3_multipart_durability_gate.rs`: leg (E0), "ListMultipartUploads answers
    `501`" (`:616-630`, and the module doc at `:25`): it now passes the gate like Create and Abort.
  / out of scope: UploadPart, ListParts and their rows (the sibling child); Complete (#670); the
  trait and `MultipartRefusal` (no new arm); a request-body deadline for the listing verbs (the whole
  front door lacks one, `crates/gateway-s3/src/lib.rs:287` on `main`:
  #1191); single-PUT behaviour.

## 2. Disposition claimed               ← sign-off confirms or overrides
- Outcome: likely-fix
- Confidence: medium
- Recommendation: (set by Do)

## 3. Correctness (Check — chain)
- C1 Spec: none — brief.md
- C2 Reproduction (red pre-fix): none — (no gate configured)
- C3 Change: none — patch.diff
- C4 Wyrd gate: cargo xtask ci (fmt/clippy/build/test/deny/conformance): pass — xtask ci: all checks passed
- C4 per-fix red->green: this patch's test red pre-fix, green post-fix: pass — run-verify.sh: PASS — red without the fix, green with it (6 test(s) ran red).
- C4 diff coverage: changed lines executed by the patch's tests: fail — diff coverage not measured — patch.diff does not apply on origin/main
- C5 surviving mutants on the bundle diff (cargo mutants --in-diff): pending — deferred to the settled round (rounds = "settled")

## 4. Conformance (Check — stack)
- T1 Structure: none — (no gate configured)
- T2 Shape: none — (no gate configured)
- T3 Runtime: none — (no gate configured)
- T4 batched multi-pass rubric review (3x codex, union, triaged): fail — review-branch: 3 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_1193/review-
- T4 contribution artifacts complete (user-impact opener + tracker id in both): deferred — pr-description.md not drafted yet — the substantive T4 audit of the contribution artifacts runs at publish
- T4 tikv feature compiles (crate + server selection arms): pass —     Finished `dev` profile [unoptimized + debuginfo] target(s) in 14.01s
- T5 Judgment: none — reviewer + human sign-off
- T5 judgment: → see §5.

## 5. Advisory review (artifact-only, decorrelated)
Reviewer ran without build-notes.md. Summary:

Review #1193’s bucket-scoped ListMultipartUploads, pagination, XML encoding and reaper gate: the required red→green behavior holds, but one duplicate-parameter defect needs iteration.

| Item | Verdict | Basis |
|------|---------|-------|
| C1 Spec | PASS | The requested session states, bucket/prefix isolation, resumability, encoding refusals and gate behavior have explicit observable criteria; `brief.md:22`, `crates/core/src/multipart/answers.rs:595`. |
| C2 Reproduction (red pre-fix) | PASS | Independently stashing the production fix while retaining the new test produced six assertion failures, including the old 501 response, with successful compilation; `review-red.log:3`, `review-red.log:66`. |
| C3 Change | PASS | The change stays within the requested verb, its shared wire helpers, existing-suite migration and living docs; the companion trait remains unchanged; `crates/server/src/lib.rs:916`, `docs/design/architecture/06-runtime-view.md:100`. |
| C4 Verification (red→green) | PASS | Restoring the patch passed all six new tests and 19 affected server tests; the full-CI snapshot limitation and unmeasured diff coverage are caveats below, not established patch defects; `review-green-restored.log:51`, `review-ci.log:4308`, `gate-logs/C4-diff-cov.log:10`. |
| C5 Causal adequacy | NEEDS-HUMAN [impl] | Enforce the documented duplicate-parameter refusal for delimiter too—repeated empty occurrences currently pass, and the duplicate test omits that case; `crates/gateway-s3/src/multipart_listing.rs:171`, `crates/gateway-s3/src/multipart_listing.rs:432`, `docs/design/architecture/06-runtime-view.md:100`. |
| T1 Structure | PASS | The gateway stays on the narrow multipart seam, while the composition root owns metadata access and core state classification; `crates/gateway-s3/src/multipart.rs:192`, `crates/server/src/multipart.rs:218`. |
| T2 Shape | PASS | One sorted view supports prefix filtering and strict resume ordering; XML-unrepresentable keys fail before a partial page can be returned; `crates/gateway-s3/src/multipart_listing.rs:241`, `crates/gateway-s3/src/multipart_listing.rs:292`. |
| T3 Runtime | PASS | The listing makes no commits, propagates malformed metadata as errors, and uses the existing bounded scan contract; the two-bucket/abort test checks exact identities and unchanged commit counts; `crates/server/src/multipart.rs:193`, `crates/server/tests/s3_multipart_uploads_listing.rs:672`. |
| T4 Contribution | FAIL | The required batch review still has an unresolved finding, independently confirmed and deduplicated to C5; contribution-artifact auditing itself is N/A until publish; `gate-logs/T4-batch-review.log:13`, `AGENTS.md:221`, `gate-logs/T4-contribution.log:10`. |
| T5 Judgment | NEEDS-HUMAN | Confirm prerequisite integration and release ordering before ready/merge—#1187 remains unmerged and #625 remains open, so the brief’s release obligation is not discharged; `review-pr-state.jsonl:2`, `review-dependencies.jsonl:1`, `brief.md:122`. |
| Validation — fitness-to-purpose | NEEDS-HUMAN | Accept the demonstrated API behavior as fit for the intended deployment—the tests exercise the real front door and adapter, but deployment/release readiness remains a human decision; `crates/server/tests/s3_multipart_uploads_listing.rs:240`, `brief.md:106`, `brief.md:122`. |

Source citations without an evidence-file prefix are relative to `$PDCA_TARGET`; logs and bundle citations are relative to this review directory. The supplied target is usable and matches the patch (`git apply --reverse --check ../patch.diff` passes). Its synthetic base commit is `23ac0e0`, labeled pre-fix base `f3bca219dcfb3ea62eccba925e7c4ef96b1b9a8a`. Production changes were restored after the red leg; no implementation edits were made.

**One implementation concern remains.** The delimiter branch reads all occurrences with `values().any(...)`, bypassing `single()`’s one-occurrence check (`crates/gateway-s3/src/multipart_listing.rs:90`). When every supplied delimiter is empty, the branch accepts them all; decoded aliases take the same path. This contradicts both the module contract at line 17 and the living architecture description at `docs/design/architecture/06-runtime-view.md:100`. Apply the existing duplicate validation before checking the delimiter value and cover repeated empty values, including an encoded parameter-name alias. The three batch findings are this same concern, not three separate defects. Existing tests pass because their duplicate list excludes empty delimiters (`crates/gateway-s3/src/multipart_listing.rs:433`). This is source-confirmed; no additional runtime reproduction is claimed.

**Independent execution supports the requested A–E behavior.** I ran `cargo test --locked --offline -p wyrd-server --test s3_multipart_uploads_listing`, stashed only the production fix, reran that same test with its new file retained, then popped the stash and reran it alongside `multipart_gateway_seam`, `s3_multipart_routing` and `s3_multipart_durability_gate`. The red leg compiled and failed all six tests by assertion; the restored run passed 25/25 across the four suites (`review-red.log:66`, `review-green-restored.log:15`, `review-green-restored.log:22`, `review-green-restored.log:39`, `review-green-restored.log:51`). These exercise exact bucket membership, state exclusion, abort disappearance, multi-key and prefix pagination, XML-illegal keys and both reaper-declaration settings. The existing reaper gate is an explicit requirement, not a new capability probe hiding an eager-load cause; the C5 symptom-guard trigger does not apply. The request-body deadline remains the settled #1191 deferral (`brief.md:100`).

**Verification caveats have separate evidence and dispositions.**

- `C4-ci`: the frozen gate passed in full, including the RustSec pin test and all three deny checks (`gate-logs/C4-ci.log:4496`, `gate-logs/C4-ci.log:4961`, `gate-logs/C4-ci.log:4980`, `gate-logs/C4-ci.log:4983`, `gate-logs/C4-ci.log:5646`). The independent `cargo xtask ci` run encountered a missing `.github/advisory-db` gitlink in this synthetic checkout: `git ls-files --stage .github/advisory-db` and `git ls-tree HEAD .github/advisory-db` both returned nothing. That fails the unchanged pin test and prevents the advisory check (`xtask/tests/advisory_db.rs:65`, `review-ci.log:4308`, `review-ci.log:4327`). The run completed with exit 1 and exactly these two failures (`review-ci.log:4990`). Spelling, docs lint/render, formatting, workspace Clippy/build, dependency-use scanning, conformance, statics/deployment guards and the DST checks passed. The declared `typos` and docs-renderer dependencies were exercised, not waived (`review-ci.log:1`, `review-ci.log:10`). The patch does not touch the submodule or these checks; this is a target-snapshot caveat, not C4 evidence against the patch.
- `host-tikv`: independently passed both Clippy invocations, for `wyrd-metadata-tikv --features tikv --tests` and `wyrd-server --features tikv,etcd --tests`, with the declared toolchain variable (`review-tikv.log:202`). This is compile evidence, not a live TiKV topology test.
- `C4-diff-cov`: coverage was not measured. Its frozen log stops because the patch does not apply on `origin/main` (`gate-logs/C4-diff-cov.log:10`). The prerequisite PR is still unmerged (`review-pr-state.jsonl:2`), while the supplied patched target compiles. Preserve this base-ordering caveat; neither a coverage percentage nor a patch-application defect is established.
- `T4-contribution`: **N/A**. The PR description is absent by design; the substantive artifact audit reruns at publish (`gate-logs/T4-contribution.log:10`). This is not a human-clearance item.
- `C5-mutants`: **N/A for this round**. It is pending for the settled round, not an executed green or evidence of killed mutants (`check-gates.json:67`).

**Prior art was checked by affected path and includes rejected work.** Main-branch history was queried for `crates/gateway-s3/src/multipart.rs` and `crates/server/src/lib.rs`, along with literal-path closed-work searches and closed/unmerged multipart PR searches. These confirm the existing unimplemented seam, merged routing PR #1033, the still-open Create/Abort prerequisite #1187, and closed-unmerged #647 touching the server path but concerning segmented maps (`review-prior-art.log:2`, `review-prior-art.log:7`, `review-prior-art.log:8`). The brief’s earlier absent-bucket, marker-only and XML-key failures are explicitly covered by the new suite. The sign-off obligation remains: [#625](https://github.com/getwyrd/wyrd/issues/625) is open; [#633](https://github.com/getwyrd/wyrd/issues/633) is closed as completed, which alone does not establish every required merge (`review-dependencies.jsonl:1`, `review-dependencies.jsonl:2`).

<!-- pdca:leaf-complete -->

### Advisory — adversary

# Adversarial review — #1193 ListMultipartUploads

Verdict: **partly refuted.** The red→green proof holds. Paging, prefix, bucket filtering and XML handling held up against every input I tried. One input still breaks the stated contract, and it is the same one the T4 gate already blocks on. The patch has not fixed it.

## Findings

- NEEDS-HUMAN [impl] — `crates/gateway-s3/src/multipart_listing.rs:171-174`: the T4 blocking finding is **still open in this patch**. `delimiter` is checked with `query.values("delimiter").any(|d| !d.is_empty())` and never goes through `single()`. So `GET /b?uploads&delimiter=&delimiter=` (also `&delimiter=&d%65limiter=`, also `&delimiter&delimiter`) parses and gets a `200` listing. The module doc (`multipart_listing.rs:17-18`: "A parameter sent twice is `400 InvalidArgument`, never first-wins") and the runtime-view doc (`docs/design/architecture/06-runtime-view.md:100`: "a parameter sent twice … refused `400 InvalidArgument`") say this request is refused. **Reproduced:** I added a probe test to a scratch copy of the patched tree and ran `cargo test -p wyrd-gateway-s3 --lib`. The three spellings above all returned `Ok` from `UploadsQuery::parse`. The controls `prefix=&prefix=` and `key-marker=&key-marker=` returned `400 InvalidArgument`. The unit test at `multipart_listing.rs:444-452` checks only `delimiter=&delimiter=x`, where the non-empty value triggers the `501`, so it misses this case. Fix: read `delimiter` through `single()` first (repeat → `400`), then refuse a non-empty value with `501`, and add the all-empty duplicate to the test table.

- NEEDS-HUMAN [impl] — `crates/server/src/multipart.rs:208-209` (and the `parent != ROOT` filter at `:212`): no test checks the "error, never skip" rule. The new module doc and `06-runtime-view.md:100` both promise that a record that does not decode fails the listing (`500`) instead of being skipped. This is the rubric's *absent or unsupported entries* class. But no test in the patch plants an undecodable `mpu:` key or value, or a session whose parent is not the root. `s3_multipart_uploads_listing.rs` plants only canonical `Completing`/`Completed` records (`:138-190`). `multipart_gateway_seam.rs:225` covers only the missing-bucket refusal. If `.map_err(..)?` on either line were changed to `continue`, every test in this patch would still pass, so the property can break silently. The C4 diff-coverage gate did not run (see the note below), so no gate shows these lines as unexercised. Add one leg that plants garbage bytes at an `mpu:<id>` key and expects the listing to answer `500 InternalError`, not `200`.

- NEEDS-HUMAN [impl] — `docs/design/architecture/05-building-block-view.md:137`: this diff edits the paragraph to say `Gateway` now serves three multipart verbs, but keeps "`Gateway` holds its metadata store in shared ownership so that each multipart call runs on a task of its own". ListMultipartUploads does not run on its own task. The new module doc says so (`crates/server/src/multipart.rs:56`: "needs no task of its own"), and `list_uploads` is awaited inline (`crates/server/src/lib.rs:917`). This is a small docs-currency slip in a paragraph the patch already touches: limit the sentence to Create and Abort, or to "each multipart call that commits".

## Attacks that did not land

- **Red→green evidence.** `gate-logs/C4-verify.log`: all 6 new tests fail by assertion on the base (`501 NotImplemented` against the expected `200`/`404`/`503`), not by a build error, and pass with the fix. The tests run the real `serve_s3` → router → SigV4 → reaper gate → `Gateway::list_multipart_uploads` path over redb in memory. The store wrapper (`s3_multipart_uploads_listing.rs:76-99`) only forwards calls and counts commits. It does not re-implement production logic.
- **Paging.** The seam sorts by `String` byte order (`server/src/multipart.rs`, `sort_by`), and `wants()` (`multipart_listing.rs:241-256`) compares with the same byte order, so the resume point matches the sort. A page boundary inside one key's uploads is covered (8 uploads, `max-uploads=3`, `page-b` split across pages). `IsTruncated` comes from whether a kept entry remains, not from page length (`:135-143`), so a constant `false` and an exact-fit last page both fail the test. `key-marker` alone skips every upload of that key (`:251-254`). `prefix` filters before the page is cut.
- **Bucket filter.** `in_bucket = "{container}/"` stops `b` from matching `b2/…`, and the test covers the same key in both buckets.
- **XML-illegal keys.** Only the keys actually on the page are rendered, and all of them are rendered before any XML is written (`:293-297`), so a page cannot drop a key or its `NextKeyMarker` while saying `IsTruncated=true`. Echoed values that XML cannot carry are refused when parsed.
- **Units and clock.** `ListedUpload::initiated` is epoch millis (`gateway-core/src/lib.rs:612-613`), matching `created_at_millis`. `shown_modified` caps it at one wall-clock reading that also sets `Date`, so this is a single clock and conforms to ADR-0009.
- **Scan size.** The `mpu:` namespace is bounded by admission (`MAX_SESSIONS`, which counts records until the reaper deletes them), and a scan over the cap returns an error instead of truncating.

## Note on gates (not a refutation)

`C4-diff-cov` is marked fail only because `patch.diff` is stacked on #668 (PR #1187), which is not on `origin/main`. It is a stacking artifact, not a defect in the fix, but it means no gate measured coverage of the changed lines. That gap is what hides the second finding above. The T4 gate's three blocking findings are one finding (the duplicate `delimiter`), confirmed above.

<!-- pdca:leaf-complete -->

### Advisory — code-review

- NEEDS-HUMAN [impl] — `crates/gateway-s3/src/multipart_listing.rs:171`: `delimiter` uses `values().any(...)` instead of the shared `single()` check, so repeated empty delimiters (including encoded aliases) are accepted and can return `200`, contrary to the new parser and runtime documentation's `400 InvalidArgument` rule for repeated parameters. Validate its cardinality with `single()` before checking its value, and add regression coverage for repeated empty delimiters. The three frozen T4 findings describe this same defect; this is one finding.

No additional correctness, reuse, simplification, or efficiency findings in this diff. Reviewed the target source read-only and used frozen gate evidence: CI and six-test red/green verification passed; diff coverage was not measured because the patch did not apply on `origin/main`. No gates were rerun.

<!-- pdca:leaf-complete -->

### Advisory — security-review

Assets: multipart-session metadata/namespace and external-access authentication; boundaries: Internet → S3 gateway (L1) → zonal metadata (L4), including bucket namespace scoping.

No security findings in this diff. The new authenticated listing has no identified adverse security effect under the target's threat model.

- Authentication and fail-closed routing remain intact: `crates/gateway-s3/src/dispatch.rs:51` verifies SigV4 before dispatch; `crates/gateway-s3/src/dispatch.rs:418` rejects bucket aliases; `crates/gateway-s3/src/multipart.rs:217` retains the reaper gate and body-integrity check before the new listing call. Relevant rubric: §14.2 gateway boundary; §14.5 External-principal impersonation and Cross-tenant read / traversal.
- The listing validates session keys and records, filters by root parent and the exact bucket prefix, and performs no writes (`crates/server/src/multipart.rs:193`). Admission bounds the shipped population to 46 sessions (`crates/core/src/multipart/knobs.rs:320`); scan errors propagate, and client errors omit backend detail (`crates/gateway-s3/src/error.rs:108`). Relevant rubric: §14.4 Information disclosure / Denial of service; §14.5 Cross-tenant read / traversal and Write-path DoS / resource exhaustion.
- Abuse-case assertions preserve bucket separation (`crates/server/tests/s3_multipart_uploads_listing.rs:658`), reject unrepresentable XML keys (`crates/server/tests/s3_multipart_uploads_listing.rs:822`), and refuse undeclared deployments (`crates/server/tests/s3_multipart_uploads_listing.rs:896`). Existing alias and encoded-subresource refusals remain (`crates/server/tests/s3_multipart_routing.rs:811`, `crates/server/tests/s3_multipart_routing.rs:845`). Relevant rubric: §14.6–§14.7 abuse-case verification and isolation.

Reading review only. Frozen CI and red/green evidence report all six new integration tests passing. Diff coverage was not measured because the patch did not apply to origin/main. No builds or tests were run for this advisory.
<!-- pdca:leaf-complete -->

## 6. NEEDS-HUMAN — items the human must clear before sign-off
- [ ] C5 Causal adequacy — Enforce the documented duplicate-parameter refusal for delimiter too—repeated empty occurrences currently pass, and the duplicate test omits that case; `crates/gateway-s3/src/multipart_listing.rs:171`, `crates/gateway-s3/src/multipart_listing.rs:432`, `docs/design/architecture/06-runtime-view.md:100`.
- [ ] T5 Judgment — Confirm prerequisite integration and release ordering before ready/merge—#1187 remains unmerged and #625 remains open, so the brief’s release obligation is not discharged; `review-pr-state.jsonl:2`, `review-dependencies.jsonl:1`, `brief.md:122`.
- [ ] Validation — fitness-to-purpose — Accept the demonstrated API behavior as fit for the intended deployment—the tests exercise the real front door and adapter, but deployment/release readiness remains a human decision; `crates/server/tests/s3_multipart_uploads_listing.rs:240`, `brief.md:106`, `brief.md:122`.
- [ ] `crates/gateway-s3/src/multipart_listing.rs:171-174`: the T4 blocking finding is **still open in this patch**. `delimiter` is checked with `query.values("delimiter").any(|d| !d.is_empty())` and never goes through `single()`. So `GET /b?uploads&delimiter=&delimiter=` (also `&delimiter=&d%65limiter=`, also `&delimiter&delimiter`) parses and gets a `200` listing. The module doc (`multipart_listing.rs:17-18`: "A parameter sent twice is `400 InvalidArgument`, never first-wins") and the runtime-view doc (`docs/design/architecture/06-runtime-view.md:100`: "a parameter sent twice … refused `400 InvalidArgument`") say this request is refused. **Reproduced:** I added a probe test to a scratch copy of the patched tree and ran `cargo test -p wyrd-gateway-s3 --lib`. The three spellings above all returned `Ok` from `UploadsQuery::parse`. The controls `prefix=&prefix=` and `key-marker=&key-marker=` returned `400 InvalidArgument`. The unit test at `multipart_listing.rs:444-452` checks only `delimiter=&delimiter=x`, where the non-empty value triggers the `501`, so it misses this case. Fix: read `delimiter` through `single()` first (repeat → `400`), then refuse a non-empty value with `501`, and add the all-empty duplicate to the test table.
- [ ] `crates/server/src/multipart.rs:208-209` (and the `parent != ROOT` filter at `:212`): no test checks the "error, never skip" rule. The new module doc and `06-runtime-view.md:100` both promise that a record that does not decode fails the listing (`500`) instead of being skipped. This is the rubric's *absent or unsupported entries* class. But no test in the patch plants an undecodable `mpu:` key or value, or a session whose parent is not the root. `s3_multipart_uploads_listing.rs` plants only canonical `Completing`/`Completed` records (`:138-190`). `multipart_gateway_seam.rs:225` covers only the missing-bucket refusal. If `.map_err(..)?` on either line were changed to `continue`, every test in this patch would still pass, so the property can break silently. The C4 diff-coverage gate did not run (see the note below), so no gate shows these lines as unexercised. Add one leg that plants garbage bytes at an `mpu:<id>` key and expects the listing to answer `500 InternalError`, not `200`.
- [ ] `docs/design/architecture/05-building-block-view.md:137`: this diff edits the paragraph to say `Gateway` now serves three multipart verbs, but keeps "`Gateway` holds its metadata store in shared ownership so that each multipart call runs on a task of its own". ListMultipartUploads does not run on its own task. The new module doc says so (`crates/server/src/multipart.rs:56`: "needs no task of its own"), and `list_uploads` is awaited inline (`crates/server/src/lib.rs:917`). This is a small docs-currency slip in a paragraph the patch already touches: limit the sentence to Create and Abort, or to "each multipart call that commits".
- [ ] `crates/gateway-s3/src/multipart_listing.rs:171`: `delimiter` uses `values().any(...)` instead of the shared `single()` check, so repeated empty delimiters (including encoded aliases) are accepted and can return `200`, contrary to the new parser and runtime documentation's `400 InvalidArgument` rule for repeated parameters. Validate its cardinality with `single()` before checking its value, and add regression coverage for repeated empty delimiters. The three frozen T4 findings describe this same defect; this is one finding.
- [ ] C5 surviving mutants on the bundle diff (cargo mutants --in-diff) NEVER RAN — deferred to the settled round, which did not run on this patch; `pdca run <id>` runs it
- [ ] T4 batched multi-pass rubric review (3x codex, union, triaged) FAILED (gating) — review-branch: 3 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_1193/review-
- [ ] **The acceptance cases do not distinguish correct filtering from an unfiltered session listing.** `brief.md:50` promises sessions “for the bucket it names,” and `brief.md:61` includes `prefix`, but A–E require neither a second populated bucket nor a non-empty prefix. This matters because session keys are global `mpu:<upload-id>` keys (`crates/core/src/multipart/keys.rs:440`), with the parent stored in the record (`crates/core/src/multipart/session.rs:305`); state filtering alone does not establish bucket isolation. Likewise, the cited ListObjects implementation explicitly filters keys by prefix before paging (`crates/gateway-s3/src/listing.rs:100`). An implementation that checks bucket existence but omits parent and prefix filtering could satisfy the stated fixtures. Revise A/B to require sessions in two buckets, matching and nonmatching prefixes, and exact returned key/id sets across pages, including an empty prefix match.
- [ ] **The declared conflict contradicts the ordering instruction.** `brief.md:101` leaves `Conflicts with` empty, while `brief.md:105` explicitly says #1194 “conflicts with this one” and must build afterward because it edits the same listing area and suite rows. Populate the conflict field with #1194 and make the required successor ordering explicit in the dependency declarations for that child; do not rely solely on this paragraph. The supplied `dependency-state.json:2` validates only #668 as existing and COMPLETE, so it supplies no evidence that the #1194 relationship is recorded. The repo/branch and #668 themselves resolve: origin is `getwyrd/wyrd`, `origin/main` is the reviewed commit, and `f69e011` is its direct child, consistent with the brief's prerequisite warning.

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
- Iteration delta (if iterating): Auto-iterate (round 1): rebuilding for the implementation-level findings — C5 Causal adequacy — Enforce the documented duplicate-parameter refusal for delimiter too—repeated empty occurrences currently pass, and the duplicate test omits that case; `crates/gateway-s3/src/multipart_listing.rs:171`, `crates/gateway-s3/src/multipart_listing.rs:432`, `docs/design/architecture/06-runtime-view.md:100`.; `crates/gateway-s3/src/multipart_listing.rs:171-174`: the T4 blocking finding is **still open in this patch**. `delimiter` is checked with `query.values("delimiter").any(|d| !d.is_empty())` and never goes through `single()`. So `GET /b?uploads&delimiter=&delimiter=` (also `&delimiter=&d%65limiter=`, also `&delimiter&delimiter`) parses and gets a `200` listing. The module doc (`multipart_listing.rs:17-18`: "A parameter sent twice is `400 InvalidArgument`, never first-wins") and the runtime-view doc (`docs/design/architecture/06-runtime-view.md:100`: "a parameter sent twice … refused `400 InvalidArgument`") say this request is refused. **Reproduced:** I added a probe test to a scratch copy of the patched tree and ran `cargo test -p wyrd-gateway-s3 --lib`. The three spellings above all returned `Ok` from `UploadsQuery::parse`. The controls `prefix=&prefix=` and `key-marker=&key-marker=` returned `400 InvalidArgument`. The unit test at `multipart_listing.rs:444-452` checks only `delimiter=&delimiter=x`, where the non-empty value triggers the `501`, so it misses this case. Fix: read `delimiter` through `single()` first (repeat → `400`), then refuse a non-empty value with `501`, and add the all-empty duplicate to the test table.; `crates/server/src/multipart.rs:208-209` (and the `parent != ROOT` filter at `:212`): no test checks the "error, never skip" rule. The new module doc and `06-runtime-view.md:100` both promise that a record that does not decode fails the listing (`500`) instead of being skipped. This is the rubric's *absent or unsupported entries* class. But no test in the patch plants an undecodable `mpu:` key or value, or a session whose parent is not the root. `s3_multipart_uploads_listing.rs` plants only canonical `Completing`/`Completed` records (`:138-190`). `multipart_gateway_seam.rs:225` covers only the missing-bucket refusal. If `.map_err(..)?` on either line were changed to `continue`, every test in this patch would still pass, so the property can break silently. The C4 diff-coverage gate did not run (see the note below), so no gate shows these lines as unexercised. Add one leg that plants garbage bytes at an `mpu:<id>` key and expects the listing to answer `500 InternalError`, not `200`.; `docs/design/architecture/05-building-block-view.md:137`: this diff edits the paragraph to say `Gateway` now serves three multipart verbs, but keeps "`Gateway` holds its metadata store in shared ownership so that each multipart call runs on a task of its own". ListMultipartUploads does not run on its own task. The new module doc says so (`crates/server/src/multipart.rs:56`: "needs no task of its own"), and `list_uploads` is awaited inline (`crates/server/src/lib.rs:917`). This is a small docs-currency slip in a paragraph the patch already touches: limit the sentence to Create and Abort, or to "each multipart call that commits".; `crates/gateway-s3/src/multipart_listing.rs:171`: `delimiter` uses `values().any(...)` instead of the shared `single()` check, so repeated empty delimiters (including encoded aliases) are accepted and can return `200`, contrary to the new parser and runtime documentation's `400 InvalidArgument` rule for repeated parameters. Validate its cardinality with `single()` before checking its value, and add regression coverage for repeated empty delimiters. The three frozen T4 findings describe this same defect; this is one finding.; T4 batched multi-pass rubric review (3x codex, union, triaged) FAILED (gating) — review-branch: 3 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_1193/review-. Deferred, not addressed here: 3 finding(s) that need human judgment, held in deferred-findings.json for the human at handover — not build work
- By / date: auto-iterate / 2026-12-10

## 10. Act candidates (hints for the next Act review)
- Plan advisory: 2 finding(s); brief revised: yes (plan-advisory-*.md)
- (empty is the common case)
