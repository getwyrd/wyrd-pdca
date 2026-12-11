<!-- pdca:split-proposal v1 -->
# Split proposal — issue 669

> **Intake-cap override (wyrd-pdca-P1).** Granted by the human (Eduard Ralph) in this Plan session
> on 2026-12-11, for **this split of #669 only** ("override the top limits for the split"). It is
> no licence for any other alpha brief. The script, run before drafting:
>
> ```
> $ scripts/plan-cap --track alpha --need 3
> planned 5/6 (cap, track alpha) — room for 1, need 3: Plan intake closed
>   PLANNED            2  1098 670
>   BUILT              3  508 625 633
>   rule wyrd-pdca-P1 (docs/INTEGRATION.md §11): no new brief in track alpha, no `pdca split --accept`, no split or reslicing proposal until its sign-offs make room.
> ```
>
> #669 is UNPLANNED (its brief was archived to `iteration-v2/` by the 2026-12-10 iterate-plan), so
> it is not in the count. Accepting marks it `split` and adds three children. Measured after
> acceptance: alpha is at **9/6** (`PLANNED 1098 1192 1193 1194 670`, `BUILT 508 625 633 669`), not
> the 8/6 first estimated: the split parent shows BUILT until its split is signed off, then leaves
> the count. Children 2 and 3 cannot build until #668 (PR #1187, open) is on
> their base, so two of the three add count before they add work in flight.
>
> Authored in the Plan session, not by the splitter leaf: `pdca split 669` needs a `brief.md` at
> the bundle root, and #669's is archived. `--accept` rebuilds the parent's Plan artifact from
> `iteration-v2/brief.md`.

## Why this slice is oversized

Iteration 2 of #669 measured **163 KB of production logic across 18 files** (budget 150 KB / 15),
up 37% in one round, and each Check round found new implementation-level findings. The human's
2026-12-10 sign-off (`iteration-v2/SUMMARY.md` §9) asked for a re-slice along the seams
`sizing.json` found. The slice is three outcomes that can each ship alone:

1. **The aws-chunked decoder ends where its transport ends and stops with its consumer.** Both
   faults are in `crates/gateway-s3/src/streaming.rs`, which PutObject already uses. They are
   PutObject defects today, provable through PutObject, and UploadPart only inherits them.
2. **ListMultipartUploads.** It lists the sessions #668 opens. It needs no part, so it does not
   wait on UploadPart.
3. **UploadPart with ListParts.** These stay together: every UploadPart leg (replace, mismatch
   leaves the part unchanged, copy refusal, wrong target) checks its result through ListParts, and
   splitting them would force planted-record stand-ins.

