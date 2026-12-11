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
- C4 per-fix red->green: this patch's test red pre-fix, green post-fix: pass — run-verify.sh: PASS — red without the fix, green with it (7 test(s) ran red).
- C4 diff coverage: changed lines executed by the patch's tests: fail — diff coverage not measured — patch.diff does not apply on origin/main
- C5 surviving mutants on the bundle diff (cargo mutants --in-diff): pending — deferred to the settled round (rounds = "settled")

## 4. Conformance (Check — stack)
- T1 Structure: none — (no gate configured)
- T2 Shape: none — (no gate configured)
- T3 Runtime: none — (no gate configured)
- T4 batched multi-pass rubric review (3x codex, union, triaged): pass — review-branch: 0 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_1193/review-
- T4 contribution artifacts complete (user-impact opener + tracker id in both): deferred — pr-description.md not drafted yet — the substantive T4 audit of the contribution artifacts runs at publish
- T4 tikv feature compiles (crate + server selection arms): pass —     Finished `dev` profile [unoptimized + debuginfo] target(s) in 13.80s
- T5 Judgment: none — reviewer + human sign-off
- T5 judgment: → see §5.

## 5. Advisory review (artifact-only, decorrelated)
Reviewer ran without build-notes.md. Summary:

The #1193 ListMultipartUploads change meets the scoped bucket/state filtering, pagination, XML encoding and reaper-gate contract; release sequencing and fitness-to-purpose remain for human sign-off.

| Item | Verdict | Basis |
|------|---------|-------|
| C1 Spec | PASS | The acceptance contract is falsifiable and bounded to this listing verb, including exact bucket membership, resumable pages and explicit refusals; `brief.md:18`, `brief.md:69`, `brief.md:99`. |
| C2 Reproduction (red pre-fix) | PASS | With production changes stashed and the new test retained, compilation succeeded and all seven tests failed by assertion against the base's 501 answers; `reviewer-red.log:259`, `reviewer-red.log:331`. |
| C3 Change | PASS | The requested behavior stays within the existing multipart seam and updates its living documentation and capability declaration; `crates/server/src/lib.rs:916`, `crates/gateway-s3/src/multipart.rs:265`, `crates/validate/src/matrix.rs:320`, `docs/design/architecture/06-runtime-view.md:100`. |
| C4 Verification (red→green) | PASS | Restoring the patch changed seven assertion failures into seven passes; all 289 targeted tests and Clippy reruns passed, while diff coverage remains unmeasured because its gate used a different base; `reviewer-green.log:52`, `reviewer-unit-validation.log:355`, `reviewer-clippy.log:418`, `gate-logs/C4-diff-cov.log:11`. |
| C5 Causal adequacy | PASS | The implementation supplies the missing listing directly, with exact-set and pagination assertions; repeated empty delimiters and unreadable session records now have regression coverage, and no new optional-capability probe masks a load-time cause; `crates/server/tests/s3_multipart_uploads_listing.rs:676`, `crates/server/tests/s3_multipart_uploads_listing.rs:778`, `crates/server/tests/s3_multipart_uploads_listing.rs:843`, `crates/gateway-s3/src/multipart_listing.rs:431`. |
| T1 Structure | PASS | Backend reads and core state decisions remain in the composition root; HTTP parameters, paging and XML remain in the wire crate, preserving the narrow trait boundary; `crates/server/src/multipart.rs:189`, `crates/gateway-core/src/lib.rs:747`, `crates/gateway-s3/src/multipart_listing.rs:286`. |
| T2 Shape | PASS | Duplicate parameters, unsupported grouping and unrepresentable keys fail explicitly; the existing value projection is reused and the touched architecture prose matches task ownership; `crates/gateway-s3/src/multipart_listing.rs:90`, `crates/gateway-s3/src/multipart_listing.rs:173`, `crates/gateway-s3/src/multipart_listing.rs:260`, `docs/design/architecture/05-building-block-view.md:137`. |
| T3 Runtime | PASS | The listing makes no commits, uses the store's complete consistent scan, propagates malformed records as errors and returns computed continuation markers; the exercised read path introduces no detached task or new destructive lifecycle; `crates/server/src/multipart.rs:200`, `crates/traits/src/lib.rs:1275`, `crates/server/tests/s3_multipart_uploads_listing.rs:702`, `crates/gateway-s3/src/multipart_listing.rs:311`. |
| T4 Contribution | PASS | Path-based merged-history and closed/rejected-work checks found no conflicting served listing; the frozen three-pass review is clean, while contribution-artifact auditing is N/A until its mandatory publish rerun; `reviewer-prior-art.json:2`, `gate-logs/T4-batch-review.log:10`, `gate-logs/T4-contribution.log:10`. |
| T5 Judgment | NEEDS-HUMAN | Confirm prerequisite integration and discharge the #625 release condition before readiness/merge — #1187 remains open and #625 remains open despite merged reaper work, so passing listing tests alone do not settle the brief's release obligations; `brief.md:112`, `brief.md:122`, `reviewer-prior-art.json:2`. |
| Validation — fitness-to-purpose | NEEDS-HUMAN | Accept this partial S3 capability and its deployment conditions — the real in-process gateway behavior is exercised, but product acceptance and a same-store deployed reaper remain operator decisions; `brief.md:18`, `docs/design/architecture/06-runtime-view.md:100`, `docs/design/architecture/06-runtime-view.md:102`. |

