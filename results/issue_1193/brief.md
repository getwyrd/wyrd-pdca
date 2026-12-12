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
- **Falsifiability:** assertion-red, in-process, on a base carrying #668: every leg asserts an
  answer the base does not give (it answers `501` to every `?uploads` request), and E's
  declared-gateway half reds the same way. The test file references nothing this child adds, so the
  RED leg fails by assertion, never by a build error. The C4 verify gate classifies the new file as
  an added test in crate `crates/server` (dry-run of `run-verify.sh --classify`). Record the base
  commit, #668's commit on it, and the RED leg's counts in `build-notes.md`.
- **Invariant to restore:** ListMultipartUploads shows exactly the sessions 0016's table lists
  (`Open` and `Completing`, `0016:979`) for the bucket it names and under the `prefix` it gives,
  and every page a client receives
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
- **Depends on:** 668
- **Conflicts with:** 1194
- **Ordering note:** wave 1 of #669's split, in parallel with the decoder child. Needs **#668**
  (PR #1187, open) on its base: merge it to `main` first, or run it in the same `pdca flow` batch
  (COMPLETE alone does not fold it); `Depends on` names it. The decoder child is #1192. The UploadPart
  child, #1194, conflicts with this one: it
  adds ListParts beside this listing and edits the same suite rows, so it builds after. Both
  briefs declare the conflict. The scheduler treats it as one undirected pair and builds the
  lower id first (`src/pdca_harness/waves.py`, `compute_waves`), so this child goes first; #1194
  also depends on #1192, which puts it in wave 2 either way. It is a conflict, not a dependency,
  by the split's choice: a #1193 that iterates does not hold #1194. All of
  #668's own prerequisites (#1007–#1011, #1013, #1027–#1030, #1083–#1085, #932, #933) are on
  `main`. Sign-off obligation carried from #669: not ready, not merged, before #625 and #633 have
  merged.
- **Citations expected:** cite `path:line` on your base for every change. Mirror: ListObjects'
  page computation (`crates/gateway-s3/src/listing.rs:73`), its `encoding-type` parsing
  (`:207-225`) and value projection (`:413-424`); #668's Create/Abort arms for the gate and the
  answer path (`crates/gateway-s3/src/multipart.rs:183-229`). **Salvage is an optional aid, not
  an input:** every leg above is stated in full here; if a salvage file cannot be read, build from
  this brief alone. Paths are from your working directory, the bundle dir `results/issue_1193/`.
  Test salvage: `../issue_669/s3_multipart_parts.rs`: the harness (`:1-1250`, keep only what this
  file uses), `the_upload_listing_shows_open_and_completing_sessions_only` (`:1994`),
  `the_upload_listing_is_paged_and_resumes_without_loss` (`:2045`),
  `an_upload_key_xml_cannot_carry_is_listed_only_percent_encoded` (`:2128`), and the uploads half
  of `the_part_verbs_serve_only_once_the_reaper_is_declared` (`:2309`). `:1994` already plants a
  second bucket; none of them sends a `prefix`, so B's prefix cases are new. Iteration-v2's
  `crates/gateway-s3/src/multipart_listing.rs` (in `../issue_669/iteration-v2/patch.diff`) holds
  a reference version of this listing's parameters, XML and paging (that Check was interrupted
  before its re-review; treat it as a reference, not as reviewed code). Size guide: about
  35–45 KB of production logic.
- **Prior-art check (triage cycles):** searched by path (`crates/gateway-s3/src/multipart.rs`,
  `crates/server/src/lib.rs`): #667 (PR #1033, merged, the classifier), #668 (PR #1187, open, Create
  and Abort); no other PR serves this verb. Earlier findings it must not repeat: #508 v2 §9 item 7
  (`GET /bucket?uploads` on an unknown bucket answered `200`), #508 v7 `review-batch.md`
  (key-marker-only pagination repeated a key's uploads), #669 v1 T4 (a truncated page dropped its
  resume key for an unencodable key).
- **Disposition hint:** likely-fix

Plan-review response (2026-12-11, revision pass): (1) holds. Leg A now requires each bucket's exact `(key, upload id)` set with sessions in a second bucket, one on the same key. Leg B adds `prefix` filtering before paging, including a prefix nothing matches. The invariant names the prefix. (2) holds in part. `Conflicts with` now names 1194. The order was already right: the scheduler treats a conflict as one undirected pair and builds the lower id first (`waves.py`, `compute_waves`). #1194 keeps it a conflict, not a dependency, because the split chose that so a #1193 that iterates does not hold #1194.

