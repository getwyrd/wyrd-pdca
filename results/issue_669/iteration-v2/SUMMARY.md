# Result — issue 669 / multipart-upload-part

## 1. Spec (from brief.md)              ← Check verifies against THIS
- Defect: after #668, a client can open and abort an upload but cannot put a byte in it or
  list anything: UploadPart, ListParts and ListMultipartUploads answer #667's `501
  NotImplemented`, and their composition-root bodies are placeholders
  (`crates/server/src/lib.rs:835`, `:875`, `:883`).
- Success criterion: the four existing suites Scope lists pass with these three verbs' rows
  migrated, and the NEW file `crates/server/tests/s3_multipart_parts.rs` passes, with
  the gateway served in-process through `wyrd_server::cli::serve_s3` over
  `RedbMetadataStore::in_memory`, a retained store handle and a lowered `with_chunk_size` so
  multi-chunk parts appear at test sizes. Every answer is **exact status + exact S3 code**:
  - **(A) UploadPart.** Parts uploaded **out of order** with aws-sdk-s3, at least one that is not
    a whole multiple of the chunk size (e.g. 5 MiB + 7 B), each answer `200` with an ETag that
    is **that part's lowercase-hex SHA-256**, quoted, never the composed multipart form and never
    MD5. Re-uploading a part number replaces it (last writer wins). A part number outside
    `1..=10000` → `400 InvalidArgument`. A part whose chunk count exceeds `MAX_PART_CHUNKS` →
    `400 EntityTooLarge`, and the session stays usable (a following valid part succeeds).
    UploadPart after Abort → `404 NoSuchUpload`.
  - **(B) Payload integrity.** A signed request whose body does not match its
    `x-amz-content-sha256` is refused as plain `PutObject` refuses it, and **no part is committed
    or replaced**: ListParts is unchanged (a part already staged under that number keeps its ETag
    and size), and the session stays usable (a following valid part succeeds). Use a body several
    chunks long at the lowered chunk size, so chunks are written before the digest is known: core
    stages each full chunk as it streams (`crates/core/src/multipart/stage.rs:2098-2115`), and
    plain PUT also checks after writing (`crates/server/src/lib.rs:417-445`). The chunks such an
    attempt wrote are residue under the attempt's own ownership records, reclaimed by the
    existing staged-residue path; the leg does not assert there are none. v1 dropped this check
    on this path.
  - **(C) UploadPartCopy is refused before anything is staged.** With part 1 staged, `PUT
    /b/k?partNumber=1&uploadId=U` carrying `x-amz-copy-source` → `501 NotImplemented` naming the
    operation. ListParts still shows part 1 with its original ETag and size. Today the header is
    refused only inside the PUT arm (`crates/gateway-s3/src/lib.rs:1853-1871`); v6 served it as a
    0-byte part.
  - **(D) ListParts.** Reflects the staged parts (number, size, per-part ETag). Pagination is
    computed: with more parts than `max-parts`, `IsTruncated` is true and
    `NextPartNumberMarker` resumes without loss or repetition. A constant `IsTruncated=false`
    fails. ListParts after Abort → `404 NoSuchUpload`. On a session with staged parts **planted
    `Completing`** (canonical bytes, `crates/core/src/multipart.rs:4878-4886`; `0016:973-979`):
    ListParts → `200` with the frozen part set, the same numbers, sizes and ETags; UploadPart →
    `404 NoSuchUpload` (`:4819-4829`), with the part set unchanged.
  - **(D2) ListMultipartUploads.** Lists `Open` **and `Completing`** sessions and not `Completed` or
    `Aborting` ones (`:4891-4896`; plant the last three as canonical bytes). Pagination is computed: with more sessions than
    `max-uploads`, `IsTruncated` is true and the `NextKeyMarker` / `NextUploadIdMarker` pair
    resumes without loss or repetition. A `key-marker` **without** `upload-id-marker` resumes
    after **every** upload of that key (the v7 batch found `(key, "")` repeating them). An
    absent bucket → **`404 NoSuchBucket`**, not an empty list. The seam returns the whole set
    and the wire layer paginates (`crates/gateway-core/src/lib.rs:737`), over one sorted view as
    ListObjects does (`:425-445`); say in `build-notes.md` that you did, or why not.
  - **(E) Target and alias.** With a live upload `U` on `/b/k` and a second bucket `b2`:
    UploadPart and ListParts naming `U` on `/b/other` and on `/b2/k` → `404 NoSuchUpload`, and
    afterwards ListParts on `/b/k` lists the parts unchanged. With a live upload on `/b/a/k`,
    both verbs on `/b%2Fa/k` → `400 InvalidBucketName` (hand-signed raw requests), parts
    unchanged. Compare with `SessionRecord::parent()` / `object()`
    (`crates/core/src/multipart.rs:2490`, `:2495`) before calling core.
  - **(F) Behind the gate.** UploadPart, ListParts and ListMultipartUploads answer `503
    ServiceUnavailable` (code `ServiceUnavailable`, `<Message>` naming `WYRD_S3_MULTIPART_REAPER_DEPLOYED`) on a gateway
    served with the variable unset, and serve with it `true`. Every gateway start in this file
    goes through one helper that holds a file-local lock across `set_var` and the `serve_s3`
    start, so no test toggles the variable under another. Alternatively, put this leg in a second
    NEW binary and list it in `Test file`; say which.
  - **(H) The part commit is never dropped once sent.** The adapter call into #927's part commit
    runs to its end after the request is gone; no timeout wraps it; its in-doubt error answers
    `500 InternalError`, logged with the upload id. Test it at the adapter boundary through
    `MultipartGateway::upload_part`, with the held-commit store wrapper #668's test uses (copy
    it): drop the future once the part commit is held, release the commit by applying its batch
    and returning `CommitUnknownResult { may_still_commit: false }`, and assert the drop guard
    shows the commit future ran to its return and the batch took effect (ListParts shows the
    part). If #927's function settles with a read after that answer, also assert that read is
    logged after the release; confirm it on your base, and say in `build-notes.md` which it
    does. **Over the wire**, the wrapper lets setup, reservation, intent and renewal batches through
    and answers only each **part-commit batch** (the batch that puts the `part:` key)
    `CommitUnknownResult { may_still_commit: true }`, unapplied. UploadPart answers `500
    InternalError`, and the test asserts the wrapper saw at least one such batch. Injecting into
    every commit would never reach it: an ambiguous reservation ends in `SlowDown`
    (`crates/core/src/multipart/stage.rs:1241-1247`, `:1284`), which is `503`, not this leg.
  The file sets `WYRD_S3_MULTIPART_REAPER_DEPLOYED=true` for every gateway except (F)'s
  undeclared one.
- Repo + branch target: getwyrd/wyrd @ main
- Scope: replace the UploadPart, ListParts and ListMultipartUploads bodies of the
  composition-root impl (`crates/server/src/lib.rs:799-890`) with calls into #927's composed
  UploadPart, the part listing and the session listing; stream the part (the seam's `upload_part` is streaming,
  `crates/gateway-core/src/lib.rs:312`; never buffer a whole part); the target check, the
  in-doubt answer and the cancellation ownership. In `crates/gateway-s3/src/lib.rs`: replace
  #667's UploadPart, ListParts and ListMultipartUploads `501` arms with dispatch through #668's
  gate point; the `x-amz-content-sha256` check on this path; the copy-source refusal before the
  body is read; the `ListPartsResult` and `ListMultipartUploadsResult` XML and their pagination.
  Docs: the three operations in
  `docs/design/architecture/06-runtime-view.md`. Capability matrix: if
  `crates/validate/src/matrix.rs` is on your base, move these three rows as #668 moved its two,
  and update the exact-row assertion. **Existing assertions this change contradicts, migrated
  here**, on #668's assembled base (#668 migrated only Create and Abort; do not assume it
  touched these rows). Each suite must pass afterwards. Only the expected answer of these three
  verbs' rows changes: none of these suites declares the reaper, so #668's gate refuses them
  with `503 ServiceUnavailable` naming the variable. Every protection stays: the malformed-query
  `400`s, the encoded selectors, no fall-through to an object or listing verb. Complete keeps
  #667's `501` (it is #670's). Line numbers are f54db83's; re-locate them:
  - `crates/server/tests/s3_multipart_routing.rs`: the UploadPart, ListParts and
    ListMultipartUploads rows of `well_formed_multipart_shapes_answer_501_naming_the_operation`
    (`:703-720`).
  - `crates/server/tests/multipart_gateway_seam.rs`: leg 1's own assertions on the real adapter
    (`:109-111`; #668 split them from the shared helper): `upload_part` and `list_parts` with the
    malformed id `u` answer `Refused(NoSuchUpload)`, `list_multipart_uploads` on the absent
    container `b` answers `Refused(NoSuchContainer)`. In
    `every_multipart_form_still_answers_501_without_entering_the_seam` (`:389-403`), the three
    forms answer `503`, and both counters stay `0`.
  - `crates/gateway-s3/src/lib.rs`, unit test `the_router_answers_each_query_route_and_reaches_no_write`
    (`:5705-5716`): the ListMultipartUploads row; keep the "a `501` names its selector" check on
    a row that still answers `501`.
  - `crates/validate/tests/s3_client_smoke_verbs.rs`: the `UploadPart`, `ListParts` and
    `ListMultipartUploads` probe cases (`:1098-1150`).
  / out of scope: Complete, EntityTooSmall (Complete's
  answer), the restored-image gate (#670); staging, slots, renewal and the part commit
  themselves (#932, #933, #927); the trait and `MultipartRefusal` (no new arm here); leg E's
  telemetry (#668); single-PUT behaviour.

## 2. Disposition claimed               ← sign-off confirms or overrides
- Outcome: likely-fix
- Confidence: medium
- Recommendation: (set by Do)

## 3. Correctness (Check — chain)
- C1 Spec: none — brief.md
- C2 Reproduction (red pre-fix): none — (no gate configured)
- C3 Change: none — patch.diff
- C4 Wyrd gate: cargo xtask ci (fmt/clippy/build/test/deny/conformance): pass — xtask ci: all checks passed
- C4 per-fix red->green: this patch's test red pre-fix, green post-fix: pass — run-verify.sh: PASS — red without the fix, green with it (23 test(s) ran red).
- C4 diff coverage: changed lines executed by the patch's tests: fail — diff coverage not measured — patch.diff does not apply on origin/main
- C5 surviving mutants on the bundle diff (cargo mutants --in-diff): unverifiable — gate exceeded its 7200s timeout

## 4. Conformance (Check — stack)
- T1 Structure: none — (no gate configured)
- T2 Shape: none — (no gate configured)
- T3 Runtime: none — (no gate configured)
- T4 batched multi-pass rubric review (3x codex, union, triaged): fail — review-branch: 6 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_669/review-b
- T4 contribution artifacts complete (user-impact opener + tracker id in both): deferred — pr-description.md not drafted yet — the substantive T4 audit of the contribution artifacts runs at publish
- T4 tikv feature compiles (crate + server selection arms): pass —     Finished `dev` profile [unoptimized + debuginfo] target(s) in 13.97s
- T5 Judgment: none — reviewer + human sign-off
- T5 judgment: → see §5.

## 5. Advisory review (artifact-only, decorrelated)
Reviewer ran without build-notes.md. Summary:

Review of #669’s UploadPart, ListParts and ListMultipartUploads: the required tests reproduce red→green, but four implementation concerns and a full-CI discrepancy remain.

| Item | Verdict | Basis |
|------|---------|-------|
| C1 Spec | PASS | Exact wire answers, state transitions, target isolation, integrity and cancellation obligations are falsifiable and scoped; `brief.md:18`, `brief.md:83`. |
| C2 Reproduction (red pre-fix) | PASS | The retained new suite compiled against the stashed pre-fix production tree and failed all 23 tests by assertions, establishing the missing functionality; `reviewer-evidence/red.log:469`, `reviewer-evidence/verification.txt:2`. |
| C3 Change | PASS | Scope matches the accepted verbs and required test migrations, with living documentation updated and Complete reserved for #670; `crates/server/src/lib.rs:888`, `docs/design/architecture/06-runtime-view.md:100`. |
| C4 Verification (red→green) | NEEDS-HUMAN | Decide the full-CI discrepancy—23 red→23 green and all migrated suites pass, but workspace CI saw one unchanged logging-test failure that passed on exact-binary reruns; patch causality is unestablished; `reviewer-evidence/ci-rerun.log:2451`, `reviewer-evidence/bodyless-binary-rerun.log:121`. |
| C5 Causal adequacy | NEEDS-HUMAN [impl] | Restore upload availability during drain and terminal-state error precedence—both defects reproduce against the patched adapter (findings 1–2); `crates/server/src/multipart.rs:519`, `crates/server/src/multipart.rs:321`. |
| T1 Structure | PASS | Protocol handling stays behind MultipartGateway, with backend composition and commit ownership in server; `crates/gateway-s3/src/multipart.rs:218`, `crates/server/src/multipart.rs:328`. |
| T2 Shape | PASS | Transport validation and pagination have separate modules, shared encoders remain reused, and formatting/lint checks pass; `crates/gateway-s3/src/multipart_body.rs:73`, `crates/gateway-s3/src/multipart_listing.rs:110`, `reviewer-evidence/clippy-result.txt:1`. |
| T3 Runtime | FAIL | The newly served listings await request-body completion without a deadline, contrary to the standing await rule; finding 4, `crates/gateway-s3/src/multipart.rs:263`, `crates/gateway-s3/src/bulk_delete.rs:82`. |
| T4 Contribution | NEEDS-HUMAN | Confirm prior-art/rejection dispositions—searches covered all 27 affected paths, but bounded history and PR-text matches cannot establish exhaustive coverage; the frozen batch has six undispositioned entries representing four distinct concerns; `reviewer-evidence/prior-art.txt:1`, `gate-logs/T4-batch-review.log:13`. |
| T5 Judgment | NEEDS-HUMAN [impl] | Enforce the metadata envelope for the configured erasure scheme and cover its boundary—the accepted 158-chunk shape can exceed one value (finding 3); `crates/server/src/multipart.rs:343`, `reviewer-evidence/adapter-probes.log:11`. |
| Validation — fitness-to-purpose | NEEDS-HUMAN | Confirm the #625/#633 merge obligations and fleet suitability—the live reaper/fleet was not exercised, so acceptance rests on in-process fixtures; #625 remains open and #633 is completed; `brief.md:152`, `crates/server/tests/s3_multipart_parts.rs:511`, `reviewer-evidence/dependencies.txt:1`. |

Source citations resolve inside the supplied `$PDCA_TARGET` (`target/`); brief, gate-log and reviewer-evidence citations resolve from this leaf’s cwd. The target is usable: its synthetic base represents `f3bca219dcfb3ea62eccba925e7c4ef96b1b9a8a`, and the patch was restored byte-for-byte after the red run. This report is advisory; it does not override deterministic gates.

1. **UploadPart loses spare capacity during an ordinary drain.** `store_topology` registers only `placement(k + m)`, which describes one chunk’s destinations, not the whole fleet (`crates/server/src/multipart.rs:513`; trait contract at `crates/traits/src/lib.rs:1203`). Core then excludes draining servers before selecting enough domains (`crates/core/src/multipart/stage.rs:1136`, `crates/core/src/multipart/stage.rs:1520`). An independent adapter test used a real ten-store FanoutChunkStore with RS(6,3): the control upload succeeded; after marking server 0 draining, the next upload returned `InsufficientDomains { have: 8, need: 9 }` despite nine stores remaining (`reviewer-evidence/adapter-probes.log:16`). Supply the actual eligible topology and retain a regression with a spare server. The frozen batch reports this same defect three times; it is one finding.

2. **The clock check overrides the terminal-state refusal.** A session on the correct target reaches the foreign-clock error before core checks whether UploadPart is allowed (`crates/server/src/multipart.rs:311`, `crates/server/src/multipart.rs:321`). The answer table requires NoSuchUpload for Completing, Aborting and Completed (`crates/core/src/multipart/answers.rs:523`). The independent wire test planted a canonical foreign-clock session, successfully aborted it with 204, then observed UploadPart return `500 InternalError` instead of `404 NoSuchUpload` (`reviewer-evidence/adapter-probes.log:3`). Apply the state refusal before the writer-only clock check; retain the clock check for an Open session that could write timestamps.

3. **The admitted part ceiling is unsafe for wider configured schemes.** The new adapter passes arbitrary `part.scheme` together with the fixed RS(6,3)-sized MAX_PART_CHUNKS (`crates/server/src/multipart.rs:340`, `crates/server/src/multipart.rs:343`). The public builder accepts other schemes (`crates/server/src/lib.rs:245`), while the shared sizing contract explicitly requires scheme-specific sizing (`crates/core/src/multipart/knobs.rs:25`, `crates/core/src/multipart/knobs.rs:55`). Using the actual codec and canonical decoder, 158 valid RS(200,40) chunk references with small numeric fields occupy **146,180 bytes**, exceeding the **100,000-byte** metadata value limit (`reviewer-evidence/adapter-probes.log:11`; `crates/traits/src/lib.rs:1330`). Reject incompatible configuration or derive a safe admission cap from the shared sizing functions before staging. This is a library-composition defect; the shipped S3 CLI’s default RS(6,3) is not shown to exceed the limit. The probe measured encoding, not an actual FoundationDB commit.

4. **Listing body reads have no time bound.** Both new listing routes enter `intact_body`, whose byte-capped reader awaits the next transport frame without a deadline (`crates/gateway-s3/src/multipart.rs:263`, `crates/gateway-s3/src/multipart.rs:468`, `crates/gateway-s3/src/bulk_delete.rs:82`). The serving router adds no timeout layer (`crates/gateway-s3/src/lib.rs:299`, `crates/gateway-s3/src/lib.rs:305`). A body that stops progressing therefore has no application deadline on these paths; the byte cap bounds allocation, not wait duration. Bound body reads before entering either listing seam and test cancellation. This finding is grounded by the complete caller chain; no live stalled-client reproduction was run.

The previous round’s principal streaming concerns are addressed: UploadPart checks transport completion, decoder drop aborts its helper, transport inactivity is timed before decoding, and the added suite exercises streaming and unsigned payloads. The independent green runs include those tests. The listing now refuses an unrepresentable resume key unless URL encoding is requested. No capability probe masking an eager/load-time side effect was introduced. The existing seeded-DST deferral to #660 remains settled (`crates/core/src/multipart/commit.rs:359`); it is not re-raised here.

Independent verification used the actual pinned Rust toolchain, with all scratch output under this cwd:

- **Required red→green:** 0/23 passing before the fix, 23/23 afterward. The restored routing, seam, and durability suites pass 11, 7 and 1 tests respectively (`reviewer-evidence/green-server.log:17`, `reviewer-evidence/green-server.log:24`, `reviewer-evidence/green-server.log:70`).
- **Wire and validator:** gateway unit tests 108/108; validator unit tests 27/27; capability matrices 30/30 and 42/42; client smoke verbs 58/58 (`reviewer-evidence/green-wire-validator.log:130`, `reviewer-evidence/green-wire-validator.log:311`).
- **Scanners:** typos, docs lint, the actual renderer’s 100-page render/link audit, fmt, and touched-package all-target clippy pass (`reviewer-evidence/scanners.log:1`, `reviewer-evidence/clippy-result.txt:1`). Thus the brief’s named external tools were exercised, not replaced by shims.
- **Additional checks:** two adapter regressions and the canonical-codec size assertion fail on the patched tree, as detailed above. Their harness is an external copy linked against Cargo-selected patched libraries; no target source was edited (`reviewer-evidence/adapter-probes.rs:2495`, `reviewer-evidence/run-adapter-probes.py:1`).

The frozen gate evidence has distinct limits:

- **C4-ci and host-tikv:** the frozen logs show successful workspace CI and real TiKV/server feature compilation (`gate-logs/C4-ci.log:5665`, `gate-logs/host-tikv.log:210`). Independent TiKV crate and server feature checks also passed (`reviewer-evidence/tikv-rerun.log:100`, `reviewer-evidence/tikv-rerun.log:192`).
- **C4-diff-cov:** coverage was not measured because the wrapper could not apply the bundle to origin/main (`gate-logs/C4-diff-cov.log:10`). That is a remote-base mismatch, not a compile/apply defect in this usable supplied target; no changed-line coverage claim follows.
- **C5-mutants:** the 7,200-second run was interrupted after a green baseline and partial results, including MISSED entries (`gate-logs/C5-mutants.log:11`, `gate-logs/C5-mutants.log:14`). It is neither deferred nor a completed adequacy proof. The log does not show enough test-selection detail to conclude those mutations survive the server integration suite.
- **T4-batch-review:** the log’s six entries reduce to findings 1–4 above; there are no recorded rejection dispositions (`gate-logs/T4-batch-review.log:13`).
- **T4 contribution artifacts: N/A.** They are absent by design at Check; their substantive audit is deferred to the mandatory publish rerun (`gate-logs/T4-contribution.log:10`). This creates no human clearance item.

The independent full `cargo xtask ci` run finished with exit 1 and exactly two reported failures; DST, conformance, repository guards, build, clippy and machete completed successfully (`reviewer-evidence/ci-rerun.log:3134`). The workspace test run observed an empty log capture in the unchanged `tests::a_bodyless_response_is_recorded_complete_not_aborted` (`crates/gateway-s3/src/tests.rs:868`; `reviewer-evidence/ci-rerun.log:2451`). The exact same workspace-built binary then passed that test alone and its whole 108-test suite (`reviewer-evidence/bodyless-binary-rerun.log:6`, `reviewer-evidence/bodyless-binary-rerun.log:121`); a separate Cargo rerun also passed. This is an intermittent verification discrepancy, not an established patch defect. The advisory-database step also cannot reproduce in this synthetic target: `.github/advisory-db` has no gitlink in its index, while the frozen CI log records fetching and auditing the actual pin (`gate-logs/C4-ci.log:4956`). That missing snapshot metadata is a host/target caveat, not a C4 patch FAIL.

Prior-art investigation queried default-branch commit history by each affected file path and searched closed PRs by the same paths, including merged work. Results and query limits are preserved in `reviewer-evidence/prior-art.txt:1`; empty PR-text results are not evidence that no rejected work touched a path. The earlier #508 dispositions supplied in `brief.md:166` were also checked against the new tests. The human still owes disposition completeness. The live tracker check found [#625 open](https://github.com/getwyrd/wyrd/issues/625) and [#633 completed](https://github.com/getwyrd/wyrd/issues/633); merged reaper child PRs alone do not settle the brief’s explicit #625 sign-off obligation. No INTEGRATION.md was present in the supplied bundle or target, so additional enumerated human-only items could not be inspected.

<!-- pdca:leaf-complete -->

### Advisory — adversary

# Adversarial review — #669 (UploadPart, ListParts, ListMultipartUploads)

**Evidence re-run.** In a scratch copy of `$PDCA_TARGET` I ran `cargo test -p wyrd-server --test s3_multipart_parts`: 23/23 pass. `gate-logs/C4-verify.log` shows the same 23 tests red before the fix, failing on the old `501`s, so the red→green is real and runs the production path (`serve_s3` → router → `Gateway` → core). The iteration-1 hole is closed. `every_payload_form_commits_the_bytes_the_client_sent` (`crates/server/tests/s3_multipart_parts.rs:1634`) now runs aws-chunked, `UNSIGNED-PAYLOAD` and a tampered chunk signature, and checks the ETag and size of the de-framed bytes.

## Findings

- NEEDS-HUMAN [human] — **16 failed part bodies lock the upload. Every later valid part gets `503 SlowDown`.** A body that fails is handed back with no compensation: a digest mismatch, a 30 s stall (`RequestTimeout`), a client disconnect (`IncompleteBody`), or a bad aws-chunked frame (`crates/server/src/multipart.rs:542-545`; core's `upload_part` returns the staging error as is, `crates/core/src/multipart/commit.rs:1715-1720`). So the attempt's `slot:` record stays. A new reservation only takes an index whose key is absent (`crates/core/src/multipart/stage.rs:1314-1322`), and there are 16 (`MAX_INFLIGHT_PARTS`). **Probe I ran** (added to a scratch copy of the test file): 16 signed UploadParts whose body doesn't match `x-amz-content-sha256` each answer `400`, which is correct. That leaves 16 `slot:` records. Then a valid UploadPart answers `503 SlowDown` ("this upload already has 16 parts in flight") instead of `200`. Brief legs (A)/(B) promise "the session stays usable (a following valid part succeeds)". Leg B's test proves this after only 2 failures (`s3_multipart_parts.rs:1573-1620`). Proposal 0016 accepts this lock-up for *crashed* parts (F11a: `0016:2581`, `:2860`, "the client must Abort to recover"). Here, though, the gateway is alive and knows the attempt failed, and the new 30 s idle bound makes the case easy to reach: a flaky client or SDK retries can burn 16 slots over a long upload. The alternative is core running its live-session compensation for a body failure the gateway saw, which is #932/#933/#927 scope, not #669. So a human has to choose: accept this, limit the brief's usability claim, and document it in `06-runtime-view.md`; or open a core issue.
- NEEDS-HUMAN [impl] — **ListParts' second session read is untested.** `crates/server/src/multipart.rs:409-414` reads the session again after the `psum:` scan, so a teardown that runs during the scan never shows a partial part set (the claim at `:96-98`). **Mutant I ran:** with those six lines deleted, all 23 tests in `s3_multipart_parts` still pass. Fix: add one test where the session moves to `Aborting` between the first read and the second (the file's `Watched` wrapper already intercepts reads, `:286-290`, `:387-406`) and assert `404 NoSuchUpload`. Or drop the claim.
- NEEDS-HUMAN [human] — **Triage of T4's 6 blocking findings: 4 of them can't happen in the shipped binary.** (a) The three `store_topology` drain findings (`crates/server/src/multipart.rs:513-523`) are correct as logic. `placement(9)` registers exactly 9 servers, so one drain record leaves 8 domains, fewer than the 9 a chunk needs, and staging stops with `Stop::Placement`, which answers 500 (`stage.rs:1129-1136`). But nothing in the shipped binary writes a drain record (`desired:dserver:`): the only writer is `wyrd_custodian::set_lifecycle` (`crates/custodian/src/desired_state.rs:143`), and only tests call it. Single PUT uses the same identity placement (`crates/core/src/write.rs:182-185`). So the bug stays hidden until a drain command ships. Fix it or track it, but it is not a live failure. (b) The RS(200,40) `MAX_PART_CHUNKS` finding: `Gateway::with_durability` (`crates/server/src/lib.rs:245`) has no non-test caller, so the S3 role always runs RS(6,3). (c) Clock check before state check (`multipart.rs:321`): reachable only with a planted record, because every session this tree creates is stamped `WALL_CLOCK_SOURCE` (`multipart.rs:232`). Moving the check below core's state answer is cheap, but it fixes nothing that can happen today. (d) The listings read their body with no time limit (`crates/gateway-s3/src/multipart.rs:266` → `bulk_delete.rs:79-90`). That is real, but the whole front door already has this gap: `axum::serve` runs with no request or body timeout (`crates/gateway-s3/src/lib.rs:305`), and PUT, DeleteObjects, Create and Abort already read bodies this way. Under the rubric's *Out of scope* rule, decline it with an issue reference rather than fix it here.

## Attempts that did not refute the fix

- **Logged in-doubt answer (H).** A probe in the scratch copy confirmed that the wire test's part commit goes through the `part_in_doubt` branch, which logs the upload id with `may_still_commit=true` (`crates/server/src/multipart.rs:546-556`). No test asserts that log line, though the brief asks for it. This is a test gap only; the behaviour is there.
- **Target and alias checks.** `session_on_target` compares `parent == ROOT` and `object == "<bucket>/<key>"` (`multipart.rs:493`), and `b%2Fa` is refused upstream. I found no key/bucket split that reaches another session.
- **Payload integrity.** `PayloadChecked` replaces the clean end with `PayloadMismatch` (`multipart.rs:833-844`). Staging always reads to the end before it commits, and a part over the chunk bound is refused by the commit with compensation. `decode_to_end` refuses trailing bytes and a short `Content-Length`, both covered at `s3_multipart_parts.rs:1688`.
- **`PartBody` idle bound.** It polls the transport before the timer (`multipart_body.rs:105-133`), so a reader busy staging a chunk is never judged idle when bytes have arrived meanwhile.
- **Dropping the decoder stream.** The new abort-on-drop of the decoder task (`streaming.rs:281-285`) doesn't change PUT, whose `DeclaredLengthSource` reads to `None` (`crates/server/src/lib.rs:1031`).
- **Pagination.** Key-marker-only resume, marker pairs, `max=0`, and keys XML can't carry (`multipart_listing.rs:298-326`) all behave correctly.
- **Shared chunk ids.** Cloned `ChunkIds` share one `Arc<AtomicU64>` sequence (`lib.rs` `ChunkIds`), so ids stay unique within a process.
<!-- pdca:leaf-complete -->

### Advisory — code-review

- NEEDS-HUMAN [impl] — `crates/server/src/multipart.rs:519`: `store_topology` builds staging's entire topology from `placement(k + m)`, which describes one chunk's destinations, not the available fleet. With RS(6,3) over ten servers, draining any of the first nine leaves staging only eight candidates even though nine eligible servers remain; UploadPart fails with `InsufficientDomains`/`500 InternalError`. Supply the full fleet topology before staging excludes draining servers. Add coverage with a spare server and a drain record.

- NEEDS-HUMAN [impl] — `crates/server/src/multipart.rs:343`: the adapter combines configurable `part.scheme` with the fixed RS(6,3)-sized `MAX_PART_CHUNKS`. A gateway configured through `with_durability` for RS(200,40) can stage 158 chunks whose placement arrays alone encode to 134,458 bytes, exceeding the 100,000-byte metadata-value ceiling before other fields. This reaches backend failure after staging instead of the promised `EntityTooLarge` refusal. Reuse `max_chunkref_bytes_for` and `value_chunk_capacity` (`crates/core/src/multipart/knobs.rs:55`, `:81`) to bound admission, or reject unsupported configurations before accepting parts; cover a wider scheme.

- NEEDS-HUMAN [impl] — `crates/gateway-s3/src/multipart.rs:263`: the newly served ListParts and ListMultipartUploads paths enter `intact_body`, whose `buffer_capped(...).await` has no deadline. The byte cap bounds memory but cannot finish a stalled body, and the router installs no request timeout. Consequently either listing can retain its handler indefinitely, contrary to await discipline. Bound this body-validation phase and return a client timeout without entering the listing seam; keep commit settlement outside that timeout.

- NEEDS-HUMAN [impl] — `crates/server/src/multipart.rs:321`: the foreign-clock check runs before the session-state refusal. An Aborting, Completed, or Completing session carrying another clock source therefore answers `500 InternalError` and raises an alarm instead of `404 NoSuchUpload`, even though no part timestamps could be written. Apply the existing state decision (`crates/core/src/multipart/answers.rs:523`) before checking clock ownership, and cover a non-Open foreign-clock session alongside the existing Open-session test.

<!-- pdca:leaf-complete -->

### Advisory — security-review

Assets: chunk data, multipart namespace/commit metadata, leases and ownership records, audit signals; boundaries: Internet → L1 gateway, L1 → metadata and D-server staging, namespace isolation (§14.1–14.2).

- NEEDS-HUMAN [impl] — **The newly served listings have an unbounded request-body wait.** `crates/gateway-s3/src/multipart.rs:175` and `crates/gateway-s3/src/multipart.rs:182` route ListParts and ListMultipartUploads through `intact_body` at `crates/gateway-s3/src/multipart.rs:266`. Its read at `crates/gateway-s3/src/multipart.rs:468` reaches `buffer_capped`, whose stream wait has no deadline (`crates/gateway-s3/src/bulk_delete.rs:82`); the router supplies no enclosing timeout (`crates/gateway-s3/src/lib.rs:299`). An authenticated client whose listing body stalls can therefore retain the handler and connection indefinitely. The 4 KiB cap limits bytes, not retention time. These routes previously returned 501 before reading a body; this finding concerns their newly exposed wait. This weakens resource-exhaustion protection at **§14.4 Gateway / Denial of service** and **§14.5 Write-path DoS / resource exhaustion**. Bound the body-read phase and add the missing **§14.6** abuse-case regression for both listings: a stalled body must time out, release request resources, and never reach the gateway seam.

No other diff-scoped defence weakening identified. Review used target source and frozen gate evidence only; no builds or tests were run. The frozen C4 logs report all 23 multipart tests passing; diff coverage was not measured.
<!-- pdca:leaf-complete -->

## 6. NEEDS-HUMAN — items the human must clear before sign-off
- [ ] C4 Verification (red→green) — Decide the full-CI discrepancy—23 red→23 green and all migrated suites pass, but workspace CI saw one unchanged logging-test failure that passed on exact-binary reruns; patch causality is unestablished; `reviewer-evidence/ci-rerun.log:2451`, `reviewer-evidence/bodyless-binary-rerun.log:121`.
- [ ] C5 Causal adequacy — Restore upload availability during drain and terminal-state error precedence—both defects reproduce against the patched adapter (findings 1–2); `crates/server/src/multipart.rs:519`, `crates/server/src/multipart.rs:321`.
- [ ] T4 Contribution — Confirm prior-art/rejection dispositions—searches covered all 27 affected paths, but bounded history and PR-text matches cannot establish exhaustive coverage; the frozen batch has six undispositioned entries representing four distinct concerns; `reviewer-evidence/prior-art.txt:1`, `gate-logs/T4-batch-review.log:13`.
- [ ] T5 Judgment — Enforce the metadata envelope for the configured erasure scheme and cover its boundary—the accepted 158-chunk shape can exceed one value (finding 3); `crates/server/src/multipart.rs:343`, `reviewer-evidence/adapter-probes.log:11`.
- [ ] Validation — fitness-to-purpose — Confirm the #625/#633 merge obligations and fleet suitability—the live reaper/fleet was not exercised, so acceptance rests on in-process fixtures; #625 remains open and #633 is completed; `brief.md:152`, `crates/server/tests/s3_multipart_parts.rs:511`, `reviewer-evidence/dependencies.txt:1`.
- [ ] **16 failed part bodies lock the upload. Every later valid part gets `503 SlowDown`.** A body that fails is handed back with no compensation: a digest mismatch, a 30 s stall (`RequestTimeout`), a client disconnect (`IncompleteBody`), or a bad aws-chunked frame (`crates/server/src/multipart.rs:542-545`; core's `upload_part` returns the staging error as is, `crates/core/src/multipart/commit.rs:1715-1720`). So the attempt's `slot:` record stays. A new reservation only takes an index whose key is absent (`crates/core/src/multipart/stage.rs:1314-1322`), and there are 16 (`MAX_INFLIGHT_PARTS`). **Probe I ran** (added to a scratch copy of the test file): 16 signed UploadParts whose body doesn't match `x-amz-content-sha256` each answer `400`, which is correct. That leaves 16 `slot:` records. Then a valid UploadPart answers `503 SlowDown` ("this upload already has 16 parts in flight") instead of `200`. Brief legs (A)/(B) promise "the session stays usable (a following valid part succeeds)". Leg B's test proves this after only 2 failures (`s3_multipart_parts.rs:1573-1620`). Proposal 0016 accepts this lock-up for *crashed* parts (F11a: `0016:2581`, `:2860`, "the client must Abort to recover"). Here, though, the gateway is alive and knows the attempt failed, and the new 30 s idle bound makes the case easy to reach: a flaky client or SDK retries can burn 16 slots over a long upload. The alternative is core running its live-session compensation for a body failure the gateway saw, which is #932/#933/#927 scope, not #669. So a human has to choose: accept this, limit the brief's usability claim, and document it in `06-runtime-view.md`; or open a core issue.
- [ ] **ListParts' second session read is untested.** `crates/server/src/multipart.rs:409-414` reads the session again after the `psum:` scan, so a teardown that runs during the scan never shows a partial part set (the claim at `:96-98`). **Mutant I ran:** with those six lines deleted, all 23 tests in `s3_multipart_parts` still pass. Fix: add one test where the session moves to `Aborting` between the first read and the second (the file's `Watched` wrapper already intercepts reads, `:286-290`, `:387-406`) and assert `404 NoSuchUpload`. Or drop the claim.
- [ ] **Triage of T4's 6 blocking findings: 4 of them can't happen in the shipped binary.** (a) The three `store_topology` drain findings (`crates/server/src/multipart.rs:513-523`) are correct as logic. `placement(9)` registers exactly 9 servers, so one drain record leaves 8 domains, fewer than the 9 a chunk needs, and staging stops with `Stop::Placement`, which answers 500 (`stage.rs:1129-1136`). But nothing in the shipped binary writes a drain record (`desired:dserver:`): the only writer is `wyrd_custodian::set_lifecycle` (`crates/custodian/src/desired_state.rs:143`), and only tests call it. Single PUT uses the same identity placement (`crates/core/src/write.rs:182-185`). So the bug stays hidden until a drain command ships. Fix it or track it, but it is not a live failure. (b) The RS(200,40) `MAX_PART_CHUNKS` finding: `Gateway::with_durability` (`crates/server/src/lib.rs:245`) has no non-test caller, so the S3 role always runs RS(6,3). (c) Clock check before state check (`multipart.rs:321`): reachable only with a planted record, because every session this tree creates is stamped `WALL_CLOCK_SOURCE` (`multipart.rs:232`). Moving the check below core's state answer is cheap, but it fixes nothing that can happen today. (d) The listings read their body with no time limit (`crates/gateway-s3/src/multipart.rs:266` → `bulk_delete.rs:79-90`). That is real, but the whole front door already has this gap: `axum::serve` runs with no request or body timeout (`crates/gateway-s3/src/lib.rs:305`), and PUT, DeleteObjects, Create and Abort already read bodies this way. Under the rubric's *Out of scope* rule, decline it with an issue reference rather than fix it here.
- [ ] `crates/server/src/multipart.rs:519`: `store_topology` builds staging's entire topology from `placement(k + m)`, which describes one chunk's destinations, not the available fleet. With RS(6,3) over ten servers, draining any of the first nine leaves staging only eight candidates even though nine eligible servers remain; UploadPart fails with `InsufficientDomains`/`500 InternalError`. Supply the full fleet topology before staging excludes draining servers. Add coverage with a spare server and a drain record.
- [ ] `crates/server/src/multipart.rs:343`: the adapter combines configurable `part.scheme` with the fixed RS(6,3)-sized `MAX_PART_CHUNKS`. A gateway configured through `with_durability` for RS(200,40) can stage 158 chunks whose placement arrays alone encode to 134,458 bytes, exceeding the 100,000-byte metadata-value ceiling before other fields. This reaches backend failure after staging instead of the promised `EntityTooLarge` refusal. Reuse `max_chunkref_bytes_for` and `value_chunk_capacity` (`crates/core/src/multipart/knobs.rs:55`, `:81`) to bound admission, or reject unsupported configurations before accepting parts; cover a wider scheme.
- [ ] `crates/gateway-s3/src/multipart.rs:263`: the newly served ListParts and ListMultipartUploads paths enter `intact_body`, whose `buffer_capped(...).await` has no deadline. The byte cap bounds memory but cannot finish a stalled body, and the router installs no request timeout. Consequently either listing can retain its handler indefinitely, contrary to await discipline. Bound this body-validation phase and return a client timeout without entering the listing seam; keep commit settlement outside that timeout.
- [ ] `crates/server/src/multipart.rs:321`: the foreign-clock check runs before the session-state refusal. An Aborting, Completed, or Completing session carrying another clock source therefore answers `500 InternalError` and raises an alarm instead of `404 NoSuchUpload`, even though no part timestamps could be written. Apply the existing state decision (`crates/core/src/multipart/answers.rs:523`) before checking clock ownership, and cover a non-Open foreign-clock session alongside the existing Open-session test.
- [ ] **The newly served listings have an unbounded request-body wait.** `crates/gateway-s3/src/multipart.rs:175` and `crates/gateway-s3/src/multipart.rs:182` route ListParts and ListMultipartUploads through `intact_body` at `crates/gateway-s3/src/multipart.rs:266`. Its read at `crates/gateway-s3/src/multipart.rs:468` reaches `buffer_capped`, whose stream wait has no deadline (`crates/gateway-s3/src/bulk_delete.rs:82`); the router supplies no enclosing timeout (`crates/gateway-s3/src/lib.rs:299`). An authenticated client whose listing body stalls can therefore retain the handler and connection indefinitely. The 4 KiB cap limits bytes, not retention time. These routes previously returned 501 before reading a body; this finding concerns their newly exposed wait. This weakens resource-exhaustion protection at **§14.4 Gateway / Denial of service** and **§14.5 Write-path DoS / resource exhaustion**. Bound the body-read phase and add the missing **§14.6** abuse-case regression for both listings: a stalled body must time out, release request resources, and never reach the gateway seam.
- [ ] C5 surviving mutants on the bundle diff (cargo mutants --in-diff) unverifiable — gate exceeded its 7200s timeout
- [ ] settled round INTERRUPTED before its re-review and SUMMARY finished — `pdca run <id>` completes it
- [ ] T4 batched multi-pass rubric review (3x codex, union, triaged) FAILED (gating) — review-branch: 6 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_669/review-b
- [ ] **The payload-integrity guarantee exceeds its oracle and conflicts with streaming.** `brief.md:28-30` promises “nothing is staged (ListParts unchanged),” and `brief.md:89-92` repeats that mismatched payloads stage nothing, while `brief.md:95-96` requires streaming without whole-part buffering. Core writes full chunks before reaching EOF (`crates/core/src/multipart/stage.rs:2098-2115`); `ListParts` exposes only **committed** parts (`crates/gateway-core/src/lib.rs:810`). Even the cited plain-PUT behavior checks the digest after writing temporary chunks (`crates/server/src/lib.rs:418-443`). Thus ListParts can remain unchanged while staging has occurred. Revise B and the invariant to require no part commit/replacement on mismatch, explicitly allowing tracked temporary residue; use a multi-chunk mismatch to exercise that boundary. Literal zero staging would require a different ingestion design outside the stated scope.
- [ ] **The scope omits existing assertions that contradict the new behavior.** The criterion and `Test file` name only the new suite (`brief.md:17`, `:109`), while the listed scope mentions production code, docs and matrix updates (`brief.md:93-107`). On the supplied target, `crates/server/tests/s3_multipart_routing.rs:703-710` requires these three operations to return `501`; `crates/server/tests/multipart_gateway_seam.rs:109-111` invokes checks requiring their real adapter methods to return `NotImplemented` (`:159-166`, `:188-203`). Its sentinel also requires zero multipart dispatches (`:389-403`). Add explicit scope to reconcile the affected assertions on the assembled #668 base and run both existing suites alongside the new suite, retaining malformed-query and no-object-fallthrough coverage. Passing the new file alone does not resolve these incompatible contracts; do not assume #668 removes assertions for operations this child owns.
- [ ] size backstop — this slice is behaving oversized: production logic is 163 KB, tests 121 KB (threshold 150 KB of logic); patch touches 18 production file(s), 9 test file(s) (threshold 15 production files); the mutation gate ran out its timeout on the bundle diff. Recommend answering `iterate-plan` at sign-off and authoring the split in the re-plan (`pdca split`), rather than `iterate-do`: a slice that is too big yields implementation-shaped findings every round, and splitting authors briefs, which is Plan's beat.
- [ ] **The placement fleet that `store_topology` builds makes any drain record either do nothing or stop all multipart uploads.** `crates/server/src/multipart.rs:482-492` builds the topology from `chunks.placement(fragments)`. No production store overrides that method, so it returns the default identity list `0..k+m` (`crates/traits/src/lib.rs:1208-1210`), and each entry gets its own made-up failure domain. Staging removes every server that has a `desired:dserver:` record before it places (`crates/core/src/multipart/stage.rs:1517-1520`). Under the default RS(6,3) (`crates/server/src/lib.rs:57`), a drain record for any id in 0..=8 leaves 8 domains for 9 fragments. The result is `Stop::Placement`, so every UploadPart in the deployment answers 500. Meanwhile single PUT ignores drain records and keeps writing to that server. A drain of any id ≥ 9 has no effect at all. This is latent today: only `custodian::desired_state::set_lifecycle` (`crates/custodian/src/desired_state.rs:143-151`) writes such records, and nothing shipped calls it. The open question is whether UploadPart should place on the real fleet, which is a scope and architecture decision, not a builder fix.

## 7. Proven / not proven
- Proven by which oracle: gates overall = fail (stub oracles).
- Unproven / needs manual run: anything flagged in §6.

## 8. Ready-to-ship attachments
- patch.diff
- tracker-comment.md     (ALWAYS, every tracker item)
- build-notes.md         (builder rationale — for the human, not the reviewer)

## 9. Check sign-off                     ← human completes Check here
- Disposition confirmed / overridden:
- Outcome: iterated-to-Plan
- Iteration delta (if iterating): Slice is oversized (167 KB logic / 18 production files, grew 37% in one round) and findings keep coming each round; re-slice rather than rebuild. Split per sizing.json into three children: 1. aws-chunked decoder fix (transport end-of-body, cancel on drop, progress signal) as a prerequisite child on streaming.rs, tested through PutObject or at the decoder level; relax "single-PUT behaviour is out of scope" for it. 2. ListMultipartUploads on its own (seam body, router arm, XML, pagination, unencodable-key fix, its runtime-view section, matrix row and migrated-suite rows). 3. UploadPart with ListParts kept together. Carry forward: a failed part body keeps its slot (core stage.rs:619-620), so 16 failures wedge a live upload with 503 SlowDown; this breaks the "session stays usable" promise. Raise a core issue for slot release on a gateway-seen body failure, and either sequence it before the UploadPart child or narrow that child's usability claim. Add a test for ListParts' second session read. Fix the clock-check-before-state-check order (cheap). Drain topology, wide-scheme part cap and the listing/gateway body timeout are latent in the shipped binary: track them as follow-up issues, not in-scope work.
- By / date: Eduard Ralph / 2026-12-10

## 10. Act candidates (hints for the next Act review)
- Plan advisory: 2 finding(s); brief revised: yes (plan-advisory-*.md)
- (empty is the common case)
