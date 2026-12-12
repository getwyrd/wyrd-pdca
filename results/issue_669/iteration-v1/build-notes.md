# Build notes — issue #669: UploadPart, ListParts and ListMultipartUploads (508.4)

## Base and prerequisites

- **Base:** `f3bca21` ("pdca-integrate: issue_668"), the tip of the stack base
  `pdca-integration/main-rc66e359f574e` (`f3bca219dcfb3ea62eccba925e7c4ef96b1b9a8a`). All
  citations below say `base:` (that commit) or `patched:` (the worktree after this patch).
- **Prerequisites present in the base** (from `git log f3bca21`): #668 (`f69e011`, folded as
  `f3bca21`); #1007 (`c9e236e`), #1008 (`5a28b33`), #1009 (`6eaf793`), #1010 (`0de399f`), #1011
  (`c27cdb0`), #1013 (`3c600b6`, `6181de4`); #927's four slices #1027 (`49463ec`), #1028
  (`1f6d6a4`), #1029 (`db1a066`), #1030 (`b74afe3`); #1085 (PR #1179, `20d7937`), which brings
  #1083 and #1084. #932 and #933 were on `main` before that.
- The brief's line numbers are `f54db83`'s. On the base the S3 crate is split into modules, so
  the arms it names live in `crates/gateway-s3/src/multipart.rs`, `dispatch.rs` and `listing.rs`;
  I cite those.

## What the patch does, and why

### The composition root (`crates/server`)

1. **The three seam bodies** (base `crates/server/src/lib.rs:843-920`, the `// #669 replaces
   this body` stubs at :871, :907, :915) now call the adapter: `multipart::upload_part`
   (patched `lib.rs:909`), `multipart::list_parts` (:942) and `multipart::list_uploads` (:946).
2. **Shared handles for a spawned part task.** Core's part upload is not cancel-safe once a batch
   is sent (base `crates/core/src/multipart/commit.rs:1623-1625`, `stage.rs:1489-1491`), so it
   must run on a task a dropped request cannot cancel, as #668 runs Create and Abort. A spawned
   task needs `'static` handles on the chunk store and the chunk-id minter, so `Gateway.chunks`
   became `Arc<C>` (base `lib.rs:137` → patched :139), and the per-gateway chunk-id epoch and
   sequence (base `lib.rs:149-155`, :181, :365-378) moved into a small `ChunkIds` value whose
   clones share one `Arc<AtomicU64>` sequence (patched `lib.rs:157`, :367, :386-405). Ids stay
   unique per gateway (ADR-0019): the part task mints from the same sequence as single PUTs.