## Iteration 1 — carry-forward (from the previous attempt)
- Sign-off rationale: Auto-iterate (round 1): rebuilding for the implementation-level findings — C5 Causal adequacy — Enforce the documented duplicate-parameter refusal for delimiter too—repeated empty occurrences currently pass, and the duplicate test omits that case; `crates/gateway-s3/src/multipart_listing.rs:171`, `crates/gateway-s3/src/multipart_listing.rs:432`, `docs/design/architecture/06-runtime-view.md:100`.; `crates/gateway-s3/src/multipart_listing.rs:171-174`: the T4 blocking finding is **still open in this patch**. `delimiter` is checked with `query.values("delimiter").any(|d| !d.is_empty())` and never goes through `single()`. So `GET /b?uploads&delimiter=&delimiter=` (also `&delimiter=&d%65limiter=`, also `&delimiter&delimiter`) parses and gets a `200` listing. The module doc (`multipart_listing.rs:17-18`: "A parameter sent twice is `400 InvalidArgument`, never first-wins") and the runtime-view doc (`docs/design/architecture/06-runtime-view.md:100`: "a parameter sent twice … refused `400 InvalidArgument`") say this request is refused. **Reproduced:** I added a probe test to a scratch copy of the patched tree and ran `cargo test -p wyrd-gateway-s3 --lib`. The three spellings above all returned `Ok` from `UploadsQuery::parse`. The controls `prefix=&prefix=` and `key-marker=&key-marker=` returned `400 InvalidArgument`. The unit test at `multipart_listing.rs:444-452` checks only `delimiter=&delimiter=x`, where the non-empty value triggers the `501`, so it misses this case. Fix: read `delimiter` through `single()` first (repeat → `400`), then refuse a non-empty value with `501`, and add the all-empty duplicate to the test table.; `crates/server/src/multipart.rs:208-209` (and the `parent != ROOT` filter at `:212`): no test checks the "error, never skip" rule. The new module doc and `06-runtime-view.md:100` both promise that a record that does not decode fails the listing (`500`) instead of being skipped. This is the rubric's *absent or unsupported entries* class. But no test in the patch plants an undecodable `mpu:` key or value, or a session whose parent is not the root. `s3_multipart_uploads_listing.rs` plants only canonical `Completing`/`Completed` records (`:138-190`). `multipart_gateway_seam.rs:225` covers only the missing-bucket refusal. If `.map_err(..)?` on either line were changed to `continue`, every test in this patch would still pass, so the property can break silently. The C4 diff-coverage gate did not run (see the note below), so no gate shows these lines as unexercised. Add one leg that plants garbage bytes at an `mpu:<id>` key and expects the listing to answer `500 InternalError`, not `200`.; `docs/design/architecture/05-building-block-view.md:137`: this diff edits the paragraph to say `Gateway` now serves three multipart verbs, but keeps "`Gateway` holds its metadata store in shared ownership so that each multipart call runs on a task of its own". ListMultipartUploads does not run on its own task. The new module doc says so (`crates/server/src/multipart.rs:56`: "needs no task of its own"), and `list_uploads` is awaited inline (`crates/server/src/lib.rs:917`). This is a small docs-currency slip in a paragraph the patch already touches: limit the sentence to Create and Abort, or to "each multipart call that commits".; `crates/gateway-s3/src/multipart_listing.rs:171`: `delimiter` uses `values().any(...)` instead of the shared `single()` check, so repeated empty delimiters (including encoded aliases) are accepted and can return `200`, contrary to the new parser and runtime documentation's `400 InvalidArgument` rule for repeated parameters. Validate its cardinality with `single()` before checking its value, and add regression coverage for repeated empty delimiters. The three frozen T4 findings describe this same defect; this is one finding.; T4 batched multi-pass rubric review (3x codex, union, triaged) FAILED (gating) — review-branch: 3 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_1193/review-. Deferred, not addressed here: 3 finding(s) that need human judgment, held in deferred-findings.json for the human at handover — not build work
- Failing gate: C4 diff coverage: changed lines executed by the patch's tests (advisory) — diff coverage not measured — patch.diff does not apply on origin/main
- Failing gate: T4 batched multi-pass rubric review (3x codex, union, triaged) — review-branch: 3 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_1193/review-
- Full previous attempt preserved in `iteration-v1/` (patch.diff, build-notes.md, SUMMARY.md, check-*).
- Address the above; do NOT re-attempt the rejected approach unchanged. Satisfy the brief's Success criterion (the end result).