Three follow-ups from the 2026-12-10 sign-off are **not** children: drain topology (#1189), the
wide-scheme part cap (#1190) and a front-door request-body deadline (#1191) are latent in the shipped binary and
go to their own issues. The slot that a failed part body keeps (16 failures wedge a live upload)
is a core defect against `0016:2860`. It also goes to its own issue (#1188), and child-3 narrows its claim
to match (see child-3's *Known limit*).

## Wave sketch

- **Wave 1: child-1 and child-2, in parallel.** They share no file: child-1 is the decoder
  (`streaming.rs`, and at most the decoder's own error answer); child-2 is the uploads listing
  (composition root, the multipart router arm, a listing module, docs, the matrix row and its
  migrated-suite rows). child-1 builds on `main`. child-2 needs #668 on its base.
- **Wave 2: child-3.** It **depends on child-1**: an aws-chunked UploadPart is only correct once
  the decoder ends at transport end and releases its reader when staging stops, and child-3's leg C
  proves that on the UploadPart path. It **conflicts with child-2**: both move a verb into the same
  `served` match (`crates/gateway-s3/src/multipart.rs:116-143`), both write the listing XML and
  paging, both replace bodies in `crates/server/src/lib.rs` and add to the adapter
  `crates/server/src/multipart.rs`, and both edit the same rows of `s3_multipart_routing.rs`,
  `multipart_gateway_seam.rs`, the smoke-verb probes, `matrix.rs` with its exact-row assertion, and
  `06-runtime-view.md`. A conflict rather than a dependency, so a child-2 that iterates does not
  hold child-3.
- **External prerequisite: #668** (COMPLETE, PR #1187 open, `f69e011`). Proposal ordering fields
  can only name siblings, so `668` is added to child-2's and child-3's `Depends on` after
  acceptance. It reaches their base only by merging PR #1187 to `main` first or by riding the same
  `pdca flow` batch: COMPLETE alone does not fold it.
- **After the split, #670 (Complete) should depend on child-3**, not on #669: a split parent counts
  as met at once, so #670's `Depends on: 669` would release it before UploadPart exists.

<!-- pdca:child child-1 -->
# s3: an aws-chunked body ends where its transport ends, and its reader stops with its consumer (508.4a)

> Do reads ONLY this file. First of three children of #669 (508.4), split on 2026-12-11. The
> `aws-chunked` decoder is shared: PutObject uses it today, #668's multipart body check uses it, and
> UploadPart (a sibling child) will. This child fixes it once and proves it through PutObject and at
> the decoder. Line numbers are getwyrd/wyrd `origin/main` @ `20d7937`; re-locate them on your base.

- **Slug:** aws-chunked-body-end
- **Track:** alpha
- **Kind:** bug
- **Defect:** the `aws-chunked` decoder (`crates/gateway-s3/src/streaming.rs:196-223`) has two
  faults that every caller inherits.
  (1) **It reports a clean end before the transport has ended.** Under the plain no-trailer framing
  (`STREAMING-AWS4-HMAC-SHA256-PAYLOAD`), the terminating zero-length chunk returns end-of-body at
  once (`:421-431`), without reading on. Bytes the client sends after the terminator, inside its
  `Content-Length`, are dropped and the PUT answers `200`. A body whose `Content-Length` declares
  more than its framing carries is committed before the rest arrives, or whether or not it ever
  does. The `-TRAILER` framings already refuse trailing bytes (`:563-573`).
  (2) **Its reader outlives its consumer.** `decode` spawns the reader and drops its handle
  (`:204`). The reader notices its consumer is gone only when it next has a chunk to send
  (`:209-211`), so when the consumer stops while the client is quiet, the task keeps the request
  body and its buffers alive until the client disconnects.
- **Success criterion:** the NEW file `crates/server/tests/s3_aws_chunked_body_end.rs` passes,
  with the gateway served in-process on a loopback listener (as
  `crates/server/tests/s3_streaming_trailer.rs:94-120` does) and each request written as raw bytes
  on a TCP socket, so the test controls the framing, the `Content-Length` and when the client stops
  sending. Every answer is **exact status + exact S3 code**:
  - **(A) Bytes after the terminator.** A signed no-trailer aws-chunked PutObject whose
    `Content-Length` covers its framing plus 5 bytes after the terminating chunk → `400
    InvalidRequest`. The key is not written: a GET answers `404 NoSuchKey`, and when the key
    already held an object, GET still returns that object's bytes.
  - **(B) A body shorter than its `Content-Length`.** A signed no-trailer PutObject whose
    `Content-Length` is 10 bytes more than the framing it sends. The client sends the whole
    framing, then shuts down its write half → `400 IncompleteBody`, and the key is not written (as
    A).
  - **(C) The well-formed body still works.** The same PutObject with `Content-Length` exactly its
    framing → `200` within 5 s, and GET returns the bytes. This guards against a fix that waits for
    bytes the `Content-Length` says are not coming.
  - **(D) The reader stops with its consumer.** At the decoder, through the public
    `wyrd_gateway_s3::streaming::decode` and `wyrd_gateway_s3::sigv4::StreamingContext`
    (`crates/gateway-s3/src/sigv4.rs:74`): give it a source that yields part of a chunk and then
    stays pending, and that signals when it is dropped. Poll the decoded stream once, drop it, and
    assert the source is dropped within 1 s.
  - The suites that already drive this decoder pass unchanged:
    `crates/server/tests/s3_streaming_trailer.rs`, `crates/server/tests/s3_http_wire.rs` (its
    `streaming_interop` module), `crates/server/tests/s3_put_object_ceiling.rs` and the unit tests in
    `crates/gateway-s3/src/streaming/tests.rs`.
- **Falsifiability:** assertion-red, in-process, on `origin/main`. A and B answer `200` and write
  the key on the base (the terminator returns at once, `:421-431`). D's source is never dropped on
  the base: the spawned reader holds it and waits on it forever (`:204-221`). C is a guard and is
  green on both. The test may use only the base's public API (`decode`, `StreamingContext`, the
  SigV4 signing helpers), so the RED leg fails by assertion, never by a build error. The C4 verify
  gate classifies the new file as an added test in crate `crates/server` (dry-run of
  `run-verify.sh --classify` on 2026-12-11). Unit tests added to `crates/gateway-s3/src/streaming/tests.rs`
  would NOT earn a red: that file is classified as production and is reverted with the fix. Record
  the base commit and the RED leg's counts in `build-notes.md`.
- **Invariant to restore:** a streamed request body is accepted only when the transport has
  delivered exactly what its framing describes: nothing after the terminating chunk, and no
  declared byte missing. (RFC 9112 §6.3, item 5: with `Content-Length`, a message is complete only
  when that many octets have arrived; a connection closed first is an incomplete message. The
  `-TRAILER` path already applies the trailing-bytes half, `streaming.rs:563-573`.) No task that
  reads a request body outlives the consumer it reads for (wyrd `AGENTS.md:196-198`, *Await
  discipline*: "spawned helper tasks are aborted on drop"). Both hold on **every** path that
  decodes aws-chunked: PutObject today, #668's multipart body check (`crates/gateway-s3/src/multipart.rs:302`
  on `f69e011`), and UploadPart next. Guarding the PutObject arm alone does not meet it.
- **Repo + branch target:** getwyrd/wyrd @ main
- **Reproduction:** on `origin/main`, a signed `STREAMING-AWS4-HMAC-SHA256-PAYLOAD` PUT with five
  bytes after `0;chunk-signature=…\r\n\r\n`, counted in `Content-Length`, answers `200` and GET
  returns the object. (From reading `streaming.rs:421-431`; iteration-v2 of #669 showed the same
  framing going red on the base for UploadPart, `results/issue_669/iteration-v2/build-notes.md` item 2.)
- **Scope:** the decoder in `crates/gateway-s3/src/streaming.rs`: where a decoded body may report
  its end, and who owns the reader it starts. If a transport that ends short of its
  `Content-Length` needs its own client-fault answer, that answer is in scope, limited to errors the
  decoder reports (`crates/gateway-s3/src/error.rs:208-290` is where answers are chosen).
  / out of scope: a deadline on a client that goes quiet mid-body. PutObject has none today, since
  the front door runs `axum::serve` with no request or body timeout (`crates/gateway-s3/src/lib.rs:287`).
  After this fix, a PutObject that declares more than it sends and keeps its connection open waits,
  exactly as one that stalls mid-chunk already does; the front-door body deadline is
  #1191. Also out of scope: the answer to a torn signed or `UNSIGNED-PAYLOAD`
  PutObject (those do not pass through the decoder); the `-TRAILER` framings' behaviour; chunk
  signature and checksum logic; every multipart verb; letting a caller see transport progress
  through the decoder (UploadPart's quiet-client bound can be measured on the raw body before the
  decoder, as #669's iteration-v2 did, so nothing here would use it).
- **External dependencies:** `typos`
- **Test file:** `crates/server/tests/s3_aws_chunked_body_end.rs` (NEW)
- **Verification posture:** DEFAULT, in-process, red then green at Check.
- **Production reach:** the tests drive the real router, SigV4 verifier, decoder and PUT write path
  in-process; only the stores are local.
- **Difficulty:** medium
- **Depends on:**
- **Conflicts with:**
- **Ordering note:** wave 1 of #669's split, in parallel with the ListMultipartUploads child; no
  shared file. Builds on `main`, not on #668: #668's multipart body check calls the same `decode`,
  so it takes this fix when both are on `main`. The UploadPart child depends on this one.
- **Citations expected:** cite `path:line` on your base for every change. Mirror: the `-TRAILER`
  branch's trailing-bytes refusal (`streaming.rs:563-573`) for the end rule, and the
  raw-socket harness of `crates/server/tests/s3_streaming_trailer.rs` (`start_gateway` `:106`,
  `send` `:139`, `parse_response` `:168`, client-side chunk signing `client_sign_chunk` `:332` and
  `streaming_seed` `:360`) for the test. Salvage: `results/issue_669/s3_multipart_parts.rs`,
  `an_aws_chunked_part_is_taken_only_from_a_body_that_ends_where_its_framing_ends` (`:1688`), with
  its `ChunkedPart` frame builder (`:881`): the same two cases on UploadPart. Iteration-v2 of #669
  (`results/issue_669/iteration-v2/patch.diff`, `streaming.rs`) fixed both faults for UploadPart
  only, behind a second entry point, and left PutObject on the old path; this child fixes the
  decoder for every caller.
- **Prior-art check (triage cycles):** searched by path (`crates/gateway-s3/src/streaming.rs`):
  merged #505 (PR #595, trailer framings, which added the trailing-bytes refusal for `-TRAILER`
  only), #671 (PR #899, decoded-length checks), the module split `fbc8e08`; no open or closed PR
  changes the no-trailer terminator or the reader's ownership. #669 iterations 1 and 2 found both
  faults (T4, adversary and security lenses) and fixed them for UploadPart only; the 2026-12-10
  sign-off moved them here, with "single-PUT behaviour is out of scope" lifted for this child.
- **Disposition hint:** likely-fix
<!-- pdca:end child-1 -->

<!-- pdca:child child-2 -->
# s3: ListMultipartUploads (508.4b)

> Do reads ONLY this file. Second of three children of #669 (508.4), split on 2026-12-11. It
> serves ListMultipartUploads over the sessions #668 opens. **Read first:** 0016's verb × state table
> (`docs/design/proposals/draft/0016-multipart-commit-protocol.md:973-979`). Line numbers are
> getwyrd/wyrd @ `f69e011` (#668's head, PR #1187, one commit on `origin/main` `20d7937`);
> re-locate them on your base.

- **Slug:** multipart-list-uploads
- **Track:** alpha
- **Kind:** enhancement
- **Defect:** after #668 a client can open and abort an upload but cannot list them: `GET
  /b?uploads` answers #667's `501 NotImplemented` (the unserved arm of `served`,
  `crates/gateway-s3/src/multipart.rs:134-142`), and the composition-root body is a placeholder
  (`crates/server/src/lib.rs:914-920`).
- **Success criterion:** the existing suites Scope lists pass with this verb's rows migrated, and
  the NEW file `crates/server/tests/s3_multipart_uploads_listing.rs` passes, with the gateway served
  in-process through `wyrd_server::cli::serve_s3` (`crates/server/src/cli/s3_role.rs:413`) over
  `RedbMetadataStore::in_memory` (`crates/metadata-redb/src/lib.rs:159`) with a retained store
  handle. Sessions are opened with #668's CreateMultipartUpload; states it cannot reach are planted
  as canonical session-record bytes. Every answer is **exact status + exact S3 code**:
  - **(A) Which sessions.** Lists `Open` **and `Completing`** sessions and never `Completed` or
    `Aborting` ones (`0016:979`; core's `list_uploads_answer`, `crates/core/src/multipart/answers.rs:595`).
    Each entry carries its key and upload id. An aborted upload drops out of the next listing.
  - **(B) Computed pagination.** With more sessions than `max-uploads`, over several keys with
    several uploads each: `IsTruncated` is true and the `NextKeyMarker` / `NextUploadIdMarker` pair
    resumes without loss or repetition. A constant `IsTruncated=false` fails. A `key-marker`
    **without** `upload-id-marker` resumes after **every** upload of that key (#508's v7 batch found
    `(key, "")` repeating them).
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
- **Falsifiability:** assertion-red, in-process, on a base carrying #668: every leg asserts an
  answer the base does not give (it answers `501` to every `?uploads` request), and E's
  declared-gateway half reds the same way. The test file references nothing this child adds, so the
  RED leg fails by assertion, never by a build error. The C4 verify gate classifies the new file as
  an added test in crate `crates/server` (dry-run of `run-verify.sh --classify`). Record the base
  commit, #668's commit on it, and the RED leg's counts in `build-notes.md`.
- **Invariant to restore:** ListMultipartUploads shows exactly the sessions 0016's table lists
  (`Open` and `Completing`, `0016:979`) for the bucket it names, and every page a client receives
  either lets it resume without loss or repetition or is refused. No page names less than it claims
  to. The listing writes nothing.
- **Repo + branch target:** getwyrd/wyrd @ main
- **Reproduction:** n/a (new functionality). On a base with #668, `GET /b?uploads` answers `501
  NotImplemented`.
- **Scope:** replace the ListMultipartUploads body of the composition-root impl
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
- **External dependencies:** `typos`, `docs-renderer`
- **Test file:** `crates/server/tests/s3_multipart_uploads_listing.rs` (NEW)
- **Verification posture:** DEFAULT, in-process, red then green at Check.
- **Production reach:** the tests drive the real router, SigV4 verifier, reaper gate and adapter;
  only the metadata backend is an in-memory double.
- **Difficulty:** medium
- **Do model:** opus
- **Depends on:**
- **Conflicts with:**
- **Ordering note:** wave 1 of #669's split, in parallel with the decoder child. Needs **#668**
  (PR #1187, open) on its base: merge it to `main` first, or run it in the same `pdca flow` batch
  (COMPLETE alone does not fold it). `668` is added to `Depends on` after acceptance; the proposal
  format only lets ordering fields name siblings. The UploadPart child conflicts with this one: it
  adds ListParts beside this listing and edits the same suite rows, so it builds after. All of
  #668's own prerequisites (#1007–#1011, #1013, #1027–#1030, #1083–#1085, #932, #933) are on
  `main`. Sign-off obligation carried from #669: not ready, not merged, before #625 and #633 have
  merged.
- **Citations expected:** cite `path:line` on your base for every change. Mirror: ListObjects'
  page computation (`crates/gateway-s3/src/listing.rs:73`), its `encoding-type` parsing
  (`:207-225`) and value projection (`:413-424`); #668's Create/Abort arms for the gate and the
  answer path (`crates/gateway-s3/src/multipart.rs:183-229`). Salvage from
  `results/issue_669/s3_multipart_parts.rs`: the harness (`:1-1250`, keep only what this file
  uses), `the_upload_listing_shows_open_and_completing_sessions_only` (`:1994`),
  `the_upload_listing_is_paged_and_resumes_without_loss` (`:2045`),
  `an_upload_key_xml_cannot_carry_is_listed_only_percent_encoded` (`:2128`), and the uploads half
  of `the_part_verbs_serve_only_once_the_reaper_is_declared` (`:2309`). Iteration-v2's
  `crates/gateway-s3/src/multipart_listing.rs` (in `results/issue_669/iteration-v2/patch.diff`)
  holds a reviewed version of this listing's parameters, XML and paging. Size guide: about
  35–45 KB of production logic.
- **Prior-art check (triage cycles):** searched by path (`crates/gateway-s3/src/multipart.rs`,
  `crates/server/src/lib.rs`): #667 (PR #1033, merged, the classifier), #668 (PR #1187, open, Create
  and Abort); no other PR serves this verb. Earlier findings it must not repeat: #508 v2 §9 item 7
  (`GET /bucket?uploads` on an unknown bucket answered `200`), #508 v7 `review-batch.md`
  (key-marker-only pagination repeated a key's uploads), #669 v1 T4 (a truncated page dropped its
  resume key for an unencodable key).
- **Disposition hint:** likely-fix
<!-- pdca:end child-2 -->

<!-- pdca:child child-3 -->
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
    operation; ListParts still shows part 1 with its original ETag and size. #668's route has no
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
    while it is listed:** a session moved to `Aborting` after ListParts first reads it and before
    ListParts answers → `404 NoSuchUpload`, never a part set (test with a store wrapper that
    intercepts reads; #669 v2's adversary deleted this re-check and every test still passed).
  - **(G) Target and alias.** With a live upload `U` on `/b/k` and a second bucket `b2`: UploadPart
    and ListParts naming `U` on `/b/other` and on `/b2/k` → `404 NoSuchUpload`, and ListParts on
    `/b/k` then shows the parts unchanged. With a live upload on `/b/a/k`, both verbs on `/b%2Fa/k`
    → `400 InvalidBucketName` (hand-signed raw requests), parts unchanged. Compare with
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
- **Depends on:** child-1
- **Conflicts with:** child-2
- **Ordering note:** wave 2 of #669's split. Depends on the decoder child: leg C proves on this
  path that an aws-chunked body ends at transport end and that its reader stops when staging does,
  which that child provides. Conflicts with the ListMultipartUploads child (same `served` match,
  listing module, adapter, composition root, suite rows, matrix assertion and runtime-view
  paragraph), so it builds after it without waiting on its acceptance. Needs **#668** (PR #1187,
  open) on its base: merge it to `main` first, or run it in the same `pdca flow` batch (COMPLETE
  alone does not fold it). `668` is added to `Depends on` after acceptance; the proposal format only
  lets ordering fields name siblings. All of #668's own prerequisites are on `main`. #670 depends on
  this child. Sign-off obligation carried from #669: not ready, not merged, before #625 and #633 have
  merged.
- **Citations expected:** cite `path:line` on your base for every change. Mirror: the PUT arm's
  payload-hash and copy-source handling (`crates/gateway-s3/src/dispatch.rs:197-215`, `:297-348`);
  the trait's `upload_part` contract (`crates/gateway-core/src/lib.rs:770-792`) and its rule that
  the part-number range is checked first (`:739-742`); the uploads listing the sibling child adds, for the XML and paging
  shape. Salvage from `results/issue_669/s3_multipart_parts.rs` (iteration-v2's file, 23 tests,
  every one red on the base by assertion): the harness (`:1-1250`) and every test except the three
  uploads-listing tests (`:1994`, `:2045`, `:2128`) and the uploads half of `:2309`. Add the
  ListParts re-read test and the non-`Open` foreign-clock case it lacks. Iteration-v2's production
  code (`results/issue_669/iteration-v2/patch.diff`: `crates/server/src/multipart.rs`,
  `crates/gateway-s3/src/multipart.rs`, `multipart_body.rs`, `error.rs`) passed review except for
  the findings this brief now settles: clock check after the state answer, `503` for a foreign
  clock (v2 answered `500`), the ListParts re-read test, and the follow-ups named out of scope. Do
  not carry over its decoder changes; the decoder child replaces them. Size guide: about 90–110 KB
  of production logic.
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
<!-- pdca:end child-3 -->