3. **The adapter** (`crates/server/src/multipart.rs`, extended from #668's):
   - `upload_part` (patched :262-326): the seam's order — part-number range first (`1..=10000`,
     `admitted_part_number` :469), then the id, then the **target check** (`session_on_target`
     :444, now shared with Abort and ListParts; compares `SessionRecord::parent()` and `object()`),
     all before anything is reserved. Then one `tokio::spawn` runs core's composed
     `commit::upload_part` (base `commit.rs:1704`) and the request awaits only the join handle.
     No timeout wraps it. The task is bounded by the store's deadlines, `W_write` and the body
     idle bound (module doc :9-33).
   - `PayloadChecked` (:719-777): the `x-amz-content-sha256` check on this path. It hashes the
     body as it streams into staging and, where the request signed a digest, turns the clean end
     of a mismatched body into `GatewayError::PayloadMismatch`. Staging stops on that body error
     (`Stop::Body`, base `stage.rs:2101`), so **no commit is ever attempted** for a mismatched
     body. The body's own error is returned as the top-level error (`upload_part_answer`
     :495-528), so the wire's `classify` (base `crates/gateway-s3/src/error.rs:217`, :265) maps it
     exactly as it maps a PUT's (`400 XAmzContentSHA256Mismatch`; plain PUT does the same check at
     base `crates/server/src/lib.rs:474`).
   - In-doubt endings (staging's, the quiesce renewal's, the part commit's) are logged from the
     task with the upload id and `may_still_commit` (`part_in_doubt` :532-547), then returned as
     `Err`, which the wire answers `500 InternalError`.
   - Staging's inputs: chunk size and scheme as objects are stored, the gateway's lease TTL,
     `wyrd_custodian::gc::W_WRITE_MILLIS` (as the custodian role passes it), `MAX_INFLIGHT_PARTS`,
     `MAX_PART_CHUNKS`, and a new `PART_BODY_IDLE_MILLIS = 30_000` (:150; no production value
     existed; it is the D server's per-request ceiling `DEFAULT_REQUEST_TIMEOUT`,
     `crates/server/src/dserver.rs:73`). The topology is the chunk store's own placement for a
     chunk's fragments (`store_topology` :482), the placement a single PUT records.
   - **One clock** (module doc :96-105): leases and deadlines read the access layer's wall clock
     (`crate::now_millis`, the clock that owns abandonment and the slot and owned-entry leases,
     `0016:2514-2517`); the runtime timer only paces waits.
   - `list_parts` (:330-388): target check, decision-3 state answer (`list_parts_answer`), scan of
     `psum:<id>:` (`psum_range`), each key and value decoded strictly (an invalid one fails the
     request, ADR-0045), a second session read so a teardown during the scan never shows as a
     part set with parts missing, then a sort.
   - `list_uploads` (:392-439): bucket marker first (absent → `NoSuchContainer`, which the wire
     answers `404 NoSuchBucket`), one scan of `mpu:`, strict decode, keep this bucket's sessions
     that `list_uploads_answer` lists (`Open`, `Completing`), sort by key then upload id.

### The S3 front door (`crates/gateway-s3`)

4. `served()` (base `multipart.rs:116` → patched :150) now serves UploadPart, ListParts and
   ListMultipartUploads; only Complete still answers `501` (it is #670's). The three verbs pass
   #668's gate point unchanged (patched :255).
5. **Copy-source refusal before anything else** (patched `multipart.rs:245-252`): an UploadPart
   carrying `x-amz-copy-source` answers `501 NotImplemented` naming UploadPartCopy before the gate
   and before any body byte is read, mirroring the PUT arm's CopyObject refusal (base
   `dispatch.rs:197-217`). The base's only refusal of that header was inside the PUT arm, which
   this route never reaches.
6. **UploadPart streams** (`upload_part_response`, patched :351-417) in the payload mode SigV4
   verified, as the PUT arm does (base `dispatch.rs:295-345`): `aws-chunked` decoded and verified
   chunk by chunk (`ContentHash::Unverified` after that), a signed digest passed as
   `ContentHash::Expected`, `UNSIGNED-PAYLOAD` unverified. A committed part answers `200` with its
   ETag quoted (`put_object_response`).
7. **The listings** (new `crates/gateway-s3/src/multipart_listing.rs`): parameter parsing
   (`ParameterRefusal` :43, `whole_number` :69 with the strict part-number grammar, `page_size`
   :84), one page function over the sorted set (`page` :101: the first `max` entries after the
   resume point, truncated only while an entry is left, `max=0` empty and not truncated), the
   `ListPartsResult` (:138) and `ListMultipartUploadsResult` (:277) XML. ListMultipartUploads
   supports `prefix` and `encoding-type=url`, refuses `delimiter` with `501` (never ignores it),
   and implements S3's marker rule (`resumes_before` :248): a `key-marker` alone resumes after
   **every** upload of that key; with an `upload-id-marker`, after the uploads of that key whose
   ids are not past it.
   **The seam returns the whole set and the wire layer paginates**, over one sorted view, as
   ListObjects does (base `listing.rs:73`, `compute_page`), and as the seam's contract says
   (base `crates/gateway-core/src/lib.rs:747`, "Listings are complete"). I did not move paging
   across the seam: the trait is out of scope.
8. `RoutedRequest` (base `dispatch.rs:433` → patched :431) carries the raw query so the listings
   can read their parameters; `url_encode_value` (`listing.rs:388`) and `xml10_text`
   (`multipart.rs:543`) became `pub(crate)` for the listing XML.

### Docs (docs currency)

- `docs/design/architecture/06-runtime-view.md:100`: a paragraph on the three operations; the
  gate sentence now says all five served verbs are refused.
- `docs/design/architecture/05-building-block-view.md:137`, :139: the seam and routing paragraphs.
- Core docs that said these functions had no production caller now name it:
  `crates/core/src/multipart.rs:118`, `multipart/commit.rs:354`, :1703, `multipart/stage.rs:17`.

### Existing assertions this change contradicts, migrated

Only the expected answer of these three verbs' rows changed; every other protection stays.

- `crates/server/tests/s3_multipart_routing.rs` (base :713-716): the three rows now expect `503
  ServiceUnavailable` (the suite does not declare the reaper).
- `crates/server/tests/multipart_gateway_seam.rs`: leg 1's real-adapter assertions (base :178,
  :206, :215) now expect `Refused(NoSuchUpload)` for `upload_part`/`list_parts` with the
  malformed id `u`, and `Refused(NoSuchContainer)` for `list_multipart_uploads` on the absent
  container; in the forms table (base :110-118) the three forms are `Refused::Gated` (`503`), and
  both counters stay `0`.
