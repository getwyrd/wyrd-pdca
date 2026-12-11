# Build notes — issue #669: UploadPart, ListParts and ListMultipartUploads (508.4), iteration 2

## Base and prerequisites

- **Base:** `f3bca21` ("pdca-integrate: issue_668"), the tip of the stack base
  `pdca-integration/main-rc66e359f574e` (`f3bca219dcfb3ea62eccba925e7c4ef96b1b9a8a`). `base:` below
  means that commit; `patched:` means the worktree after this patch. `patch.diff` is
  `git diff f3bca21` of the worktree: the whole change (iteration 1's plus iteration 2's), not a
  delta on iteration 1.
- **Prerequisites present in the base** (from `git log f3bca21`): #668 (`f69e011`, folded as
  `f3bca21`); #1007 (`c9e236e`), #1008 (`5a28b33`), #1009 (`6eaf793`), #1010 (`0de399f`), #1011
  (`c27cdb0`), #1013 (`3c600b6`, `6181de4`); #927's four slices #1027 (`49463ec`), #1028
  (`1f6d6a4`), #1029 (`db1a066`), #1030 (`b74afe3`); #1085 (PR #1179, `20d7937`), which brings
  #1083 and #1084. #932 and #933 were on `main` before that.
- The brief's line numbers are `f54db83`'s. On the base the S3 crate is split into modules, so the
  arms it names live in `crates/gateway-s3/src/multipart.rs`, `dispatch.rs` and `listing.rs`.

## Iteration 2: what the carry-forward asked, and what changed

The previous attempt (`iteration-v1/`) was rebuilt for ten blocking T4 findings (five distinct
concerns), two adversary findings and the T5 clock finding. Each is answered below by a change and
a test that goes red without it (evidence section). The approach of iteration 1 is kept where the
review found no fault; nothing it was rejected for is resubmitted unchanged.

1. **aws-chunked and `UNSIGNED-PAYLOAD` UploadPart were run by no test (adversary).** New
   `every_payload_form_commits_the_bytes_the_client_sent` (patched
   `crates/server/tests/s3_multipart_parts.rs:1634`): a signed `aws-chunked` part built frame by
   frame with the base's public `sign_chunk` and `StreamingContext` (helper `ChunkedPart`, :881),
   10,000-byte frames over 64 KiB chunks, spanning three chunks; asserts the ETag is the SHA-256 of
   the de-framed bytes and ListParts sizes it at the object's length. Then an `UNSIGNED-PAYLOAD`
   part, and a tampered second frame (`403 SignatureDoesNotMatch`, no part commit, ListParts
   unchanged). The adversary's own mutant (store the raw framing) turns it red (M9 below).
