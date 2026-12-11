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
- T4 batched multi-pass rubric review (3x codex, union, triaged): fail — review-branch: 3 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_1193/review-
- T4 contribution artifacts complete (user-impact opener + tracker id in both): deferred — pr-description.md not drafted yet — the substantive T4 audit of the contribution artifacts runs at publish
- T4 tikv feature compiles (crate + server selection arms): pass —     Finished `dev` profile [unoptimized + debuginfo] target(s) in 13.92s
- T5 Judgment: none — reviewer + human sign-off
- T5 judgment: → see §5.

## 5. Advisory review (artifact-only, decorrelated)
Reviewer ran without build-notes.md. Summary:

Review #1193: serve ListMultipartUploads with bucket/state filtering, resumable pagination and the reaper gate — red→green reproduced; foreign-clock timestamps still need an implementation fix.

| Item | Verdict | Basis |
|------|---------|-------|
| C1 Spec | PASS | The requested listing behavior, error responses and scope are falsifiable; the existing ordering contract is explicit, with its compatibility conflict reserved for T5 (`brief.md:16`, `brief.md:66`, `crates/gateway-core/src/lib.rs:835`). |
| C2 Reproduction (red pre-fix) | PASS | Independently stashing production changes while retaining the supplied test produced eight assertion failures against the pre-fix 501 responses, with successful compilation (`reviewer-evidence/red.log:262`, `reviewer-evidence/red.log:340`). |
| C3 Change | PASS | The change reaches the real composition root and router, migrates this verb's existing expectations and updates living architecture documentation within the declared scope (`crates/server/src/lib.rs:916`, `crates/gateway-s3/src/multipart.rs:265`, `docs/design/architecture/06-runtime-view.md:100`). |
| C4 Verification (red→green) | PASS | Restoring the patch passed all eight listing tests and 255 related tests; formatting, spelling and docs checks passed independently; remote-base diff coverage remains unmeasured, not a compilation defect (`reviewer-evidence/green.log:309`, `reviewer-evidence/checks.txt:5`, `gate-logs/C4-diff-cov.log:10`). |
| C5 Causal adequacy | NEEDS-HUMAN [impl] | Prevent a foreign logical clock from becoming a fabricated UTC initiation date — a canonical session at logical millisecond 1000 returned `1970-01-01T00:00:01.000Z`, misleading clients that judge upload age (`crates/server/src/multipart.rs:222`, `crates/gateway-s3/src/multipart_listing.rs:332`, `reviewer-evidence/observations.log:75`). |
| T1 Structure | PASS | The adapter keeps metadata access behind the existing narrow seam, while query parsing and XML paging remain in the wire crate; no trait or dependency expansion is required (`crates/server/src/multipart.rs:189`, `crates/gateway-s3/src/multipart_listing.rs:286`). |
| T2 Shape | PASS | Duplicate and encoded parameters, canonical page sizes, prefix-before-page filtering and XML refusal are exercised without weakening routing protections (`crates/gateway-s3/src/multipart_listing.rs:90`, `crates/gateway-s3/src/multipart_listing.rs:135`, `reviewer-evidence/gateway.log:134`). |
| T3 Runtime | PASS | In-process runtime tests exercise bucket isolation, all four states, malformed records, absent buckets, pagination and gate responses; listings issue no commits, and the added path uses existing bounded metadata reads (`crates/server/src/multipart.rs:193`, `crates/server/tests/s3_multipart_uploads_listing.rs:775`, `crates/server/tests/s3_multipart_uploads_listing.rs:860`). |
| T4 Contribution | NEEDS-HUMAN | Complete the affected-path check of closed/rejected alternatives — merged-path and closed-PR text searches ran, but the available history and search results cannot establish that no declined implementation is being repeated (`brief.md:140`, `reviewer-evidence/prior-art.txt:5`, `reviewer-evidence/prior-art.txt:10`); contribution-artifact auditing is separately N/A until publish. |
| T5 Judgment | NEEDS-HUMAN | Decide whether to retain the specified key/upload-ID order or re-enter Plan for S3 initiation-time ordering — the seam explicitly requires ID order and pagination compares IDs, so changing only the sort can lose uploads (`crates/gateway-core/src/lib.rs:835`, `crates/server/src/multipart.rs:231`, `crates/gateway-s3/src/multipart_listing.rs:250`). |
| Validation — fitness-to-purpose | NEEDS-HUMAN | Approve client compatibility and discharge release prerequisites — #625 remains open and #668's PR #1187 remains unmerged; tests exercise a declaration of the reaper, not a running reaper, so they do not establish deployment readiness (`brief.md:112`, `brief.md:122`, `reviewer-evidence/prior-art.txt:2`, `crates/server/tests/s3_multipart_uploads_listing.rs:1227`). |