- `crates/gateway-s3/src/tests/routing.rs` (base :714-729): the ListMultipartUploads rows and the
  two other verbs now expect `503`; the "a `501` names its selector" check moved to the Complete
  row (`POST /b/k?uploadId=U`), which still answers `501`.
- `crates/validate/tests/s3_client_smoke_verbs.rs` (base :1107-1155): the three probes expect
  `503`.
- `crates/validate/src/matrix.rs` (base :312, :319-322): the three rows moved to `not_checked`
  as #668 moved its two; `crates/validate/tests/capability_matrix.rs` exact-row assertion
  (base :300-331) updated, and `any_2xx_to_an_unsupported_row_is_unexpected_support` (base :695)
  now loops over rows still unsupported (UploadPart is no longer one).
  `capability_matrix_required.rs:393` comment updated.
- **Not in the brief's list:** `crates/server/tests/s3_multipart_durability_gate.rs` (#668's gate
  suite) asserted ListMultipartUploads answers `501` in every state (base :616-630, called at
  :683, :716, :750). The first full gate run failed on it. Migrated: ListMultipartUploads joins
  the verbs refused `503` while undeclared (patched :595-600) and serves `200` once declared
  (:764-766); the "the gate passes no verb the front door does not serve" check now uses
  CompleteMultipartUpload, which still answers `501` (`complete_not_implemented`, :622-643).

## Decisions and alternatives

- **(F): one file, one locked start helper** — not a second binary. Every gateway start in
  `s3_multipart_parts.rs` goes through `serve()` (:482), which holds a file-local
  `tokio::sync::Mutex` (:488) from setting or removing `WYRD_S3_MULTIPART_REAPER_DEPLOYED` until
  the started gateway has answered a probe request. `serve_s3` reads the variable as its first
  statement (`crates/server/src/cli/s3_role.rs:428`), so the read is over before the lock is
  released. A second binary would have duplicated about 330 lines of wire harness (`Served`,
  `send_signed`, `head`, `exchange`, `parse_response`, `decode_chunked`, `Reply`).
- **(H): yes, #927's function settles with reads after the unknown answer.** Base
  `commit.rs:131-133`: "The attempt reads instead, in laps of the same four reads in the same
  order (the part key, the session, its own slot, the session again)" (`settle`, base
  `commit.rs:994`). Confirmed on this base by the test: after `Released` the log shows a read of
  the `part:` key that found the applied record, a read of the session, and a read of the slot.
- **Payload check placement.** Buffering the whole part to check the digest before staging was
  rejected because the brief forbids it and a part can be `MAX_PART_CHUNKS × chunk_size` (158 MiB
  at the 1 MiB default). Checking after staging but before the commit would need a hook inside
  core's composed `upload_part`; there is none, and changing core's staging is out of scope.