No remaining builder-fixable defect was established. Repository citations above are grounded in the supplied `$PDCA_TARGET`; evidence-log and brief citations refer to this review directory.

The independent rerun establishes a real assertion-red → assertion-green transition. The disposable target's base is `7201737` (its commit subject identifies upstream base `f3bca219dcfb3ea62eccba925e7c4ef96b1b9a8a`). I stashed the patch except the added integration test, ran `cargo test --offline --locked -p wyrd-server --test s3_multipart_uploads_listing`, and observed seven assertion failures after successful compilation. After `git stash pop`, that same test file passed all seven tests. The restored tree passes `git apply --reverse --check patch.diff` and `git diff --check`; no implementation edits remain from this review.

The additional verification covers the changed surfaces:

- Server listing, multipart seam, routing and durability-gate integration suites: **26 passed** (`reviewer-green.log:15`, `:22`, `:39`, `:52`).
- Gateway library: **106 passed**; validator library, capability matrix, required-row oracle and S3 smoke verbs: **157 passed** (`reviewer-unit-validation.log:134`, `:207`, `:243`, `:291`, `:355`).
- `cargo clippy --offline --locked -p wyrd-gateway-s3 -p wyrd-server -p wyrd-validate --all-targets`: passed. Both host-gate commands also passed with `WYRD_TIKV_TOOLCHAIN=1`: metadata TiKV with `--features tikv --tests`, and server with `--features tikv,etcd --tests` (`reviewer-clippy.log:224`, `:327`, `:418`).
- `typos`, `cargo fmt --all -- --check`, docs lint and the actual docs renderer passed; rendering produced 100 pages and passed its link audit (`reviewer-scanners.log:1`). The brief's named external tools were exercised, without substitutes.
- `cargo xtask statics` and `cargo xtask blackbox-guard` passed (`reviewer-guards.log:3`, `:6`).

The earlier implementation concerns are resolved in this patch. The delimiter now passes through the same cardinality check as the other parameters, with unit and HTTP tests for repeated empty values and encoded aliases (`crates/gateway-s3/src/multipart_listing.rs:173`, `crates/server/tests/s3_multipart_uploads_listing.rs:976`). The new corruption test exercises both invalid record bytes and an invalid session key, checks `500 InternalError` for both buckets, verifies recovery after removing the record, and checks exclusion of a non-root session (`crates/server/tests/s3_multipart_uploads_listing.rs:741`). The shared-ownership paragraph now limits detached execution to Create and Abort (`docs/design/architecture/05-building-block-view.md:137`). The request-body deadline remains the explicitly excluded #1191 follow-up (`brief.md:99`).

The frozen gates support these conclusions within their actual evidence:

