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
- C4 per-fix red->green: this patch's test red pre-fix, green post-fix: pass — run-verify.sh: PASS — red without the fix, green with it (17 test(s) ran red).
- C4 diff coverage: changed lines executed by the patch's tests: fail — diff coverage not measured — patch.diff does not apply on origin/main
- C5 surviving mutants on the bundle diff (cargo mutants --in-diff): pending — deferred to the settled round (rounds = "settled")

## 4. Conformance (Check — stack)
- T1 Structure: none — (no gate configured)
- T2 Shape: none — (no gate configured)
- T3 Runtime: none — (no gate configured)
- T4 batched multi-pass rubric review (3x codex, union, triaged): fail — review-branch: 10 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_669/review-
- T4 contribution artifacts complete (user-impact opener + tracker id in both): deferred — pr-description.md not drafted yet — the substantive T4 audit of the contribution artifacts runs at publish
- T4 tikv feature compiles (crate + server selection arms): pass —     Finished `dev` profile [unoptimized + debuginfo] target(s) in 13.91s
- T5 Judgment: none — reviewer + human sign-off
- T5 judgment: → see §5.

## 5. Advisory review (artifact-only, decorrelated)
Reviewer ran without build-notes.md. Summary:

Advisory review of #669’s S3 UploadPart, ListParts and ListMultipartUploads: the specified red→green reproduces, but five implementation concerns remain.

| Item | Verdict | Basis |
|------|---------|-------|
| C1 Spec | PASS | The intended client outcomes, refusal semantics, cancellation ownership and exclusions are falsifiable; the required in-process environment is available (`brief.md:17`, `brief.md:71`, `brief.md:102`). |
| C2 Reproduction (red pre-fix) | PASS | Stashing production changes while retaining the new test file produced 17 assertion failures, including the base’s 501 responses; compilation succeeded (`reviewer-red.log:262`, `reviewer-red.log:415`). |
| C3 Change | PASS | The change stays within the three requested verbs and their supporting ownership, documentation and capability migrations; Complete remains excluded (`crates/gateway-s3/src/multipart.rs:150`, `crates/gateway-s3/src/multipart.rs:194`, `crates/validate/src/matrix.rs:312`). |
| C4 Verification (red→green) | PASS | Restoring the patch produced 17/17 passing tests and passing migrated suites; full-CI and coverage limitations are distinguished below from patch defects (`reviewer-green.log:47`, `reviewer-ci.log:2593`, `reviewer-ci.log:4158`). |
| C5 Causal adequacy | NEEDS-HUMAN [impl] | Repair whole-request acceptance and resumable pagination before claiming the invariant holds: decoded EOF need not establish transport EOF, and a truncated upload listing can omit its key marker (findings 1–2; `crates/gateway-s3/src/multipart.rs:375`, `crates/gateway-s3/src/multipart_listing.rs:303`). |
| T1 Structure | PASS | The narrow gateway seam remains intact; concrete storage and commit ownership stay in the composition root, with no new crate or shared mutable global (`crates/server/src/multipart.rs:262`, `crates/server/src/lib.rs:871`, `reviewer-ci.log:4338`). |
| T2 Shape | PASS | The part remains streamed, listings use a separate wire module, and the 76,837-byte acceptance suite fits the brief’s approximate test-size budget (`crates/server/src/multipart.rs:318`, `crates/gateway-s3/src/multipart_listing.rs:101`, `brief.md:165`). |
| T3 Runtime | FAIL | The new body deadline measures decoded-chunk delivery, and dropping that stream does not cancel its decoder helper; valid slow transfers can fail while stalled helpers retain resources (findings 3–4; `crates/server/src/multipart.rs:313`, `crates/gateway-s3/src/streaming.rs:204`). |
| T4 Contribution | NEEDS-HUMAN | Confirm prior-art and review dispositions before sign-off: all affected paths were searched, but the synthetic history and PR-text matches cannot establish exhaustive merged/rejected-work coverage; the frozen batch remains red with no recorded rejections (`reviewer-prior-art.txt:24`, `reviewer-prior-art.txt:52`, `gate-logs/T4-batch-review.log:13`). |
| T5 Judgment | NEEDS-HUMAN [impl] | Enforce and test the session’s clock ownership before staging; checking only target identity permits wall-clock stamps under a foreign session clock, contrary to the per-writer contract (finding 5; `crates/server/src/multipart.rs:289`, `docs/design/proposals/draft/0016-multipart-commit-protocol.md:1974`). |
| Validation — fitness-to-purpose | NEEDS-HUMAN | Approve this child’s limited client surface and establish the #625/#633 delivery and deployed-reaper prerequisites; in-process success does not establish that deployment, and #625 remains open despite merged reaper-related work (`brief.md:152`, `reviewer-prior-art.txt:55`). |

The five findings below are independently grounded by source inspection. They are five distinct concerns, not ten: the frozen batch repeats the pagination, idle-deadline and decoder-lifetime findings. The passing suite does not establish that these uncovered cases are safe; no separate failing runtime reproduction of these findings is claimed. Source paths below are relative to `$PDCA_TARGET`; evidence paths are relative to this review directory.

1. **FAIL — Part acceptance does not establish complete HTTP-body delivery.** The new streaming arm trusts the shared decoder’s end-of-stream (`crates/gateway-s3/src/multipart.rs:375`). Its no-trailer terminal branch checks decoded length and returns without checking the underlying stream’s completion (`crates/gateway-s3/src/streaming.rs:426`), unlike the trailer branch’s final read (`crates/gateway-s3/src/streaming.rs:563`). Consequently, a transport-level incomplete-body error need not reach staging before it commits. Require successful transport completion as part of acceptance and cover that boundary; this is the rubric’s declared-length requirement (`AGENTS.md:177`).

