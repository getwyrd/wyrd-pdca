# s3: UploadPart and ListParts (508.4c)

> Do reads ONLY this file. Third of three children of #669 (508.4), split on 2026-12-11. It serves
> UploadPart over core's composed part commit and ListParts over the parts it stages. **Read
> first:** 0016's verb × state table (`docs/design/proposals/draft/0016-multipart-commit-protocol.md:973-979`).
> Line numbers are getwyrd/wyrd @ `f69e011` (#668's head, PR #1187, one commit on `origin/main`
> `20d7937`); re-locate them on your base, which also carries the decoder child and, normally, the
> ListMultipartUploads child.

- **Slug:** multipart-upload-part
- **Track:** alpha
- **Kind:** enhancement
- **Defect:** after #668 a client can open and abort an upload but cannot put a byte in it or see
  its parts: UploadPart and ListParts answer #667's `501 NotImplemented` (the unserved arm of
  `served`, `crates/gateway-s3/src/multipart.rs:134-142`), their composition-root bodies are
  placeholders (`crates/server/src/lib.rs:859-876`, `:901-912`), and core's composed UploadPart has
  no production caller (`crates/core/src/multipart/commit.rs:1700-1704`).
- **Success criterion:** the existing suites Scope lists pass with these two verbs' rows migrated,
  and the NEW file `crates/server/tests/s3_multipart_parts.rs` passes, with the gateway served
  in-process through `wyrd_server::cli::serve_s3` (`crates/server/src/cli/s3_role.rs:413`) over
  `RedbMetadataStore::in_memory`, a retained store handle and a lowered `with_chunk_size`
  (`crates/server/src/lib.rs:238`) so multi-chunk parts appear at test sizes. Every answer is
  **exact status + exact S3 code**:
  - **(A) UploadPart.** Parts uploaded **out of order** with aws-sdk-s3, at least one not a whole
    multiple of the chunk size (e.g. 5 MiB + 7 B), each answer `200` with an ETag that is **that
    part's lowercase-hex SHA-256**, quoted: never the composed multipart form, never MD5.
    Re-uploading a part number replaces it (last writer wins). A part number outside `1..=10000` →
    `400 InvalidArgument`. A part whose chunk count exceeds `MAX_PART_CHUNKS`
    (`crates/core/src/multipart/knobs.rs:115`) → `400 EntityTooLarge`, and a following valid part
    succeeds. UploadPart after Abort → `404 NoSuchUpload`.
  - **(B) Payload integrity.** A signed request whose body does not match its `x-amz-content-sha256`
    is refused as plain PutObject refuses it, and **no part is committed or replaced**: ListParts is
    unchanged (a part already staged under that number keeps its ETag and size), and a following
    valid part succeeds. Use a body several chunks long at the lowered chunk size, so chunks are
    written before the digest is known. The chunks such an attempt wrote are residue under its own
    ownership records, reclaimed by the existing staged-residue path; the leg does not assert there
    are none.
  - **(C) Every payload form commits the bytes the client sent.** A signed `aws-chunked` part
    (several frames spanning several chunks) → ETag is the SHA-256 of the **de-framed** bytes, and
    ListParts sizes it at their length. An `UNSIGNED-PAYLOAD` part likewise. A tampered chunk
    signature → `403 SignatureDoesNotMatch`, ListParts unchanged. On the aws-chunked path, bytes after
    the terminating chunk → `400 InvalidRequest`, and a `Content-Length` 10 bytes past the framing
    with the client's write half closed → `400 IncompleteBody`; both leave the part unchanged. (#669
    v1's mutant that stored the raw framing as the part passed every test; this leg must catch it.)
  - **(D) UploadPartCopy is refused before anything is staged.** With part 1 staged, `PUT
    /b/k?partNumber=1&uploadId=U` carrying `x-amz-copy-source` → `501 NotImplemented` naming the
    operation; ListParts still shows part 1 with its original ETag and size; and **no
    metadata-store commit since a mark taken before the request** (H's oracle). Core's staging
    commits a reservation before it reads a body byte or writes a chunk
    (`crates/core/src/multipart/stage.rs:1521`), so no commit also means nothing was staged; an
    arm that stages and then refuses fails here. #668's route has no
    copy-source refusal (`crates/gateway-s3/src/multipart.rs:153-154`); #508 v6 stored the copy as
    a 0-byte part.
  - **(E) Quiet and slow clients.** A part body that sends part of its bytes and then nothing →
    `400 RequestTimeout` once the gateway's quiet-client bound passes, logged as a client fault (not
    at `error`), with no part committed and part 1 unchanged. A body that keeps sending, one
    aws-chunked chunk arriving in small pieces over longer than that bound, is not cut off and
    answers `200` with the right ETag.
  - **(F) ListParts.** Reflects the staged parts (number, size, per-part ETag). Pagination is
    computed: with more parts than `max-parts`, `IsTruncated` is true and `NextPartNumberMarker`
    resumes without loss or repetition; a constant `IsTruncated=false` fails. ListParts after Abort →
    `404 NoSuchUpload`. On a session with staged parts **planted `Completing`** (canonical bytes;
    `0016:978`): ListParts → `200` with the frozen part set (same numbers, sizes and ETags), and
    UploadPart → `404 NoSuchUpload` (`0016:975`) with the part set unchanged. **A session that moves
    while it is listed.** ListParts answers a part set only if a session read taken **after** its
    part scan still shows `Open` or `Completing`; that read is the answer's observation point. Test:
    a store wrapper that intercepts reads commits the session's move to `Aborting` while the
    request's `psum:` scan runs (after ListParts' first session read has returned, before its
    second) → `404 NoSuchUpload`, never a part set. An abort that commits after that second read is
    not this leg's: the answer is a snapshot as of the read, and nothing holds the session until
    the response is sent. (#669 v2's adversary deleted this re-read and every test still passed.)
  - **(G) Target and alias.** With a live upload `U` on `/b/k` and a second bucket `b2`: UploadPart
    and ListParts naming `U` on `/b/other` and on `/b2/k` → `404 NoSuchUpload`, and ListParts on
    `/b/k` then shows the parts unchanged. With a live upload on `/b/a/k`, both verbs on `/b%2Fa/k`
    → `400 InvalidBucketName` (hand-signed raw requests), parts unchanged. Each refused UploadPart
    here also leaves **no metadata-store commit since a mark taken before it** (D's oracle): the
    target is checked before staging reserves anything. Compare with
    `SessionRecord::parent()` / `object()` (`crates/core/src/multipart/session.rs:441`, `:446`)
    before calling core.
  - **(H) Clock ownership.** On a session planted with a `clock_source` other than
    `WALL_CLOCK_SOURCE` (`crates/core/src/multipart/session.rs:209`): if it is `Open`, UploadPart →
    `503 ServiceUnavailable` with the alarm `0016:1975-1976` requires (a counter and an audit event
    naming both sources) and nothing reserved (no store commit since the mark); if it is `Aborting`,
    `Completing` or `Completed`, UploadPart → `404 NoSuchUpload` and no alarm (the state answer,
    `crates/core/src/multipart/answers.rs:523`, comes first: nothing would be stamped). Restored to
    `wall`, the same request commits. (#669 v2 answered `500` because no `MultipartRefusal` arm
    fits; an error the S3 layer answers `503` needs no new arm.)
  - **(I) Behind the gate.** UploadPart and ListParts answer `503 ServiceUnavailable` (code
    `ServiceUnavailable`, `<Message>` naming `WYRD_S3_MULTIPART_REAPER_DEPLOYED`) on a gateway served
    with the variable unset, and serve with it `true`. Every gateway start in this file goes through
    one helper that holds a file-local lock across `set_var` and the `serve_s3` start.
  - **(J) The part commit is never dropped once sent.** The adapter call into core's part commit
    runs to its end after the request is gone; no timeout wraps it; its in-doubt error answers `500
    InternalError`, logged with the upload id. At the adapter boundary, through
    `MultipartGateway::upload_part`, with a held-commit store wrapper (#668's `crates/server/tests/s3_multipart_sessions.rs:124-170` has one; copy it):
    drop the future once the part commit is held, release the commit by applying its batch and
    returning `CommitUnknownResult { may_still_commit: false }`, and assert the commit future ran to
    its return and the batch took effect (ListParts shows the part); core then settles with reads
    (`crates/core/src/multipart/commit.rs:131-133`), so also assert a read of the `part:` key is
    logged after the release. **Over the wire**, the wrapper lets setup, reservation, intent and
    renewal batches through and answers only each **part-commit batch** (the one that puts the
    `part:` key) `CommitUnknownResult { may_still_commit: true }`, unapplied: UploadPart answers `500
    InternalError`, and the test asserts the wrapper saw at least one such batch. (Injecting into
    every commit would end in `SlowDown` at the reservation, a `503`, not this leg.)
  The file sets `WYRD_S3_MULTIPART_REAPER_DEPLOYED=true` for every gateway except (I)'s undeclared
  one.
  **Known limit, not asserted:** each refused or failed part body keeps its `slot:` record until the
  reaper clears it (`crates/core/src/multipart/stage.rs:619-620`; `0016:2581`, X41), so after
  `MAX_INFLIGHT_PARTS` (16, `crates/core/src/multipart/knobs.rs:175`) refused bodies a live upload
  answers `503 SlowDown`. `0016:2860` expects the owner's compensation batch to release the slot
  while `Open`; that core fix is #1188. This child claims only that **one** refused
  part leaves the session usable, and documents the limit and the issue in `06-runtime-view.md`.
- **Falsifiability:** assertion-red, in-process, on a base carrying #668 and the decoder child:
  every leg asserts a status the base does not give (`501`) or a stored part the base never
  stages; D reds on ListParts (the base cannot list); J reds on the wait for a held commit. The test
  file references nothing this child adds, so the RED leg fails by assertion, never by a build
  error. The C4 verify gate classifies the new file as an added test in crate `crates/server`
  (dry-run of `run-verify.sh --classify`). The quiet-client bound is a constant the test cannot
  shorten through base API, so E waits it out in real time; keep it to one or two such tests. Record
  the base commit, its prerequisites, and the RED leg's counts in `build-notes.md`.
- **Invariant to restore:** a part is committed exactly once per accepted request, byte-for-byte
  what the client sent and signed (the de-framed bytes, for aws-chunked), under the upload it names,
  on the target it names, with stamps from the session's own clock source (`0016:1974-1976`).
  Nothing that is not an accepted UploadPart commits or replaces a part: a refused or failed body
  leaves at most residue its own ownership records cover, and a copy, a request for another target,
  or a session under another clock writes nothing at all. ListParts shows only a part set the session
  held in `Open` or `Completing` (`0016:978`). A client that keeps sending is never cut off, and one
  that stops is answered as a client fault.
- **Repo + branch target:** getwyrd/wyrd @ main
- **Reproduction:** n/a (new functionality). On a base with #668, UploadPart and ListParts answer
  `501 NotImplemented`.
- **Scope:** replace the UploadPart and ListParts bodies of the composition-root impl
  (`crates/server/src/lib.rs:859-876`, `:901-912`) with calls into core's composed UploadPart
  (`crates/core/src/multipart/commit.rs:1704`) and a part listing judged by `list_parts_answer`
  (`crates/core/src/multipart/answers.rs:582`). Stream the part: the seam's `upload_part` takes a
  stream (`crates/gateway-core/src/lib.rs:775`); never buffer a whole part. Also: the target check,
  the clock check after the state answer, the in-doubt answer, cancellation ownership of the commit,
  and a quiet-client bound measured on transport progress. Staging bounds each decoded read
  (`body_idle_millis`, `crates/core/src/multipart/stage.rs:295`), and one aws-chunked chunk is
  yielded only once all of it has arrived (`crates/gateway-s3/src/streaming.rs:387-392` on `main`),
  so a bound on decoded reads cuts off a slow chunk. In `crates/gateway-s3/src/multipart.rs`: move
  UploadPart and ListParts into `served` (`:116-143`) behind #668's reaper gate (`:183-184`); the
  `x-amz-content-sha256` check on this path; the copy-source refusal before the body is read; the
  `ListPartsResult` XML and its pagination (`max-parts`, `part-number-marker`), beside the uploads
  listing the sibling child adds. Docs: the two operations in
  `docs/design/architecture/06-runtime-view.md` (with the slot limit and its issue), the stale "no
  production caller" lines in `docs/design/architecture/05-building-block-view.md` and core's doc at
  `crates/core/src/multipart/commit.rs:1703`. Capability matrix: move the UploadPart and ListParts
  rows (`crates/validate/src/matrix.rs:312`, `:319`) to `Row::not_checked(…, 750, …)` as #668 moved
  its two (`:311`, `:318`), and update the exact-row assertions
  (`crates/validate/tests/capability_matrix.rs:300`, `:303`, `:328`, `:330`). **Existing assertions this
  change contradicts, migrated here**, on the assembled base (do not assume a sibling touched these
  rows). Only these two verbs' expected answers change: none of these suites declares the reaper,
  so the gate refuses them `503 ServiceUnavailable` naming the variable. Every protection stays:
  the malformed-query `400`s, the encoded selectors, no fall-through to an object or listing verb.
  Complete keeps #667's `501` (it is #670's).
  - `crates/server/tests/s3_multipart_routing.rs`: the UploadPart and ListParts rows of
    `well_formed_multipart_shapes_answer_501_naming_the_operation` (`:713`, `:715`).
  - `crates/server/tests/multipart_gateway_seam.rs`: in
    `the_composition_root_answers_every_multipart_verb_typed`, `upload_part` (`:170-180`) and
    `list_parts` (`:201-207`) with the malformed id `u` answer `Refused(NoSuchUpload)`; the UploadPart
    and ListParts rows of `MULTIPART_FORMS` (`:89-95`, `:110-115`) are `Refused::Gated`, and both
    counters of `every_multipart_form_still_answers_501_without_entering_the_seam` (`:494-520`) stay
    `0`.
  - `crates/validate/tests/s3_client_smoke_verbs.rs`: the `UploadPart` and `ListParts` probe cases
    (`:1107`, `:1143`) and their names in the operation list (`:1209-1212`).
  / out of scope: ListMultipartUploads (the sibling child); Complete, EntityTooSmall and the
  restored-image gate (#670); the decoder's end-of-body and reader ownership (the decoder child,
  already on your base); staging, slots, renewal and the part commit themselves, including releasing
  a failed attempt's slot (#1188); the trait and `MultipartRefusal` (no new arm);
  the placement topology staging is given, drain records included (#1189); a part
  cap for erasure schemes wider than RS(6,3) (#1190); a request-body deadline for
  ListParts' body check (#1191); single-PUT behaviour.
- **External dependencies:** `typos`, `docs-renderer`
- **Test file:** `crates/server/tests/s3_multipart_parts.rs` (NEW)
- **Verification posture:** DEFAULT, in-process, red then green at Check.
- **Production reach:** the tests drive the real router, SigV4 verifier, decoder, gateway and
  staging into the real chunk store; only the metadata backend is an in-memory double.
- **Difficulty:** high
- **Do model:** opus-max
- **Depends on:** 1192, 668
- **Conflicts with:** 1193
- **Ordering note:** wave 2 of #669's split. Depends on the decoder child, #1192, which makes an
  aws-chunked body end at transport end and makes the decoder's reader stop with its consumer. Leg
  C proves the first on this path. The second is proved once, at the shared decoder, by #1192's
  leg D, and holds for every caller; no leg here re-proves it. Conflicts with the ListMultipartUploads child, #1193 (same `served` match,
  listing module, adapter, composition root, suite rows, matrix assertion and runtime-view
  paragraph), so it builds after it without waiting on its acceptance. Needs **#668** (PR #1187,
  open) on its base: merge it to `main` first, or run it in the same `pdca flow` batch (COMPLETE
  alone does not fold it); `Depends on` names it. All of #668's own prerequisites are on `main`. #670 depends on
  this child. Sign-off obligation carried from #669: not ready, not merged, before #625 and #633 have
  merged.
- **Citations expected:** cite `path:line` on your base for every change. Mirror: the PUT arm's
  payload-hash and copy-source handling (`crates/gateway-s3/src/dispatch.rs:197-215`, `:297-348`);
  the trait's `upload_part` contract (`crates/gateway-core/src/lib.rs:770-792`) and its rule that
  the part-number range is checked first (`:739-742`); the uploads listing the sibling child adds, for the XML and paging
  shape. **Salvage is an optional aid, not an input:** every leg above is stated in full here; if a
  salvage file cannot be read, build from this brief alone. Paths are given from your working
  directory, the bundle dir `results/issue_1194/` of the harness repo. Test salvage:
  `../issue_669/s3_multipart_parts.rs` (iteration-v2's file, 23 tests, every one red on its base
  by assertion): the harness (`:1-1250`) and every test except the three uploads-listing tests
  (`:1994`, `:2045`, `:2128`) and the uploads half of `:2309`. It lacks the ListParts re-read
  test (F) and the non-`Open` foreign-clock case (H); add them. Its copy test (`:1820`, no store
  call at all) and target test (`:2180`, `store.mark()` at `:2189`) already carry D's and G's
  no-commit check; keep it.
  Production reference: iteration-v2's diff (`../issue_669/iteration-v2/patch.diff`:
  `crates/server/src/multipart.rs`, `crates/gateway-s3/src/multipart.rs`, `multipart_body.rs`,
  `error.rs`). Its Check findings are each settled by this brief (clock check after the state
  answer, `503` for a foreign clock where v2 answered `500`, the ListParts re-read) or named out
  of scope as a follow-up; that Check was interrupted before its re-review, so treat the diff as a
  reference, not as reviewed code. Do not carry over its decoder changes; the decoder child
  replaces them. Size guide: about 90–110 KB of production logic.
- **Prior-art check (triage cycles):** searched by path (`crates/gateway-s3/src/multipart.rs`,
  `crates/server/src/lib.rs`, `crates/server/src/multipart.rs`): #667 (PR #1033, merged), #668 (PR
  #1187, open); no other PR serves these verbs. Findings it must not repeat: #508 v1 §9 (dropped
  `x-amz-content-sha256` check; unvalidated part range; pagination stubbed), #508 v6 §9
  (UploadPartCopy served as a 0-byte part; a same-number retry answered `404`), plan review
  2026-10-22 (copy-source bypass), #669 v1 (aws-chunked and `UNSIGNED-PAYLOAD` arms untested; a
  stalled client answered `500`; the idle bound cut off a slow chunk; clock source unchecked), #669
  v2 (clock check before the state check; ListParts re-read untested; the slot lock-up, now a
  documented limit; drain topology, wide-scheme cap and body deadline, now follow-ups).
