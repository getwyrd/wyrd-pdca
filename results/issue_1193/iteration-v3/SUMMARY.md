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
- C4 per-fix red->green: this patch's test red pre-fix, green post-fix: pass — run-verify.sh: PASS — red without the fix, green with it (8 test(s) ran red).
- C4 diff coverage: changed lines executed by the patch's tests: fail — diff coverage not measured — patch.diff does not apply on origin/main
- C5 surviving mutants on the bundle diff (cargo mutants --in-diff): pending — deferred to the settled round (rounds = "settled")

## 4. Conformance (Check — stack)
- T1 Structure: none — (no gate configured)
- T2 Shape: none — (no gate configured)
- T3 Runtime: none — (no gate configured)
- T4 batched multi-pass rubric review (3x codex, union, triaged): pass — review-branch: 0 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_1193/review-
- T4 contribution artifacts complete (user-impact opener + tracker id in both): deferred — pr-description.md not drafted yet — the substantive T4 audit of the contribution artifacts runs at publish
- T4 tikv feature compiles (crate + server selection arms): pass —     Finished `dev` profile [unoptimized + debuginfo] target(s) in 14.03s
- T5 Judgment: none — reviewer + human sign-off
- T5 judgment: → see §5.

## 5. Advisory review (artifact-only, decorrelated)
Reviewer ran without build-notes.md. Summary:

Review #1193: serve S3 ListMultipartUploads with bucket/state filtering, resumable pagination, safe XML, and the reaper deployment gate.

| Item | Verdict | Basis |
|------|---------|-------|
| C1 Spec | PASS | The requested behavior is falsifiable and bounded to this verb: exact bucket/state membership, prefix-before-pagination, representable resume markers, explicit refusals, and deployment gating; `brief.md:18`, `crates/core/src/multipart/answers.rs:595`. |
| C2 Reproduction (red pre-fix) | PASS | Independently stashing production changes while retaining the new test produced eight assertion failures against the base's 501 responses, with a successful build; `reviewer-red.log:262`, `reviewer-red.log:340`. |
| C3 Change | PASS | The patch stays within the listing, its routing/expectation migrations, and living documentation; sibling multipart verbs retain their placeholders and the existing narrow seam remains intact; `crates/server/src/lib.rs:908`, `crates/server/src/lib.rs:916`, `docs/design/architecture/06-runtime-view.md:100`. |
| C4 Verification (red→green) | PASS | Restoring the patch independently changes all eight tests to green; full frozen CI passes, while the local full-CI rerun has the missing-gitlink host caveat detailed below, not a patch failure; `reviewer-green.log:16`, `gate-logs/C4-ci.log:5650`, `reviewer-ci.log:4992`. |
| C5 Causal adequacy | NEEDS-HUMAN | Settle the mutation-evidence obligation before claiming surviving-mutant adequacy — the scheduled C5-mutants row is pending and has no execution log; behavioral red→green and source review do not establish its result; `check-gates.json:66`. |
| T1 Structure | PASS | Backend reads and state selection remain at the composition root, while parameter validation and paging remain in the wire layer, consistent with the complete-listing seam; `crates/server/src/multipart.rs:189`, `crates/gateway-core/src/lib.rs:747`, `crates/gateway-s3/src/multipart_listing.rs:286`. |
| T2 Shape | PASS | Strict cardinality checks, shared number/XML helpers, and explicit refusal paths preserve the documented request contract; the earlier duplicate-delimiter and echoed-field gaps now have wire assertions; `crates/gateway-s3/src/multipart_listing.rs:173`, `crates/server/tests/s3_multipart_uploads_listing.rs:962`, `crates/server/tests/s3_multipart_uploads_listing.rs:1118`. |
| T3 Runtime | PASS | The exercised listing preserves exact bucket membership, excludes terminal states, resumes without repetition, rejects corrupt records, and sends no metadata commits; its response clock is explicitly owned; `crates/server/tests/s3_multipart_uploads_listing.rs:697`, `crates/server/tests/s3_multipart_uploads_listing.rs:778`, `crates/server/tests/s3_multipart_uploads_listing.rs:870`, `crates/gateway-s3/src/multipart_listing.rs:281`. |
| T4 Contribution | N/A | Publication artifacts are intentionally drafted after Check; their substantive audit must rerun at publish, so this deferred row is neither verified nor missing human evidence; `gate-logs/T4-contribution.log:10`. |
| T5 Judgment | NEEDS-HUMAN | Resolve the stated release-order prerequisites before readiness/merge — PR #1187 remains unmerged and #625 remains open; the known merged reaper PR covers only its first part, while #633 is closed; `brief.md:112`, `brief.md:122`, `reviewer-dependencies.json:5`, `reviewer-dependencies.json:19`, `reviewer-dependencies.json:38`. |
| Validation — fitness-to-purpose | NEEDS-HUMAN | Approve the partial S3 surface and deployment fitness — the tests exercise real routing/signing with in-memory redb and planted canonical states, but no deployed reaper topology; setting its declaration does not validate that operational dependency; `crates/server/tests/s3_multipart_uploads_listing.rs:7`, `crates/server/tests/s3_multipart_uploads_listing.rs:243`, `docs/design/architecture/m4-first-deployment-blueprint.md:1155`. |