2. **FAIL — A successful truncated listing can lack a usable continuation key.** For an accepted key that XML 1.0 cannot represent, `UploadsQuery::text` returns `None` (`crates/gateway-s3/src/multipart_listing.rs:264`, `crates/gateway-s3/src/multipart.rs:543`). The response omits both the upload’s key and, when it is the last entry, `NextKeyMarker`, while retaining `IsTruncated=true` (`crates/gateway-s3/src/multipart_listing.rs:303`, `crates/gateway-s3/src/multipart_listing.rs:319`). An upload-id marker alone is ignored (`crates/gateway-s3/src/multipart_listing.rs:233`), so clients cannot reliably advance. Preserve a usable identity/continuation or explicitly refuse an unrepresentable response; silent omission is not a successful listing.

3. **FAIL — The idle deadline can reject a transfer that is making progress.** The adapter gives staging a 30-second body-idle interval (`crates/server/src/multipart.rs:150`, `crates/server/src/multipart.rs:313`), but its stream produces verified, complete decoded chunks. The decoder buffers a chunk before yielding it (`crates/gateway-s3/src/streaming.rs:387`), while staging’s deadline runs from the beginning of that decoded read (`crates/core/src/multipart/stage.rs:2084`). A valid chunk arriving continuously for longer than the interval is therefore treated as idle. Measure inactivity at transport progress, preserving the requirement never to cancel an already-sent commit.

4. **FAIL — The decoder helper is not owned by the returned stream.** `decode` discards its spawned task handle and returns only a channel receiver (`crates/gateway-s3/src/streaming.rs:204`, `crates/gateway-s3/src/streaming.rs:221`). Receiver disappearance is noticed only on a subsequent send; a decoder awaiting source input has no cancellation branch (`crates/gateway-s3/src/streaming.rs:309`). The new staging timeout can therefore end an upload without ending its body-reading helper. Tie helper cancellation to stream lifetime. This concerns the decoder helper, not the deliberately detached commit-owning task whose survival the acceptance test verifies (`crates/server/tests/s3_multipart_parts.rs:1915`).

5. **FAIL — UploadPart ignores the session’s clock source before writing session-scoped timestamps.** The target lookup returns a full session, but UploadPart reduces it to presence (`crates/server/src/multipart.rs:289`); staging then uses `PartRuntime`’s wall clock (`crates/server/src/multipart.rs:786`). No comparison with the session’s recorded source occurs. This breaks the inheritance assumption under which the reaper interprets part and slot stamps. Proposal 0016 explicitly requires every timestamp-writing operation to compare its source and refuse/alarm on mismatch (`docs/design/proposals/draft/0016-multipart-commit-protocol.md:1966`). Add the admission check and a foreign-clock regression. This is the new writer’s responsibility, distinct from #670’s restored-image gate.

The verification evidence supports the requested functionality, with two infrastructure caveats:

- **Independent red→green: PASS.** On synthetic base `e3494e6` representing `f3bca219dcfb3ea62eccba925e7c4ef96b1b9a8a`, `git stash` retained the untracked acceptance test while reverting production. `cargo test --offline --locked -p wyrd-server --test s3_multipart_parts` compiled and failed all 17 tests by assertion. After `git stash pop`, all 17 passed. The seam, routing and durability-gate suites added 19 passing tests (`reviewer-red.log:415`, `reviewer-green.log:17`, `reviewer-green.log:24`, `reviewer-green.log:47`, `reviewer-green.log:64`). The patch remains applied; a final reverse-apply check succeeded.
- **CI rerun: snapshot caveat, not a patch failure.** `cargo xtask ci` ran spelling, docs lint/render, format, clippy, build, workspace tests, conformance and DST. The required gateway routing test and validate smoke suite passed (`reviewer-ci.log:2593`, `reviewer-ci.log:4158`). The aggregate was red because this synthetic repository lacks the `.github/advisory-db` gitlink: its index test failed and the advisory-pin step could not run (`reviewer-ci.log:4315`, `reviewer-ci.log:4997`; the unchanged test reads the index at `xtask/tests/advisory_db.rs:65`). Later workspace tests and the local advisory audit are not claimed as executed. The frozen original-worktree log does show the pinned audit and complete CI passing (`gate-logs/C4-ci.log:4949`, `gate-logs/C4-ci.log:5653`). Both TiKV feature-clippy commands independently passed (`reviewer-tikv.log:102`, `reviewer-tikv.log:201`).
- **Diff coverage: unmeasured.** The frozen gate failed while applying the bundle to `origin/main`, before measurement (`gate-logs/C4-diff-cov.log:10`). This is a gate-base compatibility caveat, not evidence that the supplied, successfully compiled target is stale or that the patch cannot compile.
- **External tools: satisfied in the evidence.** Both `typos` and the real docs renderer ran successfully in the independent CI invocation (`reviewer-ci.log:2`, `reviewer-ci.log:7`); neither was replaced by a shim or code-read. The accepted test environment uses the specified in-memory redb backend and real filesystem chunk store.

Contribution and human decisions remain explicit:

