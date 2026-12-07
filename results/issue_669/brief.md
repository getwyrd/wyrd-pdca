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
