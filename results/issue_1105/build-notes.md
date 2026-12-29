# Build notes: issue 1105, a refused reply is not "no response"

Base: `getwyrd/wyrd` main at `40298bb`. "Base" line numbers are that commit's; "new" ones are
the patched tree's.

## What was wrong

The connector turned every failure of `send_request` into an I/O error (base
`crates/validate/src/s3/wire.rs:131-137`), and the client turned every dispatch failure with no
response into `NoResponse` (base `crates/validate/src/s3.rs:490`). So an endpoint that answered
`NOT HTTP` was reported as one that did not answer. Four texts then repeated it: `no answer: {e}`
around a listing's error (base `s3/answer.rs:367`), and `smoke`'s "got no answer" for the probe
bucket, a HEAD and a GET (base `smoke.rs:606`, `:1306`, `:1348`). `matrix.rs:1415` (follow-up HEAD)
and `smoke.rs:1590` (the printed reason) did the same.

## What changed

| Where (new) | What |
|---|---|
| `s3/error.rs:52`, `:73` | `S3Error::UnusableReply(ReplyFault)`; `ReplyFault` is `Unparsable`, `BeforeRequest` or `RequestCut`. `NoResponse` docs state the distinction |
| `s3/error.rs:198` | `S3Error::got()`: "an unusable reply" or "no answer", for the texts that wrap the error |
| `s3/wire.rs:145`, `:227` | `converse` (split out of `exchange`) and `reply_fault`, which decides what the endpoint had said |
| `s3/wire.rs:253`, `:285`, `:325`, `:345` | `parsed` runs hyper's own parser over bytes in memory; `drive` hands the connection back; `received` reads what is left on it |
| `s3.rs:493` | the last arm of `classify` looks for the `ReplyFault` before it says `NoResponse` |
| `s3/answer.rs:357`, `:372` | `NoResult::NoAnswer` docs and text; hook docs |
| `matrix.rs:550`, `:820`, `:1520` | an `UnusableReply` beside `NoAnswer` in `Answer`, `RowResult` and `Unproved`; judged the same, worded apart |
| `smoke.rs:607`, `:1209`, `:1227`, `:1311`, `:1357`, `:1601`; `smoke/observe.rs:126` | the texts. The verdict stays INCONCLUSIVE |
| `Cargo.toml` | tokio's `io-util` feature on `validate`, already on through other crates. `Cargo.lock` is unchanged |
| `docs/design/architecture/05-building-block-view.md` | the three statements the change made incomplete |

The GET text (`smoke.rs:1348`) and the probe-bucket text (`smoke.rs:606`) are not named in the
brief. They made the same false claim, so they are fixed too.

## Iteration 1's findings

1. **A PUT answered with garbage by an endpoint that hangs up was still "no response".** hyper
   reads, then writes (`hyper` 1.13.1 `src/proto/h1/dispatch.rs:185-194`), and ends the connection
   on the first failed write without another read. The reply sits unread in the socket. The
   connection is now taken back from hyper, what is left on it is read without waiting, and
   hyper's own parser says what it is.
   Test: `a_refused_reply_from_an_endpoint_that_hung_up_on_a_put_is_still_an_answer`. On base it
   fails with `hyper::Error(BodyWrite, ConnectionReset)`, which is the fault that was reported.
2. **A valid HTTP reply was called "not HTTP".** Only bytes hyper's parser refuses are
   `Unparsable`. A whole head that came before the request is `BeforeRequest`; one that came
   before the request was all sent, on a connection that then failed, is `RequestCut`. Both give
   the status and neither says the reply could not be read.
   Tests: `an_http_head_from_an_endpoint_that_hung_up_on_a_put_is_reported_by_its_status`, and in
   `wire.rs` `what_an_endpoint_said_before_the_request_is_told_from_silence`.
3. **Diff coverage was 43.5%, floor 80%.** Now 90.1% (100 of 111 instrumented changed lines) from
   `s3_client_refused_reply` alone. That is my own count from `cargo llvm-cov`'s lcov, not the
   gate's output. Of the 11 lines left, the follow-up HEAD arm (`matrix.rs:1434-1437`) runs in
   `smoke_loopback.rs`, `BeforeRequest` (`error.rs:257-258`, `wire.rs:236-237`) runs in the
   `wire.rs` unit tests, and `wire.rs:464-465` is base behaviour, moved.

