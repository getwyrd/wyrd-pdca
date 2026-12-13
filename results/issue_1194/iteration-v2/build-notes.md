# Build notes — #1194 s3: UploadPart and ListParts (508.4c), iteration 2

## Base and prerequisites

- Target: getwyrd/wyrd @ main. Worktree base `f7a42d4` ("pdca-integrate: issue_1193"), the
  bundle's `stack-base` `pdca-integration/main-rc66e359f574e`. It is `origin/main` `20d7937`
  plus, in order: #668 (`f69e011`, integrated `f3bca21`), the decoder child #1192 (`c890217`,
  integrated `c7c8d50`) and the ListMultipartUploads sibling #1193 (`7a9f0c6`, integrated
  `f7a42d4`). Both declared prerequisites (#668, #1192) are on the base, and so is #1193, so the
  surfaces the brief says conflict with it were edited on top of it.
- Every `path:line` below is on the patched tree unless it says "base".
- Nothing was committed, pushed or opened. The two new files are marked intent-to-add
  (`git add -N`) so `git diff f7a42d4` shows them; that is the only index change.
- `patch.diff` applies to a clean `f7a42d4` (`git apply --cached --check` on a scratch index), and
  `engine/scripts/run-verify.sh --classify patch.diff` prints `ADDED_TEST
  crates/server/tests/s3_multipart_parts.rs` and the crates core, custodian, gateway-core,
  gateway-s3, server, validate.

## Iteration 2: what changed, item by item

I started from iteration 1's `patch.diff` (it applies to `f7a42d4` unchanged) and kept its
design, as the sign-off asked ("No production bug found; the design fits ... Keep the slice as
is"). The four carry-forward items, plus the advisory mutation gate:

1. **SDK client deadline** (T4 finding at test `:829`). `sdk_client`
   (`crates/server/tests/s3_multipart_parts.rs:823`) now sets `TimeoutConfig` with
   `operation_timeout(HTTP_TIMEOUT)` (`:825-827`, `:839`), the pattern `crates/validate/src/s3.rs:185-212`
   uses. Every SDK `send()` and each paginator page now fails at 30 s instead of hanging. No SDK
   call waits out the quiet-client bound: both leg E tests use raw sockets bounded by
   `PACED_TIMEOUT` (90 s), so the slow-body test keeps its room.

2. **Leg E stall tests for a signed single-shot body and an `UNSIGNED-PAYLOAD` body.**
   `a_part_body_that_sends_nothing_is_a_request_timeout` (`:2060`) now sends three quiet bodies at
   once, one per payload form (`PayloadForm`, `:2000`; `part_request`, `:2011`), each re-sending
   part 1 of an upload of its own. Each body is `3 * CHUNK + 5` bytes and the client sends half,
   so a chunk is staged before it goes quiet. For each: `400 RequestTimeout`, waited at least
   30 s, part 1 unchanged, at least one `sidx:<its upload id>:` intent committed (so staging had
   written a chunk before the client went quiet), logged at `warn` with
   `s3_code=RequestTimeout`, nothing at `error`. Across all three: no part commit since the mark.
   - Why one test, not two more: the brief says the real-time wait should be kept to "one or two
     such tests". Running the three bodies concurrently inside the existing test keeps it at two
     (this one and the slow-body one), and the file still takes about 40 s.
   - Why one upload per form: the file's module doc promises no test refuses more than two bodies
     on one upload (the #1188 slot limit). One refused body per upload keeps that true.
   - It pins `crates/gateway-s3/src/error.rs:341-343`, the direct `PartBodyError` match. With
     those three lines deleted, the test fails on the signed body: `(500, InternalError)`, expected
     `(400, RequestTimeout)` (run below). Before this change all 21 tests passed with them deleted.

3. **Empty pieces and the stall timer** (T4 finding at `multipart_body.rs:114`).
   `crates/gateway-s3/src/multipart_body.rs:136-141`: an empty piece is now handled like a wait.
   It arms the read's bound if no wait armed it (`bound()`, `:102`), and checks it. Only a
   non-empty piece resets the bound (`:142-145`). A source that always has an empty piece ready
   now fails at the bound (`stalled()`, `:110`).
   - The check compares the bound's deadline to the runtime clock (`tokio::time::Instant::now()`),
     not the timer's `poll`. In tokio 1.54.1, `TimerEntry::poll_elapsed` only reads the "fired"
     state the timer driver sets (`tokio-1.54.1/src/runtime/time/entry.rs:530-541`). A reader
     that never waits never lets the driver turn, so a poll could miss a deadline that has
     passed. Both the deadline and the check use the same runtime clock (ADR-0009 note in the
     module doc, `:26-27`, and at the read, `:130-135`).
   - New unit tests: `empty_pieces_always_ready_do_not_hold_off_the_bound` (`:235`, paused clock,
     stalls at exactly the bound, not 1 ms before), `empty_pieces_meet_the_bound_on_the_clock_without_a_timer_turn`
     (`:257`, real clock, blocks the thread past a 20 ms bound so the driver can't turn), and
     `a_byte_after_empty_pieces_restarts_the_bound` (`:273`). Red/green runs below.
   - The previous Check noted this source can't come from the wire today (axum is built for
     HTTP/1 only, and hyper's HTTP/1 reader passes no empty data frame). The fix is cheap
     hardening so the bound doesn't depend on that.

4. **`store_topology` / spare-server finding → recorded as rejected**, citing #1189, in
   `review-rejected.md` (bundle dir). #1189 is open and describes this exact case ("spare servers
   are never offered"). I also added an in-code `// deferred: #1189` marker at
   `crates/server/src/multipart.rs:611-612`, which the target's rubric ("Deferrals are settled")
   treats as resolved, so review passes don't raise it again. The marker shifts the loop from
   iteration 1's `:612` to `:614`. `review-rejected.md` records `:606`, `:612` and `:614`
   (class BUG, phrase "spare servers"), because the gate binds each line to the nearest finding.

5. **Advisory C5 survivors (not asked for; cheap).** In iteration 1, 13 mutants survived. Most of
   the S3-crate ones survived because `cargo mutants` runs only the mutated crate's tests, and the
   S3 crate had none for this surface. I added in-crate tests:
   - `crates/gateway-s3/src/tests/routing.rs:995`
     `upload_part_copy_is_refused_before_the_seam_and_a_part_reaches_it`, `:1037`
     `list_parts_renders_the_seams_part_set`, `:1056`
     `create_is_held_to_the_key_limit_before_the_seam`. They use a recording seam double
     (`PartsGateway`, `:827`) behind the real router, with the reaper declared.
   - `crates/gateway-s3/src/tests.rs:480` `part_body_failures_and_a_foreign_clock_keep_their_s3_codes`:
     `Stalled` → 400 `RequestTimeout`, `Torn` → 400 `IncompleteBody`, a stall handed on by the real
     `streaming::decode` → 400 `RequestTimeout`, `ForeignClock` → 503 `ServiceUnavailable` with a
     message that names neither clock.
   - `crates/gateway-s3/src/multipart_body.rs:300` (`PartBodyError` display text) and
     `crates/gateway-core/src/lib.rs:896` (`ForeignClock` display names the upload and both clocks).
   - Checked by hand, one mutant at a time, each restored and checked with `cmp`; each turned
     the S3 crate's own tests red (120 passed, 1 failed): copy guard → `true`, copy guard →
     `false`, key guard `>` → `>=`, `>` → `==`, `ForeignClock` arm deleted, `part_body_error` →
     `None`, and the direct `PartBodyError` match deleted. I did not re-run `cargo mutants` (41 min
     for the gate's run).
   - Left as they are: `ChunkIds::mint` `|` → `^` (`crates/server/src/lib.rs:403`) is equivalent,
     because the two operands use separate bit ranges. `store_topology` `+` → `*` is in #1189's
     code. `PartRuntime::now_millis` → `0` timed out, so the test did catch it.

Not changed: C4 diff coverage was red because `patch.diff` "does not apply on origin/main". That
is the stack: the patch is against `f7a42d4`, which has #668, #1192 and #1193, and none of them
is on `origin/main` yet. It applies there (above). This needs the stack merged, not a rebase of
this bundle.

## What the patch does (carried from iteration 1, line numbers re-checked)

Front door (`crates/gateway-s3`):
- `multipart.rs:188-205`: UploadPart and ListParts move into `served`, so they now pass #668's
  reaper gate (`:287`); only Complete stays `501` (`:225`). `Served` is split into `Part`
  (streamed body) and `Bodiless` (body read whole by `intact_body`).
- `multipart.rs:277`: an UploadPart carrying `x-amz-copy-source` is refused `501 NotImplemented`
  naming UploadPartCopy, before the gate and before any body byte is read. This mirrors the PUT
  arm's CopyObject refusal (base `dispatch.rs:297-348`); #668's route had none.
- `multipart.rs:391` `upload_part_response`: the body streams to the seam in the payload mode
  SigV4 verified, as the PUT arm does (base `dispatch.rs:197-215`): `Signed(hex)` becomes
  `ContentHash::Expected`, `Streaming` goes through `streaming::decode` (the #1192 decoder) as
  `Unverified`, and `UNSIGNED-PAYLOAD` is `Unverified`. A committed part answers through
  `put_object_response` (quoted ETag).
- `multipart_body.rs` (new): `PartBody` wraps the raw transport stream before any decoding.
  `PART_BODY_IDLE` (`:44`) is 30 s with no byte while a read waits → `PartBodyError::Stalled`;
  a transport error → `PartBodyError::Torn`.
- `error.rs:260-279`, `:340` `part_body_error`: `Stalled` → `400 RequestTimeout`, `Torn` →
  `400 IncompleteBody`, found either as the error itself or as the direct source of the decoder's
  `IncompleteBody` wrapper, and nowhere deeper, so an in-doubt part error still answers `500`.
  `:320`: `GatewayError::ForeignClock` → `503 ServiceUnavailable`.
- `multipart_listing.rs`: `PartsQuery` (`max-parts` through the sibling's `page_size`;
  `part-number-marker` canonical digits 0..=i32::MAX), `list_parts_response`, `parts_document`
  (`ListPartsResult`; `NextPartNumberMarker` only when truncated; `LastModified` as stored).

Seam (`crates/gateway-core/src/lib.rs:289`): new `GatewayError::ForeignClock`, trait doc updated.
No new `MultipartRefusal` arm (out of scope per the brief).

Composition root (`crates/server`):
- `lib.rs`: `chunks` becomes `Arc<C>`, and the chunk-id epoch and sequence move into `ChunkIds`
  (`:386`), whose clones share the sequence, so a part staged on its own task mints from the
  same sequence as the PUT paths. `upload_part` and `list_parts` call the adapter (`:910`, `:943`).
- `multipart.rs:347` `upload_part`: part-number range first, then upload id, target
  (`session_on_target`, `:569`), state answer (`upload_part_answer`, `:382`), then the clock
  check (`:389`), only for `Open`. A foreign clock raises `alarm_foreign_clock` (`:852`: counter
  `multipart_foreign_clock_refusals` plus an audit event naming the upload and both clocks) and
  returns `GatewayError::ForeignClock`. Then core's `commit::upload_part` runs on `tokio::spawn`
  (`:397`), detached on drop, never aborted. `PayloadChecked` (`:909`) holds a signed body to its
  digest and ends it with `PayloadMismatch` instead of a clean end, so staging stops before any
  commit. `PART_BODY_READ_MILLIS` (`:232`) is `W_SESSION_MILLIS`, not the quiet-client bound.
- `multipart.rs:431` `list_parts`: target, `list_parts_answer`, clock check (foreign → `500`, as
  #1193's uploads listing does), one scan of `psum:<id>:`, decode errors are errors, then **the
  session is read again** (`:487`) and the part set is answered only if that read still lists it.

Migrated assertions (the brief's Scope list, plus one it missed): `s3_multipart_routing.rs`,
`multipart_gateway_seam.rs`, `s3_client_smoke_verbs.rs`, `matrix.rs` rows →
`Row::not_checked(…, 750, …)` and `capability_matrix.rs` exact-row assertions. **Not in the
brief's list:** `capability_matrix.rs` `any_2xx_to_an_unsupported_row_is_unexpected_support` used
`row(UploadPart)` as its example of an unsupported row; I swapped in `CompleteMultipartUpload`, the
multipart row still `unsupported(#508)`. No assertion removed.

Docs: `05-building-block-view.md`, `06-runtime-view.md` (UploadPart and ListParts, the #1188 slot
limit), `m4-first-deployment-blueprint.md`, and doc comments in core (`multipart.rs`, `commit.rs`
`:1703`, `stage.rs`, `metadata/ops.rs`) and custodian (`desired_state.rs`). The runtime-view text
"one that sends nothing for 30 seconds" still holds after item 3, since an empty piece sends
nothing, so it needed no change.

## Test: `crates/server/tests/s3_multipart_parts.rs` (new, 21 tests)

### RED (base `f7a42d4` with only the new test file)

Method: saved `git diff f7a42d4` to scratch, reverse-applied everything except the new test file
(no stash, no commit), ran `timeout 2400 cargo test -p wyrd-server --test s3_multipart_parts`,
then re-applied and checked `git diff f7a42d4` was byte-identical to the saved diff.

Result: **21 of 21 failed, 0 passed**, in 6.0 s. The binary built, so no failure is a build
error. All 21 are assertion failures: 17 raw-wire tests fail on `left: (501,
Some("NotImplemented"))` at their first UploadPart or ListParts (leg E's quiet test fails at its
first part-1 setup: "part 1 of the Signed upload"); 3 SDK tests fail on the SDK's
`NotImplemented` service error; J's adapter test fails with "UploadPart answered
Ok(Refused(NotImplemented)) with no part commit held".

### GREEN

`timeout 2400 cargo test -p wyrd-server --test s3_multipart_parts`: **21 passed, 0 failed**,
39.1 s.

### Targeted red runs this iteration

| Change (applied alone, then restored and `cmp`-checked) | Result |
|---|---|
| Delete `error.rs:341-343` (direct `PartBodyError` match) | Leg E red: signed body answered `(500, InternalError)`, expected `(400, RequestTimeout)` |
| `PartBody` empty-piece arm back to iteration 1's code | `empty_pieces_always_ready_do_not_hold_off_the_bound` and `empty_pieces_meet_the_bound_on_the_clock_without_a_timer_turn` red (5 passed, 2 failed) |
| Empty-piece check using the timer's `poll` instead of the deadline | `empty_pieces_meet_the_bound_on_the_clock_without_a_timer_turn` red |
| Seven S3-crate mutants (item 5) | each red in the crate's own tests |

Iteration 1's mutants M1–M7 (ListParts re-read, copy refusal, clock-check order, raw framing,
target check, digest check, 30 s bound on decoded reads) target code this iteration did not
touch, and the tests that caught them are unchanged except leg E, which is stricter now.

## Self-refutation (forced)

- **(a) Genuine red? Yes.** With the whole change reverted, all 21 tests fail by assertion (RED
  above). The targeted runs show the new parts bind: deleting the direct body-error match turns
  leg E red, and iteration 1's empty-piece code turns both new empty-piece unit tests red.
- **(b) Production path? Yes.** Every wire test goes through `wyrd_server::cli::serve_s3`, the
  real router, SigV4 verifier, #1192 decoder, `Gateway`, core's staging and part commit, and
  `FsChunkStore`. Only the metadata backend is in-memory redb, wrapped by `Watched`, which
  forwards every call to it. The new leg E bodies are real signed, `aws-chunked` and
  `UNSIGNED-PAYLOAD` requests on real sockets. The `PartBody` unit tests drive the production
  `PartBody` type itself, and the S3-crate router tests drive the production router; only the
  seam behind it is a recording double, which is what those tests are about (what the front door
  decides before and after the seam).
- **(c) Fixture includes the fault? Yes.** Leg E's clients really go quiet: half the body is
  written, the socket stays open, and the test asserts each answer took at least 30 s and that
  each body had a chunk staged first (a `sidx:` intent under that body's own upload). The empty-piece tests use a source that
  really yields empty pieces forever, and one of them really blocks the thread past the deadline
  so the timer driver cannot turn.

## Rejected alternatives, with costs

1. **Two more real-time leg E test functions** instead of three bodies in one. Same assertions,
   about +40 lines more (a second copy of the log checks), and it would make four tests that wait
   out 30 s, against the brief's "keep it to one or two such tests".
2. **Empty-piece check by polling the timer** (`this.bound().poll(cx).is_ready()`): the same
   one-line size as the deadline compare, but it misses a passed deadline while the timer driver
   hasn't turned. The unit test at `multipart_body.rs:257` goes red with it.
3. **Dropping empty pieces inside `PartBody` (loop until a non-empty piece)**: about the same
   size, but on a source that always has an empty piece ready the loop never returns, so it
   would spin a worker thread and never reach the bound. Rejected.
4. Iteration 1's rejected alternatives still stand: a new `MultipartRefusal` arm for the foreign
   clock (out of scope), the quiet-client bound in staging (cuts off slow `aws-chunked` chunks;
   M5), running core's part upload on the request task (not cancel-safe; leg J), ListParts without
   the second session read (M1).

## Known limits and things left alone

- Slot residue (#1188): documented in `06-runtime-view.md` and the module doc; not asserted.
- Out of scope per the brief and untouched: placement topology and drain records (#1189, now
  also marked in code), a part cap for schemes wider than RS(6,3) (#1190), a request-body
  deadline for ListParts' body check (#1191), Complete (#670).
- Raised by iteration 1's adversary as a human decision, not in the brief and not addressed:
  UploadPart does not read the declared `Content-Length` before staging, while the PUT arm
  answers `411` with no length and `400 EntityTooLarge` before reading a body declared past the
  ceiling (base `dispatch.rs:259-298`). An oversize part is still refused `EntityTooLarge`, but
  only once staging reaches `MAX_PART_CHUNKS`. Up to the human whether this gets a follow-up issue.
- Stale lines left for #668's owner: core `multipart.rs:114` and `05-building-block-view.md:246`
  still say Create/Abort have no production caller until #668.
- DST: this patch changes `wyrd-core` and `wyrd-custodian` only in doc comments, so the madsim
  build cannot change; core's `commit::upload_part` already has DST coverage.

## External dependencies

`typos` and the docs-renderer modules are installed; `cargo xtask ci` ran both (below). Nothing
the brief didn't list was missing, so there is no external-dependency marker.

## Gates run (on the final tree)

- `cargo xtask ci` (timeout 5400 s), run 2: **all checks passed**, exit 0. That is typos,
  `lint_docs: OK`, `render_site` (100 pages, link audit OK), the gitlink, unsafe and blackbox
  guards, `cargo fmt --check`, clippy over the workspace (warnings denied), the build, `cargo test
  --workspace --exclude wyrd-dst` (249 test binaries, no failure; `s3_multipart_parts` 21 passed
  in 39.1 s), conformance vectors, the statics gate and the deploy guard.
- Run 1 of `cargo xtask ci` did not finish clean, and the cause looks unrelated to this patch:
  `crates/server/tests/custodian_day_one.rs` hung. 13 of its 15 tests sat at 0% CPU for about
  19 minutes, with all 78 threads waiting on futexes and no socket open. I stopped that one test
  process (my own run's child), which failed the step. The same binary then passed 3 of 3 runs
  on its own (0.2 s each) and passed in run 2 (0.18 s); it passed in iteration 1's CI too. This
  patch doesn't touch that test file, and touches custodian only in a doc comment. I couldn't
  get a stack trace: `ptrace_scope` is 1, so gdb can't attach to a process it didn't start. It
  may be worth an issue if it shows up again.
- After run 2 I changed one thing, a stricter assertion in leg E (each quiet body's `sidx:`
  intent checked under its own upload, not a total). Re-checked on the final tree:
  `cargo fmt --all -- --check`, `typos` on the file, `cargo clippy -p wyrd-server --all-targets`
  (clean), the test file (21 passed, 39.1 s), and the RED run above (21 of 21 failed, same
  shape).
- Earlier, on the same tree before the last two comment and assertion edits: `cargo test -p
  wyrd-gateway-s3 --lib` 121 passed (113 + 8 new), `cargo test -p wyrd-gateway-core --lib` 3
  passed (2 + 1 new), `cargo clippy -p wyrd-gateway-s3 -p wyrd-gateway-core -p wyrd-server
  --all-targets` clean. The xtask run 2 covers them on the final production code.

## For sign-off

- Carried from the brief (and #669): not ready, not merged, before #625 and #633 have merged.
  Iteration 1's Check found #625 still open.
- #670 (Complete) depends on this child.
