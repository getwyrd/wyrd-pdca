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
- C4 per-fix red->green: this patch's test red pre-fix, green post-fix: pass — run-verify.sh: PASS — red without the fix, green with it (10 test(s) ran red).
- C4 diff coverage: changed lines executed by the patch's tests: fail — diff coverage not measured — patch.diff does not apply on origin/main
- C5 surviving mutants on the bundle diff (cargo mutants --in-diff): fail — 40 mutants tested in 4m: 1 missed, 29 caught, 10 unviable

## 4. Conformance (Check — stack)
- T1 Structure: none — (no gate configured)
- T2 Shape: none — (no gate configured)
- T3 Runtime: none — (no gate configured)
- T4 batched multi-pass rubric review (3x codex, union, triaged): fail — review-branch: 3 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_1193/review-
- T4 contribution artifacts complete (user-impact opener + tracker id in both): deferred — pr-description.md not drafted yet — the substantive T4 audit of the contribution artifacts runs at publish
- T4 tikv feature compiles (crate + server selection arms): pass —     Finished `dev` profile [unoptimized + debuginfo] target(s) in 15.16s
- T5 Judgment: none — reviewer + human sign-off
- T5 judgment: → see §5.

## 5. Advisory review (artifact-only, decorrelated)
Reviewer ran without build-notes.md. Summary:

Review #1193 adds S3 ListMultipartUploads over existing sessions; one reproducible pagination defect remains despite the successful independent red→green run.

| Item | Verdict | Basis |
|------|---------|-------|
| C1 Spec | PASS | Bucket/state isolation, resumable pages, XML encoding and reaper gating have falsifiable acceptance criteria; the upstream ordering conflict is assigned to T5 (`brief.md:18`, `brief.md:58`, `crates/gateway-core/src/lib.rs:682`). |
| C2 Reproduction (red pre-fix) | PASS | Reverting the tracked fix while retaining its new integration test produced ten assertion failures, including the base's 501 responses; compilation succeeded (`reviewer-evidence/red.log:348`). |
| C3 Change | PASS | The change stays within the requested listing surface, migrates affected expectations and updates the living architecture and capability declaration (`crates/server/src/lib.rs:916`, `crates/validate/src/matrix.rs:320`, `docs/design/architecture/06-runtime-view.md:100`). |
| C4 Verification (red→green) | PASS | Independent red→green and all 29 related tests pass; full-CI support comes from the frozen pass because this synthetic target lacks its advisory-db gitlink. Diff coverage is unmeasured (`reviewer-evidence/green.log:57`, `gate-logs/C4-ci.log:5651`, `reviewer-evidence/ci.log:4334`, `gate-logs/C4-diff-cov.log:10`). |
| C5 Causal adequacy | NEEDS-HUMAN [impl] | Make an empty-key upload's continuation advance — following the returned marker pair currently repeats the same truncated page and prevents reaching later uploads (`crates/gateway-s3/src/multipart_listing.rs:193`, `reviewer-evidence/probes.log:8`). |
| T1 Structure | PASS | The existing narrow multipart seam remains intact; metadata selection belongs to the adapter and paging to the protocol layer (`crates/server/src/multipart.rs:202`, `crates/gateway-s3/src/multipart_listing.rs:298`). |
| T2 Shape | PASS | Parameter cardinality, encoded aliases, XML representability and stored timestamp identity have explicit behavior and regression assertions (`crates/gateway-s3/src/multipart_listing.rs:172`, `crates/server/tests/s3_multipart_uploads_listing.rs:1161`, `crates/server/tests/s3_multipart_uploads_listing.rs:1434`). |
| T3 Runtime | PASS | The listing is read-only and uses the store's complete-or-error scan; reversed scan order, unreadable records and foreign clocks are exercised (`crates/server/src/multipart.rs:213`, `crates/traits/src/lib.rs:1352`, `crates/server/tests/s3_multipart_uploads_listing.rs:104`, `crates/server/tests/s3_multipart_uploads_listing.rs:934`). |
| T4 Contribution | FAIL | One in-scope batch finding remains confirmed (the C5 pagination defect); its duplicate is consolidated and the ordering finding belongs to T5. Affected-path prior art is checked; contribution-artifact auditing is separately N/A until publish (`gate-logs/T4-batch-review.log:13`, `reviewer-evidence/prior-art-summary.json:18`). |
| T5 Judgment | NEEDS-HUMAN | Decide whether to retain the existing key/upload-ID contract or re-enter Plan for S3 initiation-time ordering — the two produce different orders for uploads of the same key (`crates/gateway-core/src/lib.rs:682`, `crates/server/src/multipart.rs:253`, `reviewer-evidence/probes.log:17`). |
| Validation — fitness-to-purpose | NEEDS-HUMAN | Confirm client/deployment suitability, release prerequisites and acceptance of frozen audit evidence — #668/#625 remain open; the local CI copy lacks the RustSec gitlink and no deployed reaper topology was exercised (`brief.md:106`, `brief.md:112`, `reviewer-evidence/prior-art-summary.json:2`, `reviewer-evidence/ci.log:4334`). |