## Iteration 2 — carry-forward (from the previous attempt)
- Sign-off rationale: Auto-iterate (round 2): rebuilding for the implementation-level findings — `crates/gateway-s3/src/multipart_listing.rs:307-310`, `:321`, `:322`: no test reads the echoed `<KeyMarker>`, `<UploadIdMarker>` or `<MaxUploads>`, and `<Prefix>` is checked only in the plain case (`s3_multipart_uploads_listing.rs:892`). Three mutants survive both suites. (1) Swapping the two marker echoes. (2) Hard-coding `<MaxUploads>1000`. (3) Emitting the raw prefix under `encoding-type=url`. Mutant (3) breaks a promise the module doc makes (`multipart_listing.rs:31-32`, "the values the answer echoes … are held to the same rule"): `GET /b?uploads&encoding-type=url&prefix=k%01` would send a raw U+0001 inside `<Prefix>`, which is malformed XML, and every test still passes. The unit test at `:541-543` checks the `Echoed` struct, not the document. The first two only died in a plain build through `dead_code`, not through any test. Fix: one wire assertion of `KeyMarker`/`UploadIdMarker`/`MaxUploads`/`Prefix` on a resumed, clamped (`max-uploads=5000`) page, and one with `encoding-type=url&prefix=k%01` that expects `<Prefix>k%01</Prefix>`.. Deferred, not addressed here: 4 finding(s) that need human judgment, held in deferred-findings.json for the human at handover — not build work
- Failing gate: C4 diff coverage: changed lines executed by the patch's tests (advisory) — diff coverage not measured — patch.diff does not apply on origin/main
- Full previous attempt preserved in `iteration-v2/` (patch.diff, build-notes.md, SUMMARY.md, check-*).
- Address the above; do NOT re-attempt the rejected approach unchanged. Satisfy the brief's Success criterion (the end result).

## Iteration 3 — carry-forward (from the previous attempt)
- Sign-off rationale: Auto-iterate (round 3): rebuilding for the implementation-level findings — `crates/server/tests/s3_multipart_uploads_listing.rs:726-731`: the test does not pin the `<Initiated>` value. It only checks that the value `starts_with("20")`. I changed `crates/server/src/multipart.rs:222` to `initiated: u64::MAX,` and re-ran the listing suite (8/8 pass), `multipart_gateway_seam` (7/7 pass) and `s3_multipart_durability_gate` (1/1 pass). The mutant survives because `shown_modified` (`crates/gateway-s3/src/multipart_listing.rs:332`) caps any future time at the response's clock, so every upload shows "now". So a listing that makes up its timestamps passes every test. That is the rubric's *serialization identity* class ("never fabricated"). It also breaks the promise at `crates/server/src/multipart.rs:71` and `docs/design/architecture/06-runtime-view.md:100` ("with its creation time"). Fix: read each session through `served.store.session(id)` + `decode_session_record`, and assert that `<Initiated>` equals the ISO-8601 form of its `created_at_millis`, cut to whole seconds.; `crates/server/src/multipart.rs:228-232`: the second sort key (upload id) is never tested. I removed `.then_with(|| a.upload_id.cmp(&b.upload_id))` and all three suites still passed. The reason: redb's `scan` returns `mpu:<id>` keys in upload-id order, and `sort_by` keeps that order for equal keys. But the trait says scan order is unspecified (`crates/traits/src/lib.rs:1353-1354`). On a store that returns another order, one key's uploads would come out in scan order. `wants` (`crates/gateway-s3/src/multipart_listing.rs:250-253`) resumes by comparing upload ids, so a page break inside one key's uploads would then lose or repeat uploads. Production is correct today; only the test misses this. Fix: make the test's `Shared::scan` (`s3_multipart_uploads_listing.rs:85-87`) return its pairs reversed. Then both sort keys matter to the existing paging test. Low priority.. Deferred, not addressed here: 4 finding(s) that need human judgment, held in deferred-findings.json for the human at handover — not build work
- Failing gate: C4 diff coverage: changed lines executed by the patch's tests (advisory) — diff coverage not measured — patch.diff does not apply on origin/main
- Full previous attempt preserved in `iteration-v3/` (patch.diff, build-notes.md, SUMMARY.md, check-*).
- Address the above; do NOT re-attempt the rejected approach unchanged. Satisfy the brief's Success criterion (the end result).

