# s3: CompleteMultipartUpload, end to end, and the restored-image gate (508.5)

> Do reads ONLY this file. Last of four children of #508 (tracker #670). It serves Complete over
> #658, so `aws s3 cp` of a large file works with default settings. **Read first:** 0016's verb
> × state table and decision 3
> (`docs/design/proposals/draft/0016-multipart-commit-protocol.md:894-1037`, table `:969-978`)
> and the restore requirement (`:836-841`, `:3017-3021`). Line numbers are at getwyrd/wyrd
> `origin/main` @ `376b106`; re-locate them on your base. **A move away from #670's issue text,
> agreed at the split:** the reaper-absent gate and its alarm are #668's; this child only puts
> Complete behind that gate.

- **Slug:** multipart-complete
- **Track:** alpha
- **Kind:** enhancement
- **Defect:** after #669 a client can stage parts but cannot publish them: Complete answers
  #667's `501 NotImplemented` (`crates/server/src/lib.rs:849`). Objects over 5 GB are
  impossible, and `aws s3 cp` / boto3, which switch to multipart above about 8 MB, fail on
  ordinary large uploads (issue #508's headline). Nothing stops a gateway on a restored metadata
  image from publishing over reclaimed bytes while the post-restore pass is incomplete.
- **Success criterion:** the four existing suites Scope lists pass with Complete's rows migrated,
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
- **Repo + branch target:** getwyrd/wyrd @ main
- **Reproduction:** n/a (new functionality). On a base with #669, Complete answers `501
  NotImplemented`, and `aws s3 cp` of a 16 MB file fails at Complete.
- **Falsifiability:** assertion-red, in-process, on a base carrying #669 and the external
  prerequisites (`Ordering note`): (A)–(E), (G) and (H) assert statuses and store effects the base
  does not give (Complete answers `501`); (F) reds on Complete's `503` and on the served arm. The
  test file references nothing this child adds. Record the base commit, its prerequisites and the
  RED leg's counts in `build-notes.md`.
- **Invariant to restore:** an object is published from exactly the parts the client named, in a
  body the request's signature authenticates (a signed payload digest, or signed `aws-chunked`
  chunks whose declared trailer checksum also matches), in their order,
  with the ETag those bytes determine, at most once per fingerprint; and no gateway
  publishes from a restored image whose post-restore pass it can see has not finished.
- **Scope:** replace the Complete body of the composition-root impl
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
- **External dependencies:** `aws cli (S3 gateway round-trip)`, `typos`, `docs-renderer`
- **Test file:** `crates/server/tests/s3_multipart_complete.rs` (NEW)
- **Difficulty:** high
- **Do model:** opus-max
- **Depends on:** 1194, 1193, 1030, 1007, 1008, 1009, 1010, 1011, 1013, 1085
- **Conflicts with:**
- **Ordering note:** **#669 was split on 2026-12-11** into #1192 (the aws-chunked decoder), #1193 (ListMultipartUploads) and #1194 (UploadPart and ListParts), and a split parent counts as met at once, so this field names #1194, which brings #1192 and #668, **and #1193**. Read #669 in this brief as #1194 and #1193. Complete itself needs none of #1193's listing, but two promises here do: (F) gates all six multipart verbs, and the Scope's migration of the router unit test says no multipart verb answers `501` any more. Without #1193 on the base, ListMultipartUploads still answers `501` from its unserved arm (`crates/gateway-s3/src/multipart.rs:62` on `20d7937`), before any gate. #1194 only conflicts with #1193, so it does not guarantee #1193 is on the base; this field does. It adds no wave: #1193 is wave 1, #1194 wave 2, this bundle wave 3. **#927 was split on 2026-11-01** into #1027, #1028, #1029 and #1030, and a split parent counts as met at once, so this field now names #1030, the last of the four. This bundle leads to or is the production caller, so it needs the whole commit (`0016:234-268`). Read #927 in this brief as those four slices. wave 4 of #508's split, on #669 (child-3): Complete needs staged parts.
  **The prerequisites are all resolved, and nothing is left to add to `Depends on`.** Merged to
  `main`: #813 (PR #824), #814 (#826), #808 (#822), #810 (#857), #693 (#799), #894 (#908), #895
  (#909), #932 (#942), #933 (#965), #653 (#930). The split parents map to the field: #927 to
  1030, which brings 1027 to 1029; #658 to 1007 to 1011; #659 to 1013 and 1014, which bring 1012; and #1014 was split on 2026-11-18 into #1083, #1084 and #1085, so this field names #1085, which brings the other two.
  Where this brief says #658 or #659, read those children. **#1007 is COMPLETE with no published
  branch**, so it must be published and carried or merged first (#1008's note says how). A
  prerequisite reaches the base only through the same `pdca flow` batch or by merging to `main`
  first; COMPLETE alone does not fold it. #658's Complete and #810's fence-generation record are the ones this child
  calls. Sign-off obligation: not ready, not merged, before #625 and #633 have merged
  (`0016:234-268`). This PR carries `Fixes #670`, and #508 closes once #667–#670 have.
- **Verification posture:** (A)–(C), (E)–(H): DEFAULT, in-process. (D): DEFAULT with a deadline.
  **DEFERRED, off-Check:** the issue's headline acceptance, `aws s3 cp <8+ GB file> s3://b/k`
  (auto-multipart, default settings) round-tripping `sha256`-identical, needs a running
  gateway, real disk and the AWS CLI, and is not reachable from `cargo xtask ci`. Do not fake it
  with a smaller object dressed up as one. **Named confirmer: Eduard Ralph at sign-off**, against
  a deploy stack on this host (aws-cli 2.36.1; doctor row `aws cli (S3 gateway round-trip)`),
  with the variable set `true`. Record the command and the `sha256` comparison in the sign-off
  notes.
- **Production reach:** this is the consumer the whole stack exists for: the tests drive real
  HTTP through the real router, SigV4 verifier, gateway, commit protocol and chunk store.
- **Citations expected:** cite `path:line` on your base for every change. Say in `build-notes.md`
  which payload mode aws-sdk-s3 and the deferred `aws s3 cp` run each send on Complete; if the CLI
  sends one (C2) refuses, raise it as a §6 item rather than widening (C2). Salvage from
  `results/issue_508/s3_multipart_upload.rs`: the harness and the ETag oracle (`:1-389`,
  `expected_multipart_etag` `:362`), `multipart_round_trip_is_byte_identical_and_etag_is_the_settled_composition`
  (`:390`), `verb_by_state_answers_are_exact` (`:881`, the Complete cells),
  `multipart_error_forms_are_exact` (`:1170`) and
  `publication_disposes_of_every_part_record_and_orphans_only_the_unnamed` (`:1656`). Do not
  carry over the single-PUT tests (`:1846`, `:1902`; #671's) or anything from
  `s3_multipart_lifecycle.rs` (#637's). Size budget: about 70–90 KB.
- **Prior-art check (triage cycles):** #508's v2 §9 (ETag composition, base staleness), v7 §9 and
  `review-batch.md` (decoded content length on the Complete body; epoch adoption, now #658's),
  #670's issue text (`Checksum*` children; the restored-image red case). Leg F's design was
  revised on 2026-10-15 after the plan review showed the record cannot be authoritative
  (`crates/core/src/multipart.rs`, `FenceGeneration` doc).
- **Disposition hint:** likely-fix

Plan-review response (2026-11-01, revision pass): all three findings hold. New leg C2 authenticates the body before Complete for signed and streaming requests, and refuses a body nothing proves. Refusing `UNSIGNED-PAYLOAD` is a choice made here to match DeleteObjects, and it is flagged for sign-off. Leg H now observes `Completed` and the object after the caller is dropped, and states the unknown-fence outcome from #1010's G5. The deferred dependency list was replaced with the actual mapping.

Plan-review response (2026-11-18, revision pass): both findings hold, checked on f54db83. (1) C2 now names exact fixtures. `UNSIGNED-PAYLOAD` and every `STREAMING-UNSIGNED-PAYLOAD-TRAILER` body with a declared trailer get `400 InvalidRequest` from this verb's own arm. The case with no `x-amz-trailer` header stays the shared verifier's `403 AuthorizationHeaderMalformed`, so shared authentication is not touched. (2) EntityTooSmall is assigned to core Complete's validator, with a new `TooSmall` reason in core and the seam and a minimum passed by the adapter; a wire-layer check is rejected because it races part replacement and breaks identical retries. Same gap as #668/#669, found in this pass: Scope now migrates the existing Complete rows, and the criterion requires those suites to pass.

Plan-review response (2026-11-19, amended at the human's direction): the 5 MiB minimum part size moves out of core and the seam into the S3 layer, so Wyrd's own model carries no S3 rule. This replaces point (2) of the 2026-11-18 line. Its two reasons for core did not hold. Retries: `list_parts` answers `NoSuchUpload` on a `Completed` upload, so the S3 layer skips the check and the tombstone still answers. Races: core publishes only a part whose digest equals the ETag the client named (`complete.rs:1136`), so the size the S3 layer read is the size of any part Complete could publish. The criterion adds a leg proving core still publishes a too-small part list sent straight to the seam.

Plan-review response (2026-12-11, revision pass): all three findings hold. (1) The "exact with no race" claim was wrong for a list the check did not match. Scope now states the gap: an UploadPart that commits between the S3 layer's listing and core's fence can turn that list into a match that publishes a short non-final part. It keeps the human's S3-only rule (2026-11-19) and accepts the gap. Only the same upload's writer can cause it, and the result is an object Wyrd allows. Closing it would move `InvalidPart` ahead of the state answer for every `Completing` session, or need a seam change. Flagged for sign-off. (2) Leg C now asserts the `Completing` cells: `409` for an identical list and for an unmatched one, and the one departure from the table, `400 EntityTooSmall` for a matching list with a short non-final part. Also flagged for sign-off. (3) `Depends on` now names 1193, so ListMultipartUploads is served on the base and the six-verb gate and the "no `501` left" migration both hold. This adds no wave. Also fixed: the router unit test now lives in `crates/gateway-s3/src/tests/routing.rs` on main.

## Iteration 1 — carry-forward (from the previous attempt)
- Sign-off rationale: Auto-iterate (round 1): rebuilding for the implementation-level findings — C5 Causal adequacy — Strengthen the discarded-fragment oracle — earlier part-2 marks can satisfy the count while the latest unnamed replacement has no marks, leaving a retirement regression undetected (`crates/server/tests/s3_multipart_complete.rs:1930`, `crates/server/tests/s3_multipart_complete.rs:2010`; `AGENTS.md:190`).; T4 Contribution — Confirm the unpublished #508 v2/v7 dispositions and #625 landing obligation — path-based history searches ran, but cannot establish the omitted rejection records, and #625's tracker remains open despite reaper code being present (`brief.md:226`, `brief.md:248`, `reviewer-evidence/prior-art.json:1`).; **One (H2) negative assertion can never fail, and the others are checked before the task is known to have finished.** `crates/server/tests/s3_multipart_complete.rs:2256-2262` (`ready`) stages 5 MiB + 1,000 B. At the test's 64 KiB chunk size that is 81 chunks. 81 is under `MAX_MAP_CHUNKS` (158), so the object would be published flat, and no `seg:` record is ever written whether core behaves or not. That makes the "no segment record" check at `:2387-2390` always pass. The other two negative checks (`Completing@1` at `:2381-2386`, no dirent at `:2391-2394`) run as soon as the poll at `:2359-2373` sees the read after release. Nothing waits for the detached Complete task to end. If core wrongly took the in-doubt fence as its own (the #1010 G5 bug this leg guards against), it would flip a few milliseconds later, and the test could still pass. The red leg never ran these lines: the test panicked earlier, at `:2281` (`Refused(NotImplemented)`). **Fix:** stage more than 158 chunks, as leg (A) does with 162. Then wait for the adapter's in-doubt log (`capture().errors_naming(&upload_id)`, emitted at `crates/server/src/multipart.rs:1038`) before the negative checks.; **The restore gate's fail-closed arm has no test.** `crates/gateway-s3/src/multipart.rs:312` answers an unreadable record as an error. `crates/server/src/multipart.rs:561` turns a record that fails to decode into `Err`. `docs/design/architecture/06-runtime-view.md:69` promises "a record it cannot decode refuses them `500 InternalError`, never read as absent or complete". Leg (F) plants only canonical bytes (`s3_multipart_complete.rs:2134-2160`). A mutant that maps the decode error to `Ok(None)` would pass all 15 tests, and that turns the gate from fail-closed into fail-open. **Concrete case:** plant `mpufence` = `{"generation":0,"complete":false}` (generation 0 is refused at decode) or non-JSON bytes, then assert `500 InternalError` on all six verbs with nothing published.; **`unrecorded_etag` has no test.** `crates/server/src/multipart.rs:468`, `:523-546`. This is a hand-written copy of core's answer order (state first, then list order, then `InvalidPart`) for an ETag that is not 64 lowercase hex characters. No test in `s3_multipart_complete.rs` or the adapter's unit tests (`multipart.rs:1333`) sends one. A wrong arm would pass everything. **Concrete cases to pin:** a `Completing` session plus a Complete naming a part by an MD5-shaped ETag such as `"d41d8cd98f00b204e9800998ecf8427e"` should answer `409 OperationAborted`, not `400 InvalidPart`. An `Open` upload plus a staged part's ETag in uppercase hex should answer `400 InvalidPart`, with nothing published and no inode spent. A `Completed` upload plus a bad ETag should answer `404 NoSuchUpload`.; **Stale architecture doc (the rubric's docs-currency MUST).** `docs/design/architecture/05-building-block-view.md:256` still says "No gateway reads it yet. The gateway gate (#508) needs a restore-scoped signal beside it…" about the `mpufence` record. This patch makes the S3 front door read that record before every multipart verb. The patch updates section 6.5 and the building-block paragraph at `:137`, but not this sentence.; `crates/server/tests/s3_multipart_complete.rs:2010`: The retirement assertion can pass without marking the latest unnamed part. Part 2 is uploaded twice at lines 1930–1931, so marks for its superseded version alone can make `marks.len() > wanted.len()` true even if its current version remains entirely unmarked. Capture each version's chunk references before replacement/completion and use the existing `positions` helper to assert every expected orphan key. This confirms the frozen batch review's test-gap finding.; `crates/gateway-s3/src/multipart_complete.rs:210`: Feeding the entire buffered body to `streaming::decode` as one item introduces unnecessary repeated copying. The decoder copies that item into its buffer (`crates/gateway-s3/src/streaming.rs:358`), then removes each chunk's header and data with prefix `Vec::drain` calls (`crates/gateway-s3/src/streaming.rs:390`, `crates/gateway-s3/src/streaming.rs:442`). Each removal shifts the remaining body, making copying grow with body size times chunk count. Feed bounded slices of the buffered `Bytes` to the existing decoder, preserving the body cap and authentication checks, so multi-chunk Complete requests retain incremental decoding costs.; `crates/server/tests/s3_multipart_complete.rs:2010`: the orphan-count assertion does not prove that the latest unnamed part was retired. Marks from its earlier replacement can satisfy `marks.len() > wanted.len()` even if the latest part's retirement obligation disappears without its fragments being marked. Capture both versions' fragment positions before replacement/publication and assert every expected orphan key, retaining the existing assertion that published fragments are unmarked. This corroborates the frozen T4 finding; it is a test gap, not evidence that the implementation leaks bytes. Threat model: §14.5 Torn write / half-commit observable (orphan collectability), §14.5 Write-path DoS / resource exhaustion, §14.6.; `crates/server/tests/s3_multipart_complete.rs:2143`: the new restore-gate test covers incomplete, complete and absent records, but neither a corrupt `mpufence` value nor a failed metadata read. The implementation at `crates/server/src/multipart.rs:558` currently propagates both errors correctly; that fail-closed property lacks an abuse-case test. Add both fault cases and assert refusal before any multipart operation, with no publication or session mutation. Otherwise treating an unreadable record as absent could silently admit Complete over reclaimed bytes. Threat model: §14.5 Premature GC of a still-referenced fragment, §14.6–§14.7.; T4 batched multi-pass rubric review (3x codex, union, triaged) FAILED (gating) — review-branch: 3 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_670/review-b. Deferred, not addressed here: 7 finding(s) that need human judgment, held in deferred-findings.json for the human at handover — not build work
- Failing gate: C4 diff coverage: changed lines executed by the patch's tests (advisory) — diff coverage not measured — patch.diff does not apply on origin/main
- Failing gate: T4 batched multi-pass rubric review (3x codex, union, triaged) — review-branch: 3 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_670/review-b
- Full previous attempt preserved in `iteration-v1/` (patch.diff, build-notes.md, SUMMARY.md, check-*).
- Address the above; do NOT re-attempt the rejected approach unchanged. Satisfy the brief's Success criterion (the end result).