Source citations resolve in the supplied `$PDCA_TARGET`; input and evidence paths resolve in this review directory. The disposable target is usable: its synthetic base commit identifies pre-fix base `f3bca219dcfb3ea62eccba925e7c4ef96b1b9a8a`, and reverse-application checking confirms that its restored contents match `patch.diff`. The frozen coverage failure concerns its `origin/main` base, not a compilation or application failure in this target.

**The builder-fixable concern is one pagination bug.** The public gateway accepts `create_multipart_upload("b", "", None)`. With that upload and one on `z`, `GET /b?uploads&max-uploads=1` returns the empty key and `IsTruncated=true`. Resuming with its exact `NextKeyMarker` and `NextUploadIdMarker` returns the same upload and markers. Parsing drops the present-but-empty key marker, then drops its upload-ID marker; the request consequently starts at the beginning again. Preserve the distinction between an absent marker and an empty key, and cover a native empty-key upload followed by another key. This confirms and consolidates the first two frozen T4 findings (`crates/gateway-s3/src/multipart_listing.rs:193`, `crates/gateway-s3/src/multipart_listing.rs:243`, `reviewer-evidence/probes.log:8`). The retained reproducer runs with `python3 reviewer-evidence/run-probes.py` from this directory; its empty-key assertion fails on this patch. Production source was not edited.

**Ordering requires a contract decision.** A second probe returned a same-key upload initiated in 2001 before one initiated in 2000, because its ID sorts earlier (`reviewer-evidence/probes.log:17`). That follows the existing seam's explicit key/ID order. AWS documents initiation-time order within each key, while also describing lexicographic upload-ID marker filtering. Accepting this compatibility difference or changing the contract requires human judgment; the brief excludes changing the trait (`brief.md:99`). The third frozen T4 finding is therefore not an instruction to silently change the approved contract. [AWS ListMultipartUploads specification](https://docs.aws.amazon.com/AmazonS3/latest/API/API_ListMultipartUploads.html).