## Iteration 4 — carry-forward (from the previous attempt)
- Sign-off rationale: Auto-iterate (round 4): rebuilding for the implementation-level findings — C5 Causal adequacy — Prevent a foreign logical clock from becoming a fabricated UTC initiation date — a canonical session at logical millisecond 1000 returned `1970-01-01T00:00:01.000Z`, misleading clients that judge upload age (`crates/server/src/multipart.rs:222`, `crates/gateway-s3/src/multipart_listing.rs:332`, `reviewer-evidence/observations.log:75`).; T4 Contribution — Complete the affected-path check of closed/rejected alternatives — merged-path and closed-PR text searches ran, but the available history and search results cannot establish that no declined implementation is being repeated (`brief.md:140`, `reviewer-evidence/prior-art.txt:5`, `reviewer-evidence/prior-art.txt:10`); contribution-artifact auditing is separately N/A until publish.; `crates/server/src/multipart.rs:222`: validate the session's clock source before exposing `created_at_millis` as an epoch timestamp. The decoder accepts foreign-clock sessions, and `SessionRecord::created_at_millis` is explicitly logical time (`crates/core/src/multipart/session.rs:455`), whereas `ListedUpload::initiated` requires epoch milliseconds (`crates/gateway-core/src/lib.rs:612`). An otherwise valid listed session stamped at 1,000 ms under a logical clock therefore becomes `1970-01-01T00:00:01.000Z` at `crates/gateway-s3/src/multipart_listing.rs:332`. That invents an initiation date and can mislead clients selecting old uploads for cleanup. Check `clock_source()` against `WALL_CLOCK_SOURCE` before constructing the entry; return an explicit error for an unconvertible timestamp and cover that case with a canonical foreign-clock record. This confirms the clock-conversion finding in the frozen T4 log; it is one defect.; T4 batched multi-pass rubric review (3x codex, union, triaged) FAILED (gating) — review-branch: 3 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_1193/review-. Deferred, not addressed here: 5 finding(s) that need human judgment, held in deferred-findings.json for the human at handover — not build work
- Failing gate: C4 diff coverage: changed lines executed by the patch's tests (advisory) — diff coverage not measured — patch.diff does not apply on origin/main
- Failing gate: T4 batched multi-pass rubric review (3x codex, union, triaged) — review-branch: 3 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_1193/review-
- Full previous attempt preserved in `iteration-v4/` (patch.diff, build-notes.md, SUMMARY.md, check-*).
- Address the above; do NOT re-attempt the rejected approach unchanged. Satisfy the brief's Success criterion (the end result).