## Alternatives ruled out

Line counts are estimates from sketching each one, not from building it.

- **A socket wrapper that hides a failed write so hyper reads on.** About 60 lines (`AsyncRead` and
  `AsyncWrite`, vectored writes, the stored error). It removes the cause, but it acts on every
  request, and it can turn a `200` read after a failed write into a PUT receipt. That is a false
  success in a validator. The chosen way runs only where the result was already an error.
- **Hold reads back until the request is written.** A `200` sent before the request would then be
  taken as its answer.
- **Call `httparse` directly.** About 15 lines, plus a new direct dependency to audit (ADR-0003),
  and it does not apply hyper's rules for `Content-Length`, `Transfer-Encoding` or status.
- **A hand-written in-memory stream for the parser.** About 40 lines with waker handling, against
  about 6 with `tokio::io::duplex` and the `io-util` feature.
- **Report a whole non-2xx head after a failed write as a real answer.** It would change `smoke`'s
  verdict, which the brief puts out of scope.
- **A flag on `matrix::Answer::NoAnswer`.** It breaks every existing test that builds
  `NoAnswer { why }`; the new variants are about 30 lines.

## Refuting the test

- **(a) Genuine red? Yes.** On a clean export of `40298bb` with only the two test files added,
  `s3_client_refused_reply` compiles and gives 4 failed, 4 passed. The four failures are the fault
  tests, all by assertion; the four passes are (b), (c) and the hang-up with no whole head. The
  new `smoke_loopback.rs` leg fails too. A panic stops a test at its first case, so I also tallied
  every case on base with a scratch-only edit: all 20 client cases (15 for (a), 3 garbage PUTs hung
  up on, 2 whole heads) are `NoResponse`, and all 5 binary cases say "no answer" or "no response".
- **(b) Production path? Yes.** The tests call `S3Client`, built through `resolve_config`, and the
  real binary (`CARGO_BIN_EXE_wyrd-validate`), over loopback TCP. Only the endpoint is scripted.
- **(c) Fixture includes the fault? Yes.** The endpoint writes the refused bytes. In the hang-up
  tests it reads one byte, replies and closes with the request unread, so the kernel resets the
  connection; base's error names that reset. `smoke_loopback.rs` puts the garbage in front of a
  real gateway.

## Checks run

- `engine/xtask.sh ci` on the final tree: "all checks passed", exit 0. A first run failed at clippy
  (`type_complexity` in the new test); that is fixed.
- `patch.diff` applies to a clean export of the base and gives the worktree's `crates/` and `docs/`.
- `cargo mutants --in-diff`: 60 mutants, 27 caught, 30 unviable, 3 missed. The misses were the
  wording of `got()` and the connector's handling of a caller's own failing body. I added
  assertions for both and re-ran those three with the neighbouring guards: 9 of 9 caught. The full
  set was not run again after that.
- The new test, and the `wire.rs` unit tests, 40 runs each under CPU load (64 spinning processes):
  no failure. The later assertions on wording and the failing-body test were added after these runs.

cargo-mutants could not copy the worktree here, because the sandbox denies one of its `.claude`
settings files. I ran it on an export of the tracked files instead, with the same `crates/`.

## For the human at sign-off

- **The hang-up tests wait 200 ms for a reset** (`RESET_ARRIVES`). If a host were slower than that,
  the garbage cases would still pass and the whole-head test would fail, not pass wrongly.
- **Reading a reply after a reset relies on the kernel keeping received bytes**, as Linux does. On
  one that drops them the outcome is `NoResponse`, as before.
- **Only interim (1xx) heads and then a close** is still `NoResponse`: no final head arrived.
- **New variants on public enums** (`S3Error`, `Answer`, `RowResult`, `Unproved`), which are not
  `#[non_exhaustive]`. Everything in the workspace that matches on them is updated.
- The finding the carry-forward deferred to you is untouched.

No undeclared external dependency was needed.
