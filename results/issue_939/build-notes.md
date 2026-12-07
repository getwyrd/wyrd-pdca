# Build notes — issue 939, iteration 7 (round-6 carry-forward: R1–R4)

Target: `getwyrd/wyrd` @ `main`. Base commit of the worktree and of `patch.diff`:
`359fbbe78ffd1ebb6724c8b4f94818f5e5105e71`.

Starting point: the iteration-6 patch (`iteration-v6/patch.diff`), applied to the clean base
with `git apply`. This round changes only what R1–R4 need. `matrix.rs`,
`tests/capability_matrix.rs` and `tests/cli_surface.rs` are byte-identical to the base
(`git diff 359fbbe --stat` lists none of them). No new dependency, no gateway change, no
`wyrd-*` crate in `[dependencies]` (the `blackbox-guard` step of `cargo xtask ci` passes).

Line numbers below are in the patched tree.

## For sign-off — three things a human should look at

1. **R4's relay leg does not show "exit 4" after a stall, and cannot.** The carry-forward
   asks for a leg where the relay answers the PUT early, then stalls, and the binary exits 4.
   I added the relay's early-answer mode and a leg that uses it, but the stall-then-exit-4
   result cannot be reached through the binary, for two measured reasons:
   - The only deadline on a PUT's answer body is the operation deadline, fixed at 15 minutes
     in the binary. There is no flag to shorten it, and adding one is a scope change the
     carry-forward rules out.
   - `smoke` uploads at most 64 KiB. The client hands that to its socket whole before any
     answer can come back, so by the client's own measure the upload has always ended when
     the head arrives. The new leg shows this: the relay answers on the request head with
     fewer than 65,536 body bytes read (asserted), and the report still says
     `row PutObject (required): 4 passed`. So through the binary this answer is not "early",
     and with a stall it would end INCONCLUSIVE after 15 minutes, not exit 4.

   The red→green proof for R4 is therefore in `src/smoke/observe.rs`'s unit tests: the real
   client, a real loopback socket, a source that stops half way, a 1 s deadline. This is the
   same arrangement earlier rounds accepted for "a head whose body never comes". If
   unit-level proof is not enough, the follow-up is a deadline flag or the larger size
   classes (#761), not something this round may add.
2. **The R3 binary leg needs a C compiler (`cc`) at test time.** It is on this host
   (`/usr/bin/cc`), so the evidence below was produced. It is not in the brief's
   `External dependencies` (`typos`, `docs-renderer`). The leg is compiled only on Linux
   with glibc, and fails by name, never skips, when `cc` is missing. `rustc` already links
   with `cc` on that target, so any host that builds the test has it unless a custom linker
   is configured. A doctor row that would register it:

   ```toml
   [[doctor.checks]]
   id    = "cc"
   cmd   = "cc --version"
   hint  = "install a C compiler driver (e.g. `apt install gcc`); the smoke_loopback stalled-lookup leg builds an LD_PRELOAD shim with it"
   level = "MISSING"
   ```
3. **Still deferred, not build work** (unchanged from the carry-forward): how a wrong
   `--region` (`AuthorizationHeaderMalformed`) should be classified, and whether a 301
   `PermanentRedirect` should be exit 2.

## What changed, and why

### R1 — malformed framing that arrived is a FAIL, not a cut, on every verb

The defect: three places read a failed body read, each its own way. Only the SDK-buffered
path (PUT/DELETE) split "bytes that are wrong" from "the body ended early". The two paths
the client reads itself turned every failure into a cut.

The fix removes the cause: one function reads every failed body read.

- `crates/validate/src/s3/response.rs:261-301` — `FailedRead { Overrun, Malformed, Cut }` and
  `failed_read`. The rule: a failed read is a fact about the answer only on bytes that
  arrived. `Overrun` (the connector found bytes past the end) and an I/O error of kind
  `InvalidInput`/`InvalidData` (hyper's decoder could not read chunk framing) are such
  bytes. Everything else is a cut, including a failure with no I/O error beneath it (the
  connector's `State::Lost`, `wire.rs:340-349`; hyper's own "connection error").
- `response.rs:458` — `Budgeted` (PUT/DELETE) records a cut when `failed_read` says `Cut`.
  In iteration 6 a failure with no I/O error beneath it was not a cut here, so it became
  `protocol` just because the PUT path read it. The carry-forward names that as wrong.
- `crates/validate/src/s3/answer.rs:220`, `:273`, `:627` — new `BodyFailure::Malformed`;
  `read_whole` (listing pages, probes, error bodies) maps through `failed_read`.
- `crates/validate/src/s3/error.rs:129`, `:262` and `crates/validate/src/s3/body.rs:502-519`
  — new `BodyError::Malformed`; `ObjectBody::read` (streamed GETs) maps through
  `failed_read`.
- `crates/validate/src/smoke/observe.rs:65-78` (`of_body_failure`) and `:252-266`
  (`of_object_failure`, used at `:215` and `:237`) — `Malformed` is `Body::Unreadable`, which
  the matrix calls `protocol`. A real early close stays `Body::Cut`, which stays
  INCONCLUSIVE.

Tests:
- `tests/smoke_loopback.rs:2093` — whole GET of the empty object, whole GET of a 4 KiB
  object, 206 GET, a `ListObjectsV2` page and a v1 page, each re-framed chunked with `zz\r\n`
  where a chunk size is due → exit 4, `fatal: protocol on <row>`, "bytes that are not its
  framing". That request is the last one, and every object the run PUT is still on the
  gateway and listed as left in place (`body_edited`, `:2065`).
- `tests/smoke_loopback.rs:2117` — the same five answers cut by their connection (half of
  the declared length; chunked and closed before the first chunk) → exit 3, `unproved:`, no
  `fatal:` line, keys in place.
- `src/s3/response.rs:738`, `:815` — `failed_read` on each error shape, and `Budgeted`
  recording a cut for a lost body with no I/O error beneath it but not for malformed
  framing or an overrun.

Rejected:
- *A `malformed: bool` field on the existing `Transport` variants.* Two existing tests
  destructure every field (`tests/s3_client_smoke_verbs.rs:2281`, `:4255`) and would stop
  compiling: 2 edits to test files this round may not touch. New variants: 0.
- *Reuse iteration 6's `cut_by_the_connection` on the other two paths* (about 12 lines: one
  `pub(super)` and two call sites, against about 45 for the chosen change). It keeps the
  PUT/DELETE half of the defect: no I/O error beneath means "not a cut".
- *Match hyper's message text in `observe.rs`* (about 8 lines). It guards the symptom with a
  string compare and leaves three readings of one failure in the client.

### R2 — HEAD's `Content-Length` read by the client's own rule

- `crates/validate/src/s3/response.rs:161` — `decimal_length` is now `pub(super)`.
- `crates/validate/src/s3/answer.rs:145` — `Head::content_length()` calls it on every
  `Content-Length` line.
- `crates/validate/src/smoke/observe.rs:38` — `of_head` uses it. `0, 0`, `N, N` and the same
  length on two lines declare that length; lines that disagree declare none.

Test: `tests/smoke_loopback.rs:1794` — every HEAD answer restated as `N, N` on one line
(so `0, 0` for the empty object), and in a second run as `N` on two lines → exit 0, PASS.
The leg checks the client really got those header lines for all four objects.

Rejected: a second copy of the rule in `observe.rs` (about 15 duplicated lines against 1
visibility change and a 4-line method).

### R3 — the report is not held up by a stalled name lookup

- `crates/validate/src/smoke.rs:214-233` — `on_own_thread` calls
  `runtime.shutdown_background()` after `block_on`, as `s3.rs`'s `on_own_runtime` does. It
  is generic over the future now so a unit test can drive it; the call site is `:189`.

Tests:
- `tests/smoke_loopback.rs:3741` — the binary, pointed at a host name, with the C library's
  `getaddrinfo` replaced by a preloaded shim that sleeps 60 s (`stalled_lookup`, `:3701`).
  Exit 3, "the connect deadline of 10s expired", nothing written, and the binary exits
  between 10 s and 30 s on the test's monotonic clock. Linux with glibc only.
- `src/smoke.rs:1340` — `on_own_thread` returns its result while a task it started is
  stalled for 20 s on the runtime's blocking pool. Runs everywhere.

Rejected:
- *`shutdown_timeout(Duration::ZERO)`*: same effect, same one line; `shutdown_background`
  is what the peer call site uses.
- *An abortable resolver inside the connector* (own thread plus a channel, 40+ lines in
  `wire.rs`): a client change R3 does not ask for. The stalled thread ends with the
  process, which exits right after the report (measured: 10.01 s with a 40 s stall).

### R4 — an early 2xx stays early however its body ends

- `crates/validate/src/s3/body.rs:142` — `Upload::source_ended_at_the_answer()`: the record
  `Upload::answered` made when the head arrived.
- `crates/validate/src/s3.rs:327-329` — `put_recording` copies it into the call's record
  right after the request returns, whatever the outcome; `Seen.source_ended` at `:721`,
  `Recorded` at `:731`, `:740`.
- `crates/validate/src/smoke/observe.rs:169-181` — `put` hands the matrix
  `seen.source_ended == Some(true)` on every path. Nothing is filled in: a timeout no longer
  gets `true`.

Tests (`src/smoke/observe.rs`):
- `:659` — a `200` with a strong `ETag` arrives while the source is half sent, then the body
  never comes; the 1 s deadline ends the call; the row is `Fatal { Protocol }`, "answered
  200 before the request body had ended".
- `:690` — the control: the same head and stall after an upload that had ended → unproved,
  not early, not a pass.
- `:712` — an early `200` whose body then ends whole, is cut before its terminal chunk, or
  carries `zz\r\n` → `protocol`, early, each time.
- `tests/smoke_loopback.rs:3255` — the relay's early-answer mode (`Early` `:727`,
  `Relay::start_with` `:743`, `answer_early` `:898`; the request reader is split into
  `read_request_head` `:1051` and `read_request_body` `:1090`). The relay answers the 64 KiB
  PUT `200` on its head alone; the upload never reaches the gateway; the run exits 4
  (`oracle on GetObject: answered 404 to a read of a key the run wrote`) and deletes
  nothing. See "For sign-off" item 1 for why this leg cannot show the stall case.