No new builder-fixable defect was established. The behavioral contract passes an independent red→green run, the previous implementation findings are addressed, and the remaining decisions concern pending mutation evidence and release/deployment readiness. Source citations above are relative to `$PDCA_TARGET`; evidence-file citations are relative to this review directory.

- **Independent execution supports the requested behavior.** The disposable target's single base commit is `950d153be934799fec6481918172c2424b853fd6`, labelled pre-fix base `f3bca219dcfb3ea62eccba925e7c4ef96b1b9a8a`. I used `git stash push -u` excluding `crates/server/tests/s3_multipart_uploads_listing.rs`, ran `cargo test --offline --locked -p wyrd-server --test s3_multipart_uploads_listing` (0 passed, 8 assertion failures), restored with `git stash pop`, and reran the identical command (8 passed). The target still matches `patch.diff`: reverse-apply checking and whitespace checking succeed, and no stash remains (`reviewer-target-state.json:1`).
- **The local CI failure is attributable to the disposable checkout.** `cargo xtask ci` ran spelling, documentation lint/render, fmt, clippy, build, changed integration/unit suites, dependency-usage checks, conformance, statics/deployment guards, and DST. Its two failed steps stem from the absent `.github/advisory-db` gitlink: one index assertion and the advisory-pin step (`reviewer-ci.log:4310`, `reviewer-ci.log:4992`). The target index independently contains no such entry (`reviewer-target-state.json:14`). The frozen log shows that same assertion passing and the real RustSec pin fetched and audited successfully (`gate-logs/C4-ci.log:4499`, `gate-logs/C4-ci.log:4939`, `gate-logs/C4-ci.log:4965`). I therefore do not claim a locally green full gate or attribute this host fault to the patch. Both TiKV/etcd feature clippy commands also reran successfully (`reviewer-host-tikv.log:201`). The named `typos` and docs-renderer dependencies were exercised, not substituted (`reviewer-ci.log:2`, `reviewer-ci.log:7`).
- **Coverage and mutation evidence have explicit limits.** The frozen diff-coverage wrapper stopped before measuring coverage because the patch did not apply to `origin/main` (`gate-logs/C4-diff-cov.log:10`). This is consistent with the open prerequisite and is not evidence that the supplied, successfully compiled target is defective. No coverage percentage is claimed. C5-mutants is scheduled for the settled round and has neither a log nor its instance-scoped wrapper in this input bundle; no mutation result is claimed or invented. The frozen batched review reports three clean passes (`gate-logs/T4-batch-review.log:10`). The deferred contribution audit remains due at publish, without a new human escalation.

The earlier defects are settled by executable assertions: corrupt values and malformed session keys fail both buckets' listings instead of disappearing (`crates/server/tests/s3_multipart_uploads_listing.rs:794`); repeated empty and encoded-alias delimiters are refused (`:1118`); marker, prefix, and clamped page-size echoes are checked on actual wire responses (`:962`), including a percent-encoded control-character prefix (`:1049`). The building-block description now distinguishes committing calls from the read-only listing (`docs/design/architecture/05-building-block-view.md:137`). The C5 symptom-guard smell-test did not identify a new optional-capability probe or fallback masking a load-time cause. The body-deadline deferral remains with #1191 as the brief requires; it is not re-raised.

