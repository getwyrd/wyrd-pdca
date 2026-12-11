# s3: UploadPart, ListParts and ListMultipartUploads (508.4)

> Do reads ONLY this file. Third of four children of #508 (tracker #669). It serves UploadPart
> over #927's part commit, ListParts over the parts it stages, and ListMultipartUploads over the
> sessions #668 opens. **Read first:** 0016's verb ×
> state table (`docs/design/proposals/draft/0016-multipart-commit-protocol.md:969-978`). Line
> numbers are at getwyrd/wyrd `origin/main` @ `376b106`; re-locate them on your base. **A move
> away from the tracker text, agreed at the split:** both listings came here from #668.

- **Slug:** multipart-upload-part
- **Track:** alpha
- **Kind:** enhancement
- **Defect:** after #668, a client can open and abort an upload but cannot put a byte in it or
  list anything: UploadPart, ListParts and ListMultipartUploads answer #667's `501
  NotImplemented`, and their composition-root bodies are placeholders
  (`crates/server/src/lib.rs:835`, `:875`, `:883`).
- **Success criterion:** the four existing suites Scope lists pass with these three verbs' rows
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
- **Repo + branch target:** getwyrd/wyrd @ main
- **Reproduction:** n/a (new functionality). On a base with #668, UploadPart, ListParts and
  ListMultipartUploads answer
  `501 NotImplemented`.
- **Falsifiability:** assertion-red, in-process, on a base carrying #668 and the external
  prerequisites (`Ordering note`): every leg asserts a status the base does not give (`501`) or
  a stored part the base never stages; (C) reds on ListParts (the base cannot list); (H) reds on
  the wait for a held commit. The test file references nothing this child adds. Record the base
  commit, its prerequisites, and the RED leg's counts in `build-notes.md`.
- **Invariant to restore:** a part is committed exactly once per accepted request, byte-for-byte
  what the client signed, under the upload it names on the target it names; nothing that is not
  an accepted UploadPart commits or replaces a part. A mismatched payload leaves at most
  residue its own ownership records cover; a copy or a request for another target writes
  nothing at all.
- **Scope:** replace the UploadPart, ListParts and ListMultipartUploads bodies of the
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
- **External dependencies:** `typos`, `docs-renderer`
- **Test file:** `crates/server/tests/s3_multipart_parts.rs` (NEW)
- **Difficulty:** high
- **Do model:** opus-max
- **Depends on:** 668, 1030, 1007, 1008, 1009, 1010, 1011, 1013, 1085
- **Conflicts with:**
- **Ordering note:** **#927 was split on 2026-11-01** into #1027, #1028, #1029 and #1030, and a split parent counts as met at once, so this field now names #1030, the last of the four. This bundle leads to or is the production caller, so it needs the whole commit (`0016:234-268`). Read #927 in this brief as those four slices. wave 3 of #508's split, on #668 (child-2): its tests open and abort sessions
  with #668's verbs, and its routes pass #668's gate. **The prerequisites are all resolved, and nothing is left to add to `Depends on`.** Merged to
  `main`: #813 (PR #824), #814 (#826), #808 (#822), #810 (#857), #693 (#799), #894 (#908), #895
  (#909), #932 (#942), #933 (#965), #653 (#930). The split parents map to the field: #927 to
  1030, which brings 1027 to 1029; #658 to 1007 to 1011; #659 to 1013 and 1014, which bring 1012; and #1014 was split on 2026-11-18 into #1083, #1084 and #1085, so this field names #1085, which brings the other two.
  Where this brief says #658 or #659, read those children. **#1007 is COMPLETE with no published
  branch**, so it must be published and carried or merged first (#1008's note says how). A
  prerequisite reaches the base only through the same `pdca flow` batch or by merging to `main`
  first; COMPLETE alone does not fold it. Sign-off obligation: not ready, not merged, before #625 and #633 have merged.
- **Verification posture:** DEFAULT, in-process, red then green at Check.
- **Production reach:** the tests drive the real router, SigV4 verifier, gateway and staging into
  the real chunk store; only the metadata backend is an in-memory double.
- **Citations expected:** cite `path:line` on your base for every change. Mirror: the PUT arm's
  payload-hash and copy-source handling (`crates/gateway-s3/src/lib.rs:1842-1905`), the trait's
  `upload_part` contract (`crates/gateway-core/src/lib.rs:710-834`: the part-number range is
  checked first). Salvage from `results/issue_508/s3_multipart_upload.rs`: the harness
  (`:1-389`), `list_parts_pagination_is_genuinely_computed` (`:1360`),
  `concurrent_part_uploads_do_not_conflict_with_each_other` (`:1986`) and
  `a_same_part_number_retry_racing_the_original_is_not_a_lost_upload` (`:2050`). Do not carry
  over `staged_chunks_live_under_the_disjoint_owned_class_while_in_flight` (`:1450`); that is
  #637's. Also `open_upload_listing_is_paged_and_its_truncation_is_computed` (`:687`). Size
  budget: about 75–90 KB.
- **Prior-art check (triage cycles):** #508's v1 §9 (dropped `x-amz-content-sha256` check;
  unvalidated part range; pagination stubbed), v2 §9 item 7 (`GET /bucket?uploads` on an unknown
  bucket answered 200), `review-batch.md` (key-marker-only pagination), v6 §9 (UploadPartCopy served as a 0-byte part; same-part retry
  answered `404`), plan review 2026-10-22 (copy-source bypass). #669's issue text asks for all
  three refusals.
- **Disposition hint:** likely-fix

Plan-review response (2026-11-01, revision pass): both findings hold. H's fault now goes only into the part-commit batch, and the test asserts that batch was reached. D and D2 now cover `Completing`, including UploadPart's `404`, using a planted record, so Complete stays out of scope. The stale "add after acceptance" list was replaced with the actual mapping, as in #668.

Plan-review response (2026-11-18, revision pass): both findings hold, checked on f54db83. (1) Leg B and the invariant now promise that a mismatched payload commits or replaces no part, not that it stages nothing. Core stages full chunks before the digest is known, so B uses a multi-chunk body and allows residue its own ownership records cover. (2) Scope lists the existing assertions to migrate for these three verbs on #668's assembled base (routing, seam, gateway-s3 unit test, validate smoke probes), and the criterion requires those suites to pass.

## Iteration 1 — carry-forward (from the previous attempt)
- Sign-off rationale: Auto-iterate (round 1): rebuilding for the implementation-level findings — C5 Causal adequacy — Repair whole-request acceptance and resumable pagination before claiming the invariant holds: decoded EOF need not establish transport EOF, and a truncated upload listing can omit its key marker (findings 1–2; `crates/gateway-s3/src/multipart.rs:375`, `crates/gateway-s3/src/multipart_listing.rs:303`).; T4 Contribution — Confirm prior-art and review dispositions before sign-off: all affected paths were searched, but the synthetic history and PR-text matches cannot establish exhaustive merged/rejected-work coverage; the frozen batch remains red with no recorded rejections (`reviewer-prior-art.txt:24`, `reviewer-prior-art.txt:52`, `gate-logs/T4-batch-review.log:13`).; T5 Judgment — Enforce and test the session’s clock ownership before staging; checking only target identity permits wall-clock stamps under a foreign session clock, contrary to the per-writer contract (finding 5; `crates/server/src/multipart.rs:289`, `docs/design/proposals/draft/0016-multipart-commit-protocol.md:1974`).; **The aws-chunked and `UNSIGNED-PAYLOAD` arms of UploadPart are run by no test.** `crates/gateway-s3/src/multipart.rs:374-411` has three payload arms. Every SDK call in the new file sends `ByteStream::from(Vec)` (`crates/server/tests/s3_multipart_parts.rs:627`, `:1313`). aws-sdk-s3 1.161 treats that as an in-memory body: it signs it as one hash and sends the CRC32 as a header (`http_request_checksum.rs`, `modify_before_signing`: `body().bytes()` is `Some`). Every hand-built request goes through `send_signed` with a real digest (`:732-776`). So only the `Signed` arm runs. **Mutant I ran:** in a scratch copy I replaced `crates/gateway-s3/src/multipart.rs:375` (`let decoded = streaming::decode(raw, ctx);`) with `let _ = ctx; let decoded = raw;`. That commits the raw aws-chunked framing as the part bytes. Results: `s3_multipart_parts` 17/17 pass, `s3_multipart_routing` 11/11 pass, `multipart_gateway_seam` passes, `wyrd-gateway-s3 --lib` 102/102 pass. aws-chunked is what stock tools send when they stream a file (aws-cli, boto3 `upload_file`, `ByteStream::from_path`). So the most common real UploadPart could store framing bytes and nothing would catch it. No gate measured this: C4-diff-cov never ran ("patch.diff does not apply on origin/main") and C5 mutants were deferred. Fix: add one signed aws-chunked UploadPart (ETag is the SHA-256 of the *decoded* bytes; ListParts size is the decoded length) and one `UNSIGNED-PAYLOAD` UploadPart. Ideally also a tampered chunk signature that must answer `403 SignatureDoesNotMatch` and leave ListParts unchanged. The PUT tests already have an aws-chunked request builder (`crates/gateway-s3/src/tests/routing.rs:195-240`).; **A client that stalls mid-part gets `500 InternalError`, logged as a gateway fault.** `upload_part_answer` (`crates/server/src/multipart.rs:511-526`) unwraps only `Stop::Body`. `Stop::BodyIdle` falls through to `Err(Box::new(err))`. `classify` (`crates/gateway-s3/src/error.rs:217-290`) only checks the error's outer type, so it answers `500 InternalError`. `gateway_error_response` (`error.rs:161-178`) then logs it at the error level, which `error.rs:164-171` reserves for failures that are "us". Concrete case: send the head and half the body, then pause 31 s (`PART_BODY_IDLE_MILLIS`, `crates/server/src/multipart.rs:142-150`). S3 answers that with `400 RequestTimeout`. Map `BodyIdle` to a client-fault `GatewayError` in the adapter (for example `LengthMismatch` → `400 IncompleteBody`, or a new variant).; **UploadPart can commit before the raw request body is complete.** `crates/gateway-s3/src/multipart.rs:375` passes the decoder directly to staging. The no-trailer decoder returns clean EOF at its logical terminator without establishing transport EOF (`crates/gateway-s3/src/streaming.rs:421`), so an incomplete declared `Content-Length` can go undetected before a part is committed or replaced. Require raw-body completion before exposing successful decoded EOF; cover this on the new UploadPart path.; **Stopping staging does not cancel its decoder helper.** At `crates/gateway-s3/src/multipart.rs:375`, the decoded stream owns only a receiver; `decode` discards its task handle (`crates/gateway-s3/src/streaming.rs:204`). When the new staging idle deadline expires, dropping that receiver does not interrupt a decoder awaiting raw input, leaving the helper and request resources alive. Give the decoder cancellation ownership on stream drop while preserving the separately owned core commit task.; **The idle limit rejects uploads that are still making transport progress.** `crates/server/src/multipart.rs:313` applies the 30-second limit to decoded-stream reads. The decoder buffers a complete signed chunk before yielding (`crates/gateway-s3/src/streaming.rs:387`), so a valid chunk taking longer than 30 seconds to arrive is rejected even when bytes arrive continuously. Measure transport inactivity, or convey transport progress to the staging deadline, and cover a slow but progressing stream.; **A truncated upload listing can omit its resume key.** At `crates/gateway-s3/src/multipart_listing.rs:303`, an accepted key containing an XML-incompatible character makes `asked.text` return `None` unless URL encoding was requested. The response still reports `IsTruncated=true` and emits `NextUploadIdMarker`, but omits both `NextKeyMarker` and the upload's `Key` (`crates/gateway-s3/src/multipart_listing.rs:322`). An upload-id marker alone is ignored, so pagination cannot advance. Return an explicit encoding-related error or otherwise preserve usable identifiers; do not silently omit them.; **UploadPart writes timestamps without checking the session's clock source.** `crates/server/src/multipart.rs:289` discards the returned session after checking its target, then stages and commits using the wall-clock runtime. A session created under another source therefore acquires slot, lease and part timestamps from a different epoch while retaining its original source tag. Preserve the session and reject/alarm on a mismatch with `WALL_CLOCK_SOURCE` before reservation, as required by `docs/design/proposals/draft/0016-multipart-commit-protocol.md:1974`.; **UploadPart's idle timeout leaves the decoder helper alive.** `crates/gateway-s3/src/multipart.rs:375` passes a spawned decoder's receiver into staging, whose new deadline is configured at `crates/server/src/multipart.rs:313`. On timeout, staging drops that receiver, but `crates/gateway-s3/src/streaming.rs:204` discards the helper's task handle; receiver closure is checked only after `decoder.next_chunk().await` returns. A stalled body can therefore retain the helper, its buffered bytes and transport resources after the upload has already failed. This undermines **§14.5 Write-path DoS / resource exhaustion** at L1. Make dropping the decoded stream cancel its helper while preserving the separately owned commit task. Missing abuse-case coverage (§14.6): assert that an idle UploadPart releases the decoder and raw body when staging stops, with no part committed.; **The new streaming UploadPart path can commit before HTTP body completion is established.** `crates/gateway-s3/src/multipart.rs:375` trusts decoder completion as the part's end. For the no-trailer variant, `crates/gateway-s3/src/streaming.rs:427` checks decoded length and returns EOF without establishing raw-body EOF. Consequently, an incomplete declared `Content-Length` or trailing bytes can escape validation while a part is committed or replaced. The new caller exposes this existing decoder behavior on a write operation that previously refused requests. This weakens validation at **§14.2 Internet / L1** and the integrity boundary in **§14.4 Gateway / Tampering**. Require clean transport completion before permitting the part commit. Missing abuse-case coverage (§14.6): malformed transport completion in this streaming mode must fail and leave the prior part unchanged; the digest-mismatch test at `crates/server/tests/s3_multipart_parts.rs:1400` does not exercise it.; T4 batched multi-pass rubric review (3x codex, union, triaged) FAILED (gating) — review-branch: 10 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_669/review-. Deferred, not addressed here: 3 finding(s) that need human judgment, held in deferred-findings.json for the human at handover — not build work
- Failing gate: C4 diff coverage: changed lines executed by the patch's tests (advisory) — diff coverage not measured — patch.diff does not apply on origin/main
- Failing gate: T4 batched multi-pass rubric review (3x codex, union, triaged) — review-branch: 10 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_669/review-
- Full previous attempt preserved in `iteration-v1/` (patch.diff, build-notes.md, SUMMARY.md, check-*).
- Address the above; do NOT re-attempt the rejected approach unchanged. Satisfy the brief's Success criterion (the end result).

## Iteration 2 — carry-forward (from the previous attempt)
- Sign-off rationale: Slice is oversized (167 KB logic / 18 production files, grew 37% in one round) and findings keep coming each round; re-slice rather than rebuild. Split per sizing.json into three children: 1. aws-chunked decoder fix (transport end-of-body, cancel on drop, progress signal) as a prerequisite child on streaming.rs, tested through PutObject or at the decoder level; relax "single-PUT behaviour is out of scope" for it. 2. ListMultipartUploads on its own (seam body, router arm, XML, pagination, unencodable-key fix, its runtime-view section, matrix row and migrated-suite rows). 3. UploadPart with ListParts kept together. Carry forward: a failed part body keeps its slot (core stage.rs:619-620), so 16 failures wedge a live upload with 503 SlowDown; this breaks the "session stays usable" promise. Raise a core issue for slot release on a gateway-seen body failure, and either sequence it before the UploadPart child or narrow that child's usability claim. Add a test for ListParts' second session read. Fix the clock-check-before-state-check order (cheap). Drain topology, wide-scheme part cap and the listing/gateway body timeout are latent in the shipped binary: track them as follow-up issues, not in-scope work.
- Sign-off session carry-forward (captured live, before §9 flattened it):
  Slice is oversized (167 KB logic / 18 production files, grew 37% in one round) and findings keep coming each round; re-slice rather than rebuild. Split per sizing.json into three children:
  1. aws-chunked decoder fix (transport end-of-body, cancel on drop, progress signal) as a prerequisite child on streaming.rs, tested through PutObject or at the decoder level; relax "single-PUT behaviour is out of scope" for it.
  2. ListMultipartUploads on its own (seam body, router arm, XML, pagination, unencodable-key fix, its runtime-view section, matrix row and migrated-suite rows).
  3. UploadPart with ListParts kept together.
  Carry forward: a failed part body keeps its slot (core stage.rs:619-620), so 16 failures wedge a live upload with 503 SlowDown; this breaks the "session stays usable" promise. Raise a core issue for slot release on a gateway-seen body failure, and either sequence it before the UploadPart child or narrow that child's usability claim. Add a test for ListParts' second session read. Fix the clock-check-before-state-check order (cheap). Drain topology, wide-scheme part cap and the listing/gateway body timeout are latent in the shipped binary: track them as follow-up issues, not in-scope work.
- Failing gate: C4 diff coverage: changed lines executed by the patch's tests (advisory) — diff coverage not measured — patch.diff does not apply on origin/main
- Failing gate: T4 batched multi-pass rubric review (3x codex, union, triaged) — review-branch: 6 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_669/review-b
- Full previous attempt preserved in `iteration-v2/` (patch.diff, build-notes.md, SUMMARY.md, check-*).
- Address the above; do NOT re-attempt the rejected approach unchanged. Satisfy the brief's Success criterion (the end result).