## Iteration 5 — carry-forward (from the previous attempt)
- Sign-off rationale: Auto-iterate (round 5): rebuilding for the implementation-level findings — C5 Causal adequacy — Preserve the stored creation time under clock skew: an unchanged upload's Initiated advanced between responses because the renderer clamps it to now, misleading age-based clients (`crates/gateway-s3/src/multipart_listing.rs:335`, `reviewer-evidence/observations-final.log:9`).; `crates/gateway-s3/src/multipart_listing.rs:335` and `:342-346`: the cap and the `Date` header the listing sets are not covered by any test. In a scratch copy I applied two mutants: (a) `shown_modified(Some(upload.initiated), None)`, which removes the cap, and (b) `date_header(now_secs).filter(|_| false)`, which drops the `Date` header. Both survived the whole listing suite (9 tests, plus my probe, which passes under (a)), `wyrd-gateway-s3 --lib` (106), `multipart_gateway_seam` (7), `s3_multipart_durability_gate` (1) and `s3_multipart_routing` (11). No test plants a future-stamped wall-clock session: `backdate` (`s3_multipart_uploads_listing.rs:186`) only goes back to 2001. No test reads the listing's `Date` header. The diff-coverage gate did not run (the patch does not apply on `origin/main`), so no gate flags these lines. Whatever the decision above, add one wire leg that uses `restamp` (`:161`) to plant a stamp ahead of now and assert the chosen answer, and, if the cap stays, that `Date` ≥ `<Initiated>`.; `crates/gateway-s3/src/multipart_listing.rs:335`: Preserve the stored initiation time instead of passing it through `shown_modified`. That helper computes `min(stored, response_clock)` (`crates/gateway-s3/src/dates.rs:94`), implementing the cap for `Last-Modified`. With clock skew or rollback, an upload created at 12:00 is reported as initiated at 11:59 and then 11:59:01 on successive requests, although its session never changed. This contradicts the creation-time contract (`crates/gateway-core/src/lib.rs:612`) and can mislead clients comparing upload ages. Render the validated wall-clock initiation timestamp directly with `iso8601`; add a future-stamped wall-clock session case asserting the stored time survives rendering. The current timestamp regression only backdates a session (`crates/server/tests/s3_multipart_uploads_listing.rs:826`). This confirms the frozen T4 timestamp finding, rather than adding a second instance.; T4 batched multi-pass rubric review (3x codex, union, triaged) FAILED (gating) — review-branch: 2 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_1193/review-. Deferred, not addressed here: 6 finding(s) that need human judgment, held in deferred-findings.json for the human at handover — not build work
- Failing gate: C4 diff coverage: changed lines executed by the patch's tests (advisory) — diff coverage not measured — patch.diff does not apply on origin/main
- Failing gate: T4 batched multi-pass rubric review (3x codex, union, triaged) — review-branch: 2 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_1193/review-
- Full previous attempt preserved in `iteration-v5/` (patch.diff, build-notes.md, SUMMARY.md, check-*).
- Address the above; do NOT re-attempt the rejected approach unchanged. Satisfy the brief's Success criterion (the end result).

## Iteration 6 — carry-forward (from the previous attempt)
- Sign-off rationale: Fix the one confirmed bug: an upload on the empty key makes ListMultipartUploads repeat the same page forever (multipart_listing.rs ~:193 drops an empty key-marker and with it the upload-id-marker). Either keep a non-empty upload-id-marker when key-marker is present but empty, or refuse an empty-key session loudly as the foreign-clock case does; add a paging leg with an empty-key upload followed by another key. Settled by the human, do not rework: (1) same-key uploads stay in key-then-upload-id order per the seam contract (gateway-core lib.rs:835) — an accepted, documented deviation from AWS initiation-time order; state it in docs/design/architecture/06-runtime-view.md; a tracking issue for time-ordered upload ids is filed separately, so the T4 ordering finding is to be recorded as rejected with that reason. (2) Keep the current foreign-clock refusal (whole listing errors until an operator aborts); no seam type change. (3) Keep <Initiated> as stored, uncapped. Keep the patch narrow: no new scope beyond the empty-key fix, its test and the doc line.
- Sign-off session carry-forward (captured live, before §9 flattened it):
  Fix the one confirmed bug: an upload on the empty key makes ListMultipartUploads repeat the same page forever (multipart_listing.rs ~:193 drops an empty key-marker and with it the upload-id-marker). Either keep a non-empty upload-id-marker when key-marker is present but empty, or refuse an empty-key session loudly as the foreign-clock case does; add a paging leg with an empty-key upload followed by another key.
  Settled by the human, do not rework: (1) same-key uploads stay in key-then-upload-id order per the seam contract (gateway-core lib.rs:835) — an accepted, documented deviation from AWS initiation-time order; state it in docs/design/architecture/06-runtime-view.md; a tracking issue for time-ordered upload ids is filed separately, so the T4 ordering finding is to be recorded as rejected with that reason. (2) Keep the current foreign-clock refusal (whole listing errors until an operator aborts); no seam type change. (3) Keep <Initiated> as stored, uncapped.
  Keep the patch narrow: no new scope beyond the empty-key fix, its test and the doc line.
- Failing gate: C4 diff coverage: changed lines executed by the patch's tests (advisory) — diff coverage not measured — patch.diff does not apply on origin/main
- Failing gate: C5 surviving mutants on the bundle diff (cargo mutants --in-diff) (advisory) — 40 mutants tested in 4m: 1 missed, 29 caught, 10 unviable
- Failing gate: T4 batched multi-pass rubric review (3x codex, union, triaged) — review-branch: 3 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_1193/review-
- Full previous attempt preserved in `iteration-v6/` (patch.diff, build-notes.md, SUMMARY.md, check-*).
- Address the above; do NOT re-attempt the rejected approach unchanged. Satisfy the brief's Success criterion (the end result).