- **C4-ci — PASS from frozen evidence.** Its log shows actual spellcheck, docs rendering, compilation, tests, dependency scans and DST execution, ending successfully (`gate-logs/C4-ci.log:11`, `:4932`, `:5238`, `:5648`). I independently reran the relevant tests and scanners above, rather than claiming a second full aggregate CI run. The instance wrapper is outside this target, and the synthetic target index lacks the advisory-database gitlink required by aggregate CI (`xtask/src/main.rs:2012`).
- **C4-verify — PASS, independently reproduced.** The frozen seven-green/seven-red result agrees with the local rerun (`gate-logs/C4-verify.log:10`, `reviewer-red.log:331`, `reviewer-green.log:52`).
- **C4-diff-cov — recorded FAIL, base-state caveat.** Its entire substantive output says the patch does not apply on `origin/main`; it measured no coverage (`gate-logs/C4-diff-cov.log:10`). The supplied target compiles and exercises the patch, and prerequisite PR #1187 is still unmerged. This is not evidence of a patch compile or behavioral defect. No coverage percentage is asserted.
- **C5-mutants — pending, no mutation verdict.** The row is scheduled for the settled round; it provides no survivor evidence and is not counted as green (`check-gates.json:65`).
- **T4-batch-review — PASS from frozen evidence.** All three recorded passes report no findings (`gate-logs/T4-batch-review.log:10`). This review independently examined the changed code and tests.
- **T4-contribution — N/A.** The artifacts are drafted after Check; the log explicitly reserves substantive auditing for the mandatory publish rerun (`gate-logs/T4-contribution.log:10`).
- **host-tikv — PASS, independently reproduced.** The frozen log shows real feature compilation, and both matching local Clippy commands completed successfully (`gate-logs/host-tikv.log:210`, `reviewer-clippy.log:327`, `:418`).