The implementation concern is reproducible with canonical stored data. Source citations above and below resolve in `$PDCA_TARGET`; evidence paths resolve in this review sandbox. The independent probes use the patched target crates through an isolated scratch manifest and leave production source unchanged.

- **C5: foreign-clock timestamps require a fix and regression coverage.** `SessionRecord::created_at_millis` is explicitly logical time, with its epoch identified separately (`crates/core/src/multipart/session.rs:455`). The adapter transfers it into a seam field documented as epoch milliseconds (`crates/gateway-core/src/lib.rs:612`) without reading `clock_source`. The wire renderer then treats it as Unix time. A probe created an upload, planted a decoder-accepted record with `clock_source="reviewer-logical"` and `created_at_millis=1000`, and received HTTP 200 with `<Initiated>1970-01-01T00:00:01.000Z</Initiated>` (`reviewer-evidence/observations.log:75`). The current production Create stamps `wall` (`crates/server/src/multipart.rs:130`); this observation concerns a valid foreign-clock record already in the store, not evidence that Create produces one. Fail explicitly when its time cannot be represented, or provide a sound representation; do not silently skip the upload or fabricate its date. Add a wire regression for that case. No capability-probe or load-time symptom guard was added by this patch.
- **T5: ordering is a contract decision, counted once.** The frozen batch's two ordering findings are duplicates (`gate-logs/T4-batch-review.log:13`). [AWS documents initiation-time ordering for equal keys](https://docs.aws.amazon.com/AmazonS3/latest/API/API_ListMultipartUploads.html), whereas the unchanged local seam requires upload-ID ordering and the brief excludes changing that trait. The independent probe assigned an earlier creation time to the lexicographically larger ID and observed 2004 before 2001 (`reviewer-evidence/observations.log:73`). Existing paging is internally consistent and passes; adopting time order requires coordinated marker semantics and contract changes, not merely replacing the secondary sort key. Record an explicit compatibility disposition.
- **Validation: deployment prerequisites remain outstanding.** Read-only GitHub checks found [#625 open](https://github.com/getwyrd/wyrd/issues/625) and [PR #1187 unmerged](https://github.com/getwyrd/wyrd/pull/1187). [#633 is closed](https://github.com/getwyrd/wyrd/issues/633), but its closing event provides no commit, so closure alone did not establish the brief's merge condition. The declared `typos` and docs-renderer dependencies were exercised successfully; no shim or code-read substitutes for those checks. A running reaper/topology was not exercised, and the declaration-only test does not discharge that operational dependency.

Verification evidence supports the requested behavior without asserting that every gate is green:

- **Independent re-runs:** 8/8 assertion-red before the fix; 8/8 listing tests green afterward; seam 7/7, durability gate 1/1, routing 11/11, gateway library 106/106, capability matrix 30/30, required matrix 42/42 and client smoke 58/58. `cargo fmt --all -- --check`, `typos`, docs lint and the 100-page render/link audit passed. Commands and outcomes are recorded in `reviewer-evidence/checks.txt:3`. The retained test was removed from the base by moving it back into evidence before stash restoration; reverse-apply checking confirms the target again matches the supplied patch.
- **C4-ci and host-tikv: PASS from frozen execution evidence.** The full CI log records compilation, tests, dependency checks, conformance and DST completion (`gate-logs/C4-ci.log:4984`, `gate-logs/C4-ci.log:5648`); the feature log records both requested clippy builds completing (`gate-logs/host-tikv.log:210`). Those broader commands were not independently repeated; the re-run subset is enumerated above. Instance-root wrapper absence is not a finding.
- **C4-diff-cov: measurement unavailable.** Its log shows rejection against `origin/main`, before any coverage measurement (`gate-logs/C4-diff-cov.log:10`). The supplied stacked target compiles and supports the independent red→green run. This remote-base caveat is not a C4 patch failure, and no coverage percentage is claimed.
- **T4-batch-review: frozen FAIL remains recorded.** Its three entries reduce to the two distinct concerns adjudicated in C5 and T5 above. Neither the log nor this review records them as fixed or rejected.
- **T4-contribution: N/A.** The artifacts are absent by design at Check; their substantive audit must re-run at publish (`gate-logs/T4-contribution.log:10`). This is not a human blocker.
- **C5-mutants: pending, not verified.** The configured sweep is reserved for the settled round (`check-gates.json:67`); no mutation result is claimed. The previous iteration's concrete coverage concerns are now addressed by duplicate-delimiter, malformed-record, wire-echo, exact stored-time and reverse-scan checks (`crates/server/tests/s3_multipart_uploads_listing.rs:88`, `crates/server/tests/s3_multipart_uploads_listing.rs:353`, `crates/server/tests/s3_multipart_uploads_listing.rs:1031`). The tracked body-deadline deferral to #1191 is not re-raised (`brief.md:100`).

The prior-art investigation found the recorded path-based triage in the brief, checked both affected paths against main history, and searched closed PR text for both literal paths. The disposable target has only one synthetic base commit; the remote server-path sample and PR text searches are not an exhaustive changed-file audit of rejected work. That remaining decision is T4, rather than a claim that the check was complete. No `INTEGRATION.md` was present among the supplied inputs or target files, so no additional project-specific human-only checklist could be derived.

<!-- pdca:leaf-complete -->

### Advisory — adversary

# Adversarial review — #1193 ListMultipartUploads (round 4)

I re-ran the red→green proof and tried to break the fix with mutations and planted records. The listing logic held up. The two open items are the two T4 blocking findings. Both are real, but neither can be fixed inside the brief's scope, so a human has to decide them. I found no implementation defect to send back to Do.

## Findings

- NEEDS-HUMAN [human] — `crates/server/src/multipart.rs:222` (`initiated: session.created_at_millis()`) shows a session stamped under a non-wall clock as a 1970 date. **Reproduced:** in a scratch copy I took a Create'd session, set `"clock_source":"dst-logical"` and `"created_at_millis":5` (still canonical, `decode_session_record` accepts it), and listed `b`. The answer was `200 … <Upload><Key>foreign</Key>…<Initiated>1970-01-01T00:00:00.000Z</Initiated>`. The rubric's *serialization identity* class forbids exactly this ("never fabricated (epoch-1970)"). The codebase expects foreign-clock records to exist: the reaper never judges them (`crates/core/src/multipart/session.rs:203-208`), and `crates/core/src/multipart/expire.rs:37-40` names restores and hand edits as their source. So the server refuses to age these sessions, but the listing hands S3 clients a made-up age. A client-side "abort uploads older than N days" sweep would then abort a live upload. Three places claim more than the code does: the module doc's "the only production writer" (`crates/server/src/multipart.rs:70-73`), `crates/gateway-s3/src/multipart_listing.rs:281-285`, and `docs/design/architecture/06-runtime-view.md:100` ("with its creation time"). The test helper `crates/server/tests/s3_multipart_uploads_listing.rs:353-355` checks `<Initiated>` against `created_at_millis` without looking at `clock_source`, so it locks the current behaviour in. The clean fix is to make `ListedUpload::initiated` an `Option<u64>` (`crates/gateway-core/src/lib.rs:613`) and leave `<Initiated>` out for non-`WALL_CLOCK_SOURCE` sessions, the same way ListObjects leaves out an unknown `LastModified`. That changes a seam type, and the brief puts the seam out of scope. That is why this is tagged `[human]`: either allow the seam change in this PR or defer it with a tracking issue.
- NEEDS-HUMAN [human] — `crates/server/src/multipart.rs:228-232` sorts one key's uploads by upload id. T4 blocks on this twice; both entries are the same finding. It cites S3's "ascending initiation time" order. But this sort is exactly the seam contract that existed before this PR (`crates/gateway-core/src/lib.rs:682`, `:835`), and the brief told the builder to follow it. S3's own resume rule only works over upload-id order: `upload-id-marker` resumes after uploads with a "lexicographically greater" id. Sorting by initiation time and resuming by id would lose or repeat uploads whenever a page breaks inside one key. The two S3 rules agree only if upload ids are minted in time order, which would be a core change. The builder cannot clear this gate row by iterating inside scope, so sending it back as `[impl]` would waste a round. The human should either reject the finding with the reason above, or open an issue for time-ordered upload ids. Possible client impact if left as is: a client that treats the last listed upload of a key as the newest gets an arbitrary one.

## Refutation attempts that failed

- **Red→green, re-run independently** (scratch copy of `$PDCA_TARGET`). Green: `cargo test -p wyrd-server --test s3_multipart_uploads_listing` passed 8/8. Red: I reverted the 7 production files (`gateway-s3/src/{dispatch,lib,listing,multipart,routing}.rs`, `server/src/{lib,multipart}.rs`) and kept the test. The file still compiles, and all 8 tests fail by assertion (`501 NotImplemented` at `s3_multipart_uploads_listing.rs:395`/`:408`). The tests run the real path: `serve_s3`, SigV4, the reaper gate, and `Gateway` over redb. The store wrapper returns scans in reverse order (`s3_multipart_uploads_listing.rs:85-88`), so the result cannot depend on the store's scan order.
- **Mutations.** Removing the upload-id tie-break (`crates/server/src/multipart.rs:231`) breaks 2 integration tests. Removing `&& key_marker.is_some()` (`crates/gateway-s3/src/multipart_listing.rs:197`) breaks the unit test `a_key_marker_alone_resumes_after_every_upload_of_its_key`. Both mutants are caught.
- **Scan cap.** I tried to make the global `mpu:` scan exceed `SCAN_CAP`, which would fail every listing. It can't: the admission count only goes down at the terminal delete, and that same batch deletes the `mpu:` record (`crates/core/src/multipart/admission.rs:398-408`). So the number of records stays at or below `max_sessions` (46 shipped), far under `SCAN_CAP` = 2^20 (`crates/traits/src/lib.rs:286`).
- **A key holding `\r`.** XML parsers turn a raw `\r` into `\n`, which could turn `NextKeyMarker` into a different key and make paging repeat forever. It doesn't happen here: `xml_escape` writes `&#xD;` (`crates/gateway-s3/src/error.rs:31`), so the marker reads back unchanged.
- **Earlier rounds' findings are fixed and tested:** a repeated empty `delimiter` gets `400`, the echoed values are checked, `<Initiated>` is pinned to the stored stamp, torn records give `500`, the absent bucket gives `404`, and the docs no longer say ListMultipartUploads runs on its own task (`docs/design/architecture/05-building-block-view.md:137`).
- **Migrated suites ran and passed** in the frozen `C4-ci` log (`multipart_gateway_seam`, `s3_multipart_routing`, `s3_multipart_durability_gate`, `capability_matrix*`, `s3_client_smoke_verbs`). The protections the brief listed are still there: the malformed-query `400`s and encoded selectors keep their rows.

## Notes (not refutations)

- C4 diff coverage has not been measured in any of the four rounds: `patch.diff does not apply on origin/main`, because the base carries #668 (PR #1187), which is not merged yet. That is an ordering problem in the environment, not a fault in this fix. My mutations cover part of the gap. The sign-off obligation from the brief still applies: #668 merges first.

<!-- pdca:leaf-complete -->

### Advisory — code-review

- NEEDS-HUMAN [impl] — `crates/server/src/multipart.rs:222`: validate the session's clock source before exposing `created_at_millis` as an epoch timestamp. The decoder accepts foreign-clock sessions, and `SessionRecord::created_at_millis` is explicitly logical time (`crates/core/src/multipart/session.rs:455`), whereas `ListedUpload::initiated` requires epoch milliseconds (`crates/gateway-core/src/lib.rs:612`). An otherwise valid listed session stamped at 1,000 ms under a logical clock therefore becomes `1970-01-01T00:00:01.000Z` at `crates/gateway-s3/src/multipart_listing.rs:332`. That invents an initiation date and can mislead clients selecting old uploads for cleanup. Check `clock_source()` against `WALL_CLOCK_SOURCE` before constructing the entry; return an explicit error for an unconvertible timestamp and cover that case with a canonical foreign-clock record. This confirms the clock-conversion finding in the frozen T4 log; it is one defect.

No additional correctness or actionable reuse, simplification, or efficiency findings. The upload-id sort follows the existing seam contract at `crates/gateway-core/src/lib.rs:835`; changing that contract is outside this implementation review.

Reviewed the target source and frozen gate evidence. CI and the eight-test red/green check passed; diff coverage was not measured. No builds or tests were rerun, and the target was not modified.

<!-- pdca:leaf-complete -->

### Advisory — security-review

Assets: metadata/namespace (multipart keys, upload IDs, states and creation times); boundaries: Internet → L1 S3 gateway → L4 metadata, including bucket namespace separation (§14.1–§14.2).

No security findings. No adverse security effect or threat-model update identified within this diff.

- Authentication and fail-closed routing remain intact: SigV4 precedes dispatch (`crates/gateway-s3/src/dispatch.rs:49`), encoded bucket aliases remain refused (`crates/gateway-s3/src/dispatch.rs:418`), and the listing passes the reaper gate and body-integrity check (`crates/gateway-s3/src/multipart.rs:217`). Relevant rubric: §14.5 External-principal impersonation; §14.4 Gateway tampering.
- The new read validates session keys and records before using them, filters by root parent and exact bucket prefix, and propagates scan/decode errors (`crates/server/src/multipart.rs:200`). Bucket separation and malformed-record refusal are asserted at `crates/server/tests/s3_multipart_uploads_listing.rs:775` and `:860`. This preserves the existing single-owner Alpha namespace boundary (ADR-0046), without claiming future tenant isolation is implemented (§14.5 Cross-tenant read / traversal; §14.6–§14.7).
- Query cardinality and page size are checked, and unrepresentable XML values are refused or encoded (`crates/gateway-s3/src/multipart_listing.rs:90`, `:108`, `:260`). Regression coverage includes duplicate encoded parameters and XML control characters (`crates/gateway-s3/src/multipart_listing.rs:431`; `crates/server/tests/s3_multipart_uploads_listing.rs:1108`). Relevant rubric: §14.4 Gateway tampering / denial of service; §14.6.

Reading review only; no builds or tests run. Frozen evidence reports CI and red→green verification passing; diff coverage was not measured because the patch did not apply to origin/main. The separate T4 findings concern listing order and timestamp interpretation; this report does not adjudicate acceptance.
<!-- pdca:leaf-complete -->

## 6. NEEDS-HUMAN — items the human must clear before sign-off
- [ ] C5 Causal adequacy — Prevent a foreign logical clock from becoming a fabricated UTC initiation date — a canonical session at logical millisecond 1000 returned `1970-01-01T00:00:01.000Z`, misleading clients that judge upload age (`crates/server/src/multipart.rs:222`, `crates/gateway-s3/src/multipart_listing.rs:332`, `reviewer-evidence/observations.log:75`).
- [ ] T4 Contribution — Complete the affected-path check of closed/rejected alternatives — merged-path and closed-PR text searches ran, but the available history and search results cannot establish that no declined implementation is being repeated (`brief.md:140`, `reviewer-evidence/prior-art.txt:5`, `reviewer-evidence/prior-art.txt:10`); contribution-artifact auditing is separately N/A until publish.
- [ ] T5 Judgment — Decide whether to retain the specified key/upload-ID order or re-enter Plan for S3 initiation-time ordering — the seam explicitly requires ID order and pagination compares IDs, so changing only the sort can lose uploads (`crates/gateway-core/src/lib.rs:835`, `crates/server/src/multipart.rs:231`, `crates/gateway-s3/src/multipart_listing.rs:250`).
- [ ] Validation — fitness-to-purpose — Approve client compatibility and discharge release prerequisites — #625 remains open and #668's PR #1187 remains unmerged; tests exercise a declaration of the reaper, not a running reaper, so they do not establish deployment readiness (`brief.md:112`, `brief.md:122`, `reviewer-evidence/prior-art.txt:2`, `crates/server/tests/s3_multipart_uploads_listing.rs:1227`).
- [ ] `crates/server/src/multipart.rs:222` (`initiated: session.created_at_millis()`) shows a session stamped under a non-wall clock as a 1970 date. **Reproduced:** in a scratch copy I took a Create'd session, set `"clock_source":"dst-logical"` and `"created_at_millis":5` (still canonical, `decode_session_record` accepts it), and listed `b`. The answer was `200 … <Upload><Key>foreign</Key>…<Initiated>1970-01-01T00:00:00.000Z</Initiated>`. The rubric's *serialization identity* class forbids exactly this ("never fabricated (epoch-1970)"). The codebase expects foreign-clock records to exist: the reaper never judges them (`crates/core/src/multipart/session.rs:203-208`), and `crates/core/src/multipart/expire.rs:37-40` names restores and hand edits as their source. So the server refuses to age these sessions, but the listing hands S3 clients a made-up age. A client-side "abort uploads older than N days" sweep would then abort a live upload. Three places claim more than the code does: the module doc's "the only production writer" (`crates/server/src/multipart.rs:70-73`), `crates/gateway-s3/src/multipart_listing.rs:281-285`, and `docs/design/architecture/06-runtime-view.md:100` ("with its creation time"). The test helper `crates/server/tests/s3_multipart_uploads_listing.rs:353-355` checks `<Initiated>` against `created_at_millis` without looking at `clock_source`, so it locks the current behaviour in. The clean fix is to make `ListedUpload::initiated` an `Option<u64>` (`crates/gateway-core/src/lib.rs:613`) and leave `<Initiated>` out for non-`WALL_CLOCK_SOURCE` sessions, the same way ListObjects leaves out an unknown `LastModified`. That changes a seam type, and the brief puts the seam out of scope. That is why this is tagged `[human]`: either allow the seam change in this PR or defer it with a tracking issue.
- [ ] `crates/server/src/multipart.rs:228-232` sorts one key's uploads by upload id. T4 blocks on this twice; both entries are the same finding. It cites S3's "ascending initiation time" order. But this sort is exactly the seam contract that existed before this PR (`crates/gateway-core/src/lib.rs:682`, `:835`), and the brief told the builder to follow it. S3's own resume rule only works over upload-id order: `upload-id-marker` resumes after uploads with a "lexicographically greater" id. Sorting by initiation time and resuming by id would lose or repeat uploads whenever a page breaks inside one key. The two S3 rules agree only if upload ids are minted in time order, which would be a core change. The builder cannot clear this gate row by iterating inside scope, so sending it back as `[impl]` would waste a round. The human should either reject the finding with the reason above, or open an issue for time-ordered upload ids. Possible client impact if left as is: a client that treats the last listed upload of a key as the newest gets an arbitrary one.
- [ ] `crates/server/src/multipart.rs:222`: validate the session's clock source before exposing `created_at_millis` as an epoch timestamp. The decoder accepts foreign-clock sessions, and `SessionRecord::created_at_millis` is explicitly logical time (`crates/core/src/multipart/session.rs:455`), whereas `ListedUpload::initiated` requires epoch milliseconds (`crates/gateway-core/src/lib.rs:612`). An otherwise valid listed session stamped at 1,000 ms under a logical clock therefore becomes `1970-01-01T00:00:01.000Z` at `crates/gateway-s3/src/multipart_listing.rs:332`. That invents an initiation date and can mislead clients selecting old uploads for cleanup. Check `clock_source()` against `WALL_CLOCK_SOURCE` before constructing the entry; return an explicit error for an unconvertible timestamp and cover that case with a canonical foreign-clock record. This confirms the clock-conversion finding in the frozen T4 log; it is one defect.
- [ ] C5 surviving mutants on the bundle diff (cargo mutants --in-diff) NEVER RAN — deferred to the settled round, which did not run on this patch; `pdca run <id>` runs it
- [ ] T4 batched multi-pass rubric review (3x codex, union, triaged) FAILED (gating) — review-branch: 3 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_1193/review-
- [ ] **The acceptance cases do not distinguish correct filtering from an unfiltered session listing.** `brief.md:50` promises sessions “for the bucket it names,” and `brief.md:61` includes `prefix`, but A–E require neither a second populated bucket nor a non-empty prefix. This matters because session keys are global `mpu:<upload-id>` keys (`crates/core/src/multipart/keys.rs:440`), with the parent stored in the record (`crates/core/src/multipart/session.rs:305`); state filtering alone does not establish bucket isolation. Likewise, the cited ListObjects implementation explicitly filters keys by prefix before paging (`crates/gateway-s3/src/listing.rs:100`). An implementation that checks bucket existence but omits parent and prefix filtering could satisfy the stated fixtures. Revise A/B to require sessions in two buckets, matching and nonmatching prefixes, and exact returned key/id sets across pages, including an empty prefix match.
- [ ] **The declared conflict contradicts the ordering instruction.** `brief.md:101` leaves `Conflicts with` empty, while `brief.md:105` explicitly says #1194 “conflicts with this one” and must build afterward because it edits the same listing area and suite rows. Populate the conflict field with #1194 and make the required successor ordering explicit in the dependency declarations for that child; do not rely solely on this paragraph. The supplied `dependency-state.json:2` validates only #668 as existing and COMPLETE, so it supplies no evidence that the #1194 relationship is recorded. The repo/branch and #668 themselves resolve: origin is `getwyrd/wyrd`, `origin/main` is the reviewed commit, and `f69e011` is its direct child, consistent with the brief's prerequisite warning.
- [ ] T5 Judgment — Confirm prerequisite integration and release ordering before ready/merge—#1187 remains unmerged and #625 remains open, so the brief’s release obligation is not discharged; `review-pr-state.jsonl:2`, `review-dependencies.jsonl:1`, `brief.md:122`.
- [ ] T5 Judgment — Confirm prerequisite integration and discharge the #625 release condition before readiness/merge — #1187 remains open and #625 remains open despite merged reaper work, so passing listing tests alone do not settle the brief's release obligations; `brief.md:112`, `brief.md:122`, `reviewer-prior-art.json:2`.
- [ ] `crates/server/src/multipart.rs:222` (rendered at `crates/gateway-s3/src/multipart_listing.rs:332`): `initiated` is `created_at_millis()` whatever the session's `clock_source()`. Core treats a session under another clock name as a real case: the reaper "never judges" it (`crates/core/src/multipart/session.rs:199-208`), and `wyrd mpu expire` exists for it (`session.rs:105-111`). The listing still shows its stamp as wall time, so a session stamped by a logical clock would list `<Initiated>1970-01-01T…`. The rubric's *serialization identity* class says timestamps are never fabricated as epoch-1970 or sent unvalidated. Today the only production writer stamps `WALL_CLOCK_SOURCE` (`multipart.rs:130`), so it is low severity. Tagged [human] because the clean fix is not inside this brief: `ListedUpload::initiated` is a plain `u64` in the seam (`crates/gateway-core/src/lib.rs:613`), so leaving the time out for a foreign clock means making it optional, a seam change the brief keeps out of scope ("the trait … no new arm"). Decide whether to file a follow-up, or accept wall-only stamping as the stated invariant (the module doc already states it, `multipart.rs:71-73`).
- [ ] C5 Causal adequacy — Settle the mutation-evidence obligation before claiming surviving-mutant adequacy — the scheduled C5-mutants row is pending and has no execution log; behavioral red→green and source review do not establish its result; `check-gates.json:66`.
- [ ] T5 Judgment — Resolve the stated release-order prerequisites before readiness/merge — PR #1187 remains unmerged and #625 remains open; the known merged reaper PR covers only its first part, while #633 is closed; `brief.md:112`, `brief.md:122`, `reviewer-dependencies.json:5`, `reviewer-dependencies.json:19`, `reviewer-dependencies.json:38`.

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
- Iteration delta (if iterating): Auto-iterate (round 4): rebuilding for the implementation-level findings — C5 Causal adequacy — Prevent a foreign logical clock from becoming a fabricated UTC initiation date — a canonical session at logical millisecond 1000 returned `1970-01-01T00:00:01.000Z`, misleading clients that judge upload age (`crates/server/src/multipart.rs:222`, `crates/gateway-s3/src/multipart_listing.rs:332`, `reviewer-evidence/observations.log:75`).; T4 Contribution — Complete the affected-path check of closed/rejected alternatives — merged-path and closed-PR text searches ran, but the available history and search results cannot establish that no declined implementation is being repeated (`brief.md:140`, `reviewer-evidence/prior-art.txt:5`, `reviewer-evidence/prior-art.txt:10`); contribution-artifact auditing is separately N/A until publish.; `crates/server/src/multipart.rs:222`: validate the session's clock source before exposing `created_at_millis` as an epoch timestamp. The decoder accepts foreign-clock sessions, and `SessionRecord::created_at_millis` is explicitly logical time (`crates/core/src/multipart/session.rs:455`), whereas `ListedUpload::initiated` requires epoch milliseconds (`crates/gateway-core/src/lib.rs:612`). An otherwise valid listed session stamped at 1,000 ms under a logical clock therefore becomes `1970-01-01T00:00:01.000Z` at `crates/gateway-s3/src/multipart_listing.rs:332`. That invents an initiation date and can mislead clients selecting old uploads for cleanup. Check `clock_source()` against `WALL_CLOCK_SOURCE` before constructing the entry; return an explicit error for an unconvertible timestamp and cover that case with a canonical foreign-clock record. This confirms the clock-conversion finding in the frozen T4 log; it is one defect.; T4 batched multi-pass rubric review (3x codex, union, triaged) FAILED (gating) — review-branch: 3 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_1193/review-. Deferred, not addressed here: 5 finding(s) that need human judgment, held in deferred-findings.json for the human at handover — not build work
- By / date: auto-iterate / 2026-12-10

## 10. Act candidates (hints for the next Act review)
- Plan advisory: 2 finding(s); brief revised: yes (plan-advisory-*.md)
- (empty is the common case)