Rejected: a special case for `Timeout` only in `put` (3 lines). The carry-forward says
"through every way the body read can end"; the single rule is 8 lines shorter than
iteration 6's match and has no case to forget.

### Other edits

- Relay (`tests/smoke_loopback.rs`): `Edit::Rechunked` now replaces whatever body the answer
  had (`:1273`); `Edit::Length` restates a `Content-Length` (`:1289`); `run_in` passes extra
  environment to the child (`:438`). The file's header (`:1-96`) lists every new leg.
- `docs/design/architecture/05-building-block-view.md:309` — the smoke paragraph says bytes
  that are not framing are `protocol` on every verb, and that a PUT's "upload had ended" is
  the client's record from when the head arrived. `:307` — the client paragraph's list of
  body failures gains the new one. Line 297 is untouched.

## Refuting my own tests

**(a) Genuine red?** Yes. Each fix was reverted on its own, the bound test re-run through
`cargo test -p wyrd-validate`, and the source restored (checked byte-for-byte against a
backup). All failures are assertion failures in a test that ran; none is a compile error.

| Reverted | Test | Result without the fix |
|---|---|---|
| R1: `Malformed` mapped to a cut in `observe.rs` (iteration 6's behaviour) | `b_bytes_that_are_not_chunk_framing_…` | exit 3 where 4 is expected: `smoke INCONCLUSIVE — GetObject not proved: cut off after 0 correct bytes of 0 …` |
| R1: `failed_read` with iteration 6's rule (no I/O error beneath → not a cut) | `response::tests` (both) | `left: Malformed, right: Cut`; cut slot `None` where `Some(0)` is expected |
| R2: `of_head` reading one line of plain digits | `a_a_head_stating_its_length_…` | exit 4 where 0 is expected: `fatal: oracle on HeadObject: Content-Length None; the object holds 0 bytes` |
| R3: `drop(runtime)` | `smoke::tests::the_run_s_thread_…` | "took 20.000590455s to hand back its report" |
| R3: `drop(runtime)` | `e_a_stalled_name_lookup_…` | "the binary exited 60.01403039s in, held up by a lookup stalled for 60s" |
| R4: iteration 6's `ended` (true unless `AcknowledgedEarly`) | `a_put_answered_200_early_whose_body_never_comes_is_still_early` | "the matrix was told the request body had ended" |

With R1 reverted the cut leg (`b_a_body_its_connection_cut_…`) stays green, as it should:
it guards the other side of the line.

**(b) Production path?** Yes. The relay legs spawn the real binary
(`CARGO_BIN_EXE_wyrd-validate`) against the real gateway. The `observe.rs` unit tests use
the real `S3Client` over loopback sockets, then the production `observe::put` and
`matrix::classify`. The `smoke.rs` unit test calls the production `on_own_thread`.
One honest limit: `response.rs`'s unit tests feed `Budgeted` an inner body that fails with
a chosen error (`Fails`). That stand-in is the input, not the code under test; `Budgeted`
and `failed_read` are production. It is there because no socket script can make the
connector's task end early or pick the kind a socket fails with.

**(c) Fixture includes the fault?** Yes, and each leg asserts it did:
- R1: the answer the client got is chunked with no `Content-Length`, and is the gateway's
  own 200/206.
- R2: each object's HEAD answer, as delivered, carries exactly the restated lines.
- R3: the run lasted at least the 10 s connect deadline, so the lookup really stalled; a
  lookup that failed fast would fail the leg.
- R4 (unit): `seen.source_ended == Some(false)` is asserted before the verdict. R4 (relay):
  fewer than 65,536 upload bytes had been read when the relay answered, and the object is
  not on the gateway.

## Demonstrated reds required by the brief

All 13 were re-run this round against the final production code. Each mutation was applied
alone, the named leg run, and the source restored.

| # | Mutation | Leg | Failure |
|---|---|---|---|
| 1 | bulk-deleted keys dropped from the record on the document alone (`Smoke::delete_many`) | (D) acknowledged-not-done | `"left in place: \"smoke-d-ack/s1/1\"" not in the output` |
| 2 | probe bucket stem `wyrd-validate-probe-` (a valid name) | (D) bucket probes, both runs | `the probe named "wyrd-validate-probe-…", which S3's bucket-naming rules allow` (CreateBucket and DeleteBucket) |
| 3 | a failed PUT judgement ignored, so `*` is reused | (D) malformed ETag | `the malformed tag was sent back: If-None-Match "*"` |
| 4 | an answer with a failed body turned into "no answer" (`observe::answered`) | (B)(ii) | exit status differs |
| 5 | the `--scenario` check never fires | (E) | `--scenario endurance: exit status` |
| 6 | `('d', 24 + 60 * 60)` | (E) | `--duration 1d is not echoed as 86400 s` |
| 7 | `+git.unknown` rewritten to a known sha before the profile is selected | (C) | `Server "0.0.0+git.unknown" …: exit status` |
| 8 | the occupied-prefix check never fires | (D) | `occupied prefix: exit status` |
| 9 | `--duration` forced to zero in `go` | (E) | `the run stated 0.292 s of the 2 s asked` |
| 10 | the whole-GET exercise given the arrived bytes when lengths match | (B)(iii) | exit status differs |
| 11 | the single-object DELETE never sent | (A) | exit status differs |
| 12 | the ranged-GET exercise given the arrived bytes when lengths match | (B)(iv) | exit status differs |
| 13 | the probe-bucket check's result ignored | (D) absence check | both legs: exit status differs |

For 10 and 12 the mutation is made where `smoke` builds the exercise, not in `matrix.rs`,
which this cycle never edits; the effect is the same length-only compare.

## Gates run

- `./engine/scripts/run-verify.sh` with `PDCA_BUNDLE=results/issue_939` (the C4-verify
  gate, on the final `patch.diff`, in the harness's own `../wyrd-verify` worktree at
  `origin/main` = `359fbbe`): **PASS**. Green leg: `cargo test -p wyrd-validate --test
  smoke_loopback`, 45 passed. Red leg (production reverted, test kept): 45 ran, 45 failed.
  Its closing line: `run-verify.sh: PASS — red without the fix, green with it (45 test(s)
  ran red).`
- `./engine/xtask.sh ci` (`cargo xtask ci`) on the worktree: **all checks passed**, exit 0
  (typos, docs lint, docs render check, the guards, `cargo fmt --check`, clippy, build, the
  workspace tests, `cargo-machete`, `cargo deny`, conformance, the DST clippy and tests).
  240 test targets reported `ok`, none failed.
- Two small edits were made after that CI run had started and are not in it: the R3 leg's
  shim files got a per-process name and are removed when the test ends, with the `cc` build
  put under the run limit (test file only); and one clause was added to the client
  paragraph of the architecture doc (`:307`). After those edits these were re-run on the
  final tree, all clean: `cargo fmt --all -- --check`; `cargo clippy -p wyrd-validate
  --all-targets --all-features -- -D warnings`; `typos`; `python3
  docs/publishing/tools/lint_docs.py`; `python3 docs/publishing/tools/render_site.py
  --check`; and the verify gate above, whose green leg compiles and runs the final test
  file.
- `patch.diff` was checked to apply cleanly on a clean export of `359fbbe` and to
  reproduce the worktree's files byte for byte. The bundle's `smoke_loopback.rs` is the same
  file as the one in the patch.
- `cargo test -p wyrd-validate`: every target passes; the library's unit tests, 20 passed.
  `smoke_loopback` takes about 10 s, set by the R3 leg's connect deadline.

## Self-review against the repo's review rubric

- Clock sources: the R3 leg and the `smoke.rs` unit test read the test's own monotonic
  clock (`Instant`) and say so. No production code reads a clock in this round's changes.
- Bounded waits: the shim build is under the test's run limit; the relay's early-answer
  drain reads under a 30 s limit per read; the binary is killed past the run limit.
- Absent things are never a silent pass: a missing `cc` fails the leg by name; a relay edit
  that found nothing to edit fails on the leg's check of what the client got; `position`
  panics when no request was picked.
- Test fidelity: see (b) above, including the one stand-in.
- Docs: module docs of `response.rs`, `answer.rs`, `body.rs`, `s3.rs`, `observe.rs`,
  `smoke.rs`, the test file's header, and the architecture doc are updated.
- `#![forbid(unsafe_code)]` holds everywhere; the shim is C source text built by `cc`, not
  Rust.
- No attribution lines anywhere.
