# Build notes — #1194 s3: UploadPart and ListParts (508.4c)

## Base and prerequisites

- Target: getwyrd/wyrd @ main. Worktree base `f7a42d4` ("pdca-integrate: issue_1193"), the
  bundle's `stack-base` `pdca-integration/main-rc66e359f574e`. It is `origin/main` `20d7937`
  plus, in order: #668 (`f69e011`, integrated `f3bca21`), the decoder child #1192 (`c890217`,
  integrated `c7c8d50`) and the ListMultipartUploads sibling #1193 (`7a9f0c6`, integrated
  `f7a42d4`). Both declared prerequisites (#668, #1192) are on the base; #1193 is too, so the
  conflicting surfaces (the `served` match, `multipart_listing.rs`, the adapter, the suite rows,
  the matrix assertion, the runtime-view paragraph) were edited on top of it.
- Every `path:line` below is on the patched tree unless it says "base".
- Nothing was committed, pushed or opened. The two new files are marked intent-to-add
  (`git add -N`) so `git diff f7a42d4` shows them; that is the only index change.

## What the patch does

Front door (`crates/gateway-s3`):
- `multipart.rs:188-205`: UploadPart and ListParts move into `served`, so they now pass #668's
  reaper gate (`:287-289`); only Complete stays `501` (`:225`). `Served` is split into
  `Part` (streamed body) and `Bodiless` (body read whole by `intact_body`), so no
  `unreachable!` arm is needed after the body check.
- `multipart.rs:277`: an UploadPart carrying `x-amz-copy-source` is refused `501 NotImplemented`
  naming UploadPartCopy, before the gate and before any body byte is read. This mirrors the PUT
  arm's CopyObject refusal (`dispatch.rs`, base `:297-348`); #668's route had none (brief).
- `multipart.rs:391` `upload_part_response`: the body streams to the seam in the payload mode
  SigV4 verified, as the PUT arm does (base `dispatch.rs:197-215`): `Signed(hex)` becomes
  `ContentHash::Expected`, `Streaming` goes through `streaming::decode` (the #1192 decoder) as
  `Unverified`, and `UNSIGNED-PAYLOAD` is `Unverified`. A committed part answers through
  `put_object_response` (quoted ETag).
- `multipart_body.rs` (new): `PartBody` wraps the raw transport stream before any decoding.
  `PART_BODY_IDLE` (`:44`) is 30 s with no byte while a read waits → `PartBodyError::Stalled`;
  a transport error → `PartBodyError::Torn`. Unit tests use tokio's paused clock.
- `error.rs:260-279`, `:340` `part_body_error`: `Stalled` → `400 RequestTimeout`, `Torn` →
  `400 IncompleteBody`, found either at the top level or as the direct source of the decoder's
  `IncompleteBody` wrapper, and nowhere deeper, so an in-doubt part error still answers `500`.
  `:320`: `GatewayError::ForeignClock` → `503 ServiceUnavailable`.
- `multipart_listing.rs:159` `PartsQuery` (`max-parts` through the sibling's `page_size`;
  `part-number-marker` canonical digits 0..=i32::MAX), `:205` `list_parts_response`, `:216`
  `parts_document` (`ListPartsResult`; `NextPartNumberMarker` only when truncated;
  `LastModified` as stored, never capped, as #1193 shows `Initiated`; an ETag that is not a
  valid entity-tag is left out, as ListObjects does).

Seam (`crates/gateway-core/src/lib.rs:289`): new `GatewayError::ForeignClock` with the trait doc
updated. No new `MultipartRefusal` arm (out of scope per the brief).

Composition root (`crates/server`):
- `lib.rs`: `chunks` becomes `Arc<C>` (5 borrow sites become `&*self.chunks`), and the chunk-id
  epoch and sequence move into `ChunkIds` (`:386`), whose clones share the sequence, so a part
  staged on its own task mints from the same sequence as the PUT paths. `upload_part` and
  `list_parts` call the new adapter functions (`:910`, `:943`).
- `multipart.rs:347` `upload_part`: order of checks is part-number range (`:593`), upload id,
  target (`session_on_target`, `:569`, now shared with Abort), state answer
  (`upload_part_answer`, `:382`), then the clock check (`:389`), only for `Open`. A foreign clock
  raises `alarm_foreign_clock` (`:850`: counter `multipart_foreign_clock_refusals` into the
  role's metrics sink, plus an audit event naming the upload and both clock sources, modelled on
  the reaper's `emit_foreign`) and returns `GatewayError::ForeignClock`. Then core's
  `commit::upload_part` runs on `tokio::spawn` (`:397`), detached on drop, never aborted, like
  #668's Create and Abort. `PayloadChecked` (`:907`) holds a signed body to its digest and ends
  it with `PayloadMismatch` instead of a clean end, so staging stops before any commit.
  `PART_BODY_READ_MILLIS` (`:232`) is `W_SESSION_MILLIS`, not the quiet-client bound (see M5).
  `store_topology` (`:606`) builds the fleet from `PlacementChunkStore::placement`, the
  placement a single PUT records.
- `multipart.rs:431` `list_parts`: target, `list_parts_answer`, clock check (foreign → error,
  500, as #1193's uploads listing), one scan of `psum:<id>:`, decode errors are errors, then
  **the session is read again** (`:487`) and the part set is answered only if that read still
  lists it. Sorted by part number.

Migrated assertions (brief's Scope list, plus one it missed):
- `s3_multipart_routing.rs` rows for UploadPart/ListParts → `503`.
- `multipart_gateway_seam.rs`: typed answers `NoSuchUpload`, `MULTIPART_FORMS` rows `Gated`,
  docs; the leg-3 counters stay 0 (test passes unchanged).
- `s3_client_smoke_verbs.rs` probe cases → `503 ServiceUnavailable`.
- `matrix.rs` rows → `Row::not_checked(…, 750, …)`; `capability_matrix.rs` exact-row and anchor
  assertions, as #1193 did for its row.
- **Not in the brief's list:** `capability_matrix.rs:692`
  `any_2xx_to_an_unsupported_row_is_unexpected_support` used `row(UploadPart)` from PRE_0_1 as
  its example of an unsupported row. It failed once the row became `supported, not checked`. I
  swapped in `CompleteMultipartUpload`, the multipart row that is still `unsupported(#508)`, with
  a comment. No assertion was removed.

Docs: `05-building-block-view.md` (five verbs served, `ForeignClock`, routing paragraph, the
two stale "nothing calls it in production until … (#669)" sentences), `06-runtime-view.md`
(UploadPart and ListParts paragraphs, the #1188 slot limit, gate paragraph "all five verbs"),
`m4-first-deployment-blueprint.md` (only Complete answers 501). Doc comments: core
`multipart.rs`, `commit.rs` (`:1703` and module doc), `stage.rs`, custodian
`desired_state.rs:220`, and core `metadata/ops.rs:654-656`, which named the two `Gateway` fields
folded into `ChunkIds`.

## Test: `crates/server/tests/s3_multipart_parts.rs` (new, 21 tests)

Built from the #669 iteration-v2 salvage harness. Changes from the salvage: legs relabelled to
the brief's A–J; the three uploads-listing tests and the uploads half of the gate test removed;
the foreign-clock test rewritten for H (503 + counter + audit event for `Open`; 404 and no alarm
for `Aborting`, `Completing`, `Completed`; restored to wall it commits); a new F test that aborts
the upload (core's `abort_session` on the inner store) inside the gateway's `psum:` scan; a
process-wide log capture (`capture()`, installed before any gateway, issue #214) used by E
(the timeout is logged at `warn` with `s3_code=RequestTimeout`, nothing at `error`) and J (the
in-doubt part is logged at `error` with `upload_id` and `may_still_commit=true`); H reads the
counter from a `DurabilityTelemetry` Prometheus surface passed as `serve_s3`'s metrics sink; C
also asserts the aws-chunked reply's ETag header. Every gateway start goes through `serve()`,
which holds a file-local lock across `set_var`/`remove_var` and the `serve_s3` start.

### RED (base `f7a42d4` with only the new test file)

Method: saved `git diff f7a42d4` to `$PDCA_SCRATCH/pdca-builder-1194-red/tracked.patch`,
`git apply -R` (no stash, no commit), ran `timeout 1500 cargo test -p wyrd-server --test
s3_multipart_parts`, then re-applied and checked `git diff f7a42d4` was byte-identical to the
saved patch. That scratch dir (patch, logs) was removed at the end; the results are below.

Result: **21 of 21 failed, 0 passed**, in 6 s. The binary built, so no failure is a build
error. Each failure is an assertion on the base's answer. 20 fail on `501 NotImplemented`
("the `partNumber` S3 subresource selects UploadPart, which is not implemented") at their first
UploadPart, over the wire or the SDK: among them the gate test I (expects `200` from the
declared gateway first), the slow-client test E (answered `501` at once), J's over-the-wire
test (expects `500`) and the part-number test (expects `400 InvalidArgument` for part 0). J's
adapter test fails with "UploadPart answered Ok(Refused(NotImplemented)) with no part commit
held".

### GREEN

`timeout 900 cargo test -p wyrd-server --test s3_multipart_parts`: **21 passed, 0 failed**, 39 s
(the two E tests wait out the real 30 s bound, in parallel with the rest).

### Mutants (each applied alone, the one targeted test run, file restored and checked with `cmp`)

| Mutant | Change | Result |
|---|---|---|
| M1 | ListParts re-read removed; answer judged on the first session read | F re-read test red: `200` with the aborted upload's part set, expected `404 NoSuchUpload` |
| M2 | copy-source refusal disabled | D red |
| M3 | clock check also before the state answer (v2's order) | H red: an `Aborting` foreign upload answered `503`, expected `404` |
| M4 | aws-chunked body passed raw, not de-framed (v1's mutant) | C red: ETag header is the framing's SHA-256 |
| M5 | staging's per-read bound set to 30 s (the bound on decoded reads, v1's defect) | E slow-client red: `500 InternalError` after 33 s, expected `200` |
| M6 | target check accepts any target | G red: UploadPart on `/b/other` answered `200` |
| M7 | signed digest not checked | B red: mismatched body answered `200` |

## Self-refutation (forced)

- **(a) Genuine red? Yes.** With the whole change reverted, all 21 tests fail by assertion (RED
  above). The seven mutants show the specific legs bind: removing the re-read, the copy
  refusal, the de-framing, the target check or the digest check, or moving the clock check
  first, or bounding decoded reads at 30 s, each turns its leg red.
- **(b) Production path? Yes.** Every wire test goes through `wyrd_server::cli::serve_s3` (the
  production entry point), the real router, SigV4 verifier, #1192 decoder, `Gateway`, core's
  staging and part commit, and `FsChunkStore` with erasure-coded fragment writes. The SDK legs
  use `aws-sdk-s3`. Only the metadata backend is in-memory redb, wrapped by `Watched`, which
  forwards every call to the real redb store. The wrapper only logs, except where a leg needs a
  fault: J holds or doubts a part commit, the same-number race test hides one read, and F runs
  core's own `abort_session` inside the scan. J's first test calls the production
  `MultipartGateway::upload_part` impl directly, as the brief asks.
- **(c) Fixture includes the fault? Yes.** B sends a body several chunks long whose bytes don't
  match the signed digest, and asserts at least 4 `sidx:` intents committed first, so chunks
  were written before the digest was known. C sends real tampered chunk signatures, trailing
  bytes, and a `Content-Length` 10 past the framing with the write half really shut down. E
  really stops sending (half a framed body, socket left open) and really trickles one chunk
  over 39 s. F commits a real `Aborting` fence (core's Abort) between the two session reads,
  and the test asserts that order from the store log: a read finding `Open`, the scan, the
  fenced abort, then a read finding `Aborting`. H plants a canonical record naming `logical`
  in each of the four states. J holds the real part-commit batch (it puts `part:<id>:00001`),
  drops the request future, then applies the batch and answers `CommitUnknownResult`.

## Rejected alternatives, with costs

1. **Foreign clock as a new `MultipartRefusal` arm.** Out of scope by the brief ("the trait and
   `MultipartRefusal` (no new arm)"). A new `GatewayError` variant costs +30 lines in
   gateway-core and an 11-line arm in `classify`. #669 v2 answered `500` instead; the brief
   asks for `503` with the alarm.
2. **Quiet-client bound in staging** (`body_idle_millis = 30_000`: a 1-line change, against
   `multipart_body.rs`'s 145 lines of code and docs plus 94 of tests, and 20 lines in
   `error.rs`). Rejected: staging bounds each *decoded* read, and the decoder yields an
   aws-chunked chunk only once all of it has arrived, so a slow client that never stops sending
   gets cut off. M5 is exactly this change: the slow-client test answers `500` after 33 s.
3. **Running core's `upload_part` on the request's own task** (no `Arc<C>` and no `ChunkIds`;
   those hunks are about +55/−31 of `lib.rs`'s +76/−46). Rejected: core's part upload is not
   cancel-safe once a batch is sent (`stage.rs:1489`, `commit.rs:1623`), and a dropped request
   would drop it mid-commit. J's first test exists to catch that.
4. **ListParts without the second session read** (one store read fewer per listing). Rejected:
   an abort or completion that commits during the scan would be answered as a part set (M1).
5. **Copy-source refusal after the gate.** Either order meets the brief. Before the gate it
   matches the PUT arm, which refuses CopyObject whatever the deployment, and costs nothing.

## Known limits and things left alone

- Slot residue (#1188): a part body refused or failed after staging began keeps its slot until
  the reaper reclaims the upload; after 16 such parts an upload answers `503 SlowDown`.
  Documented in `06-runtime-view.md` and the module doc; not asserted (brief).
- Out of scope per the brief and untouched: placement topology and drain records (#1189), a
  part cap for schemes wider than RS(6,3) (#1190), a request-body deadline for ListParts' body
  check (#1191), Complete (#670).
- Stale lines I did not change because they belong to #668, not this slice: core
  `multipart.rs:114` and `05-building-block-view.md:246` still say Create/Abort "have no
  production caller until the S3 verb is wired (#668)". A follow-up for #668's owner.
- DST: this patch changes `wyrd-core` and `wyrd-custodian` only in doc comments, so the madsim
  build (`cargo xtask dst`, outside `cargo xtask ci`) can't change; I did not run it. Core's
  `commit::upload_part` already has DST coverage (`crates/dst/tests/custodian.rs:8293`,
  `:8768`, `:9062`).

## External dependencies

`typos` (typos-cli 1.48.0) and the docs-renderer modules (`markdown_it`, `yaml`) are installed.
`cargo xtask ci` ran both: typos clean, `lint_docs: OK`, `render_site: link audit OK`. Nothing
the brief didn't list was missing, so there is no external-dependency marker for sign-off.

## Gates run

- `cargo test -p wyrd-gateway-s3 --lib`: 113 passed (19 multipart, including the new
  `multipart_body` and `multipart_listing` tests).
- `cargo test -p wyrd-server --test s3_multipart_routing --test multipart_gateway_seam`: 7 and
  11 passed.
- `cargo test -p wyrd-validate`: all binaries passed after the `:692` migration.
- `cargo xtask ci` (timeout 5400 s): **all checks passed**, exit 0. That is typos, `lint_docs`,
  `render_site --check` (link audit OK), the gitlink, unsafe and blackbox guards, `cargo fmt
  --check`, `cargo clippy --workspace --exclude wyrd-dst --all-targets` (warnings denied by the
  crates), the build, and `cargo test --workspace --exclude wyrd-dst` (249 test binaries, no
  failure).
- After that run I changed doc comments only: `multipart_body.rs:19-24` (the classifier
  looks in exactly two places, not "anywhere on the chain"), core `metadata/ops.rs:654-656`, and
  two links in `server/src/lib.rs` (`:202`, `:867`) that pointed public docs at private items.
  Re-checked on the final tree: `cargo fmt --check`, `typos` (whole tree), `lint_docs: OK`,
  `cargo clippy -p wyrd-server -p wyrd-gateway-s3 -p wyrd-core -p wyrd-custodian --all-targets`
  clean.
- Rustdoc is not a gate here (no `cargo doc` in CI or xtask), and `cargo doc --no-deps
  --document-private-items` already fails on the base for gateway-core, gateway-s3 and server
  (for example `gateway-core/src/lib.rs` base `:7`, `:307`; `server/src/lib.rs:9`, `:461`,
  `:520`). After the two link fixes above, none of its errors points at text this patch adds.
- `patch.diff` applies to a clean `f7a42d4` (`git apply --cached --check` on a scratch index),
  and `engine/scripts/run-verify.sh --classify patch.diff` prints `ADDED_TEST
  crates/server/tests/s3_multipart_parts.rs` and the crates core, custodian, gateway-core,
  gateway-s3, server, validate.
- `cargo fmt --all` was applied before the RED and GREEN runs.

## For sign-off

- Carried from the brief (and #669): not ready, not merged, before #625 and #633 have merged.
- #670 (Complete) depends on this child.
