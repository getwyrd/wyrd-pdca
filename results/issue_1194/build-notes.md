# Build notes — #1194 s3: UploadPart and ListParts (508.4c), iteration 3

## Base and prerequisites

- Target: getwyrd/wyrd @ main. Worktree base `f7a42d4` ("pdca-integrate: issue_1193"), the
  bundle's `stack-base` `pdca-integration/main-rc66e359f574e`. It is `origin/main` `20d7937`
  plus, in order: #668 (`f69e011`, integrated `f3bca21`), the decoder child #1192 (`c890217`,
  integrated `c7c8d50`) and the ListMultipartUploads sibling #1193 (`7a9f0c6`, integrated
  `f7a42d4`). Both declared prerequisites (#668, #1192) are on the base, and so is #1193.
- Every `path:line` below is on the patched tree unless it says "base".
- Nothing was committed, pushed or opened. The two new files are marked intent-to-add
  (`git add -N`) so `git diff f7a42d4` shows them; that is the only index change.
- `patch.diff` applies to a clean `f7a42d4` (`git apply --cached --check` on a scratch index), it
  touches the same 27 files as iteration 2's, and `engine/scripts/run-verify.sh --classify
  patch.diff` prints `ADDED_TEST crates/server/tests/s3_multipart_parts.rs` and the crates core,
  custodian, gateway-core, gateway-s3, server, validate.
- The test file `crates/server/tests/s3_multipart_parts.rs` is byte-identical to iteration 2's.

## Iteration 3: what changed

I started from iteration 2's `patch.diff` (it applies to `f7a42d4` unchanged) and kept its
design, as the sign-off asked ("Keep the slice whole; no production design problem"). Two
carry-forward items, both from the T4 batch review:

### 1. A late answer to a waiting read fails the body (`multipart_body.rs`)

The finding (T4 at `multipart_body.rs:142`, confirmed by the adversary with a scratch test and by
the code and security reviews): once a read had armed its 30 s bound (it found nothing waiting),
a non-empty piece or the body's end that was ready on a later poll was taken without checking
the deadline. If the task was polled late (a loaded runtime), a body that had been quiet past the
bound could still finish and commit. Only the empty-piece branch checked.

The fix, `crates/gateway-s3/src/multipart_body.rs:135-176`:
- `past_bound()` (`:110-118`): true only when a bound is armed and its deadline is at or before
  `tokio::time::Instant::now()`. Same clock as the deadline (the runtime's), same comparison as
  core's (`now < deadline` is in time, `crates/core/src/multipart/stage.rs:1967`).
- `poll_next` (`:141-156`): an empty piece arms the bound as before (`:144-146`). Then **any**
  ready answer (non-empty piece, transport error, end) is checked against the bound before it is
  taken (`:154`). Late means `PartBodyError::Stalled`, so `400 RequestTimeout`.
- The rule that time with no pending read does not count is kept: a read that finds its answer
  already waiting never armed a bound (`stall` is `None`), so `past_bound()` is false. A non-empty
  piece still clears the bound (`:159-161`).
- Module doc updated (`:11-14`): a late-seen answer is "as late as none", as staging judges its
  own reads.

Why errors too, not only pieces and the end: core's rule is about *any* answer
(`Late::Refused`, `crates/core/src/multipart/stage.rs:1156-1159`, `:1965-1968`, applied to the
whole `Option<Result<Bytes>>` the read yields). One check for every ready answer is also the
simplest code. A transport error seen in time is still a torn body (`400 IncompleteBody`); seen
late it is a stall (`400 RequestTimeout`). Both are client faults, logged at `warn`.

New paused-clock unit tests over a hand-driven transport (`ByHand`, `:320-356`, a queue the test
fills; it returns `Pending` while empty):
- `a_piece_seen_only_past_the_bound_is_as_late_as_none` (`:359`): arm on `Pending`, advance 29 s,
  byte ready → taken; then 120 s with no read waiting, byte ready → taken (the no-pending-read
  rule); then arm on `Pending`, advance 35 s without polling, byte ready → `Stalled`, nothing
  after.
- `an_end_seen_only_past_the_bound_is_as_late_as_none` (`:398`): arm on `Pending`, advance 30 s
  without polling, end ready → `Stalled` (taken, it would let the part commit).
- `an_end_or_error_seen_in_time_is_taken_as_it_is` (`:418`): the end at 30 s − 1 ms is the end; a
  transport error at 30 s − 1 ms is `Torn`, at exactly 30 s it is `Stalled` (the deadline is "at or
  past", as in core).

### 2. ListParts' body-read deadline → deferred to #1191

The finding (T4 at `crates/gateway-s3/src/multipart.rs:201`): ListParts goes through
`intact_body`, which has no body deadline. The brief puts this out of scope ("a request-body
deadline for ListParts' body check (#1191)"), and the sign-off asked for a marker and a recorded
rejection.
- In code: a `// deferred: #1191` marker at the body check, `crates/gateway-s3/src/multipart.rs:297-300`,
  above the `intact_body` call (`:301`, iteration 2's `:297`). The comment says the read has no
  deadline for ListParts and ListMultipartUploads as for Create and Abort, and that UploadPart has
  its own (`PartBody`). The marker form matches the rubric's "an in-code `// deferred: #N`
  marker".
- In `review-rejected.md` (bundle dir): three lines for one decision, at `:201`, `:300` and `:301`,
  class `CONVENTION`, phrase "deadline", reason citing the brief's Scope and #1191 (open, "s3: the
  front door has no request-body deadline, so a stalled client holds a handler until it
  disconnects", which names ListParts' `intact_body` read). The iteration-1 #1189 lines are kept
  unchanged; `crates/server/src/multipart.rs` did not change this iteration, so `:606`, `:612`,
  `:614` still hold.

Not changed: C4 diff coverage is red because `patch.diff` "does not apply on origin/main". That is
the stack: the patch is against `f7a42d4`, which carries #668, #1192 and #1193, none of them on
`origin/main` yet. It applies there (above). Clearing it needs the stack merged, not a change to
this bundle.

## What the patch does (carried from iterations 1 and 2, line numbers re-checked)

Front door (`crates/gateway-s3`):
- `multipart.rs:188-205`: UploadPart and ListParts move into `served`, so they now pass #668's
  reaper gate; only Complete stays `501` (`:225`). `Served` is split into `Part` (streamed body)
  and `Bodiless` (body read whole by `intact_body`).
- `multipart.rs:277`: an UploadPart carrying `x-amz-copy-source` is refused `501 NotImplemented`
  naming UploadPartCopy, before the gate and before any body byte is read (mirrors the PUT arm's
  CopyObject refusal, base `dispatch.rs:297-348`).
- `multipart.rs` `upload_part_response`: the body streams to the seam in the payload mode SigV4
  verified, as the PUT arm does (base `dispatch.rs:197-215`): `Signed(hex)` becomes
  `ContentHash::Expected`, `Streaming` goes through `streaming::decode` (the #1192 decoder) as
  `Unverified`, `UNSIGNED-PAYLOAD` is `Unverified`. The raw body is first wrapped in `PartBody`
  (`:413-418`).
- `multipart_body.rs` (new): `PartBody`, `PART_BODY_IDLE` = 30 s (`:45`), `Stalled` → `400
  RequestTimeout`, `Torn` → `400 IncompleteBody`.
- `error.rs:260-279`, `:340` `part_body_error`: `PartBodyError` found as the error itself or as
  the direct source of the decoder's `IncompleteBody` wrapper, nowhere deeper. `:320`:
  `GatewayError::ForeignClock` → `503 ServiceUnavailable`.
- `multipart_listing.rs`: `PartsQuery` (`max-parts`, `part-number-marker`), `list_parts_response`,
  `parts_document` (`ListPartsResult`; `NextPartNumberMarker` only when truncated).

Seam (`crates/gateway-core/src/lib.rs`): new `GatewayError::ForeignClock`, trait doc updated. No
new `MultipartRefusal` arm.

Composition root (`crates/server`):
- `lib.rs`: `chunks` becomes `Arc<C>`, chunk-id epoch and sequence move into `ChunkIds`.
  `upload_part` and `list_parts` call the adapter.
- `multipart.rs` `upload_part`: part-number range first, then upload id, target
  (`session_on_target`), state answer (`upload_part_answer`), then the clock check, only for
  `Open` (foreign → counter `multipart_foreign_clock_refusals` + audit event naming both clocks,
  `GatewayError::ForeignClock`). Core's `commit::upload_part` runs on `tokio::spawn`, detached on
  drop, never aborted. `PayloadChecked` holds a signed body to its digest.
- `multipart.rs` `list_parts`: target, `list_parts_answer`, clock check, one `psum:<id>:` scan,
  then the session is read again and the part set is answered only if that read still lists it.

Migrated assertions: `s3_multipart_routing.rs`, `multipart_gateway_seam.rs`,
`s3_client_smoke_verbs.rs`, `matrix.rs` rows → `Row::not_checked(…, 750, …)`,
`capability_matrix.rs` exact-row assertions, and (not in the brief's list) the example row in
`any_2xx_to_an_unsupported_row_is_unexpected_support` swapped from UploadPart to
CompleteMultipartUpload. No assertion removed.

Docs: `05-building-block-view.md`, `06-runtime-view.md` (both verbs, the #1188 slot limit),
`m4-first-deployment-blueprint.md`, doc comments in core and custodian. The runtime-view text
("one that sends nothing for 30 seconds `400 RequestTimeout`", `06-runtime-view.md:104`) still
holds after item 1, so it needed no change: a late answer is one the part waited 30 s for.

## Test: `crates/server/tests/s3_multipart_parts.rs` (new, 21 tests, unchanged this iteration)

### RED (base `f7a42d4` with only the new test file), re-run this iteration

Method: saved `git diff f7a42d4` to scratch, reverse-applied everything except the new test file
(no stash, no commit), ran `timeout 2400 cargo test -p wyrd-server --test s3_multipart_parts`,
then re-applied and checked `git diff f7a42d4` was byte-identical to the saved diff (`cmp`: same).

Result: **21 of 21 failed, 0 passed**, in 6.0 s. The binary built, so no failure is a build
error. All 21 are assertion failures: 17 on `left: (501, Some("NotImplemented"))` at their first
raw UploadPart or ListParts (`:930`, `:868`), the SDK tests on the SDK's `NotImplemented` service
error (`:1687`), and J's adapter test with "UploadPart answered Ok(Refused(NotImplemented)) with
no part commit held" (`:2648`).

### GREEN

`timeout 2400 cargo test -p wyrd-server --test s3_multipart_parts`: **21 passed, 0 failed**,
39.1 s. `timeout 1800 cargo test -p wyrd-gateway-s3 --lib`: **124 passed** (121 + the 3 new).

### Targeted red runs this iteration

| Change (applied alone, then restored and `cmp`-checked) | Result |
|---|---|
| Late-answer check narrowed back to iteration 2's rule (empty pieces only): `:154` guard `read.is_ready()` → `matches!(&read, Poll::Ready(Some(Ok(piece))) if piece.is_empty())` | `multipart_body` tests: 7 passed, **3 failed** — all three new tests (run before `cargo fmt` re-wrapped two of their lines) |
| `past_bound` compare `<=` → `<` | 3 failed (`an_end_seen_only_past_the_bound_is_as_late_as_none`, `an_end_or_error_seen_in_time_is_taken_as_it_is`, `empty_pieces_always_ready_do_not_hold_off_the_bound`) |
| `past_bound` → always `false` | 5 failed, the three new tests among them |
| `past_bound` → always `true` | 9 failed |
| A non-empty piece no longer clears the bound (delete `this.stall = None`, `:160`) | 3 failed, `a_piece_seen_only_past_the_bound_is_as_late_as_none` among them (its 120 s no-read gap) |
| An empty piece no longer arms the bound (delete `this.bound()`, `:145`) | 2 failed (iteration 2's empty-piece tests) |

Each mutant was applied alone to the patched tree, run with `timeout 1800 cargo test -p
wyrd-gateway-s3 --lib multipart_body`, then restored from a scratch copy and checked with `cmp`.
A literal "delete the check" (`if read.is_ready() && false`) does not build, because the crate
denies the then-unused `past_bound`; the always-`false` mutant above is that case in a form that
builds. After all of them, `git diff f7a42d4` is byte-identical to `patch.diff`. I did not re-run
`cargo mutants` (iteration 1's gate run took 41 min).

## Self-refutation (forced)

- **(a) Genuine red? Yes.** With the whole production change reverted, all 21 wire tests fail by
  assertion (RED above). For this iteration's change: narrowing the check back to iteration 2's
  rule turns all three new unit tests red (table above), so they bind the late-answer rule, for a
  piece, for the end and for an error.
- **(b) Production path? Yes.** Every wire test goes through `wyrd_server::cli::serve_s3`, the
  real router, SigV4 verifier, #1192 decoder, `Gateway`, core's staging and part commit, and
  `FsChunkStore`; only the metadata backend is in-memory redb behind a forwarding wrapper. The new
  unit tests drive the production `PartBody` type itself; only its transport is a hand-driven
  queue, which is what lets the test decide when an answer becomes ready.
- **(c) Fixture includes the fault? Yes.** The fault is "the read waited, then the answer was
  only seen past the deadline". Each new test arms the bound with a real `Pending` poll, moves the
  paused runtime clock past the deadline without polling the body, then makes the answer ready
  and polls once. The no-pending-read control in the first test really lets 120 s pass between
  reads, and the in-time controls sit 1 s or 1 ms short of the deadline.

What the unit tests cannot show: the wire tests can't make the runtime poll a task late, so no
wire test reaches the late branch. That scheduling condition is exactly what the paused clock
stands in for, on the production type.

## Rejected alternatives, with costs

1. **Check only non-empty pieces and the end, not transport errors** (the carry-forward's literal
   list). Same size or larger: it needs the check in two match arms (`+4` lines) instead of one
   guard before the match. It would also make a late error `Torn` while a late piece is
   `Stalled`, which is not core's rule (`stage.rs:1965-1968` judges every answer). Rejected.
2. **Polling the timer instead of reading the clock** (`this.bound().poll(cx).is_ready()`): same
   one-line size, but misses a passed deadline while the timer driver hasn't turned (iteration 2's
   unit test `empty_pieces_meet_the_bound_on_the_clock_without_a_timer_turn`, `:278`, goes red
   with it). Rejected.
3. **Also reading the clock in the `Pending` arm.** Not needed: on `Pending` the task yields, the
   driver turns and the timer fires; a second check there adds a line and changes no answer.
4. **Recording the late-answer finding as rejected** ("a ready byte is progress"), which the
   adversary offered as the other way out. Rejected: the sign-off asked for the fix, and core's
   own bound already treats a late answer as none (`stage.rs:64-71`), so the two bounds should
   agree.
5. Earlier iterations' rejected alternatives still stand: a new `MultipartRefusal` arm for the
   foreign clock (out of scope), the quiet-client bound on decoded reads (cuts off slow
   `aws-chunked` chunks), core's part upload on the request task (not cancel-safe; leg J),
   ListParts without the second session read.

## Known limits and things left alone

- A late answer now fails the body even if the client's bytes did arrive in time and only the
  task was polled late. That is the accepted cost of core's rule (a late answer proves nothing
  about when it came); in the tests the slow-body client sends every 3 s against a 30 s bound,
  so it has 27 s of margin.
- Slot residue (#1188): documented in `06-runtime-view.md` and the module doc; not asserted.
- Out of scope per the brief and untouched: placement topology and drain records (#1189, marked
  in code), a part cap for schemes wider than RS(6,3) (#1190), a request-body deadline for
  ListParts' body check (#1191, now marked in code too), Complete (#670).
- Raised in iteration 1 as a human decision, still not addressed: UploadPart does not read the
  declared `Content-Length` before staging, while the PUT arm answers `411` without one and `400
  EntityTooLarge` before reading a body declared past the ceiling (base `dispatch.rs:259-298`). An
  oversize part is still refused `EntityTooLarge` once staging reaches `MAX_PART_CHUNKS`. Up to the
  human whether this gets a follow-up issue.
- Stale lines left for #668's owner: core `multipart.rs:114` and `05-building-block-view.md:246`
  still say Create/Abort have no production caller until #668.
- DST: this patch changes `wyrd-core` and `wyrd-custodian` only in doc comments, so the madsim
  build cannot change.

## External dependencies

`typos` and the docs-renderer modules are installed; `cargo xtask ci` ran both (below). Nothing
the brief didn't list was missing, so there is no external-dependency marker.

## Gates run (on the final tree)

- `PDCA_WORKTREE=<worktree> timeout 5400 ./engine/xtask.sh ci` (the project's gate, `cargo xtask
  ci`), on the final tree: **all checks passed**, exit 0. Steps: typos, `lint_docs: OK`,
  `render_site` (100 pages, link audit OK), the gitlink, unsafe and blackbox guards, `cargo fmt
  --all -- --check`, `cargo clippy --workspace --exclude wyrd-dst --all-targets` (warnings
  denied), the build, `cargo test --workspace --exclude wyrd-dst` (249 test binaries, none
  failed; `s3_multipart_parts` 21 passed in 39.1 s), `cargo-machete`, `cargo deny` (advisories,
  all-features advisories, licenses/bans/sources), the statics gate, the deploy guard, and
  clippy + test of `wyrd-dst` under `--cfg madsim`.
- The `custodian_day_one.rs` hang iteration 2 saw in its first CI run did not recur.
- Before CI: `cargo fmt --all` (it re-wrapped two lines of the new unit tests), `cargo clippy -p
  wyrd-gateway-s3 --all-targets -- -D warnings` clean, `cargo test -p wyrd-gateway-s3 --lib` 124
  passed.
- Only the mutant runs above touched the tree after CI, each restored and `cmp`-checked, and the
  final `git diff f7a42d4` matches `patch.diff` byte for byte, so CI's result is for the shipped
  patch.

## For sign-off

- Carried from the brief (and #669): not ready, not merged, before #625 and #633 have merged.
- #670 (Complete) depends on this child.