- **T4-batch-review: FAIL as recorded.** Its log contains ten entries, no recorded rejections, and the five distinct concerns above (`gate-logs/T4-batch-review.log:13`). This advisory report does not override the deterministic gate.
- **T4-contribution: N/A.** The contribution artifacts are absent by design at Check; their substantive audit must rerun at publish (`gate-logs/T4-contribution.log:10`). This creates no human-clearance item.
- **C5-mutants: pending, no result claimed.** The configured run is scheduled for the settled round (`check-gates.json:65`); it supplies no mutation-adequacy evidence here.
- **Prior art: NEEDS-HUMAN.** Path-filtered local history and closed-PR searches were performed for all 21 affected paths. They found merged precedents, including the seam/routing work, and closed-unmerged PR #647; the target contains only one synthetic commit and the remote searches match PR text, not complete changed-file history. Confirm the relevant historical dispositions rather than treating an empty search as proof of absence (`reviewer-prior-art.txt:24`, `reviewer-prior-art.txt:29`, `reviewer-prior-art.txt:52`).
- **Fitness and delivery: NEEDS-HUMAN.** The dependency investigation found [#625](https://github.com/getwyrd/wyrd/issues/625) open and [#633](https://github.com/getwyrd/wyrd/issues/633) closed, with merged reaper-related PRs #1082, #1097, #1102 and #1103. Issue state alone does not establish fulfillment of the brief’s merge obligation; confirm the split delivery and the reaper operating over the same store before sign-off (`reviewer-prior-art.txt:54`, `brief.md:152`). Complete and the restored-image gate remain #670’s scope. Existing DST deferrals to #660/#665 remain settled (`crates/core/src/multipart/commit.rs:359`, `crates/core/src/multipart/stage.rs:201`).

The C5 capability-probe smell-test found no new probe masking a load-time cause: the existing deployment declaration gate is extended to the newly served verbs. No separate contested-root-cause finding is raised.
<!-- pdca:leaf-complete -->

### Advisory — adversary

# Adversarial review — #669 (UploadPart, ListParts, ListMultipartUploads)

Verdict: the main legs hold up, but one of the three UploadPart payload paths is untested. A mutant that breaks it passes every suite (proved below). Two smaller defects come from the new adapter code. The rest of what I attacked held.

## Refutations

- NEEDS-HUMAN [impl] — **The aws-chunked and `UNSIGNED-PAYLOAD` arms of UploadPart are run by no test.** `crates/gateway-s3/src/multipart.rs:374-411` has three payload arms. Every SDK call in the new file sends `ByteStream::from(Vec)` (`crates/server/tests/s3_multipart_parts.rs:627`, `:1313`). aws-sdk-s3 1.161 treats that as an in-memory body: it signs it as one hash and sends the CRC32 as a header (`http_request_checksum.rs`, `modify_before_signing`: `body().bytes()` is `Some`). Every hand-built request goes through `send_signed` with a real digest (`:732-776`). So only the `Signed` arm runs. **Mutant I ran:** in a scratch copy I replaced `crates/gateway-s3/src/multipart.rs:375` (`let decoded = streaming::decode(raw, ctx);`) with `let _ = ctx; let decoded = raw;`. That commits the raw aws-chunked framing as the part bytes. Results: `s3_multipart_parts` 17/17 pass, `s3_multipart_routing` 11/11 pass, `multipart_gateway_seam` passes, `wyrd-gateway-s3 --lib` 102/102 pass. aws-chunked is what stock tools send when they stream a file (aws-cli, boto3 `upload_file`, `ByteStream::from_path`). So the most common real UploadPart could store framing bytes and nothing would catch it. No gate measured this: C4-diff-cov never ran ("patch.diff does not apply on origin/main") and C5 mutants were deferred. Fix: add one signed aws-chunked UploadPart (ETag is the SHA-256 of the *decoded* bytes; ListParts size is the decoded length) and one `UNSIGNED-PAYLOAD` UploadPart. Ideally also a tampered chunk signature that must answer `403 SignatureDoesNotMatch` and leave ListParts unchanged. The PUT tests already have an aws-chunked request builder (`crates/gateway-s3/src/tests/routing.rs:195-240`).

- NEEDS-HUMAN [impl] — **A client that stalls mid-part gets `500 InternalError`, logged as a gateway fault.** `upload_part_answer` (`crates/server/src/multipart.rs:511-526`) unwraps only `Stop::Body`. `Stop::BodyIdle` falls through to `Err(Box::new(err))`. `classify` (`crates/gateway-s3/src/error.rs:217-290`) only checks the error's outer type, so it answers `500 InternalError`. `gateway_error_response` (`error.rs:161-178`) then logs it at the error level, which `error.rs:164-171` reserves for failures that are "us". Concrete case: send the head and half the body, then pause 31 s (`PART_BODY_IDLE_MILLIS`, `crates/server/src/multipart.rs:142-150`). S3 answers that with `400 RequestTimeout`. Map `BodyIdle` to a client-fault `GatewayError` in the adapter (for example `LengthMismatch` → `400 IncompleteBody`, or a new variant).

- NEEDS-HUMAN [human] — **The placement fleet that `store_topology` builds makes any drain record either do nothing or stop all multipart uploads.** `crates/server/src/multipart.rs:482-492` builds the topology from `chunks.placement(fragments)`. No production store overrides that method, so it returns the default identity list `0..k+m` (`crates/traits/src/lib.rs:1208-1210`), and each entry gets its own made-up failure domain. Staging removes every server that has a `desired:dserver:` record before it places (`crates/core/src/multipart/stage.rs:1517-1520`). Under the default RS(6,3) (`crates/server/src/lib.rs:57`), a drain record for any id in 0..=8 leaves 8 domains for 9 fragments. The result is `Stop::Placement`, so every UploadPart in the deployment answers 500. Meanwhile single PUT ignores drain records and keeps writing to that server. A drain of any id ≥ 9 has no effect at all. This is latent today: only `custodian::desired_state::set_lifecycle` (`crates/custodian/src/desired_state.rs:143-151`) writes such records, and nothing shipped calls it. The open question is whether UploadPart should place on the real fleet, which is a scope and architecture decision, not a builder fix.

## Reviewer findings I checked (already blocking in T4, so not repeated as NEEDS-HUMAN)

- Confirmed `crates/gateway-s3/src/multipart_listing.rs:303-309`. When a key holds a character XML 1.0 can't carry (for example `%01`), a truncated page drops `<NextKeyMarker>` but still sends `<NextUploadIdMarker>`. `UploadsQuery::parse` ignores `upload-id-marker` without `key-marker` (`:235`), so a paginator asks for page 1 again forever.
- Confirmed the clock-source point. Core's Complete refuses a session whose `clock_source` differs (`crates/core/src/multipart/complete.rs:969`). UploadPart reads the session (`crates/server/src/multipart.rs:289`) and stamps wall-clock leases without that check, and staging has no such check either.
- The "aws-chunked terminator without raw EOF" item comes from the shared decoder (`crates/gateway-s3/src/streaming.rs:421-431`), which object PUT has used since before this patch. The terminal chunk is signed, which limits the harm. I'd decline it as out of scope for #669, with an issue reference.

## Attempted and could not refute

- **Red→green evidence** (`gate-logs/C4-verify.log`): all 17 tests fail on the base with the exact `501 NotImplemented` (or, for (H), "no part commit held"), and all pass with the fix. The mutant run's 17/17 green on a build that differs from the patch in one line confirms the green side.
- **(B) payload mismatch** drives the real router and staging. It asserts at least 4 `sidx:` intents land before the digest is known, zero part commits, and an unchanged ListParts. Removing `PayloadChecked` would turn it red.
- **(H) drop test**: an inline (not spawned) core call would log `HeldDropped`, and `release.send` would fail. So the test tells a detached task from a cancelled one.
- Copy-source refusal before the gate with zero store calls; the target and alias checks; ListParts re-reading the session after its scan; key-marker-only resume; and the migrated routing, seam and smoke rows all keep their `400`s and encoded selectors.

<!-- pdca:leaf-complete -->

### Advisory — code-review

- NEEDS-HUMAN [impl] — **UploadPart can commit before the raw request body is complete.** `crates/gateway-s3/src/multipart.rs:375` passes the decoder directly to staging. The no-trailer decoder returns clean EOF at its logical terminator without establishing transport EOF (`crates/gateway-s3/src/streaming.rs:421`), so an incomplete declared `Content-Length` can go undetected before a part is committed or replaced. Require raw-body completion before exposing successful decoded EOF; cover this on the new UploadPart path.

- NEEDS-HUMAN [impl] — **Stopping staging does not cancel its decoder helper.** At `crates/gateway-s3/src/multipart.rs:375`, the decoded stream owns only a receiver; `decode` discards its task handle (`crates/gateway-s3/src/streaming.rs:204`). When the new staging idle deadline expires, dropping that receiver does not interrupt a decoder awaiting raw input, leaving the helper and request resources alive. Give the decoder cancellation ownership on stream drop while preserving the separately owned core commit task.

- NEEDS-HUMAN [impl] — **The idle limit rejects uploads that are still making transport progress.** `crates/server/src/multipart.rs:313` applies the 30-second limit to decoded-stream reads. The decoder buffers a complete signed chunk before yielding (`crates/gateway-s3/src/streaming.rs:387`), so a valid chunk taking longer than 30 seconds to arrive is rejected even when bytes arrive continuously. Measure transport inactivity, or convey transport progress to the staging deadline, and cover a slow but progressing stream.

- NEEDS-HUMAN [impl] — **A truncated upload listing can omit its resume key.** At `crates/gateway-s3/src/multipart_listing.rs:303`, an accepted key containing an XML-incompatible character makes `asked.text` return `None` unless URL encoding was requested. The response still reports `IsTruncated=true` and emits `NextUploadIdMarker`, but omits both `NextKeyMarker` and the upload's `Key` (`crates/gateway-s3/src/multipart_listing.rs:322`). An upload-id marker alone is ignored, so pagination cannot advance. Return an explicit encoding-related error or otherwise preserve usable identifiers; do not silently omit them.

- NEEDS-HUMAN [impl] — **UploadPart writes timestamps without checking the session's clock source.** `crates/server/src/multipart.rs:289` discards the returned session after checking its target, then stages and commits using the wall-clock runtime. A session created under another source therefore acquires slot, lease and part timestamps from a different epoch while retaining its original source tag. Preserve the session and reject/alarm on a mismatch with `WALL_CLOCK_SOURCE` before reservation, as required by `docs/design/proposals/draft/0016-multipart-commit-protocol.md:1974`.

No separate actionable reuse, simplification or efficiency finding. This was a static review against the target source. Frozen evidence reports CI passing and all 17 new integration tests passing with the patch and failing without it; diff coverage was unavailable because the patch did not apply on origin/main. No builds or tests were rerun.

<!-- pdca:leaf-complete -->

### Advisory — security-review

Assets: bulk chunk data, metadata/namespace, commit point and staging leases; boundaries: Internet → S3 gateway (L1), gateway → metadata/storage, and bucket/key target isolation.

- NEEDS-HUMAN [impl] — **UploadPart's idle timeout leaves the decoder helper alive.** `crates/gateway-s3/src/multipart.rs:375` passes a spawned decoder's receiver into staging, whose new deadline is configured at `crates/server/src/multipart.rs:313`. On timeout, staging drops that receiver, but `crates/gateway-s3/src/streaming.rs:204` discards the helper's task handle; receiver closure is checked only after `decoder.next_chunk().await` returns. A stalled body can therefore retain the helper, its buffered bytes and transport resources after the upload has already failed. This undermines **§14.5 Write-path DoS / resource exhaustion** at L1. Make dropping the decoded stream cancel its helper while preserving the separately owned commit task. Missing abuse-case coverage (§14.6): assert that an idle UploadPart releases the decoder and raw body when staging stops, with no part committed.

- NEEDS-HUMAN [impl] — **The new streaming UploadPart path can commit before HTTP body completion is established.** `crates/gateway-s3/src/multipart.rs:375` trusts decoder completion as the part's end. For the no-trailer variant, `crates/gateway-s3/src/streaming.rs:427` checks decoded length and returns EOF without establishing raw-body EOF. Consequently, an incomplete declared `Content-Length` or trailing bytes can escape validation while a part is committed or replaced. The new caller exposes this existing decoder behavior on a write operation that previously refused requests. This weakens validation at **§14.2 Internet / L1** and the integrity boundary in **§14.4 Gateway / Tampering**. Require clean transport completion before permitting the part commit. Missing abuse-case coverage (§14.6): malformed transport completion in this streaming mode must fail and leave the prior part unchanged; the digest-mismatch test at `crates/server/tests/s3_multipart_parts.rs:1400` does not exercise it.

Read-only review; no builds or tests run. Frozen evidence reports CI passing and all 17 new integration tests passing, but diff coverage was not measured. The findings above are source-grounded and remain advisory.
<!-- pdca:leaf-complete -->

## 6. NEEDS-HUMAN — items the human must clear before sign-off
- [ ] C5 Causal adequacy — Repair whole-request acceptance and resumable pagination before claiming the invariant holds: decoded EOF need not establish transport EOF, and a truncated upload listing can omit its key marker (findings 1–2; `crates/gateway-s3/src/multipart.rs:375`, `crates/gateway-s3/src/multipart_listing.rs:303`).
- [ ] T4 Contribution — Confirm prior-art and review dispositions before sign-off: all affected paths were searched, but the synthetic history and PR-text matches cannot establish exhaustive merged/rejected-work coverage; the frozen batch remains red with no recorded rejections (`reviewer-prior-art.txt:24`, `reviewer-prior-art.txt:52`, `gate-logs/T4-batch-review.log:13`).
- [ ] T5 Judgment — Enforce and test the session’s clock ownership before staging; checking only target identity permits wall-clock stamps under a foreign session clock, contrary to the per-writer contract (finding 5; `crates/server/src/multipart.rs:289`, `docs/design/proposals/draft/0016-multipart-commit-protocol.md:1974`).
- [ ] Validation — fitness-to-purpose — Approve this child’s limited client surface and establish the #625/#633 delivery and deployed-reaper prerequisites; in-process success does not establish that deployment, and #625 remains open despite merged reaper-related work (`brief.md:152`, `reviewer-prior-art.txt:55`).
- [ ] **The aws-chunked and `UNSIGNED-PAYLOAD` arms of UploadPart are run by no test.** `crates/gateway-s3/src/multipart.rs:374-411` has three payload arms. Every SDK call in the new file sends `ByteStream::from(Vec)` (`crates/server/tests/s3_multipart_parts.rs:627`, `:1313`). aws-sdk-s3 1.161 treats that as an in-memory body: it signs it as one hash and sends the CRC32 as a header (`http_request_checksum.rs`, `modify_before_signing`: `body().bytes()` is `Some`). Every hand-built request goes through `send_signed` with a real digest (`:732-776`). So only the `Signed` arm runs. **Mutant I ran:** in a scratch copy I replaced `crates/gateway-s3/src/multipart.rs:375` (`let decoded = streaming::decode(raw, ctx);`) with `let _ = ctx; let decoded = raw;`. That commits the raw aws-chunked framing as the part bytes. Results: `s3_multipart_parts` 17/17 pass, `s3_multipart_routing` 11/11 pass, `multipart_gateway_seam` passes, `wyrd-gateway-s3 --lib` 102/102 pass. aws-chunked is what stock tools send when they stream a file (aws-cli, boto3 `upload_file`, `ByteStream::from_path`). So the most common real UploadPart could store framing bytes and nothing would catch it. No gate measured this: C4-diff-cov never ran ("patch.diff does not apply on origin/main") and C5 mutants were deferred. Fix: add one signed aws-chunked UploadPart (ETag is the SHA-256 of the *decoded* bytes; ListParts size is the decoded length) and one `UNSIGNED-PAYLOAD` UploadPart. Ideally also a tampered chunk signature that must answer `403 SignatureDoesNotMatch` and leave ListParts unchanged. The PUT tests already have an aws-chunked request builder (`crates/gateway-s3/src/tests/routing.rs:195-240`).
- [ ] **A client that stalls mid-part gets `500 InternalError`, logged as a gateway fault.** `upload_part_answer` (`crates/server/src/multipart.rs:511-526`) unwraps only `Stop::Body`. `Stop::BodyIdle` falls through to `Err(Box::new(err))`. `classify` (`crates/gateway-s3/src/error.rs:217-290`) only checks the error's outer type, so it answers `500 InternalError`. `gateway_error_response` (`error.rs:161-178`) then logs it at the error level, which `error.rs:164-171` reserves for failures that are "us". Concrete case: send the head and half the body, then pause 31 s (`PART_BODY_IDLE_MILLIS`, `crates/server/src/multipart.rs:142-150`). S3 answers that with `400 RequestTimeout`. Map `BodyIdle` to a client-fault `GatewayError` in the adapter (for example `LengthMismatch` → `400 IncompleteBody`, or a new variant).
- [ ] **The placement fleet that `store_topology` builds makes any drain record either do nothing or stop all multipart uploads.** `crates/server/src/multipart.rs:482-492` builds the topology from `chunks.placement(fragments)`. No production store overrides that method, so it returns the default identity list `0..k+m` (`crates/traits/src/lib.rs:1208-1210`), and each entry gets its own made-up failure domain. Staging removes every server that has a `desired:dserver:` record before it places (`crates/core/src/multipart/stage.rs:1517-1520`). Under the default RS(6,3) (`crates/server/src/lib.rs:57`), a drain record for any id in 0..=8 leaves 8 domains for 9 fragments. The result is `Stop::Placement`, so every UploadPart in the deployment answers 500. Meanwhile single PUT ignores drain records and keeps writing to that server. A drain of any id ≥ 9 has no effect at all. This is latent today: only `custodian::desired_state::set_lifecycle` (`crates/custodian/src/desired_state.rs:143-151`) writes such records, and nothing shipped calls it. The open question is whether UploadPart should place on the real fleet, which is a scope and architecture decision, not a builder fix.
- [ ] **UploadPart can commit before the raw request body is complete.** `crates/gateway-s3/src/multipart.rs:375` passes the decoder directly to staging. The no-trailer decoder returns clean EOF at its logical terminator without establishing transport EOF (`crates/gateway-s3/src/streaming.rs:421`), so an incomplete declared `Content-Length` can go undetected before a part is committed or replaced. Require raw-body completion before exposing successful decoded EOF; cover this on the new UploadPart path.
- [ ] **Stopping staging does not cancel its decoder helper.** At `crates/gateway-s3/src/multipart.rs:375`, the decoded stream owns only a receiver; `decode` discards its task handle (`crates/gateway-s3/src/streaming.rs:204`). When the new staging idle deadline expires, dropping that receiver does not interrupt a decoder awaiting raw input, leaving the helper and request resources alive. Give the decoder cancellation ownership on stream drop while preserving the separately owned core commit task.
- [ ] **The idle limit rejects uploads that are still making transport progress.** `crates/server/src/multipart.rs:313` applies the 30-second limit to decoded-stream reads. The decoder buffers a complete signed chunk before yielding (`crates/gateway-s3/src/streaming.rs:387`), so a valid chunk taking longer than 30 seconds to arrive is rejected even when bytes arrive continuously. Measure transport inactivity, or convey transport progress to the staging deadline, and cover a slow but progressing stream.
- [ ] **A truncated upload listing can omit its resume key.** At `crates/gateway-s3/src/multipart_listing.rs:303`, an accepted key containing an XML-incompatible character makes `asked.text` return `None` unless URL encoding was requested. The response still reports `IsTruncated=true` and emits `NextUploadIdMarker`, but omits both `NextKeyMarker` and the upload's `Key` (`crates/gateway-s3/src/multipart_listing.rs:322`). An upload-id marker alone is ignored, so pagination cannot advance. Return an explicit encoding-related error or otherwise preserve usable identifiers; do not silently omit them.
- [ ] **UploadPart writes timestamps without checking the session's clock source.** `crates/server/src/multipart.rs:289` discards the returned session after checking its target, then stages and commits using the wall-clock runtime. A session created under another source therefore acquires slot, lease and part timestamps from a different epoch while retaining its original source tag. Preserve the session and reject/alarm on a mismatch with `WALL_CLOCK_SOURCE` before reservation, as required by `docs/design/proposals/draft/0016-multipart-commit-protocol.md:1974`.
- [ ] **UploadPart's idle timeout leaves the decoder helper alive.** `crates/gateway-s3/src/multipart.rs:375` passes a spawned decoder's receiver into staging, whose new deadline is configured at `crates/server/src/multipart.rs:313`. On timeout, staging drops that receiver, but `crates/gateway-s3/src/streaming.rs:204` discards the helper's task handle; receiver closure is checked only after `decoder.next_chunk().await` returns. A stalled body can therefore retain the helper, its buffered bytes and transport resources after the upload has already failed. This undermines **§14.5 Write-path DoS / resource exhaustion** at L1. Make dropping the decoded stream cancel its helper while preserving the separately owned commit task. Missing abuse-case coverage (§14.6): assert that an idle UploadPart releases the decoder and raw body when staging stops, with no part committed.
- [ ] **The new streaming UploadPart path can commit before HTTP body completion is established.** `crates/gateway-s3/src/multipart.rs:375` trusts decoder completion as the part's end. For the no-trailer variant, `crates/gateway-s3/src/streaming.rs:427` checks decoded length and returns EOF without establishing raw-body EOF. Consequently, an incomplete declared `Content-Length` or trailing bytes can escape validation while a part is committed or replaced. The new caller exposes this existing decoder behavior on a write operation that previously refused requests. This weakens validation at **§14.2 Internet / L1** and the integrity boundary in **§14.4 Gateway / Tampering**. Require clean transport completion before permitting the part commit. Missing abuse-case coverage (§14.6): malformed transport completion in this streaming mode must fail and leave the prior part unchanged; the digest-mismatch test at `crates/server/tests/s3_multipart_parts.rs:1400` does not exercise it.
- [ ] C5 surviving mutants on the bundle diff (cargo mutants --in-diff) NEVER RAN — deferred to the settled round, which did not run on this patch; `pdca run <id>` runs it
- [ ] T4 batched multi-pass rubric review (3x codex, union, triaged) FAILED (gating) — review-branch: 10 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_669/review-
- [ ] **The payload-integrity guarantee exceeds its oracle and conflicts with streaming.** `brief.md:28-30` promises “nothing is staged (ListParts unchanged),” and `brief.md:89-92` repeats that mismatched payloads stage nothing, while `brief.md:95-96` requires streaming without whole-part buffering. Core writes full chunks before reaching EOF (`crates/core/src/multipart/stage.rs:2098-2115`); `ListParts` exposes only **committed** parts (`crates/gateway-core/src/lib.rs:810`). Even the cited plain-PUT behavior checks the digest after writing temporary chunks (`crates/server/src/lib.rs:418-443`). Thus ListParts can remain unchanged while staging has occurred. Revise B and the invariant to require no part commit/replacement on mismatch, explicitly allowing tracked temporary residue; use a multi-chunk mismatch to exercise that boundary. Literal zero staging would require a different ingestion design outside the stated scope.
- [ ] **The scope omits existing assertions that contradict the new behavior.** The criterion and `Test file` name only the new suite (`brief.md:17`, `:109`), while the listed scope mentions production code, docs and matrix updates (`brief.md:93-107`). On the supplied target, `crates/server/tests/s3_multipart_routing.rs:703-710` requires these three operations to return `501`; `crates/server/tests/multipart_gateway_seam.rs:109-111` invokes checks requiring their real adapter methods to return `NotImplemented` (`:159-166`, `:188-203`). Its sentinel also requires zero multipart dispatches (`:389-403`). Add explicit scope to reconcile the affected assertions on the assembled #668 base and run both existing suites alongside the new suite, retaining malformed-query and no-object-fallthrough coverage. Passing the new file alone does not resolve these incompatible contracts; do not assume #668 removes assertions for operations this child owns.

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
- Iteration delta (if iterating): Auto-iterate (round 1): rebuilding for the implementation-level findings — C5 Causal adequacy — Repair whole-request acceptance and resumable pagination before claiming the invariant holds: decoded EOF need not establish transport EOF, and a truncated upload listing can omit its key marker (findings 1–2; `crates/gateway-s3/src/multipart.rs:375`, `crates/gateway-s3/src/multipart_listing.rs:303`).; T4 Contribution — Confirm prior-art and review dispositions before sign-off: all affected paths were searched, but the synthetic history and PR-text matches cannot establish exhaustive merged/rejected-work coverage; the frozen batch remains red with no recorded rejections (`reviewer-prior-art.txt:24`, `reviewer-prior-art.txt:52`, `gate-logs/T4-batch-review.log:13`).; T5 Judgment — Enforce and test the session’s clock ownership before staging; checking only target identity permits wall-clock stamps under a foreign session clock, contrary to the per-writer contract (finding 5; `crates/server/src/multipart.rs:289`, `docs/design/proposals/draft/0016-multipart-commit-protocol.md:1974`).; **The aws-chunked and `UNSIGNED-PAYLOAD` arms of UploadPart are run by no test.** `crates/gateway-s3/src/multipart.rs:374-411` has three payload arms. Every SDK call in the new file sends `ByteStream::from(Vec)` (`crates/server/tests/s3_multipart_parts.rs:627`, `:1313`). aws-sdk-s3 1.161 treats that as an in-memory body: it signs it as one hash and sends the CRC32 as a header (`http_request_checksum.rs`, `modify_before_signing`: `body().bytes()` is `Some`). Every hand-built request goes through `send_signed` with a real digest (`:732-776`). So only the `Signed` arm runs. **Mutant I ran:** in a scratch copy I replaced `crates/gateway-s3/src/multipart.rs:375` (`let decoded = streaming::decode(raw, ctx);`) with `let _ = ctx; let decoded = raw;`. That commits the raw aws-chunked framing as the part bytes. Results: `s3_multipart_parts` 17/17 pass, `s3_multipart_routing` 11/11 pass, `multipart_gateway_seam` passes, `wyrd-gateway-s3 --lib` 102/102 pass. aws-chunked is what stock tools send when they stream a file (aws-cli, boto3 `upload_file`, `ByteStream::from_path`). So the most common real UploadPart could store framing bytes and nothing would catch it. No gate measured this: C4-diff-cov never ran ("patch.diff does not apply on origin/main") and C5 mutants were deferred. Fix: add one signed aws-chunked UploadPart (ETag is the SHA-256 of the *decoded* bytes; ListParts size is the decoded length) and one `UNSIGNED-PAYLOAD` UploadPart. Ideally also a tampered chunk signature that must answer `403 SignatureDoesNotMatch` and leave ListParts unchanged. The PUT tests already have an aws-chunked request builder (`crates/gateway-s3/src/tests/routing.rs:195-240`).; **A client that stalls mid-part gets `500 InternalError`, logged as a gateway fault.** `upload_part_answer` (`crates/server/src/multipart.rs:511-526`) unwraps only `Stop::Body`. `Stop::BodyIdle` falls through to `Err(Box::new(err))`. `classify` (`crates/gateway-s3/src/error.rs:217-290`) only checks the error's outer type, so it answers `500 InternalError`. `gateway_error_response` (`error.rs:161-178`) then logs it at the error level, which `error.rs:164-171` reserves for failures that are "us". Concrete case: send the head and half the body, then pause 31 s (`PART_BODY_IDLE_MILLIS`, `crates/server/src/multipart.rs:142-150`). S3 answers that with `400 RequestTimeout`. Map `BodyIdle` to a client-fault `GatewayError` in the adapter (for example `LengthMismatch` → `400 IncompleteBody`, or a new variant).; **UploadPart can commit before the raw request body is complete.** `crates/gateway-s3/src/multipart.rs:375` passes the decoder directly to staging. The no-trailer decoder returns clean EOF at its logical terminator without establishing transport EOF (`crates/gateway-s3/src/streaming.rs:421`), so an incomplete declared `Content-Length` can go undetected before a part is committed or replaced. Require raw-body completion before exposing successful decoded EOF; cover this on the new UploadPart path.; **Stopping staging does not cancel its decoder helper.** At `crates/gateway-s3/src/multipart.rs:375`, the decoded stream owns only a receiver; `decode` discards its task handle (`crates/gateway-s3/src/streaming.rs:204`). When the new staging idle deadline expires, dropping that receiver does not interrupt a decoder awaiting raw input, leaving the helper and request resources alive. Give the decoder cancellation ownership on stream drop while preserving the separately owned core commit task.; **The idle limit rejects uploads that are still making transport progress.** `crates/server/src/multipart.rs:313` applies the 30-second limit to decoded-stream reads. The decoder buffers a complete signed chunk before yielding (`crates/gateway-s3/src/streaming.rs:387`), so a valid chunk taking longer than 30 seconds to arrive is rejected even when bytes arrive continuously. Measure transport inactivity, or convey transport progress to the staging deadline, and cover a slow but progressing stream.; **A truncated upload listing can omit its resume key.** At `crates/gateway-s3/src/multipart_listing.rs:303`, an accepted key containing an XML-incompatible character makes `asked.text` return `None` unless URL encoding was requested. The response still reports `IsTruncated=true` and emits `NextUploadIdMarker`, but omits both `NextKeyMarker` and the upload's `Key` (`crates/gateway-s3/src/multipart_listing.rs:322`). An upload-id marker alone is ignored, so pagination cannot advance. Return an explicit encoding-related error or otherwise preserve usable identifiers; do not silently omit them.; **UploadPart writes timestamps without checking the session's clock source.** `crates/server/src/multipart.rs:289` discards the returned session after checking its target, then stages and commits using the wall-clock runtime. A session created under another source therefore acquires slot, lease and part timestamps from a different epoch while retaining its original source tag. Preserve the session and reject/alarm on a mismatch with `WALL_CLOCK_SOURCE` before reservation, as required by `docs/design/proposals/draft/0016-multipart-commit-protocol.md:1974`.; **UploadPart's idle timeout leaves the decoder helper alive.** `crates/gateway-s3/src/multipart.rs:375` passes a spawned decoder's receiver into staging, whose new deadline is configured at `crates/server/src/multipart.rs:313`. On timeout, staging drops that receiver, but `crates/gateway-s3/src/streaming.rs:204` discards the helper's task handle; receiver closure is checked only after `decoder.next_chunk().await` returns. A stalled body can therefore retain the helper, its buffered bytes and transport resources after the upload has already failed. This undermines **§14.5 Write-path DoS / resource exhaustion** at L1. Make dropping the decoded stream cancel its helper while preserving the separately owned commit task. Missing abuse-case coverage (§14.6): assert that an idle UploadPart releases the decoder and raw body when staging stops, with no part committed.; **The new streaming UploadPart path can commit before HTTP body completion is established.** `crates/gateway-s3/src/multipart.rs:375` trusts decoder completion as the part's end. For the no-trailer variant, `crates/gateway-s3/src/streaming.rs:427` checks decoded length and returns EOF without establishing raw-body EOF. Consequently, an incomplete declared `Content-Length` or trailing bytes can escape validation while a part is committed or replaced. The new caller exposes this existing decoder behavior on a write operation that previously refused requests. This weakens validation at **§14.2 Internet / L1** and the integrity boundary in **§14.4 Gateway / Tampering**. Require clean transport completion before permitting the part commit. Missing abuse-case coverage (§14.6): malformed transport completion in this streaming mode must fail and leave the prior part unchanged; the digest-mismatch test at `crates/server/tests/s3_multipart_parts.rs:1400` does not exercise it.; T4 batched multi-pass rubric review (3x codex, union, triaged) FAILED (gating) — review-branch: 10 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_669/review-. Deferred, not addressed here: 3 finding(s) that need human judgment, held in deferred-findings.json for the human at handover — not build work
- By / date: auto-iterate / 2026-12-10

## 10. Act candidates (hints for the next Act review)
- Plan advisory: 2 finding(s); brief revised: yes (plan-advisory-*.md)
- (empty is the common case)