The prior-art investigation checked both affected implementation paths against merged commit history and searched closed PRs by those exact paths, then searched closed multipart work and `ListMultipartUploads`. It found the merged classifier [#1033](https://github.com/getwyrd/wyrd/pull/1033), the merged seam [#896](https://github.com/getwyrd/wyrd/pull/896), and the still-open Create/Abort prerequisite [#1187](https://github.com/getwyrd/wyrd/pull/1187). The closed multipart search returned 63 results; its unmerged result [#647](https://github.com/getwyrd/wyrd/pull/647) touches `crates/server/src/lib.rs` but concerns segmented maps, not a served upload listing. The prior rejected #508/#669 listing cases recorded in `brief.md:140` are covered by the current exact-set, missing-bucket, marker-only and XML-key tests. Query results, file lists and dependency states are preserved in `reviewer-prior-art.json`.

The human release decision has concrete evidence, not an outstanding request to investigate. On 2026-12-11, [#1187](https://github.com/getwyrd/wyrd/pull/1187) is open and unmerged, [#633](https://github.com/getwyrd/wyrd/issues/633) is closed as completed, and [#625](https://github.com/getwyrd/wyrd/issues/625) remains open. Reaper implementation [#1097](https://github.com/getwyrd/wyrd/pull/1097) and startup wiring [#1102](https://github.com/getwyrd/wyrd/pull/1102) are merged. Sign-off must reconcile that parent-issue state with the brief's explicit prerequisite, integrate #668 in the required order, and accept deployment only where the declared reaper serves the same store. These are human sequencing and fitness decisions, not implementation findings.

<!-- pdca:leaf-complete -->

### Advisory — adversary

# Adversarial review — #1193 ListMultipartUploads

**Verdict: could not refute the fix.** I rebuilt the patched tree in scratch (cargo 1.96) and ran
both new suites green (`wyrd-server --test s3_multipart_uploads_listing` 7/7,
`wyrd-gateway-s3 --lib multipart_listing` 7/7). The gate's red→green is honest but shallow: all
7 tests go red at their **first** listing request (the base's `501`, `gate-logs/C4-verify.log`),
so the red leg alone does not show that the deeper assertions bite. To check that, I broke the
production code on purpose (hand-made mutants), one change at a time. The listing's key
properties are all defended. The only survivors are in the echoed XML fields, listed below.

## Attempted and failed (the fix held)

- `crates/server/src/multipart.rs:208-209`: changing either `map_err(..)?` (undecodable value, unparsable `mpu:` key) to `continue` is caught by `a_session_record_the_listing_cannot_read_fails_it` (`s3_multipart_uploads_listing.rs:740`). The round-1 "error, never skip" gap is closed.
- `crates/server/src/multipart.rs` sort (upload ids reversed within a key): caught by the paging and prefix legs (`:844`, `:890`).
- `crates/gateway-s3/src/multipart_listing.rs:138`: `IsTruncated` made count-based (`entries.len() == max`): caught (unit test, plus `page_through`'s "a page holds 1..n" check at `:602`).
- `multipart_listing.rs:250-253`: the equal-key arm forced to `false` (the upload-id-marker ignored): caught by the paging legs. The `true` variant (key-marker repeats its key's uploads, #508 v7) is caught by `:852-863`.
- `multipart_listing.rs:313-318`: `NextKeyMarker` emitted unencoded under `encoding-type=url`: caught at `:641`. Dropping `<Initiated>` is caught at `:691`.
- Round-1 findings: a repeated empty `delimiter` now goes through `single()` (`multipart_listing.rs:173`), with unit and wire tests (`:442-444`, `s3_multipart_uploads_listing.rs:976-984`). `05-building-block-view.md` now limits "a task of its own" to create and abort.
- Scan bound: `count` in `mpuctl` covers `mpu:` records "in any state" (`docs/design/proposals/draft/0016-multipart-commit-protocol.md:348`), Completed tombstones and Aborting included, so the module-doc bound (`crates/server/src/multipart.rs:67-69`) holds. The `mpu:` prefix holds only session records (`mpuctl`/`mpufence` have no colon, `crates/core/src/multipart/keys.rs:346-361`).
- A CR in a key cannot make a resumed page repeat: `xml_escape` emits `&#xD;` (`crates/gateway-s3/src/error.rs:31`), so `NextKeyMarker` reads back exactly.
- Cross-bucket: `b` vs `b2` is filtered on `"{container}/"`, and the same-key case is tested (`:665`, `:694-701`).

## Findings

- NEEDS-HUMAN [impl] — `crates/gateway-s3/src/multipart_listing.rs:307-310`, `:321`, `:322`: no test reads the echoed `<KeyMarker>`, `<UploadIdMarker>` or `<MaxUploads>`, and `<Prefix>` is checked only in the plain case (`s3_multipart_uploads_listing.rs:892`). Three mutants survive both suites. (1) Swapping the two marker echoes. (2) Hard-coding `<MaxUploads>1000`. (3) Emitting the raw prefix under `encoding-type=url`. Mutant (3) breaks a promise the module doc makes (`multipart_listing.rs:31-32`, "the values the answer echoes … are held to the same rule"): `GET /b?uploads&encoding-type=url&prefix=k%01` would send a raw U+0001 inside `<Prefix>`, which is malformed XML, and every test still passes. The unit test at `:541-543` checks the `Echoed` struct, not the document. The first two only died in a plain build through `dead_code`, not through any test. Fix: one wire assertion of `KeyMarker`/`UploadIdMarker`/`MaxUploads`/`Prefix` on a resumed, clamped (`max-uploads=5000`) page, and one with `encoding-type=url&prefix=k%01` that expects `<Prefix>k%01</Prefix>`.
- NEEDS-HUMAN [human] — `crates/server/src/multipart.rs:222` (rendered at `crates/gateway-s3/src/multipart_listing.rs:332`): `initiated` is `created_at_millis()` whatever the session's `clock_source()`. Core treats a session under another clock name as a real case: the reaper "never judges" it (`crates/core/src/multipart/session.rs:199-208`), and `wyrd mpu expire` exists for it (`session.rs:105-111`). The listing still shows its stamp as wall time, so a session stamped by a logical clock would list `<Initiated>1970-01-01T…`. The rubric's *serialization identity* class says timestamps are never fabricated as epoch-1970 or sent unvalidated. Today the only production writer stamps `WALL_CLOCK_SOURCE` (`multipart.rs:130`), so it is low severity. Tagged [human] because the clean fix is not inside this brief: `ListedUpload::initiated` is a plain `u64` in the seam (`crates/gateway-core/src/lib.rs:613`), so leaving the time out for a foreign clock means making it optional, a seam change the brief keeps out of scope ("the trait … no new arm"). Decide whether to file a follow-up, or accept wall-only stamping as the stated invariant (the module doc already states it, `multipart.rs:71-73`).
- Evidence note (not a refutation): for the second round running, C4 diff coverage was **not measured** ("patch.diff does not apply on origin/main", `gate-logs/C4-diff-cov.log`), and C5 mutants are deferred. This is expected, because the patch stacks on unmerged #668 (PR #1187), which the brief's ordering note already settles. So the `pass` in `check-gates.json` rests on the red→green gate plus the 3× clean T4 review, with no coverage number. The hand-made mutants above partly fill that gap. Everything they did not reach is unmeasured, apart from the echo fields named above.

<!-- pdca:leaf-complete -->

### Advisory — code-review

- No findings on either lens: no diff-introduced correctness bugs or actionable reuse, simplification, or efficiency issues identified. Reviewed session filtering and sorting (`crates/server/src/multipart.rs:189`), parameter validation (`crates/gateway-s3/src/multipart_listing.rs:168`), pagination and XML rendering (`crates/gateway-s3/src/multipart_listing.rs:286`), and the integration regressions (`crates/server/tests/s3_multipart_uploads_listing.rs:659`).

Validation used the frozen gate evidence: CI passed; all seven new integration tests passed with the fix and failed by assertion without it. Tests were not rerun. Diff coverage remains unmeasured because its gate could not apply the patch to `origin/main`; this is an evidence limitation, not a code finding.

<!-- pdca:leaf-complete -->

### Advisory — security-review

Assets: multipart session metadata/namespace and gateway availability; boundaries: Internet → L1 gateway, L1 → zonal metadata, and bucket namespace separation (§14.1–§14.2).

- No security findings or weakened defences found in this diff. ListMultipartUploads retains authentication before dispatch (`crates/gateway-s3/src/dispatch.rs:49`), the reaper gate and capped, integrity-checked request body (`crates/gateway-s3/src/multipart.rs:217`, `crates/gateway-s3/src/multipart.rs:319`). This preserves §14.5 External-principal impersonation and the fail-closed posture of §14.5 Write-path DoS / resource exhaustion.
- Namespace filtering requires both the root parent and the exact bucket prefix after validated decoding (`crates/server/src/multipart.rs:208`). Regression tests assert each bucket's exact upload set, reject malformed records, and exclude another parent's sessions (`crates/server/tests/s3_multipart_uploads_listing.rs:659`, `crates/server/tests/s3_multipart_uploads_listing.rs:740`), supporting §14.5 Cross-tenant read / traversal and §14.6–§14.7 within the existing single-owner Alpha bucket model (ADR-0046). No new tenant-isolation guarantee is inferred.
- Query cardinality and page sizes are checked, and unrepresentable XML keys cause refusal rather than omission (`crates/gateway-s3/src/multipart_listing.rs:90`, `crates/gateway-s3/src/multipart_listing.rs:108`, `crates/gateway-s3/src/multipart_listing.rs:260`); regression assertions remain explicit (`crates/gateway-s3/src/multipart_listing.rs:402`, `crates/gateway-s3/src/multipart_listing.rs:431`, `crates/server/tests/s3_multipart_uploads_listing.rs:913`). No unchecked-input weakening was found at the §14.2 Internet / gateway boundary.

Reading review only; no builds or tests run. Frozen C4 evidence reports CI passing and all seven new integration tests green, with seven assertion failures when production changes are reverted. Diff coverage was not measured because the patch did not apply to the gate's origin/main base. No threat-model wording update identified.

<!-- pdca:leaf-complete -->

## 6. NEEDS-HUMAN — items the human must clear before sign-off
- [ ] T5 Judgment — Confirm prerequisite integration and discharge the #625 release condition before readiness/merge — #1187 remains open and #625 remains open despite merged reaper work, so passing listing tests alone do not settle the brief's release obligations; `brief.md:112`, `brief.md:122`, `reviewer-prior-art.json:2`.
- [ ] Validation — fitness-to-purpose — Accept this partial S3 capability and its deployment conditions — the real in-process gateway behavior is exercised, but product acceptance and a same-store deployed reaper remain operator decisions; `brief.md:18`, `docs/design/architecture/06-runtime-view.md:100`, `docs/design/architecture/06-runtime-view.md:102`.
- [ ] `crates/gateway-s3/src/multipart_listing.rs:307-310`, `:321`, `:322`: no test reads the echoed `<KeyMarker>`, `<UploadIdMarker>` or `<MaxUploads>`, and `<Prefix>` is checked only in the plain case (`s3_multipart_uploads_listing.rs:892`). Three mutants survive both suites. (1) Swapping the two marker echoes. (2) Hard-coding `<MaxUploads>1000`. (3) Emitting the raw prefix under `encoding-type=url`. Mutant (3) breaks a promise the module doc makes (`multipart_listing.rs:31-32`, "the values the answer echoes … are held to the same rule"): `GET /b?uploads&encoding-type=url&prefix=k%01` would send a raw U+0001 inside `<Prefix>`, which is malformed XML, and every test still passes. The unit test at `:541-543` checks the `Echoed` struct, not the document. The first two only died in a plain build through `dead_code`, not through any test. Fix: one wire assertion of `KeyMarker`/`UploadIdMarker`/`MaxUploads`/`Prefix` on a resumed, clamped (`max-uploads=5000`) page, and one with `encoding-type=url&prefix=k%01` that expects `<Prefix>k%01</Prefix>`.
- [ ] `crates/server/src/multipart.rs:222` (rendered at `crates/gateway-s3/src/multipart_listing.rs:332`): `initiated` is `created_at_millis()` whatever the session's `clock_source()`. Core treats a session under another clock name as a real case: the reaper "never judges" it (`crates/core/src/multipart/session.rs:199-208`), and `wyrd mpu expire` exists for it (`session.rs:105-111`). The listing still shows its stamp as wall time, so a session stamped by a logical clock would list `<Initiated>1970-01-01T…`. The rubric's *serialization identity* class says timestamps are never fabricated as epoch-1970 or sent unvalidated. Today the only production writer stamps `WALL_CLOCK_SOURCE` (`multipart.rs:130`), so it is low severity. Tagged [human] because the clean fix is not inside this brief: `ListedUpload::initiated` is a plain `u64` in the seam (`crates/gateway-core/src/lib.rs:613`), so leaving the time out for a foreign clock means making it optional, a seam change the brief keeps out of scope ("the trait … no new arm"). Decide whether to file a follow-up, or accept wall-only stamping as the stated invariant (the module doc already states it, `multipart.rs:71-73`).
- [ ] C5 surviving mutants on the bundle diff (cargo mutants --in-diff) NEVER RAN — deferred to the settled round, which did not run on this patch; `pdca run <id>` runs it
- [ ] **The acceptance cases do not distinguish correct filtering from an unfiltered session listing.** `brief.md:50` promises sessions “for the bucket it names,” and `brief.md:61` includes `prefix`, but A–E require neither a second populated bucket nor a non-empty prefix. This matters because session keys are global `mpu:<upload-id>` keys (`crates/core/src/multipart/keys.rs:440`), with the parent stored in the record (`crates/core/src/multipart/session.rs:305`); state filtering alone does not establish bucket isolation. Likewise, the cited ListObjects implementation explicitly filters keys by prefix before paging (`crates/gateway-s3/src/listing.rs:100`). An implementation that checks bucket existence but omits parent and prefix filtering could satisfy the stated fixtures. Revise A/B to require sessions in two buckets, matching and nonmatching prefixes, and exact returned key/id sets across pages, including an empty prefix match.
- [ ] **The declared conflict contradicts the ordering instruction.** `brief.md:101` leaves `Conflicts with` empty, while `brief.md:105` explicitly says #1194 “conflicts with this one” and must build afterward because it edits the same listing area and suite rows. Populate the conflict field with #1194 and make the required successor ordering explicit in the dependency declarations for that child; do not rely solely on this paragraph. The supplied `dependency-state.json:2` validates only #668 as existing and COMPLETE, so it supplies no evidence that the #1194 relationship is recorded. The repo/branch and #668 themselves resolve: origin is `getwyrd/wyrd`, `origin/main` is the reviewed commit, and `f69e011` is its direct child, consistent with the brief's prerequisite warning.
- [ ] T5 Judgment — Confirm prerequisite integration and release ordering before ready/merge—#1187 remains unmerged and #625 remains open, so the brief’s release obligation is not discharged; `review-pr-state.jsonl:2`, `review-dependencies.jsonl:1`, `brief.md:122`.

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
- Iteration delta (if iterating): Auto-iterate (round 2): rebuilding for the implementation-level findings — `crates/gateway-s3/src/multipart_listing.rs:307-310`, `:321`, `:322`: no test reads the echoed `<KeyMarker>`, `<UploadIdMarker>` or `<MaxUploads>`, and `<Prefix>` is checked only in the plain case (`s3_multipart_uploads_listing.rs:892`). Three mutants survive both suites. (1) Swapping the two marker echoes. (2) Hard-coding `<MaxUploads>1000`. (3) Emitting the raw prefix under `encoding-type=url`. Mutant (3) breaks a promise the module doc makes (`multipart_listing.rs:31-32`, "the values the answer echoes … are held to the same rule"): `GET /b?uploads&encoding-type=url&prefix=k%01` would send a raw U+0001 inside `<Prefix>`, which is malformed XML, and every test still passes. The unit test at `:541-543` checks the `Echoed` struct, not the document. The first two only died in a plain build through `dead_code`, not through any test. Fix: one wire assertion of `KeyMarker`/`UploadIdMarker`/`MaxUploads`/`Prefix` on a resumed, clamped (`max-uploads=5000`) page, and one with `encoding-type=url&prefix=k%01` that expects `<Prefix>k%01</Prefix>`.. Deferred, not addressed here: 4 finding(s) that need human judgment, held in deferred-findings.json for the human at handover — not build work
- By / date: auto-iterate / 2026-12-10

## 10. Act candidates (hints for the next Act review)
- Plan advisory: 2 finding(s); brief revised: yes (plan-advisory-*.md)
- (empty is the common case)