Prior art was checked by every affected path against merged `main` history, then against the actual changed-file lists of all 26 closed, unmerged PRs returned by GitHub (`reviewer-prior-art.json:1`). Only [PR #647](https://github.com/getwyrd/wyrd/pull/647) overlaps these paths; its overlapping changes concern segmented object reads and documentation, not ListMultipartUploads (`reviewer-prior-art.json:1298`). The merged classifier [PR #1033](https://github.com/getwyrd/wyrd/pull/1033) and open session-verb prerequisite [PR #1187](https://github.com/getwyrd/wyrd/pull/1187) agree with the brief's prior-art account. No competing listing implementation was found in that check.

Release readiness remains a human decision supported by an actual investigation: [#625](https://github.com/getwyrd/wyrd/issues/625) is open, [#633](https://github.com/getwyrd/wyrd/issues/633) is closed, and [PR #1187](https://github.com/getwyrd/wyrd/pull/1187) is unmerged. [PR #1097](https://github.com/getwyrd/wyrd/pull/1097) is merged but explicitly identifies itself as the first of three #625 parts (`reviewer-dependencies.json:38`). This establishes unresolved release evidence, not absence of all reaper code. The required decision is whether the entire prerequisite has landed and the intended deployment really runs it before declaring `WYRD_S3_MULTIPART_REAPER_DEPLOYED=true`.

<!-- pdca:leaf-complete -->

### Advisory — adversary

# Adversarial review: #1193 ListMultipartUploads

**Bottom line:** I could not break the fix itself. I tried the bucket filter, pagination, prefix, the keys XML cannot carry, duplicate parameters, the absent bucket, the gate order and malformed query bytes, and each one held. Two test gaps let a broken listing pass: I proved both by running mutants (deliberately broken copies of the code), and both are cheap to close.

**Evidence re-run.** I ran `cargo test -p wyrd-server --test s3_multipart_uploads_listing` on a scratch copy of the patched tree: 8/8 pass. The frozen red leg (`gate-logs/C4-verify.log`) shows all 8 failing on the base's `501 NotImplemented`. They fail on an assertion, not a build error. The tests go through `serve_s3`, the real router, SigV4, the reaper gate and the real `Gateway` over in-memory redb. They are not a copy of production logic.

## Findings

- NEEDS-HUMAN [impl] — `crates/server/tests/s3_multipart_uploads_listing.rs:726-731`: the test does not pin the `<Initiated>` value. It only checks that the value `starts_with("20")`. I changed `crates/server/src/multipart.rs:222` to `initiated: u64::MAX,` and re-ran the listing suite (8/8 pass), `multipart_gateway_seam` (7/7 pass) and `s3_multipart_durability_gate` (1/1 pass). The mutant survives because `shown_modified` (`crates/gateway-s3/src/multipart_listing.rs:332`) caps any future time at the response's clock, so every upload shows "now". So a listing that makes up its timestamps passes every test. That is the rubric's *serialization identity* class ("never fabricated"). It also breaks the promise at `crates/server/src/multipart.rs:71` and `docs/design/architecture/06-runtime-view.md:100` ("with its creation time"). Fix: read each session through `served.store.session(id)` + `decode_session_record`, and assert that `<Initiated>` equals the ISO-8601 form of its `created_at_millis`, cut to whole seconds.
- NEEDS-HUMAN [impl] — `crates/server/src/multipart.rs:228-232`: the second sort key (upload id) is never tested. I removed `.then_with(|| a.upload_id.cmp(&b.upload_id))` and all three suites still passed. The reason: redb's `scan` returns `mpu:<id>` keys in upload-id order, and `sort_by` keeps that order for equal keys. But the trait says scan order is unspecified (`crates/traits/src/lib.rs:1353-1354`). On a store that returns another order, one key's uploads would come out in scan order. `wants` (`crates/gateway-s3/src/multipart_listing.rs:250-253`) resumes by comparing upload ids, so a page break inside one key's uploads would then lose or repeat uploads. Production is correct today; only the test misses this. Fix: make the test's `Shared::scan` (`s3_multipart_uploads_listing.rs:85-87`) return its pairs reversed. Then both sort keys matter to the existing paging test. Low priority.
- Context, not a finding: `check-gates.json` C4-diff-cov reports "patch.diff does not apply on origin/main" for the third round running, and C5 mutants is deferred. No gate has measured which changed lines the tests reach. The two mutants above are the only evidence of that kind so far. I don't think C5's `cargo mutants --in-diff` would find either one, because both are a struct field initialiser and a method-chain argument, not a return value or an operator.

## Tried to refute, could not

- **Bucket filter** (`crates/server/src/multipart.rs:212-216`): `strip_prefix("{container}/")` keeps the trailing `/`. Test A's `b` / `b2` pair includes a shared key `open`, so a filter without the slash would list `b2`'s uploads under `b` as `2/open` and fail. Bucket names cannot hold `/`. A deleted-and-recreated bucket inheriting old sessions can't happen: this base has no DeleteBucket (only the probe at `crates/validate/src/s3/verbs.rs:621`).
- **Pagination**: `IsTruncated` comes from looking one kept entry ahead (`multipart_listing.rs:135-143`), not from the page length. A key-marker with no upload-id-marker skips every upload of that key (`:247-254`). `prefix` is part of the filter, so it applies before the page is cut. `NextKeyMarker` is taken from the rendered last entry (`:313`). A page that would name a key XML cannot carry is refused whole (`:292-296`), so no truncated page drops its resume key.
- **Repeated parameters**: `delimiter` now goes through `single()` (`multipart_listing.rs:173`). That covers repeated empty values and the encoded key spelling, in the unit test at `:442-446` and on the wire at `s3_multipart_uploads_listing.rs:1118-1126`.
- **Malformed query bytes** (`prefix=%FF`): `percent_decode_utf8` turns it into U+FFFD, but SigV4's `canonical_query` does the same (`crates/gateway-s3/src/sigv4.rs:257-258`). An honest client's signature over `%FF` therefore fails with `403` before the listing reads the value. Not reachable.
- **Gate order**: parameter refusals answer before the reaper gate (`crates/gateway-s3/src/multipart.rs:200-204` vs `:217`), so `?uploads&delimiter=/` on an undeclared gateway gets `501`, not `503`. Create's key-length check uses the same order, and brief leg E names only the plain request. Not a defect.
- **Echoes**: `KeyMarker`, `UploadIdMarker`, `Prefix` and the clamped `MaxUploads` are now checked on the wire (`s3_multipart_uploads_listing.rs:958-977`), and `<Prefix>k%01</Prefix>` is checked under `encoding-type=url` (`:1049-1062`). This closes the round-2 findings.
- **Writes nothing / one clock**: a commit counter is checked around every listing in legs A and A'. The one new clock read (`epoch_secs_now`, `multipart_listing.rs:297`) is at the wire edge and is documented at `:281-285`. That conforms to ADR-0009.

<!-- pdca:leaf-complete -->

### Advisory — code-review

No actionable findings in this diff on either advisory lens: introduced correctness bugs or reuse, simplification, and efficiency.

Reviewed strict parameter handling, pagination and XML projection (`crates/gateway-s3/src/multipart_listing.rs:168`, `crates/gateway-s3/src/multipart_listing.rs:286`), bucket/state filtering and decode-error propagation (`crates/server/src/multipart.rs:189`), and the integration assertions (`crates/server/tests/s3_multipart_uploads_listing.rs:697`, `crates/server/tests/s3_multipart_uploads_listing.rs:948`). The prior delimiter and echoed-field findings are addressed.

Validation evidence: frozen CI and TiKV checks pass; all eight new integration tests fail by assertion without the fix and pass with it. Tests were not rerun against the read-only target. Diff coverage remains unmeasured because the coverage gate could not apply the patch to `origin/main`.

<!-- pdca:leaf-complete -->

### Advisory — security-review

Assets: metadata/namespace and multipart session identifiers; boundaries: Internet → S3 gateway (L1) → zonal metadata (L4), including bucket isolation (§14.1–§14.2).

- No security findings in this diff. The new listing retains authentication before dispatch (`crates/gateway-s3/src/dispatch.rs:49`), bucket-alias rejection (`crates/gateway-s3/src/dispatch.rs:418`), and the reaper gate and body-integrity check before metadata access (`crates/gateway-s3/src/multipart.rs:217`). Session keys and records are decoded before use, and results are restricted to the root parent and exact bucket prefix (`crates/server/src/multipart.rs:208`). No weakening of §14.5 External-principal impersonation or Cross-tenant read / traversal mitigations was found.
- Relevant abuse-case assertions remain effective on inspection: exact bucket separation and no writes (`crates/server/tests/s3_multipart_uploads_listing.rs:697`), malformed-record refusal (`crates/server/tests/s3_multipart_uploads_listing.rs:778`), duplicate-parameter refusal (`crates/gateway-s3/src/multipart_listing.rs:431`), and XML control-character handling (`crates/server/tests/s3_multipart_uploads_listing.rs:1025`). No missing abuse-case test requiring adjudication was identified (§14.6–§14.7). No dependency, build-script, feature, or CI-action changes widen the supply chain (§14.5 Supply-chain compromise).

Reading review only; no build or tests run. Frozen C4 evidence reports CI passing and all eight new integration tests green, with eight assertion failures before the fix. Diff coverage was not measured because the patch did not apply to the gate's origin/main base.
<!-- pdca:leaf-complete -->

## 6. NEEDS-HUMAN — items the human must clear before sign-off
- [ ] C5 Causal adequacy — Settle the mutation-evidence obligation before claiming surviving-mutant adequacy — the scheduled C5-mutants row is pending and has no execution log; behavioral red→green and source review do not establish its result; `check-gates.json:66`.
- [ ] T5 Judgment — Resolve the stated release-order prerequisites before readiness/merge — PR #1187 remains unmerged and #625 remains open; the known merged reaper PR covers only its first part, while #633 is closed; `brief.md:112`, `brief.md:122`, `reviewer-dependencies.json:5`, `reviewer-dependencies.json:19`, `reviewer-dependencies.json:38`.
- [ ] Validation — fitness-to-purpose — Approve the partial S3 surface and deployment fitness — the tests exercise real routing/signing with in-memory redb and planted canonical states, but no deployed reaper topology; setting its declaration does not validate that operational dependency; `crates/server/tests/s3_multipart_uploads_listing.rs:7`, `crates/server/tests/s3_multipart_uploads_listing.rs:243`, `docs/design/architecture/m4-first-deployment-blueprint.md:1155`.
- [ ] `crates/server/tests/s3_multipart_uploads_listing.rs:726-731`: the test does not pin the `<Initiated>` value. It only checks that the value `starts_with("20")`. I changed `crates/server/src/multipart.rs:222` to `initiated: u64::MAX,` and re-ran the listing suite (8/8 pass), `multipart_gateway_seam` (7/7 pass) and `s3_multipart_durability_gate` (1/1 pass). The mutant survives because `shown_modified` (`crates/gateway-s3/src/multipart_listing.rs:332`) caps any future time at the response's clock, so every upload shows "now". So a listing that makes up its timestamps passes every test. That is the rubric's *serialization identity* class ("never fabricated"). It also breaks the promise at `crates/server/src/multipart.rs:71` and `docs/design/architecture/06-runtime-view.md:100` ("with its creation time"). Fix: read each session through `served.store.session(id)` + `decode_session_record`, and assert that `<Initiated>` equals the ISO-8601 form of its `created_at_millis`, cut to whole seconds.
- [ ] `crates/server/src/multipart.rs:228-232`: the second sort key (upload id) is never tested. I removed `.then_with(|| a.upload_id.cmp(&b.upload_id))` and all three suites still passed. The reason: redb's `scan` returns `mpu:<id>` keys in upload-id order, and `sort_by` keeps that order for equal keys. But the trait says scan order is unspecified (`crates/traits/src/lib.rs:1353-1354`). On a store that returns another order, one key's uploads would come out in scan order. `wants` (`crates/gateway-s3/src/multipart_listing.rs:250-253`) resumes by comparing upload ids, so a page break inside one key's uploads would then lose or repeat uploads. Production is correct today; only the test misses this. Fix: make the test's `Shared::scan` (`s3_multipart_uploads_listing.rs:85-87`) return its pairs reversed. Then both sort keys matter to the existing paging test. Low priority.
- [ ] C5 surviving mutants on the bundle diff (cargo mutants --in-diff) NEVER RAN — deferred to the settled round, which did not run on this patch; `pdca run <id>` runs it
- [ ] **The acceptance cases do not distinguish correct filtering from an unfiltered session listing.** `brief.md:50` promises sessions “for the bucket it names,” and `brief.md:61` includes `prefix`, but A–E require neither a second populated bucket nor a non-empty prefix. This matters because session keys are global `mpu:<upload-id>` keys (`crates/core/src/multipart/keys.rs:440`), with the parent stored in the record (`crates/core/src/multipart/session.rs:305`); state filtering alone does not establish bucket isolation. Likewise, the cited ListObjects implementation explicitly filters keys by prefix before paging (`crates/gateway-s3/src/listing.rs:100`). An implementation that checks bucket existence but omits parent and prefix filtering could satisfy the stated fixtures. Revise A/B to require sessions in two buckets, matching and nonmatching prefixes, and exact returned key/id sets across pages, including an empty prefix match.
- [ ] **The declared conflict contradicts the ordering instruction.** `brief.md:101` leaves `Conflicts with` empty, while `brief.md:105` explicitly says #1194 “conflicts with this one” and must build afterward because it edits the same listing area and suite rows. Populate the conflict field with #1194 and make the required successor ordering explicit in the dependency declarations for that child; do not rely solely on this paragraph. The supplied `dependency-state.json:2` validates only #668 as existing and COMPLETE, so it supplies no evidence that the #1194 relationship is recorded. The repo/branch and #668 themselves resolve: origin is `getwyrd/wyrd`, `origin/main` is the reviewed commit, and `f69e011` is its direct child, consistent with the brief's prerequisite warning.
- [ ] T5 Judgment — Confirm prerequisite integration and release ordering before ready/merge—#1187 remains unmerged and #625 remains open, so the brief’s release obligation is not discharged; `review-pr-state.jsonl:2`, `review-dependencies.jsonl:1`, `brief.md:122`.
- [ ] T5 Judgment — Confirm prerequisite integration and discharge the #625 release condition before readiness/merge — #1187 remains open and #625 remains open despite merged reaper work, so passing listing tests alone do not settle the brief's release obligations; `brief.md:112`, `brief.md:122`, `reviewer-prior-art.json:2`.
- [ ] `crates/server/src/multipart.rs:222` (rendered at `crates/gateway-s3/src/multipart_listing.rs:332`): `initiated` is `created_at_millis()` whatever the session's `clock_source()`. Core treats a session under another clock name as a real case: the reaper "never judges" it (`crates/core/src/multipart/session.rs:199-208`), and `wyrd mpu expire` exists for it (`session.rs:105-111`). The listing still shows its stamp as wall time, so a session stamped by a logical clock would list `<Initiated>1970-01-01T…`. The rubric's *serialization identity* class says timestamps are never fabricated as epoch-1970 or sent unvalidated. Today the only production writer stamps `WALL_CLOCK_SOURCE` (`multipart.rs:130`), so it is low severity. Tagged [human] because the clean fix is not inside this brief: `ListedUpload::initiated` is a plain `u64` in the seam (`crates/gateway-core/src/lib.rs:613`), so leaving the time out for a foreign clock means making it optional, a seam change the brief keeps out of scope ("the trait … no new arm"). Decide whether to file a follow-up, or accept wall-only stamping as the stated invariant (the module doc already states it, `multipart.rs:71-73`).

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
- Iteration delta (if iterating): Auto-iterate (round 3): rebuilding for the implementation-level findings — `crates/server/tests/s3_multipart_uploads_listing.rs:726-731`: the test does not pin the `<Initiated>` value. It only checks that the value `starts_with("20")`. I changed `crates/server/src/multipart.rs:222` to `initiated: u64::MAX,` and re-ran the listing suite (8/8 pass), `multipart_gateway_seam` (7/7 pass) and `s3_multipart_durability_gate` (1/1 pass). The mutant survives because `shown_modified` (`crates/gateway-s3/src/multipart_listing.rs:332`) caps any future time at the response's clock, so every upload shows "now". So a listing that makes up its timestamps passes every test. That is the rubric's *serialization identity* class ("never fabricated"). It also breaks the promise at `crates/server/src/multipart.rs:71` and `docs/design/architecture/06-runtime-view.md:100` ("with its creation time"). Fix: read each session through `served.store.session(id)` + `decode_session_record`, and assert that `<Initiated>` equals the ISO-8601 form of its `created_at_millis`, cut to whole seconds.; `crates/server/src/multipart.rs:228-232`: the second sort key (upload id) is never tested. I removed `.then_with(|| a.upload_id.cmp(&b.upload_id))` and all three suites still passed. The reason: redb's `scan` returns `mpu:<id>` keys in upload-id order, and `sort_by` keeps that order for equal keys. But the trait says scan order is unspecified (`crates/traits/src/lib.rs:1353-1354`). On a store that returns another order, one key's uploads would come out in scan order. `wants` (`crates/gateway-s3/src/multipart_listing.rs:250-253`) resumes by comparing upload ids, so a page break inside one key's uploads would then lose or repeat uploads. Production is correct today; only the test misses this. Fix: make the test's `Shared::scan` (`s3_multipart_uploads_listing.rs:85-87`) return its pairs reversed. Then both sort keys matter to the existing paging test. Low priority.. Deferred, not addressed here: 4 finding(s) that need human judgment, held in deferred-findings.json for the human at handover — not build work
- By / date: auto-iterate / 2026-12-10

## 10. Act candidates (hints for the next Act review)
- Plan advisory: 2 finding(s); brief revised: yes (plan-advisory-*.md)
- (empty is the common case)