2. **Decoded EOF did not establish transport EOF (T4 ×2, reviewer C5 finding 1, security).** The
   base decoder's no-trailer branch returns at the terminating chunk without reading on (base
   `crates/gateway-s3/src/streaming.rs:421-431`). New `streaming::decode_to_end` (patched
   `streaming.rs:222`, mode `Ending::Transport`, :289) reads the transport to its end after the
   terminator (`expect_end`, :648, the trailer branch's existing tail check, now shared): a byte
   there is `400 InvalidRequest`, a transport that fails is that failure. UploadPart's arm uses it
   (patched `crates/gateway-s3/src/multipart.rs:387`). Test:
   `an_aws_chunked_part_is_taken_only_from_a_body_that_ends_where_its_framing_ends` (:1688) —
   trailing bytes inside `Content-Length` → `400 InvalidRequest`; `Content-Length` 10 bytes past
   the framing with the client's sending half closed → `400 IncompleteBody`; both leave part 1
   unchanged with zero part commits.
   **Scoped to UploadPart on purpose.** The object PUT keeps `decode` (patched `streaming.rs:211`)
   unchanged, because single-PUT behaviour is out of this brief's scope and PUT has no
   transport-idle bound, so reading to the end there could hang on a client that declares more
   than it sends. *For the human:* PUT has the same terminator gap; it wants its own issue
   (I cannot file one). Cost of fixing both instead: the same `expect_end` call made
   unconditional (−3 lines), plus a PUT idle bound (the `multipart_body` wrapper applied in
   `dispatch.rs`'s PUT arm, about +10 lines), plus PUT tests.
3. **The decoder helper outlived its stream (T4 ×2, reviewer T3 finding 4, security).** Base
   `streaming.rs:204` spawned the reader and dropped its handle. Now the stream `decode` returns
   owns the task (`Decoding`, patched `streaming.rs:268`) and aborts it on drop (:281). This is in
   the shared `spawned` (:231), so the object PUT gets it too: that changes no answer, only frees
   the request body when a write stops early (AGENTS.md *Await discipline*: helpers aborted on
   drop). Tests: unit `dropping_the_decoded_stream_releases_a_body_that_sends_nothing`
   (`crates/gateway-s3/src/streaming/tests.rs:688`, red with the abort removed: "the reader still
   holds the body after its stream was dropped"); and end to end, on iteration 1's code the
   stalled-body test below never got its response — the leaked reader kept the request body, so
   the connection never closed within 90 s.
4. **The idle limit cut off a slow but steady body (T4 ×3, reviewer T3 finding 3).** Iteration 1
   gave staging a 30 s per-read bound; staging times reads of the *de-framed* stream, and one
   `aws-chunked` chunk is yielded only once all of it has arrived and verified (base
   `streaming.rs:387`), so a chunk arriving steadily over more than 30 s was cut off. Staging
   ignores empty pieces (`crates/core/src/multipart/stage.rs:2079-2092`, `next_piece` :1186), so
   progress cannot be passed to it as heartbeats without changing core (out of scope). So the
   quiet-client bound moved to where the transport is seen: new `multipart_body::PartBody`
   (patched `crates/gateway-s3/src/multipart_body.rs:73`) wraps the raw body in every payload mode
   (patched `multipart.rs:377`) and fails it with `PartBodyError::Stalled` after `PART_BODY_IDLE`
   = 30 s (:36) with no byte while a read waits; time the part spends not reading does not count,
   nor does an empty piece (as staging counts neither). Staging's own per-read bound is now
   `PART_BODY_READ_MILLIS` = `W_SESSION_MILLIS` (patched `crates/server/src/multipart.rs:169`):
   the upload's residency ceiling, past which the reaper fences the upload and the part's next
   renewal stops it anyway. Rejected: a finite middle value (e.g. 15 min): any finite per-read
   bound still cuts off some slow-but-steady chunk (a 16 MiB `MAX_CHUNK_SIZE` chunk at under
   ~18 KB/s for 15 min), which is the finding restated. Test:
   `a_slow_part_body_that_keeps_sending_is_not_cut_off` (:1782) — one 24,000-byte chunk sent in
   13 pieces 3 s apart (about 36 s) → `200`, ETag right.
5. **A stalled client got `500` logged as a gateway fault (adversary).** `PartBodyError` is mapped
   in `classify` (patched `crates/gateway-s3/src/error.rs:263`): `Stalled` → `400 RequestTimeout`
   (S3's code and message), `Torn` (a transport error) → `400 IncompleteBody` (what `intact_body`
   already answers a torn body on the other multipart verbs). Both reach the client through
   staging's `Stop::Body`, which the adapter already hands back as the body's own error. Logged at
   `warn` as a client fault. Test: `a_part_body_that_sends_nothing_is_a_request_timeout` (:1746) —
   half a body then silence → `400 RequestTimeout` no earlier than 30 s, no part commit, part 1
   unchanged. Unit tests for the wrapper on a paused clock: `multipart_body.rs:139` (three tests:
   a body sending every 29 s for 2.5 min is never cut off; the bound only runs while a read waits
   and ignores empty pieces; a transport error is `Torn` and ends the body).
6. **A truncated upload listing could omit its resume key (T4 ×3, reviewer C5 finding 2).** For a
   key XML 1.0 cannot carry (U+0001), iteration 1 left out `<Key>` and `<NextKeyMarker>` but kept
   `IsTruncated=true`. Now every key a page names is rendered before the page is written
   (`key_text`, patched `crates/gateway-s3/src/multipart_listing.rs:315`, :346): under
   `encoding-type=url` it is percent-encoded; without it the page is refused `400
   InvalidArgument` asking for `encoding-type=url`. The echoed `key-marker` and `prefix` follow the
   same rule, checked when read (`Echoed`, :222); an `upload-id-marker` XML cannot carry is
   refused as naming no upload (:263). I chose a refusal over silently switching to URL encoding
   because a client that did not ask for encoding would read `k%01` as a literal key. Tests: unit
   `a_page_that_must_name_a_key_xml_cannot_carry_is_refused_unless_url_encoded` (:461); wire
   `an_upload_key_xml_cannot_carry_is_listed_only_percent_encoded`
   (`s3_multipart_parts.rs:2128`) — plain listing → `400`; `max-uploads=1` pages under
   `encoding-type=url` list `a`, `k%01`, `z` once each, resuming from each `NextKeyMarker`.
   ListParts' `<Bucket>`/`<Key>` omission (as in #668's Initiate answer) is unchanged: ListParts
   pages by part number, so nothing a client resumes from is ever left out.
7. **UploadPart ignored the session's clock source (T4 convention, reviewer T5 finding 5).** The
   target check's session is now kept, and before anything is reserved UploadPart compares its
   `clock_source` with `WALL_CLOCK_SOURCE` (patched `crates/server/src/multipart.rs:321`). A
   mismatch raises the alarm 0016:1974 asks for — a counter `multipart_foreign_clock_refusals` in
   the role's metrics sink and an audit event naming both sources (`alarm_foreign_clock`, :734;
   `PartWriter.metrics`, :205, wired at `crates/server/src/lib.rs:907`) — and returns
   `Err(ForeignClock)` (:712). **Decision for the human:** 0016:1974 says `503`; the seam has no
   refusal arm for it and the brief rules out a new `MultipartRefusal` arm, and core's own Complete
   reports the same mismatch as an error (`crates/core/src/multipart/complete.rs:969`,
   `Stop::ForeignClock`). So the wire answers `500 InternalError` (logged at `error`, which suits
   a deployment fault). Getting `503` needs a seam arm or a `GatewayError` variant; #670 will
   meet the same question for Complete. Test:
   `a_part_of_an_upload_under_another_clock_is_refused_before_anything_is_reserved` (:2249) —
   session planted as canonical bytes with `"clock_source":"logical"` → `500 InternalError`, zero
   commits since the mark; restored to `wall`, the same request commits.
8. **T4 prior-art / contribution and the fitness item** are human sign-off items, not build work.
   **C4 diff coverage** failed in round 1 because `run-diff-cov.sh` applies the bundle to
   `origin/main`, while this bundle is against the stack base `f3bca21` (it needs #668 and the
   other prerequisites). That is the gate's base choice, not a stale patch; `run-verify.sh` uses
   the stack base. The three deferred findings in `deferred-findings.json` (placement topology;
   two already folded into the brief's revision) were left for the human as the driver says.

## What the whole patch does (iterations 1 and 2)

### Composition root (`crates/server`)

- The three seam bodies (base `crates/server/src/lib.rs:871`, :907, :915 placeholders) call the
  adapter: `multipart::upload_part` (patched `lib.rs:910`), `list_parts` (:943), `list_uploads`
  (:947).
- `Gateway.chunks` is `Arc<C>` (patched `lib.rs:139`) and the chunk-id epoch and sequence live in
  `ChunkIds` (:386), whose clones share one sequence, so the spawned part task can mint ids from the
  same sequence as single PUTs (ADR-0019 uniqueness kept).
- Adapter (`crates/server/src/multipart.rs`): `upload_part` (:284) checks, in the seam's order,
  the part-number range (`admitted_part_number`, :500), the id, the target (`session_on_target`,
  :475, comparing `SessionRecord::parent()`/`object()`), and now the clock source; then one
  `tokio::spawn` runs core's composed `commit::upload_part`, and the request awaits only the join
  handle. No timeout wraps it (brief (H)). `PayloadChecked` (:790) holds a signed digest; a
  mismatch ends the body in `GatewayError::PayloadMismatch` so staging stops before any commit.
  In-doubt endings are logged with the upload id and `may_still_commit` (`upload_part_answer`
  :526, `part_in_doubt` :563). `list_parts` (:361) and `list_uploads` (:423) as in iteration 1.

### S3 front door (`crates/gateway-s3`)

- `served()` (patched `multipart.rs:151`) serves the three verbs through #668's gate (:257); only
  Complete still answers `501`.
- UploadPartCopy (`x-amz-copy-source`) is refused `501` before the gate and before any body byte
  (:246).
- `upload_part_response` (:359): raw body wrapped in `PartBody`; `aws-chunked` through
  `decode_to_end`; a signed digest as `ContentHash::Expected`; `UNSIGNED-PAYLOAD` unverified.
- `multipart_listing.rs`: parameters, one page function over the sorted set (`page`, :110), the
  `ListPartsResult` (:147) and `ListMultipartUploadsResult` (:334) XML, S3's key-marker rule
  (`resumes_before`, :298).
- **Pagination placement (brief D2):** the seam returns the whole set and the wire layer paginates,
  over one sorted view, as ListObjects does (base `listing.rs:73`, `compute_page`), and as the
  seam's contract says (base `crates/gateway-core/src/lib.rs:747`, "Listings are complete"). Paging
  was not moved across the seam: the trait is out of scope.
- `Cargo.toml`: `tokio-stream` dropped (its one use, `ReceiverStream` in the decoder, is gone, and
  `cargo machete` in the gate would flag it); `tokio`'s `test-util` added to dev-dependencies for
  the paused-clock tests, as `crates/server/Cargo.toml:127` already does.

### Docs (docs currency)

- `docs/design/architecture/06-runtime-view.md:100`: the three operations, now with the clock
  refusal and its counter, the transport bound, the end-of-framing rule and the listing refusal.
- `docs/design/architecture/05-building-block-view.md:137`, :139 (seam and routing paragraphs),
  and :248, whose "nothing calls it in production until #669" was stale.
- Core docs that said these functions had no production caller (iteration 1).

### Existing assertions migrated (iteration 1, unchanged)

`s3_multipart_routing.rs`, `multipart_gateway_seam.rs`, `crates/gateway-s3/src/tests/routing.rs`,
`crates/validate/tests/s3_client_smoke_verbs.rs`, `crates/validate/src/matrix.rs` and its
exact-row assertion, and (not in the brief's list) `s3_multipart_durability_gate.rs`, whose
ListMultipartUploads rows asserted `501`. Only these verbs' expected answers changed.

## (H) — does #927's function settle with reads after the unknown answer?

Yes. Base `crates/core/src/multipart/commit.rs:131-133` ("the attempt reads instead, in laps of
the same four reads"), `settle` at :994. Confirmed by `a_dropped_upload_part_still_settles_its_part_commit`
(:2370): after `Released`, the log shows a read of the `part:` key finding the applied record, then
the session, then the slot.

## (F)

One file, one locked start helper (`serve`, :499), not a second binary: a second binary would
duplicate about 330 lines of wire harness.

## Test file: `crates/server/tests/s3_multipart_parts.rs` (new, 23 tests, 94.6 KB)

About 5 KB over the brief's 75–90 KB guide; the overrun is the six tests the review asked for.
Only base API is used, so every test fails by assertion, never by a build error, on the base. Two
tests wait out the real 30 s bound (`PART_BODY_IDLE` is a constant the base-API-only file cannot
shorten); they run alongside the rest, and the file takes about 39 s. A 31 s binary already exists
in the gate (round-1 `C4-ci.log:3816`).

### Evidence

- **Green (patched, iteration 2):** `s3_multipart_parts` 23/23 in 39 s; `wyrd-gateway-s3 --lib`
  108/108 (106 + the two decoder tests).
- **Red on the base `f3bca21`** (measured this iteration as `run-verify.sh` does it: every
  changed production file back at `f3bca21`, the new test file kept): it builds, and **0 passed,
  23 failed**, every one by assertion: 19 failures read `left: (501, Some("NotImplemented"))`
  and the SDK-driven ones fail on the same `NotImplemented` answer to their first UploadPart.
- **Red on iteration 1's production code (this file kept, every other file at `iteration-v1`):**
  18 passed, 5 failed, all by assertion or the test's own timeout:
  - listing key: `(200, None)` where `(400, InvalidArgument)` expected (key left out);
  - foreign clock: `(200, None)` where `(500, InternalError)` expected (part committed);
  - end of framing: `(200, None)` where `(400, InvalidRequest)` expected;
  - slow body: `(500, InternalError)` where `(200, None)` expected (cut off at 30 s);
  - stalled body: "no end of the response within 90s" (the leaked decoder held the connection).
  The sixth new test (payload forms) passes there by design: iteration 1 handled those forms; the
  test guards against the adversary's mutant (M9).
- **Mutations on the patched tree** (one at a time, file restored after each):

  | Mutation | Test that went red |
  |---|---|
  | M9 store the raw framing (`let decoded = raw`) | payload forms: ETag/size of the framing, not the object |
  | M10 `decode` instead of `decode_to_end` | end of framing: `(200, None)` |
  | M11 no `PartBody` wrapper | stalled body: no response within 90 s |
  | M12 staging read bound back to 30 s | slow body: `(500, InternalError)` |
  | M13 clock check skipped | foreign clock: `(200, None)` |
  | M15 decoder task not aborted on drop | unit drop test: "the reader still holds the body" |

  Iteration 1's mutations M1–M8 (digest check, copy refusal, target check, spawn vs inline,
  key-marker rule, `IsTruncated`, gate, part-number clamp) target code this iteration did not
  change.

### Refutation

- **(a) Genuine red? Yes.** All 23 fail on the base by assertion (501); the six new tests each go
  red against iteration 1's code or against the mutant aimed at them (tables above).
- **(b) Production path? Yes.** Every wire test goes through `serve_s3`, the real router, SigV4
  verifier (including chunk-signature verification), `PartBody`, the `aws-chunked` decoder, the
  gateway adapter, core staging and part commit, erasure coding and `FsChunkStore`. The store
  wrapper forwards every call to the real `RedbMetadataStore`. The `aws-chunked` requests are built
  with the gateway's own public `sign_chunk`, so a mis-signed frame is caught by the real verifier.
- **(c) Fixture includes the fault? Yes.** The stalled test really stops sending mid-chunk on a
  live connection; the slow test really spreads one chunk over 36 s; the torn test really closes
  the client's sending half 10 bytes short of `Content-Length`; the trailing-bytes test really
  sends bytes after the terminator; the tamper test really sends a wrong chunk signature; the
  foreign-clock test plants canonical session bytes the store decodes with `clock_source`
  `logical`; the listing test creates a real upload whose key holds U+0001.

## Self-review against AGENTS.md *Review rubric & protocol*

- **One clock per lifecycle:** part leases and deadlines still read `crate::now_millis`; staging's
  read bound is on that clock. `PartBody`'s timer is the runtime's, pacing one request's wait on
  its transport; it owns no lifecycle and no record carries it (stated in its module doc). The
  clock-source check enforces 0016:1966-1980's per-writer rule.
- **Seams and dependency direction:** no trait, `MultipartRefusal` or `GatewayError` change; the
  new error type is the S3 crate's own; the server uses `wyrd_custodian::reaper::W_SESSION_MILLIS`
  (it already depends on the custodian for `W_WRITE_MILLIS`).
- **Validation at decode:** unchanged.
- **No DST-reachable global state:** none added.
- **No new crate root:** a new module in `wyrd-gateway-s3`, whose root already forbids unsafe.
- **Docs currency:** runtime and building-block views updated, the new counter named.
- **Protocol input:** a torn body is an error (`400 IncompleteBody`), bytes after the terminator are
  refused, and an `aws-chunked` part needs transport EOF.
- **Absent or unsupported entries:** the listing refuses rather than omits.
- **Await discipline:** body reads bounded at the transport; the decoder helper is aborted on
  drop; the part task stays deliberately detached (brief (H), module doc).
- **Test fidelity:** no new core path, so no new DST leg; core's staging and commit already have
  seeded DST coverage.

## Gates

- `./engine/xtask.sh ci` (`cargo xtask ci` in the worktree, iteration 2's final tree): exit 0,
  `xtask ci: all checks passed`. Inside it: `typos`, `lint_docs.py` OK, `render_site.py --check`
  (100 pages, link audit OK), fmt, clippy, build, workspace tests (`wyrd-gateway-s3` lib 108/108,
  `s3_multipart_parts` 23/23 in 39.06 s, the migrated suites), `cargo-machete` (no unused
  dependencies, after dropping `tokio-stream`), `cargo deny` (bans/licenses/sources and the
  all-features advisories), `xtask statics`, and the DST (`--cfg madsim`) clippy and tests.
- The Check stage's TiKV-feature gate, run by hand: `WYRD_TIKV_TOOLCHAIN=1 cargo clippy -p
  wyrd-metadata-tikv --features tikv --tests && cargo clippy -p wyrd-server --features tikv,etcd
  --tests`: both clean.
- `patch.diff` applied to `f3bca21` (in a scratch index) gives exactly the worktree's tree
  (`3b314087`).

- `cargo fmt --all` run over every touched file.
- External dependencies `typos` and `docs-renderer` ran inside `cargo xtask ci`; no NEEDS-HUMAN
  external-dependency item.

## Known gaps (for the human)

- Object PUT keeps the decoder's stop-at-terminator behaviour and has no transport-idle bound
  (item 2): out of this brief's scope; wants an issue.
- Foreign clock answers `500`, not 0016's `503` (item 7): needs a seam arm.
- A stopped part attempt keeps its slot until the upload ends (staging's design, #932/#933): after
  16 failed attempts on one upload, UploadPart answers `503 SlowDown` until it is aborted or
  reaped. Unchanged from iteration 1.
- Placement uses the chunk store's identity placement (`store_topology`, :513); the deferred
  finding about drain records stays with the human.