**Release fitness remains a sign-off decision.** Live repository reads found [PR #1187 (#668)](https://github.com/getwyrd/wyrd/pull/1187) open/unmerged, [#625](https://github.com/getwyrd/wyrd/issues/625) open, and [#633](https://github.com/getwyrd/wyrd/issues/633) closed/completed. The local base supplies the session functionality needed for the red→green test, but that does not establish that the brief's merge-order obligation or a deployment's reaper requirement has been satisfied. The named tool dependencies, `typos` and the documentation renderer, both ran successfully (`reviewer-evidence/ci.log:4`, `reviewer-evidence/ci.log:9`).

Gate adjudication and independent evidence:

- **C4-verify: PASS.** Stashed tracked changes, kept the added test, observed 0/10 passing by assertions, restored the changes and observed 10/10 passing; the three related suites added 19 passing tests (`reviewer-evidence/red.log:360`, `reviewer-evidence/restore.log:35`, `reviewer-evidence/green.log:57`). The new production module was inert on the red leg because the base did not declare it.
- **C4-ci: frozen PASS; independent rerun has a target-state failure.** The synthetic base and index both omit `.github/advisory-db`, so the unchanged pin test fails and the dependency wall cannot run (`reviewer-evidence/target-state.log:1`, `reviewer-evidence/ci.log:4334`, `reviewer-evidence/ci.log:4353`). This is a harness-copy caveat, not a patch defect. The frozen log shows the exact RustSec pin fetched and all dependency checks passing (`gate-logs/C4-ci.log:4941`, `gate-logs/C4-ci.log:4965`, `gate-logs/C4-ci.log:4984`, `gate-logs/C4-ci.log:4987`). The completed rerun exited 1 with exactly those two failures; conformance, statics, deployment checks and the DST test run completed successfully (`reviewer-evidence/ci.log:5016`). Sign-off must accept the frozen dependency-audit evidence or rerun in a complete checkout; the local run must not be described as fully green.
- **host-tikv: PASS.** Independently repeated both clippy commands with the TiKV/etcd features; both exited zero (`reviewer-evidence/tikv.log:3`). This establishes feature compilation, not a live distributed-service exercise.
- **C4-diff-cov: no measurement.** The frozen log records an incompatible `origin/main` base, so it supplies no coverage percentage and no patch defect (`gate-logs/C4-diff-cov.log:10`).
- **C5-mutants: the reported survivor is caught by existing integration tests.** The frozen run reported 29 caught, ten unviable and one missed mutation (`gate-logs/C5-mutants.log:14`). A focused local scanner first classified that mutation as unviable under denied unused-code warnings. Repeating the exact response replacement in its scratch copy with only unused-code warnings allowed produced two wire-test assertion failures: default 200 instead of 400/501 (`reviewer-evidence/mutant-wire.log:3`, `reviewer-evidence/mutant-wire.log:26`, `reviewer-evidence/mutant-wire.log:44`). This is not an additional implementation/test defect.
- **T4-batch-review: one implementation finding plus one contract decision.** The three log entries reduce to the duplicated empty-key defect and the ordering concern adjudicated above (`gate-logs/T4-batch-review.log:13`).
- **T4-contribution: N/A.** The artifacts are absent by design at Check; their substantive audit must rerun at publish (`gate-logs/T4-contribution.log:10`).
- **Prior art: PASS.** Queried merged history by all 21 affected paths and checked changed filenames for all 26 returned closed/unmerged PRs. Only #647 overlaps, in the server and runtime documentation; it concerns segmented chunk maps, not an earlier upload-listing implementation (`reviewer-evidence/merged-path-audit.json:1`, `reviewer-evidence/closed-pr-path-audit.json:1`, `reviewer-evidence/prior-art-summary.json:18`).

The carry-forward delimiter, corruption, XML echo, scan-order and timestamp cases are present and pass. The foreign-clock rejection validates stored data before interpreting it as an epoch timestamp; it is not a capability probe concealing an eager/load-time side effect (`crates/server/src/multipart.rs:236`).

<!-- pdca:leaf-complete -->

### Advisory — adversary

# Adversarial review — #1193 ListMultipartUploads (iteration 6)

- NEEDS-HUMAN [impl] — `crates/gateway-s3/src/multipart_listing.rs:193-196` with `crates/server/src/multipart.rs:228`: an upload on the **empty key** makes paging repeat the same page forever. **Reproduced** in a scratch copy of the patched tree, with a probe added to the new suite's harness. I opened `a` over the wire and `""` through the public seam (`served.gateway.create_multipart_upload("b", "", None)` answered `Created`: `crates/server/src/multipart.rs:132` builds the target `"b/"` and nothing checks the key). Then I followed the markers at `max-uploads=1`. Page 0 named key `""` with `<NextKeyMarker></NextKeyMarker><NextUploadIdMarker>1515765d…</NextUploadIdMarker>` and `IsTruncated=true`. The resume `key-marker=&upload-id-marker=1515765d…` drops the empty key-marker at `:193`, and with it the id marker at `:196`, so pages 1–5 were identical to page 0 and upload `a` was never reached. This breaks the brief's invariant ("every page … lets it resume without loss or repetition"). How it can happen: the S3 front door cannot create such a session (the same probe's `POST /b/?uploads` answered `400 InvalidArgument`). It takes a direct seam caller, whose "arguments arrive unvalidated" (`crates/gateway-core/src/lib.rs:736`), or a planted or restored record. This is the same defect as the T4 log's two `:193` findings, counted once. Fix options for the builder: fail the listing loudly on a session whose key is empty (as is already done for a foreign clock), or keep a non-empty `upload-id-marker` even when the key-marker is empty. Either way, add an empty-key paging leg.

- NEEDS-HUMAN [human] — T4's third finding (`crates/gateway-s3/src/multipart_listing.rs:303`: uploads of one key must be ordered by initiation time). I tried to turn it into a failing case and could not. The order is the one the seam contract requires: `crates/gateway-core/src/lib.rs:835`, "sorted by key, then upload id", which this patch does not change, and the brief puts the trait out of scope. S3's own `upload-id-marker` rule resumes after ids "lexicographically greater" than the marker. Wyrd's upload ids are random, so sorting a key's uploads by initiation time while resuming by id comparison would lose or repeat uploads, which is exactly what this brief forbids. Paging is correct under key-then-id order: the paging test passes with the store's scan order reversed. Meeting S3's initiation-time order would need time-ordered upload ids in core, or resume by position. That is a design change across crates, not a builder fix. I recommend recording it as rejected with a reason, or tracking it in an issue, rather than sending it back to Do.

- Evidence check (no finding): I re-ran the green leg in a scratch copy. Results: `s3_multipart_uploads_listing` 10/10, `multipart_gateway_seam` 7/7, `s3_multipart_routing` 11/11, `s3_multipart_durability_gate` 1/1, and `wyrd-gateway-s3 --lib multipart_listing` 7/7. The tests drive the real `serve_s3` router, SigV4 check, reaper gate and `Gateway`. The only stand-in is `Shared` (`crates/server/tests/s3_multipart_uploads_listing.rs:92-123`), which forwards every call to redb and reverses scan order. The trait allows that order, and it makes the sort matter. The red leg (`gate-logs/C4-verify.log`) shows all 10 tests failing at their first status check against the base's `501`. So the red leg proves only that the verb was unserved, not each leg's property. Per-leg strength rests on earlier rounds' hand-applied mutants (deliberate small code changes), because `C4-diff-cov` has not measured this bundle in any of the six rounds ("patch.diff does not apply on origin/main") and `C5-mutants` is deferred.

- Attempted and could not refute:
  - Bucket isolation, `b` against `b2` on the same key: `strip_prefix("b/")` at `crates/server/src/multipart.rs:228` cannot match `b2/…`.
  - A key-marker alone resumes after every upload of its key (`crates/gateway-s3/src/multipart_listing.rs:239-254`).
  - `prefix` filters before the page is cut, and `IsTruncated` comes from a remaining kept entry, not from page length (`:134-142`).
  - A key holding `\r`: it is sent as `&#xD;`, so a client's XML parser cannot turn it into a different resume key.
  - Keys, markers and prefixes that XML 1.0 cannot carry are refused or percent-encoded (`:198-224`, `:259-270`).
  - A repeated or encoded `delimiter` is refused (`:172`).
  - Torn records and non-root parents are covered (`crates/server/tests/s3_multipart_uploads_listing.rs:934-1012`).
  - Scan order: results are sorted at `crates/server/src/multipart.rs:253`.
  - The reaper gate runs, then the body check, both before the seam (`crates/gateway-s3/src/multipart.rs:217`, `:221`).
  - The listing writes nothing: the commit counter does not move.

  The lossy UTF-8 decoding of a parameter such as `prefix=%FF` comes from the shared `percent_decode_utf8` (`crates/gateway-s3/src/routing.rs:343-361`). ListObjects uses it the same way, so it predates this diff and is not raised here.

<!-- pdca:leaf-complete -->

### Advisory — code-review

- NEEDS-HUMAN [impl] — `crates/gateway-s3/src/multipart_listing.rs:193`: Preserve an explicitly empty `key-marker` when resuming an empty-key upload. The native gateway accepts `create_multipart_upload("b", "", None)` and stores target `b/` (`crates/server/src/multipart.rs:132`); the new listing includes it with key `""` (`crates/server/src/multipart.rs:228`). With another upload and `max-uploads=1`, the first page emits an empty `NextKeyMarker` plus its upload ID. Parsing the resumed request discards that key marker and consequently its upload-ID marker at line 196, so the first page repeats indefinitely. Distinguish an absent marker from an explicit empty one and cover pagination over an empty-key session. The two empty-key findings in the frozen T4 log are this single defect.

- NEEDS-HUMAN [human] — `crates/gateway-s3/src/multipart_listing.rs:303`: Resolve the ordering-contract conflict raised by the frozen T4 review. This new S3 response preserves `(key, upload_id)` order, so random upload IDs can place a newer upload before an older upload of the same key. That follows both the brief and the existing seam contract (`crates/gateway-core/src/lib.rs:835`), while T4 expects initiation-time order. Decide whether to document the compatibility deviation or authorize a coordinated ordering/pagination change. Changing the sort alone would invalidate the upload-ID comparison used to resume (`crates/gateway-s3/src/multipart_listing.rs:252`).

No additional reuse, simplification, or efficiency findings. Validation used the frozen gate evidence: CI passed and all 10 listing tests passed; diff coverage was not measured. Tests were not rerun and the target was not modified.

<!-- pdca:leaf-complete -->

### Advisory — security-review

Assets: metadata/namespace (upload keys, identifiers, states and creation times); boundaries: Internet → S3 gateway (L1) → zonal metadata, including bucket namespace separation (§14.1–§14.2).

- No security findings or adverse security effect identified in this diff. The new listing retains SigV4 verification, rejection of bucket aliases containing `/`, the reaper gate and bounded body verification before accessing metadata (`crates/gateway-s3/src/dispatch.rs:51`, `crates/gateway-s3/src/dispatch.rs:418`, `crates/gateway-s3/src/multipart.rs:217`). This preserves the relevant gateway protections in §14.4 and §14.5 External-principal impersonation.
- The listing validates stored records before using them, filters by root parent and exact bucket prefix, and refuses foreign-clock timestamps (`crates/server/src/multipart.rs:221`, `crates/server/src/multipart.rs:225`, `crates/server/src/multipart.rs:236`). Its read-only scan retains existing admission bounds and backend deadlines; the shipped session limit is 46 (`crates/core/src/multipart/knobs.rs:320`, `crates/traits/src/lib.rs:1333`). No commit, GC, fencing, TLS or supply-chain defence changes were found (§14.5 Cross-tenant read / traversal, Clock skew, resource exhaustion).
- Relevant abuse cases remain asserted: bucket separation, malformed-record refusal, foreign-clock refusal, XML-safe projection and the undeclared-reaper refusal (`crates/server/tests/s3_multipart_uploads_listing.rs:848`, `crates/server/tests/s3_multipart_uploads_listing.rs:934`, `crates/server/tests/s3_multipart_uploads_listing.rs:1028`, `crates/server/tests/s3_multipart_uploads_listing.rs:1434`, `crates/server/tests/s3_multipart_uploads_listing.rs:1553`; §14.6–§14.7). No additional security-specific test gap or threat-model update was identified.

Reading review only; no builds or tests run. Frozen C4 evidence reports ten listing tests passing and CI passing. Diff coverage was not measured because the patch did not apply to origin/main. This advisory does not override the separate T4 findings or gate results.

<!-- pdca:leaf-complete -->

## 6. NEEDS-HUMAN — items the human must clear before sign-off
- [x] C5 Causal adequacy — Make an empty-key upload's continuation advance — following the returned marker pair currently repeats the same truncated page and prevents reaching later uploads (`crates/gateway-s3/src/multipart_listing.rs:193`, `reviewer-evidence/probes.log:8`).
- [x] T5 Judgment — Decide whether to retain the existing key/upload-ID contract or re-enter Plan for S3 initiation-time ordering — the two produce different orders for uploads of the same key (`crates/gateway-core/src/lib.rs:682`, `crates/server/src/multipart.rs:253`, `reviewer-evidence/probes.log:17`).
- [x] Validation — fitness-to-purpose — Confirm client/deployment suitability, release prerequisites and acceptance of frozen audit evidence — #668/#625 remain open; the local CI copy lacks the RustSec gitlink and no deployed reaper topology was exercised (`brief.md:106`, `brief.md:112`, `reviewer-evidence/prior-art-summary.json:2`, `reviewer-evidence/ci.log:4334`).
- [x] `crates/gateway-s3/src/multipart_listing.rs:193-196` with `crates/server/src/multipart.rs:228`: an upload on the **empty key** makes paging repeat the same page forever. **Reproduced** in a scratch copy of the patched tree, with a probe added to the new suite's harness. I opened `a` over the wire and `""` through the public seam (`served.gateway.create_multipart_upload("b", "", None)` answered `Created`: `crates/server/src/multipart.rs:132` builds the target `"b/"` and nothing checks the key). Then I followed the markers at `max-uploads=1`. Page 0 named key `""` with `<NextKeyMarker></NextKeyMarker><NextUploadIdMarker>1515765d…</NextUploadIdMarker>` and `IsTruncated=true`. The resume `key-marker=&upload-id-marker=1515765d…` drops the empty key-marker at `:193`, and with it the id marker at `:196`, so pages 1–5 were identical to page 0 and upload `a` was never reached. This breaks the brief's invariant ("every page … lets it resume without loss or repetition"). How it can happen: the S3 front door cannot create such a session (the same probe's `POST /b/?uploads` answered `400 InvalidArgument`). It takes a direct seam caller, whose "arguments arrive unvalidated" (`crates/gateway-core/src/lib.rs:736`), or a planted or restored record. This is the same defect as the T4 log's two `:193` findings, counted once. Fix options for the builder: fail the listing loudly on a session whose key is empty (as is already done for a foreign clock), or keep a non-empty `upload-id-marker` even when the key-marker is empty. Either way, add an empty-key paging leg.
- [x] T4's third finding (`crates/gateway-s3/src/multipart_listing.rs:303`: uploads of one key must be ordered by initiation time). I tried to turn it into a failing case and could not. The order is the one the seam contract requires: `crates/gateway-core/src/lib.rs:835`, "sorted by key, then upload id", which this patch does not change, and the brief puts the trait out of scope. S3's own `upload-id-marker` rule resumes after ids "lexicographically greater" than the marker. Wyrd's upload ids are random, so sorting a key's uploads by initiation time while resuming by id comparison would lose or repeat uploads, which is exactly what this brief forbids. Paging is correct under key-then-id order: the paging test passes with the store's scan order reversed. Meeting S3's initiation-time order would need time-ordered upload ids in core, or resume by position. That is a design change across crates, not a builder fix. I recommend recording it as rejected with a reason, or tracking it in an issue, rather than sending it back to Do.
- [x] `crates/gateway-s3/src/multipart_listing.rs:193`: Preserve an explicitly empty `key-marker` when resuming an empty-key upload. The native gateway accepts `create_multipart_upload("b", "", None)` and stores target `b/` (`crates/server/src/multipart.rs:132`); the new listing includes it with key `""` (`crates/server/src/multipart.rs:228`). With another upload and `max-uploads=1`, the first page emits an empty `NextKeyMarker` plus its upload ID. Parsing the resumed request discards that key marker and consequently its upload-ID marker at line 196, so the first page repeats indefinitely. Distinguish an absent marker from an explicit empty one and cover pagination over an empty-key session. The two empty-key findings in the frozen T4 log are this single defect.
- [x] `crates/gateway-s3/src/multipart_listing.rs:303`: Resolve the ordering-contract conflict raised by the frozen T4 review. This new S3 response preserves `(key, upload_id)` order, so random upload IDs can place a newer upload before an older upload of the same key. That follows both the brief and the existing seam contract (`crates/gateway-core/src/lib.rs:835`), while T4 expects initiation-time order. Decide whether to document the compatibility deviation or authorize a coordinated ordering/pagination change. Changing the sort alone would invalidate the upload-ID comparison used to resume (`crates/gateway-s3/src/multipart_listing.rs:252`).
- [x] settled round INTERRUPTED before its re-review and SUMMARY finished — `pdca run <id>` completes it
- [x] T4 batched multi-pass rubric review (3x codex, union, triaged) FAILED (gating) — review-branch: 3 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_1193/review-
- [x] **The acceptance cases do not distinguish correct filtering from an unfiltered session listing.** `brief.md:50` promises sessions “for the bucket it names,” and `brief.md:61` includes `prefix`, but A–E require neither a second populated bucket nor a non-empty prefix. This matters because session keys are global `mpu:<upload-id>` keys (`crates/core/src/multipart/keys.rs:440`), with the parent stored in the record (`crates/core/src/multipart/session.rs:305`); state filtering alone does not establish bucket isolation. Likewise, the cited ListObjects implementation explicitly filters keys by prefix before paging (`crates/gateway-s3/src/listing.rs:100`). An implementation that checks bucket existence but omits parent and prefix filtering could satisfy the stated fixtures. Revise A/B to require sessions in two buckets, matching and nonmatching prefixes, and exact returned key/id sets across pages, including an empty prefix match.
- [x] **The declared conflict contradicts the ordering instruction.** `brief.md:101` leaves `Conflicts with` empty, while `brief.md:105` explicitly says #1194 “conflicts with this one” and must build afterward because it edits the same listing area and suite rows. Populate the conflict field with #1194 and make the required successor ordering explicit in the dependency declarations for that child; do not rely solely on this paragraph. The supplied `dependency-state.json:2` validates only #668 as existing and COMPLETE, so it supplies no evidence that the #1194 relationship is recorded. The repo/branch and #668 themselves resolve: origin is `getwyrd/wyrd`, `origin/main` is the reviewed commit, and `f69e011` is its direct child, consistent with the brief's prerequisite warning.
- [x] T5 Judgment — Confirm prerequisite integration and release ordering before ready/merge—#1187 remains unmerged and #625 remains open, so the brief’s release obligation is not discharged; `review-pr-state.jsonl:2`, `review-dependencies.jsonl:1`, `brief.md:122`.
- [x] T5 Judgment — Confirm prerequisite integration and discharge the #625 release condition before readiness/merge — #1187 remains open and #625 remains open despite merged reaper work, so passing listing tests alone do not settle the brief's release obligations; `brief.md:112`, `brief.md:122`, `reviewer-prior-art.json:2`.
- [x] `crates/server/src/multipart.rs:222` (rendered at `crates/gateway-s3/src/multipart_listing.rs:332`): `initiated` is `created_at_millis()` whatever the session's `clock_source()`. Core treats a session under another clock name as a real case: the reaper "never judges" it (`crates/core/src/multipart/session.rs:199-208`), and `wyrd mpu expire` exists for it (`session.rs:105-111`). The listing still shows its stamp as wall time, so a session stamped by a logical clock would list `<Initiated>1970-01-01T…`. The rubric's *serialization identity* class says timestamps are never fabricated as epoch-1970 or sent unvalidated. Today the only production writer stamps `WALL_CLOCK_SOURCE` (`multipart.rs:130`), so it is low severity. Tagged [human] because the clean fix is not inside this brief: `ListedUpload::initiated` is a plain `u64` in the seam (`crates/gateway-core/src/lib.rs:613`), so leaving the time out for a foreign clock means making it optional, a seam change the brief keeps out of scope ("the trait … no new arm"). Decide whether to file a follow-up, or accept wall-only stamping as the stated invariant (the module doc already states it, `multipart.rs:71-73`).
- [x] C5 Causal adequacy — Settle the mutation-evidence obligation before claiming surviving-mutant adequacy — the scheduled C5-mutants row is pending and has no execution log; behavioral red→green and source review do not establish its result; `check-gates.json:66`.
- [x] T5 Judgment — Resolve the stated release-order prerequisites before readiness/merge — PR #1187 remains unmerged and #625 remains open; the known merged reaper PR covers only its first part, while #633 is closed; `brief.md:112`, `brief.md:122`, `reviewer-dependencies.json:5`, `reviewer-dependencies.json:19`, `reviewer-dependencies.json:38`.
- [x] T5 Judgment — Decide whether to retain the specified key/upload-ID order or re-enter Plan for S3 initiation-time ordering — the seam explicitly requires ID order and pagination compares IDs, so changing only the sort can lose uploads (`crates/gateway-core/src/lib.rs:835`, `crates/server/src/multipart.rs:231`, `crates/gateway-s3/src/multipart_listing.rs:250`).
- [x] `crates/server/src/multipart.rs:222` (`initiated: session.created_at_millis()`) shows a session stamped under a non-wall clock as a 1970 date. **Reproduced:** in a scratch copy I took a Create'd session, set `"clock_source":"dst-logical"` and `"created_at_millis":5` (still canonical, `decode_session_record` accepts it), and listed `b`. The answer was `200 … <Upload><Key>foreign</Key>…<Initiated>1970-01-01T00:00:00.000Z</Initiated>`. The rubric's *serialization identity* class forbids exactly this ("never fabricated (epoch-1970)"). The codebase expects foreign-clock records to exist: the reaper never judges them (`crates/core/src/multipart/session.rs:203-208`), and `crates/core/src/multipart/expire.rs:37-40` names restores and hand edits as their source. So the server refuses to age these sessions, but the listing hands S3 clients a made-up age. A client-side "abort uploads older than N days" sweep would then abort a live upload. Three places claim more than the code does: the module doc's "the only production writer" (`crates/server/src/multipart.rs:70-73`), `crates/gateway-s3/src/multipart_listing.rs:281-285`, and `docs/design/architecture/06-runtime-view.md:100` ("with its creation time"). The test helper `crates/server/tests/s3_multipart_uploads_listing.rs:353-355` checks `<Initiated>` against `created_at_millis` without looking at `clock_source`, so it locks the current behaviour in. The clean fix is to make `ListedUpload::initiated` an `Option<u64>` (`crates/gateway-core/src/lib.rs:613`) and leave `<Initiated>` out for non-`WALL_CLOCK_SOURCE` sessions, the same way ListObjects leaves out an unknown `LastModified`. That changes a seam type, and the brief puts the seam out of scope. That is why this is tagged `[human]`: either allow the seam change in this PR or defer it with a tracking issue.
- [x] `crates/server/src/multipart.rs:228-232` sorts one key's uploads by upload id. T4 blocks on this twice; both entries are the same finding. It cites S3's "ascending initiation time" order. But this sort is exactly the seam contract that existed before this PR (`crates/gateway-core/src/lib.rs:682`, `:835`), and the brief told the builder to follow it. S3's own resume rule only works over upload-id order: `upload-id-marker` resumes after uploads with a "lexicographically greater" id. Sorting by initiation time and resuming by id would lose or repeat uploads whenever a page breaks inside one key. The two S3 rules agree only if upload ids are minted in time order, which would be a core change. The builder cannot clear this gate row by iterating inside scope, so sending it back as `[impl]` would waste a round. The human should either reject the finding with the reason above, or open an issue for time-ordered upload ids. Possible client impact if left as is: a client that treats the last listed upload of a key as the newest gets an arbitrary one.
- [x] T5 Judgment — Decide whether to retain the seam's upload-ID order as an explicit S3 deviation or authorize a contract/pagination change: AWS specifies initiation-time order for equal keys, while this slice must preserve the existing seam (`crates/gateway-core/src/lib.rs:835`, `crates/server/src/multipart.rs:251`, `brief.md:99`).
- [x] `crates/gateway-s3/src/multipart_listing.rs:335` (also `docs/design/architecture/06-runtime-view.md:100`, `crates/server/src/multipart.rs:91-92`): **T4 blocking finding #2 is confirmed, with a reproduction.** The runtime doc says "The creation time is the wall-clock time the upload's record was stamped with", and the module doc says the listing "hands a session's stamp on as a wall-clock time". The wire layer does something else: it caps `<Initiated>` at its own clock reading (`shown_modified`). **Concrete case:** I added a probe to a scratch copy of the patched tree. It plants a canonical `WALL_CLOCK_SOURCE` session stamped one day ahead of the gateway's clock, which is what happens when a peer gateway's clock runs ahead. The listing answered `<Initiated>2026-12-11T16:01:39.000Z`, but the stored stamp is `2026-12-12T16:01:39`. The test file's own check, `expect_initiated_as_created` (`crates/server/tests/s3_multipart_uploads_listing.rs:382-398`, "never a time the listing made up"), fails on that answer. The cap follows the ListObjects precedent (#768). The rubric says timestamps are "never fabricated". A human has to choose one: keep the cap and say so in both docs, or show the stamp as stored. As shipped, the docs and the test's own check claim something the code does not do.
- [x] `crates/server/src/multipart.rs:234-240`: one session on a foreign clock fails the **whole bucket's** listing (`500`) on every page and every prefix. The test confirms this at `s3_multipart_uploads_listing.rs:1040-1061`, including `prefix=wall`, which would not name the upload. Clients cannot see any other upload in that bucket until an operator runs `wyrd mpu abort`, and listing is how clients find abandoned uploads to abort. The same response code already has a narrower answer: when no date can be rendered it leaves `<Initiated>` out (`multipart_listing.rs:335`, `.and_then(iso8601)`). The rubric's serialization-identity rule names that answer: "Absent timestamps … are omitted from responses, never fabricated". Round 4's reviewer asked for an explicit error, so the builder did what it was asked. Leaving the field out would neither invent a date nor drop the upload. So the code now has three rules for a creation stamp it cannot show truthfully: fail the bucket (foreign clock), replace it with now (stamp ahead of this gateway), leave it out (no renderable date). Pick one on purpose.
- [x] `crates/gateway-s3/src/multipart_listing.rs:294` / `:250-253`, `crates/server/src/multipart.rs:251-255`: **T4 blocking finding #1 is real, but the fix sits outside this child.** S3 orders a key's uploads by initiation time. This listing orders them by random upload id, so for two Creates on key `k`, the newer upload lists first whenever its minted id sorts lower, about half the time. The order is fixed by the existing seam contract (`crates/gateway-core/src/lib.rs:835`, "sorted by key, then upload id"), and the brief puts the trait out of scope. The resume rule (`upload id > upload-id-marker`, the rule the AWS docs give) only avoids loss and repetition over upload-id order. Sorting by time without changing the marker would lose or repeat uploads. The real fixes are time-ordered upload ids (#668's minting) or a seam change. That calls for a recorded rejection or a tracking issue, not another build round. T4 is gating, so this blocks until a human records it.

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
- Iteration delta (if iterating): Fix the one confirmed bug: an upload on the empty key makes ListMultipartUploads repeat the same page forever (multipart_listing.rs ~:193 drops an empty key-marker and with it the upload-id-marker). Either keep a non-empty upload-id-marker when key-marker is present but empty, or refuse an empty-key session loudly as the foreign-clock case does; add a paging leg with an empty-key upload followed by another key. Settled by the human, do not rework: (1) same-key uploads stay in key-then-upload-id order per the seam contract (gateway-core lib.rs:835) — an accepted, documented deviation from AWS initiation-time order; state it in docs/design/architecture/06-runtime-view.md; a tracking issue for time-ordered upload ids is filed separately, so the T4 ordering finding is to be recorded as rejected with that reason. (2) Keep the current foreign-clock refusal (whole listing errors until an operator aborts); no seam type change. (3) Keep <Initiated> as stored, uncapped. Keep the patch narrow: no new scope beyond the empty-key fix, its test and the doc line.
- By / date: Eduard Ralph / 2026-12-10

## 10. Act candidates (hints for the next Act review)
- Plan advisory: 2 finding(s); brief revised: yes (plan-advisory-*.md)
- (empty is the common case)