- **Disposition hint:** likely-fix

Plan-review response (2026-12-11, revision pass): all four findings hold. (1) Leg F now names its observation point, the session read after the part scan, and the test commits the abort between the two reads. An abort after that read is outside the leg. (2) Legs D and G now also require no metadata-store commit since a mark taken before the request. Staging commits a reservation before it reads the body or writes a chunk (`stage.rs:1521`), so this rules out a stage-then-refuse arm. (3) The claim that C proves the reader stops is removed. #1192's leg D proves it once, at the shared decoder. (4) The salvage files do exist, in the harness repo under `results/issue_669/`. But the paths were written from the repo root, and Do's working directory is the bundle dir. They are now `../issue_669/…`, salvage is marked optional, and every leg is stated in full in this brief.

## Iteration 1 — carry-forward (from the previous attempt)
- Sign-off rationale: No production bug found; the design fits. Rebuild to clear the red T4 batch-review gate and two test gaps. Keep the slice as is (size backstop is inflated by doc paragraph rewrites; new production code is ~70 KB, inside the brief's guide). - s3_multipart_parts.rs:829: give the SDK client an operation timeout (HTTP_TIMEOUT via timeout_config) so SDK sends and paginator waits fail at a deadline instead of hanging; keep enough room for the slow-body leg E test. - Add leg E stall tests for a signed single-shot body and an UNSIGNED-PAYLOAD body that go silent mid-body -> 400 RequestTimeout, no part committed. They pin gateway-s3 error.rs:341-343 (the direct PartBodyError match); deleting those lines currently passes all 21 tests (#669 v1's "stalled client answered 500"). - multipart_body.rs:114: poll the armed stall timer on ready empty pieces too (only non-empty bytes reset it), with a unit test of ready empty pieces past the deadline. - Record the store_topology / spare-server finding (crates/server/src/multipart.rs:612) as rejected in review-rejected.md, citing #1189 (out of scope per the brief).
- Sign-off session carry-forward (captured live, before §9 flattened it):
  No production bug found; the design fits. Rebuild to clear the red T4 batch-review gate and two test gaps. Keep the slice as is (size backstop is inflated by doc paragraph rewrites; new production code is ~70 KB, inside the brief's guide).
  - s3_multipart_parts.rs:829: give the SDK client an operation timeout (HTTP_TIMEOUT via timeout_config) so SDK sends and paginator waits fail at a deadline instead of hanging; keep enough room for the slow-body leg E test.
  - Add leg E stall tests for a signed single-shot body and an UNSIGNED-PAYLOAD body that go silent mid-body -> 400 RequestTimeout, no part committed. They pin gateway-s3 error.rs:341-343 (the direct PartBodyError match); deleting those lines currently passes all 21 tests (#669 v1's "stalled client answered 500").
  - multipart_body.rs:114: poll the armed stall timer on ready empty pieces too (only non-empty bytes reset it), with a unit test of ready empty pieces past the deadline.
  - Record the store_topology / spare-server finding (crates/server/src/multipart.rs:612) as rejected in review-rejected.md, citing #1189 (out of scope per the brief).
- Failing gate: C4 diff coverage: changed lines executed by the patch's tests (advisory) — diff coverage not measured — patch.diff does not apply on origin/main
- Failing gate: C5 surviving mutants on the bundle diff (cargo mutants --in-diff) (advisory) — 92 mutants tested in 41m: 13 missed, 49 caught, 29 unviable, 1 timeouts
- Failing gate: T4 batched multi-pass rubric review (3x codex, union, triaged) — review-branch: 3 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_1194/review-
- Full previous attempt preserved in `iteration-v1/` (patch.diff, build-notes.md, SUMMARY.md, check-*).
- Address the above; do NOT re-attempt the rejected approach unchanged. Satisfy the brief's Success criterion (the end result).

## Iteration 2 — carry-forward (from the previous attempt)
- Sign-off rationale: Keep the slice whole; no production design problem. Rebuild to clear the red T4 batch-review gate: - crates/gateway-s3/src/multipart_body.rs PartBody::poll_next: when a read's stall timer is armed, check its deadline against the runtime clock before accepting a ready non-empty piece (:142) or end-of-body (:150), as the empty-piece branch already does; a late-seen answer counts as no answer (core's rule, crates/core/src/multipart/stage.rs:64-71). Keep the rule that time with no pending read does not count. Add paused-clock unit tests: arm on Pending, advance past 30 s without polling, then make data / EOF ready -> PartBodyError::Stalled for both. - ListParts body-read deadline finding (crates/gateway-s3/src/multipart.rs:201/:297): out of scope (#1191, brief Scope). Record it as rejected in review-rejected.md citing #1191 and add a `// deferred: #1191` marker at the ListParts body check.
- Sign-off session carry-forward (captured live, before §9 flattened it):
  Keep the slice whole; no production design problem. Rebuild to clear the red T4 batch-review gate:
  - crates/gateway-s3/src/multipart_body.rs PartBody::poll_next: when a read's stall timer is armed, check its deadline against the runtime clock before accepting a ready non-empty piece (:142) or end-of-body (:150), as the empty-piece branch already does; a late-seen answer counts as no answer (core's rule, crates/core/src/multipart/stage.rs:64-71). Keep the rule that time with no pending read does not count. Add paused-clock unit tests: arm on Pending, advance past 30 s without polling, then make data / EOF ready -> PartBodyError::Stalled for both.
  - ListParts body-read deadline finding (crates/gateway-s3/src/multipart.rs:201/:297): out of scope (#1191, brief Scope). Record it as rejected in review-rejected.md citing #1191 and add a `// deferred: #1191` marker at the ListParts body check.
- Failing gate: C4 diff coverage: changed lines executed by the patch's tests (advisory) — diff coverage not measured — patch.diff does not apply on origin/main
- Failing gate: T4 batched multi-pass rubric review (3x codex, union, triaged) — review-branch: 2 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_1194/review-
- Full previous attempt preserved in `iteration-v2/` (patch.diff, build-notes.md, SUMMARY.md, check-*).
- Address the above; do NOT re-attempt the rejected approach unchanged. Satisfy the brief's Success criterion (the end result).