- **Copy refusal before the gate.** It answers `501` even on a deployment that has not declared
  the reaper: declaring it would not make UploadPartCopy work, so `503` would mislead.
- **Listing parameters** are parsed after the body check and before the seam call; malformed
  numbers (`-1`, `02`, `two`) are `400 InvalidArgument`.

## Known gaps and follow-ups (for the human)

- **A stopped part attempt keeps its slot until the upload ends.** A mismatched digest, a torn
  body or a client that goes away mid-body stops staging, and core leaves that attempt's slot and
  owned entries for the reaper (`stage.rs` reservation doc: "live attempts and crashed ones'
  residue alike count"; `StageOutcome::Refused` doc). So after 16 such failures on one upload,
  every further UploadPart answers `503 SlowDown` until the upload is aborted or reaped. This is
  staging's design (#932/#933), outside this change; worth an issue if it matters in practice.
- **Status codes for body failures.** A torn body or a body idle past 30 s answers `500
  InternalError` (the PUT arm answers a torn body the same way; `classify` has no arm for a
  transport error). S3 would say `400 IncompleteBody` / `400 RequestTimeout`. No part is
  committed in either case.
- **No up-front declared length on UploadPart.** The seam's `upload_part` takes no length, so the
  front door does not require one (S3 answers `411` without it; a PUT here does too, #671). The
  body is still held to what it declares: hyper delivers exactly `Content-Length` bytes or an
  error, and the `aws-chunked` decoder refuses a body longer or shorter than its
  `x-amz-decoded-content-length` (`crates/gateway-s3/src/streaming.rs:369-375`, :582-590). The
  part's size bound is enforced by staging counting chunks, not by a declared length.
- **Placement.** Parts use the chunk store's identity placement (`store_topology`); staging drops
  a drained server at every plan, so a drain of one of those servers makes UploadPart fail until
  the topology source is richer. Single PUT has the same source.
- The gateway crate's top-level "Scope boundary" doc (`crates/gateway-s3/src/lib.rs:44-48`) says
  multipart and `ListObjectsV2` are deferred. It was already stale on the base (ListObjectsV2 and
  #668's verbs were served); left alone as out of scope.

## Self-review against the target's rubric (`AGENTS.md`, *Review rubric & protocol*)

- **One clock per lifecycle:** part leases and deadlines read `crate::now_millis`, the deployment
  wall clock that owns them (`0016:2514-2517`), stated in the module doc (patched
  `crates/server/src/multipart.rs:96-105`). The listings' `Date` and capped times use one
  `epoch_secs_now()` reading per response, as ListObjects does (#768); no lifecycle depends on it.
- **Seams and dependency direction:** `gateway-s3` uses only `MultipartGateway` and its answer
  types; core is called only from the composition root. No trait change.
- **Validation at decode:** every `psum:` and `mpu:` record a listing reads is decoded strictly and
  an invalid one fails the request (never skipped).
- **No DST-reachable global state:** none added (`xtask statics` passed). The test file's one
  `static` lock is in a test binary.
- **No new crate root.** The new test file carries `#![forbid(unsafe_code)]`.
- **Docs currency:** the three operations are described in `06-runtime-view.md` and the seam and
  routing paragraphs of `05-building-block-view.md` in this patch.
- **Protocol input:** see the declared-length item above; an over-bound part is refused from the
  chunk count after the body is read to the bound.
- **Grammar strictness:** page sizes and markers reuse the shared `parse_part_number` grammar (no
  sign, no leading zero, no whitespace) rather than a new parser; `encoding-type` must be exactly
  `url`.
- **Serialization identity:** `LastModified`, `Initiated` and `ETag` are emitted only when valid
  (`shown_modified`/`iso8601`, `etag_header`), never fabricated.
- **Absent or unsupported:** `delimiter` is `501`, an absent bucket `404 NoSuchBucket`, an
  undecodable record an error. Tests compare whole part and upload lists, not counts.
- **Transactions:** an in-doubt part commit is never answered as a protocol outcome (`500`,
  logged with the upload id); core keeps `CommitUnknownResult` ahead of `Conflict`.
- **Await discipline:** the spawned part task is deliberately not aborted on drop (the brief's
  (H), and the reason is stated in the module doc, patched `multipart.rs:9-33`); it is bounded by
  the store's deadlines, `W_write` and the 30 s body idle bound.
- **Test fidelity:** core's `commit::upload_part` already has seeded DST coverage
  (`crates/dst/tests/custodian.rs:8293`, :8768, :8841, :9108). The server adapter is not
  DST-reachable (`crates/server` is outside the statics scan by design), so its coverage is the
  in-process test against the production router and gateway.

## Test: `crates/server/tests/s3_multipart_parts.rs` (new, 17 tests, ~77 KB)

Served through `wyrd_server::cli::serve_s3` over `RedbMetadataStore::in_memory` wrapped by the
test's `Watched` store (forwards every call, logs it, and on request holds or doubts only batches
that put a `part:` key, or answers one chosen read absent), `FsChunkStore` on a temp dir,
`with_chunk_size(64 KiB)` (4 KiB in the bound test). Uses only base-visible API.

| Leg | Test (line) |
|---|---|
| A | `parts_uploaded_out_of_order_each_answer_their_own_sha256_etag` (:1095), `a_re_uploaded_part_number_keeps_only_the_last_writers_part` (:1138), `a_part_number_outside_1_to_10000_is_invalid_argument` (:1177), `a_part_past_the_chunk_bound_is_entity_too_large_and_the_session_stays_usable` (:1215), `upload_part_and_list_parts_after_abort_are_no_such_upload` (:1264), `concurrent_parts_of_one_upload_all_commit` (:1296), `a_part_that_loses_a_same_number_race_is_not_a_lost_upload` (:1342) |
| B | `a_body_that_does_not_match_its_signed_digest_commits_nothing` (:1400) |
| C | `a_copy_source_part_is_refused_before_anything_is_staged` (:1475) |
| D | `list_parts_pages_are_computed_and_resume_without_loss` (:1517), `a_completing_session_lists_its_frozen_parts_and_takes_no_new_one` (:1603) |
| D2 | `the_upload_listing_shows_open_and_completing_sessions_only` (:1649), `the_upload_listing_is_paged_and_resumes_without_loss` (:1700) |
| E | `an_upload_id_acts_only_on_its_own_target` (:1784) |
| F | `the_part_verbs_serve_only_once_the_reaper_is_declared` (:1854) |
| H | `a_dropped_upload_part_still_settles_its_part_commit` (:1915), `a_part_commit_left_in_doubt_answers_500` (:2006) |

Salvage from `results/issue_508/s3_multipart_upload.rs`: the harness shape, the ListParts paging
test (5 parts at `max-parts=2`, now all three pages plus the SDK paginator), the upload paging
test (page-a/b/c, now with two uploads of one key and the key-marker-alone rule), the
four-concurrent-parts test, and the same-number race. The race test is adapted: core answers the
loser `409 OperationAborted` (base `commit.rs:63`, "a same-number rival won … compensate;
`Refusal::OperationAborted`"), not `200`; the test asserts it is never `404`, the winning record
is untouched, and a retry replaces it (last writer wins). The interleaving is made by the store
wrapper (`hide_next_read`), and the test asserts the hidden read happened and the loser sent its
part commit. `staged_chunks_live_under_the_disjoint_owned_class_while_in_flight` was not carried
over.

### Evidence

- **Green (patched):** 17 passed, 0 failed, ~0.8 s; six repeat runs, all 17/17.
- **Red (base production code, this test file only):** I parked the patch in a temporary local
  commit, checked out `f3bca21`'s versions of every changed file under `crates/` and `docs/`
  (keeping only the new test), and ran it: **0 passed, 17 failed**, every one by assertion,
  none by build error. 15 fail on `501 NotImplemented` from the first UploadPart or listing
  (raw: `left: (501, Some("NotImplemented"))`; SDK: `service error … NotImplemented`); the
  range test fails on `501` where it expects `400 InvalidArgument`; (H)'s adapter test fails with
  "UploadPart answered Ok(Refused(NotImplemented)) with no part commit held". The patch was then
  restored and checked byte-for-byte against the parked commit.
- **Per-leg mutations (patched tree, one protection undone at a time, file restored after):**

  | Mutation | Test that went red |
  |---|---|
  | M1 digest never compared (`PayloadChecked`) | B: "part 1 whose body is not the one signed" (got 200) |
  | M2 copy-source refusal keyed on another header | C: "UploadPartCopy into part 1" |
  | M3 UploadPart target check skipped | E: "UploadPart 1 of /b/k's upload on /b/other" |
  | M4 core call awaited inline, not spawned | H: "the held part commit was dropped with the request" |
  | M5 key-marker alone treated as `(key, "")` | D2: "a key-marker alone resumes after every upload of its key" |
  | M6 `IsTruncated` always false | D: "ListParts page 1 … truncated exactly while a part is left"; D2 paging |
  | M7 UploadPart skips the reaper gate | F: "UploadPart with the reaper undeclared" |
  | M8 part number clamped into range | A: "UploadPart 0 of upload …" |

### Refutation

- **(a) Genuine red? Yes.** With the production change reverted the file goes 0/17 by assertion
  (above), and each mutation M1–M8 turns its own leg red, so each leg binds its own protection,
  not just "the verb exists".
- **(b) Production path? Yes.** The wire tests go through `serve_s3`, the real router, SigV4
  verifier, gateway, core staging and part commit, erasure coding and `FsChunkStore`. The store
  wrapper forwards every call to the real `RedbMetadataStore`; it only holds, doubts (part
  commits only) or hides one read when a test asks. (H)'s first test calls the production
  `MultipartGateway::upload_part` of `wyrd_server::Gateway` directly.
- **(c) Fixture includes the fault? Yes.** B sends a body that really differs from the signed
  digest and asserts four or more `sidx:` intents were committed per attempt, so chunks were
  staged before the check. The bound test sends a body exactly one byte past `MAX_PART_CHUNKS`
  chunks, after a part at exactly the bound commits. H holds the real part-commit batch, drops
  the request, applies the batch at release and answers `CommitUnknownResult`; the doubt test
  asserts the wrapper saw a part commit and that staging's own batches went through. The race
  test asserts the hidden read was consumed. (D)/(D2) plant `Completing`, `Completed` and
  `Aborting` as canonical bytes core decodes.

## Gates

- `cargo fmt --all` run over every touched file.
- `./engine/xtask.sh ci` (`cargo xtask ci` in the worktree), first run: two failures — clippy
  `result_large_err` on the listing parsers returning `Result<_, Response>` (fixed: they return
  the small `ParameterRefusal` and the handler builds the response), and the durability-gate
  suite above (migrated). Everything else passed, including `typos`, `lint_docs.py`,
  `render_site.py --check`, `cargo deny`, statics, deploy-guard, and the DST (`--cfg madsim`)
  clippy and tests. Second run after both fixes: `xtask ci: all checks passed` (exit 0), with
  `s3_multipart_parts` 17/17 and `s3_multipart_durability_gate` 1/1 inside it.
- External dependencies `typos` and `docs-renderer` are installed and ran inside `cargo xtask
  ci`; no NEEDS-HUMAN item.
- After the gate: `cargo test -p wyrd-server -p wyrd-gateway-s3` all green, and the bundle's
  `patch.diff` applied to `f3bca21` gives the worktree's exact tree (`7ca5c86b`).
- Each full gate run left about 151 `.tmp*` dirs (file chunk stores) under `$TMPDIR`. They do
  not come from this patch: the count of such dirs was unchanged (300 → 300) across a run of
  the new test alone and across a run of every `wyrd-server` and `wyrd-gateway-s3` test.
  Some other workspace test keeps its temp dir; I did not chase it (outside this brief).
