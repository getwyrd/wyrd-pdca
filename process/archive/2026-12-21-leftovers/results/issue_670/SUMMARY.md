# Result — issue 670 / multipart-complete

## 1. Spec (from brief.md)              ← Check verifies against THIS
- Defect: after #669 a client can stage parts but cannot publish them: Complete answers
  #667's `501 NotImplemented` (`crates/server/src/lib.rs:849`). Objects over 5 GB are
  impossible, and `aws s3 cp` / boto3, which switch to multipart above about 8 MB, fail on
  ordinary large uploads (issue #508's headline). Nothing stops a gateway on a restored metadata
  image from publishing over reclaimed bytes while the post-restore pass is incomplete.
- Success criterion: the four existing suites Scope lists pass with Complete's rows migrated,
  and the NEW file `crates/server/tests/s3_multipart_complete.rs` passes, with
  the gateway served in-process through `wyrd_server::cli::serve_s3` over
  `RedbMetadataStore::in_memory`, a retained store handle, a lowered `with_chunk_size`, and
  `WYRD_S3_MULTIPART_REAPER_DEPLOYED=true` except where (G) says. Every answer is **exact status
  + exact S3 code**:
  - **(A) The round trip.** `create_multipart_upload` → `upload_part` × N out of order, at least
    one non-final part not a whole multiple of the chunk size → `complete_multipart_upload`
    succeeds, and a GET returns the object **byte-identical** to the parts concatenated in
    part-number order. The returned ETag is `lowercase_hex( SHA-256( d₁ ‖ … ‖ d_N ) ) + "-" + N`
    over the **raw 32-byte** digests, in ascending part-number order, over exactly the parts
    named, quoted, **never MD5** (ADR-0047). The test computes it from the part bodies.
  - **(B) aws-cli v2's body is accepted.** A Complete body whose `<Part>` elements carry
    `ChecksumCRC32` / `ChecksumCRC32C` / `ChecksumSHA1` / `ChecksumSHA256` children (what
    aws-cli v2's default integrity protections send) completes as (A). The rejected monolith
    answered `400 MalformedXML` here and failed its own 8 GB case.
  - **(C) The answer table for Complete.** An identical Complete retry inside the tombstone
    window → `200` with the recorded ETag. A Complete reusing the upload id with a **different**
    part list → `404 NoSuchUpload` (the `complete_fingerprint` rule). A part list naming an
    unstaged part → `400 InvalidPart`; out of order → `400 InvalidPartOrder`; both **without
    publishing** (GET of the key answers what it answered before). A non-final part under 5 MiB
    → `400 EntityTooSmall`, nothing published, and the upload stays usable (a Complete naming
    parts of legal size then publishes). The check is the S3 layer's alone (Scope); also a part
    replaced by a smaller one after an earlier, valid listing → `400 EntityTooSmall`. Core and
    the seam keep no minimum: the same too-small part list sent straight to the gateway's own
    `complete_multipart_upload` (no S3 request) publishes. A body that is not well-formed XML → `400 MalformedXML`; a body over
    the size cap → `400 MalformedXML` without being read unbounded (*Protocol input*,
    `../wyrd/AGENTS.md`). An `aws-chunked` Complete body whose decoded length differs from its
    `x-amz-decoded-content-length` is refused (the v7 batch found it unchecked). Complete after
    Abort → `404 NoSuchUpload`. **A `Completing` session** (planted as canonical bytes over staged
    parts; `0016:976`): an identical Complete, and a Complete naming a part outside the frozen set,
    each → `409 OperationAborted` (forwarded; core's state answer comes first,
    `crates/core/src/multipart/complete.rs:1084-1086` on `20d7937`). The one cell where the S3
    layer answers before the state: a list that matches the frozen set and names a non-final part
    under 5 MiB → `400 EntityTooSmall`, nothing published, the session still `Completing`. The
    listing carries no state (`MultipartListPartsAnswer::Listed`,
    `crates/gateway-core/src/lib.rs:661`), and the minimum is the S3 layer's request validation,
    which runs before Complete is called, as `MalformedXML` and (C2)'s refusals do. (**For
    sign-off:** 0016's table answers `409` to every Complete on a `Completing` session.)
  - **(C2) The body is authenticated before Complete is called.** The verifier reads no body and
    leaves that to its caller (`crates/gateway-s3/src/sigv4.rs:395-399`), and no prerequisite does
    it for this verb. Match on the payload mode exhaustively, as DeleteObjects does
    (`crates/gateway-s3/src/lib.rs:2426-2459` on f54db83), so no mode can be added that skips
    the check. Unlike DeleteObjects, which refuses every streaming body, this verb accepts
    **signed** `aws-chunked`, whose chunk signatures do prove the body. A swapped part list
    publishes the wrong object, so a body nothing authenticates is refused. Each refused case
    publishes nothing, and GET of the key answers what it answered before. Exact fixtures and
    answers:
    - **Signed** (`x-amz-content-sha256` is the hex digest): a hand-signed request whose XML is
      then replaced by another valid part list → **`400 XAmzContentSHA256Mismatch`**, and the
      session stays `Open`. The original XML then publishes.
    - **Signed `aws-chunked`** (`STREAMING-AWS4-HMAC-SHA256-PAYLOAD`, and its `-TRAILER` form
      with `x-amz-trailer: x-amz-checksum-crc32`): a tampered chunk → `403
      SignatureDoesNotMatch`; a wrong trailer checksum → `400 BadDigest` (`streaming::decode`
      and its mapping, `lib.rs:4012-4038` on f54db83).
    - **Nothing authenticates the body → `400 InvalidRequest` from this verb's own arm, before
      the body is parsed:** (i) `UNSIGNED-PAYLOAD`; (ii) `STREAMING-UNSIGNED-PAYLOAD-TRAILER`
      with `x-amz-trailer: x-amz-checksum-crc32` and a correct trailer (an unsigned checksum
      proves no sender); (iii) the same with the declared trailer never sent. (**For
      sign-off:** real S3 accepts (i) and (ii).)
    - **Not this verb's answer:** `STREAMING-UNSIGNED-PAYLOAD-TRAILER` with **no**
      `x-amz-trailer` header is refused by the shared verifier before dispatch, `403
      AuthorizationHeaderMalformed` (`sigv4.rs:568-571`, answered at `lib.rs:1922-1943`). Assert
      that answer and that nothing publishes; do not change shared authentication to turn it
      into a `400`.
  - **(D) Publication and accounting, by deadline.** After Complete and its bounded drain (poll
    the store through `MetadataStore::scan` to a deadline, never sleep), the session record is
    `Completed` (a tombstone; deleting it is #625's `W_tombstone`), the `part:` / `psum:` records
    of the published parts are gone, and no `orphan:` record exists for any published chunk. A
    Complete over an existing object orphan-marks the **prior** generation's chunks. **Do NOT
    assert that Complete releases admission capacity:** `mpuctl.count` counts tombstones and is
    decremented only in the terminal delete after `W_tombstone` (`0016:348`, `:966-968`,
    `:2029-2031`). A test expecting it would contradict the identical-retry rule in (C).
  - **(E) Target and alias.** With a live upload `U` with staged parts on `/b/k` and a second
    bucket `b2`: Complete naming `U` on `/b/other` and `/b2/k` → `404 NoSuchUpload`, nothing
    published there, and a Complete on `/b/k` then publishes. On a live upload at `/b/a/k`,
    Complete on `/b%2Fa/k` → `400 InvalidBucketName` and nothing published.
  - **(F) The restored image: the guarantee is the deployment order, and the gate is defence in
    depth.** #810's record (`FenceGeneration` under `MPUFENCE_KEY`,
    `crates/core/src/multipart.rs:1178`, `:2016-2060`) cannot tell this restore's completion from
    one the image carried, because a restore rewinds it too, so it cannot be the guarantee. The
    gate: while the record is **present and not complete**, every one of the six multipart verbs
    answers `503 ServiceUnavailable` (code `ServiceUnavailable`, `<Message>` naming the
    condition), and ordinary `PutObject` / GET / DELETE are unaffected. Record **absent**, or
    `complete: true`: the verbs serve. Plant each of the three cases as canonical record bytes
    and assert all six verbs, status and code. Read the record and nothing else: write no
    generation counter, add no restore-scoped signal, and do not infer completion from session
    states.
  - **(G) Complete is behind #668's gate.** With the variable unset, Complete answers `503
    ServiceUnavailable` naming `WYRD_S3_MULTIPART_REAPER_DEPLOYED`. Serialise every gateway start
    in this file behind one file-local lock across `set_var` and the start, or put this leg in a
    second NEW binary and list it in `Test file`; say which.
  - **(H) Complete is never dropped once it may have committed.** The adapter call into #658's
    Complete runs to its end after the request is gone; no timeout wraps it; its in-doubt error,
    **and its stopped error (a fence it holds and could not release; #658's brief)**, answer
    `500 InternalError`, never a protocol answer, logged with the upload id. Test it at the
    adapter boundary through `MultipartGateway::complete_multipart_upload`, with the held-commit
    wrapper #668's test uses (copy it). Hold Complete's fence commit, drop the future, then two runs:
    - **(H1) The whole operation outlives the caller.** Release by applying the batch and answering
      plain `Committed`, with every later commit passing. Within a deadline the session decodes
      `Completed` and GET returns the expected object byte-identical. An adapter that keeps only
      the held commit alive leaves the session `Completing` and fails here.
    - **(H2) An unknown fence stays in doubt.** Release by applying the batch and answering
      `CommitUnknownResult { may_still_commit: false }`. An unknown initial fence never proves
      ownership (#1010, G5), so nothing publishes: assert the drop guard, a read of `mpu:<id>` logged
      after the release, no `seg:` record, no flip, and the session still `Completing@E+1` for the
      reaper. If your base behaves otherwise, report it rather than adjust the test. Over the
    wire, with every commit answered `may_still_commit: true` unapplied, Complete answers `500
    InternalError`.
- Repo + branch target: getwyrd/wyrd @ main
- Scope: replace the Complete body of the composition-root impl
  (`crates/server/src/lib.rs:799-890`) with a call into #658's Complete, spawning the post-Complete
  drain with #659's functions; the target check; the in-doubt and stopped answers and the
  cancellation ownership; the restored-image gate (F), applied at #668's gate point so it covers
  all six verbs. In `crates/gateway-s3/src/lib.rs`: replace #667's Complete `501` arm with
  dispatch; the `CompleteMultipartUpload` request grammar (tolerating `Checksum*` children,
  size-capped, decoded-length enforced, authenticated as (C2) says before Complete is called) and
  the `CompleteMultipartUploadResult` body. Docs:
  Complete in `docs/design/architecture/06-runtime-view.md`, **and the deployment-order
  requirement**: after a metadata restore, the post-restore pass runs before any gateway is
  re-enabled, with the reason the gate cannot replace it. Capability matrix: if
  `crates/validate/src/matrix.rs` is on your base, move the Complete row as #668 moved its rows,
  and update the exact-row assertion. **The minimum part size (`EntityTooSmall`), assigned
  here, to the S3 layer only.** It is an S3 rule, not Wyrd's: 0016 sets no minimum, and core and
  the seam must not learn one. No change to core (`crates/core/src/multipart/complete.rs`,
  `InvalidPart` at `crates/core/src/multipart.rs:5239-5248`) or to the seam's vocabulary
  (`MultipartInvalidPart`, `crates/gateway-core/src/lib.rs:480-487`). The check lives in
  `crates/gateway-s3`, in Complete's own arm, after the body is parsed and before
  `complete_multipart_upload` is called, using the seam call that already reports part sizes:
  `list_parts` (`crates/gateway-core/src/lib.rs:812`, `ListedPart::size` at `:583-593`). Rule:
  if the list the client named is strictly ascending and every named part appears in the
  listing with the ETag the client named, then any named part other than the last whose listed
  size is below 5 MiB (5,242,880 bytes) answers `400 EntityTooSmall` and Complete is not
  called. Any other list (a part missing, a different ETag, out of order) goes to Complete
  unchanged, so core's existing answer stands. If `list_parts` refuses (for example
  `NoSuchUpload` on a `Completed` upload, `crates/core/src/multipart.rs:5633-5641`), skip the
  check and send the Complete as is: an identical retry is then still answered from the
  tombstone with `200`. If `list_parts` fails with an error, answer as the S3 layer answers any
  seam error. **What the rule guarantees, and its one gap.** For a list the check matched, it is
  exact: core publishes only a part whose recorded digest
  equals the ETag the client named (`complete.rs:1136`), and the same ETag means the same bytes,
  so the size read by the S3 layer is the size of any part Complete could publish. A part
  replaced between the listing and Complete changes its ETag, and core refuses it as
  `InvalidPart`. For a list the check did **not** match (a named part missing,
  or listed with another ETag), it is not exact. Core validates against the part set its fence
  froze (`crates/core/src/multipart/complete.rs:1146-1160` on `20d7937`; module doc `:4-16`), so
  an UploadPart of the same upload that commits between the S3 layer's listing and core's fence
  can make the list match, and that Complete publishes with a non-final part under 5 MiB.
  **Accepted here, not fixed:** only a writer of the same upload can do it, racing its own
  Complete with a part whose SHA-256 it named in advance; the result is an object Wyrd's model
  allows (0016 sets no minimum, and (C) shows the seam publishes such a list). Closing it would
  need the S3 layer to refuse every unmatched list itself, which puts `InvalidPart` ahead of the
  state answer for every `Completing` session, or a seam change, which this brief rules out.
  Document the gap in `06-runtime-view.md` beside the rule; no leg asserts it. (**For sign-off.**)
  Cost: one extra part-set read per Complete. **Existing assertions
  this change contradicts, migrated here**, on #669's assembled base (#668 and #669 migrated
  only their own verbs). Each suite must pass afterwards. Only the Complete rows' expected answer
  changes: none of these suites declares the reaper, so the gate refuses Complete with `503
  ServiceUnavailable` naming the variable, before the body is read. Every protection stays.
  Line numbers are f54db83's; re-locate them:
  - `crates/server/tests/s3_multipart_routing.rs`: the CompleteMultipartUpload row of
    `well_formed_multipart_shapes_answer_501_naming_the_operation` (`:703-720`).
  - `crates/server/tests/multipart_gateway_seam.rs`: leg 1's own assertions on the real adapter
    (`:109-111`): `complete_multipart_upload` with the malformed id `u` answers
    `Refused(NoSuchUpload)`. In `every_multipart_form_still_answers_501_without_entering_the_seam`
    (`:389-403`) every form now answers `503`, and both counters stay `0`; rename it to say so.
  - `crates/gateway-s3/src/tests/routing.rs` (on `20d7937`, `:714`; it was in `lib.rs` on f54db83), unit test `the_router_answers_each_query_route_and_reaches_no_write`
    (`:5705-5716`): any Complete row; the "a `501` names its selector" check moves to a
    non-multipart row (no multipart verb answers `501` any more).
  - `crates/validate/tests/s3_client_smoke_verbs.rs`: the `CompleteMultipartUpload` probe case
    (`:1110-1122`).
  / out of scope: the ETag computation, fingerprint,
  tombstone and drain themselves (#658, #659); the reaper and `W_tombstone` (#625); the operator
  exit (#633); leg E's telemetry (#668); a restore-scoped signal (no issue; the human may file
  one); the trait's methods and `MultipartRefusal` arms (no new arm unless #668 added one for a
  gateway-side `503`, in which case reuse it; no seam vocabulary change);
  any part-size rule in core or the seam (the 5 MiB minimum is the S3 layer's alone);
  single-PUT behaviour; any file under `docs/design/adr/` or `docs/design/specs/`; any edit to
  0016.

## 2. Disposition claimed               ← sign-off confirms or overrides
- Outcome: likely-close   (issue closed upstream 2026-12-13 by PR #1216, outside the cycle)
- Confidence: medium
- Recommendation: (set by Do)

## 3. Correctness (Check — chain)
- C1 Spec: none — brief.md
- C2 Reproduction (red pre-fix): none — N/A — close disposition (no patch to verify)
- C3 Change: none — patch.diff
- C4 Verification (red→green): none — N/A — close disposition (no patch to verify)
- C5 Causal adequacy: none — reviewer + human sign-off

## 4. Conformance (Check — stack)
- T1 Structure: none — N/A — close disposition (no patch to verify)
- T2 Shape: none — N/A — close disposition (no patch to verify)
- T3 Runtime: none — N/A — close disposition (no patch to verify)
- T4 Contribution: none — N/A — close disposition (no patch to verify)
- T5 Judgment: none — reviewer + human sign-off
- T5 judgment: → see §5.

## 5. Advisory review (artifact-only, decorrelated)
Reviewer ran without build-notes.md. Summary:

# Advisory review — SKIPPED (close disposition)

The reviewer leaf was skipped: this bundle's Plan concluded a close / no-fix disposition (likely-close), so there is no patch to review.

- NEEDS-HUMAN — Confirm the close disposition 'likely-close' (no patch was built). Override to a fix path (iterate-to-Do) if the close is wrong.


### Finding triage — shadow mode, does not route (docs/finding-triage.md)

Triage unavailable this round: ModuleNotFoundError: No module named 'anthropic'

## 6. NEEDS-HUMAN — items the human must clear before sign-off
- [ ] Confirm the close disposition 'likely-close' (no patch was built). Override to a fix path (iterate-to-Do) if the close is wrong.
- [ ] **The minimum-size check's claimed race proof misses its bypass branch.** `brief.md:153-165` forwards a missing/mismatched listing to Complete unchanged, assuming core will refuse it. Core instead reads the current part set (`crates/core/src/multipart/complete.rs:1139-1167`); part commits can insert or replace those records while the session is Open (`crates/core/src/multipart/commit.rs:13`, `:1199-1213`). A listing mismatch can therefore become a match before core validates, allowing publication of a non-final part whose size the S3 layer never validated. The equal-ETag argument only proves safety for entries that actually passed the earlier check. Revise the forwarding rule to require size evidence for every path capable of fresh publication, preserving tombstone retries, and add a deterministic concurrency criterion covering changes from missing/mismatched to matching parts.
- [ ] **The same precheck changes the normative answer for an already-Completing session.** `brief.md:153-156` mandates `400 EntityTooSmall` without calling Complete whenever matching listed parts include a short non-final part. But ListParts also returns the frozen set in `Completing` (`crates/core/src/multipart/answers.rs:581-588`), and the seam's `Listed(Vec<ListedPart>)` carries no state discriminator (`crates/gateway-core/src/lib.rs:659-665`). Such a request would receive `400` instead of the required `409 OperationAborted`: core explicitly answers state before list validation (`crates/core/src/multipart/complete.rs:1082-1104`; `docs/design/proposals/draft/0016-multipart-commit-protocol.md:976-985`). Criterion (C) omits this cell. Reconcile the S3-only validation constraint with state precedence and require an exact Completing-state assertion; otherwise the proposed tests can all pass while the mandated verb table changes.
- [ ] **The split dependency chain no longer supports the all-six-verbs promise.** `brief.md:196` assigns ListMultipartUploads to #1193, excludes it from the stated prerequisite chain, and says Complete needs none of its listing. Yet (F) requires all six verbs to serve when the restore record permits it (`brief.md:92-96`), and the migration instructions assert that “no multipart verb answers `501` any more” (`brief.md:179`). The supplied target still has a separate ListUploads `501` arm (`crates/gateway-s3/src/multipart.rs:55-62`) and an unimplemented adapter (`crates/server/src/lib.rs:893-898`). Either establish #1193 as already landed or add its dependency, or revise the served-state expectations and migrations to retain the unsupported listing response. Leaving both promises intact silently makes implementing another verb part of this Complete-only slice.

## 7. Proven / not proven
- Proven by which oracle: gates overall = pass (stub oracles).
- Unproven / needs manual run: anything flagged in §6.

## 8. Ready-to-ship attachments
- patch.diff
- tracker-comment.md     (ALWAYS, every tracker item)
- build-notes.md         (builder rationale — for the human, not the reviewer)

## 9. Check sign-off                     ← human completes Check here
- Disposition confirmed / overridden:
- Outcome: discontinued
- Iteration delta (if iterating): landed outside the cycle by PR #1216; #670 closed 2026-12-13
- By / date: Eduard Ralph / 2026-12-16

## 10. Act candidates (hints for the next Act review)
- Plan advisory: 3 finding(s); brief revised: yes (plan-advisory-*.md)
- (empty is the common case)
