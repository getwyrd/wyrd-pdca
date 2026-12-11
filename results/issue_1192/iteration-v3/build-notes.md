# Build notes — #1192 (iteration 3): an aws-chunked body ends where its transport ends

Base: the worktree at `f3bca219` (`pdca-integration/main-rc66e359f574e`, which is `origin/main`
`20d79374` plus #668 `f69e011`). `git ls-remote origin refs/heads/main` still answers `20d7937`
on 2026-12-11. Line cites below are on `f3bca219` with the patch applied unless marked `base`.
`crates/gateway-s3/src/streaming.rs` is byte-identical on `20d7937` and `f3bca21`.

`patch.diff` applies cleanly on **both** `20d7937` and `f3bca21`. I checked this with
`git apply --cached --check` against a scratch index read from each tree.

## What changed from iteration 2, and why

Iteration 2's only blocking finding (T4 batch review, repeated in T5) was: the new reader
abort/join lifecycle (`Decoding`, its `JoinHandle` poll and its `Drop` abort) is a concurrent
path, and it had only ordinary Tokio tests, with no seeded coverage of consumer drop while the
reader is pending or backpressured, or of reader failure against completion.

I did not add a test around that lifecycle. **I removed the lifecycle.** `decode` no longer
spawns a task at all (`crates/gateway-s3/src/streaming.rs:249-266`). It returns a
`futures_util::stream::unfold` over the same `Decoder`, so each poll of the decoded stream
runs `next_chunk` on the consumer's own task. This removes the cause the finding is about:

- **No reader can outlive its consumer.** The decoded stream owns the `Decoder`, and the
  `Decoder` owns the source. Dropping the stream drops the source right then, wherever the
  decode was waiting. There is no task to abort, no handle to join, and no channel whose
  closing has to be told apart from a clean end. The rubric's *Await discipline* rule
  ("spawned helper tasks are aborted on drop") holds because there is no spawned helper.
- **No task failure can turn into a clean end.** Iteration 2 needed the `JoinHandle` poll so
  that a reader panic would not read as a closed channel and so as a clean end. With no task,
  a panic in the source unwinds through the consumer's own `poll_next`. The consumer never
  sees `None`. Through PutObject that is the handler's connection task, so the connection
  drops and nothing is committed, as on the signed and `UNSIGNED-PAYLOAD` arms that read the
  raw body directly (`crates/gateway-s3/src/dispatch.rs:319-341`).
- **There is no concurrent path left for seeded DST to schedule.** The rubric asks for
  seeded Tier-0 coverage of a *new* concurrent path. This patch takes away the one concurrent
  path the base had (base `streaming.rs:203-204`, the `mpsc` channel and `tokio::spawn`). What
  is left to vary is the order of transport events against consumer polls. The new seeded
  leg G covers exactly that (below).

The decoder's laziness is kept: `Decoder::new` (`:253`) does not touch the source, and the
first read happens on the first poll. A write path that refuses on its headers (#671) still
reads no body byte. Iteration 2's other changes carry over unchanged: the end rule
(`expect_transport_end` after the plain terminator, `:471-476`, shared with `-TRAILER` at
`:612-614`; the function is at `:623`), `streaming::IncompleteBody` with the transport error as its `source()`
(`:145-168`, wrapped at `:361`, answered at `crates/gateway-s3/src/error.rs:259-269`), the
`deferred: #1191` markers (`:52`, `:474`, `:622`), and the docs paragraph
(`docs/design/architecture/06-runtime-view.md:24`, edited this round to say no task is spawned
and to drop the "500 for a dying task" sentence).

Other edits this round:
- The module doc's *Stream, don't buffer* section (`streaming.rs:24-37`) no longer describes
  an `mpsc` channel and reader task. It says the decode is pulled by its consumer and spawns
  no task, with one sentence on what #1192 changed.
- `crates/gateway-s3/Cargo.toml:39`: the comment on `tokio` said it hosts "the bounded-channel
  decode/read tasks". After this patch the crate's only non-test runtime use is the listener
  (`crates/gateway-s3/src/lib.rs:302`), so the comment says that. `tokio-stream` stays dropped,
  as in iteration 2 (`ReceiverStream` was its only use).

### The rejected alternative, with its cost

Keeping iteration 2's task and adding seeded madsim coverage for it:
- `crates/dst/Cargo.toml:19-65` has no `wyrd-gateway-s3` dependency, so no DST test reaches
  this decoder today.
- The decoder's `tokio::spawn` is real tokio (`crates/gateway-s3/Cargo.toml:40`). The DST
  crate swaps in `madsim-tokio` only for itself, as a `cfg(madsim)` dev-dependency
  (`crates/dst/Cargo.toml:57`, `:69-74`). For madsim's
  seed to schedule the reader, `gateway-s3` itself would need a `cfg(madsim)` alias of `tokio`
  to `madsim-tokio`. That alias then meets `S3Gateway::serve`, which hands a real
  `tokio::net::TcpListener` to `axum::serve` (`crates/gateway-s3/src/lib.rs:302-303`), and
  axum is built on real tokio. I did not build this, so I can't give a line count. Its
  minimum is a new dst dependency, a cfg-gated tokio alias in the gateway's manifest, and
  whatever the listener needs to compile under the alias. All of that is outside the brief's
  decoder-only Scope, and it would test a lifecycle that need not exist.
- Against that, removing the task makes `decode` 18 lines (`:249-266`) where iteration 2
  needed about 70 (spawn, the `Decoding` struct, its `Stream` impl and its `Drop`). By the
  per-file count of each patch, `streaming.rs` goes from +118/−11 to +94/−40.

### What the removal costs (for the human)

- **No read-ahead.** The base's reader could decode up to 4 chunks ahead of the store write
  (the channel bound, base `:203`), overlapping chunk verification with the store write of
  the previous chunk. Now a chunk is read and verified only when the write path asks for the
  next one. Peak memory per request goes down: the base could hold 4 decoded chunks plus the
  parse buffer, up to about 4 × 16 MiB + `MAX_BUF_SIZE`, and now it holds one chunk plus the
  buffer. A single large aws-chunked PUT may be slower if verifying a chunk costs about as
  much as storing one. I did not measure it. No gate or benchmark in this cycle covers PUT
  throughput.
- **A source panic no longer becomes a `500`.** In iteration 2 a reader panic became a
  `JoinError` and the client got `500 InternalError`. Now the panic unwinds the handler and
  the client sees the connection close with no answer. Either way nothing commits. No client
  input is known to make hyper's body panic, so this is defence in depth either way.

## The test — `crates/server/tests/s3_aws_chunked_body_end.rs` (new)

The brief's five legs plus two, all through the base's public API (`decode`,
`DecodedStream`, `StreamingError`, `StreamingContext`, the SigV4 signing helpers and
`crypto`). It never names `streaming::IncompleteBody`, which the base lacks, so the RED leg
fails by assertion and not by a build error.

- **A** `:340` — 5 bytes after the terminator, counted in `Content-Length` → `400
  InvalidRequest`. A fresh key → GET `404 NoSuchKey`. A key that already held an object →
  GET returns the prior bytes.
- **B** `:372` — `Content-Length` is the framing + 10. The whole framing is sent, then a 1 s
  hold: no answer on the PUT's socket, and a GET on a second connection answers `404
  NoSuchKey` (or the prior bytes). Then `shutdown()` of the write half → `400 IncompleteBody`,
  and the key is not written. Run for a fresh key and for a key that held an object.
- **C** `:428` — the guard: `Content-Length` equals the framing → `200` within 5 s, and GET
  round-trips the bytes.
- **D** `:501` — decoder level, the source carries a drop flag and stays pending. Two shapes
  (**the second is new this round**): half a chunk header, then pending; or twelve whole
  chunks with no terminator, of which the consumer takes one. Then the decoded stream is
  dropped, and the source must be dropped within 1 s. The second shape is the
  "backpressured" case the reviewers named: on the base the reader is blocked on a full
  channel there. It is a guard, since the base's blocked `send` fails on a dropped receiver.
- **E** `:561` — decoder level. A complete framing, then pending: for 500 ms the stream
  yields neither its end nor an error. Released with its end → `None`. Released with an
  error → `Some(Err)` whose cause chain still contains the nested `io::Error` text.
- **F** `:667` (**reworked this round**) — a source that yields one complete framing and then
  panics on its next poll. The consumer runs on a spawned task, so the test sees the panic
  instead of dying from it. It accepts an error item or a panic unwound through the
  consumer, and fails on a clean end. On the base it gets a clean end.
- **G** `:789` (**new**) — the seeded campaign the reviewers asked for, at the decoder. For
  seeds `0..256`, each seed picks an object (0–599 bytes), a chunk size (1–256), a split of
  the framing into transport frames (1–97 bytes), a seeded order of frame deliveries against
  consumer polls, and a resolution: **End** (81 seeds), **Extra** 1–8 bytes after the
  framing (64), **Fault**, a transport error after a seeded prefix (62, 31 of them after the
  whole framing), or **Drop**, where the consumer drops the stream while the transport is
  open (49, 16 after the whole framing). It asserts:
  - while the open transport has carried only part or all of a valid framing, the stream
    stays pending, and what it yielded is a prefix of the object;
  - End → a clean end with every byte. Extra → a `StreamingError::Framing`. Fault → an error
    whose cause chain holds the fault's own text;
  - in every case, dropping the decoded stream releases the source.
  It polls with `Waker::noop()` and retries a pending poll after up to 8 `yield_now`s, so a
  task-based decoder like the base's gets the same chance to progress. A failure message
  names its seed and the case's shape. With the fix the campaign reads no clock, and its
  outcome depends on nothing but the seed. It runs in about 0.12 s.

### Runs (`cargo test -p wyrd-server --test s3_aws_chunked_body_end`, each under `timeout 900`)

- **GREEN, fix applied:** 7 passed, 0 failed (2.24 s).
- **RED, production diff reverted** (`git apply -R` of the `Cargo.lock`, `crates/gateway-s3`
  and `docs` hunks, test file kept): **1 passed, 6 failed**, all by assertion:
  - A `:357`: `left: (200, None)  right: (400, Some("InvalidRequest"))`.
  - B `:393`: "the PUT must not be answered while its declared bytes have not arrived (read
    Ok(Ok(1)))". The `200` came inside the 1 s hold.
  - D `:541`: "the reader still holds the source 1 s after its decoded stream was dropped
    (ahead: false)".
  - E `:583`: "must neither end nor fail while its transport is still open after the
    terminator: Ok(None)".
  - F `:697`: `left: "a clean end"  right: "an error"`.
  - G `:844`: "seed 0: End after 17 of 17 frames, object 535 bytes in 245-byte chunks: the
    decoded stream must stay pending while its open transport has carried only framing:
    Ended".
  - C passed, as the brief predicts for the guard.
- **G per seed on the base.** In a scratch copy, each seed ran in its own task and its result
  was recorded (restored afterwards). **214 of 256 seeds fail on the base**: all 81 End, all
  64 Extra, all 31 post-framing Fault, and 38 of 49 Drop. 26 of those Drop seeds fail
  only on the release assertion (the reader holding the source, the second fault); the other
  12 fail on the end rule first. The 31 mid-framing Fault seeds pass on the base, correctly:
  the base already failed a stream on a mid-body transport error. The 11 Drop seeds that
  pass on the base are ones where the stream was never polled (the base spawned its reader
  lazily, so nothing held the source) or where the base's reader had already finished.
- **Each half of the fix is bound by its own tests** (scratch edits to `streaming.rs`,
  restored after):
  - End rule kept, the base's detached spawned reader put back: **4 passed, 3 failed.** D
    (source held), F (a clean end after the panic), and G at seed 10 ("Drop after 2 of 28
    frames … dropping the decoded stream must release its source").
  - No task, end rule removed: **2 passed, 5 failed.** A, B, E, F and G fail. D passes.

### Suites the brief requires to pass unchanged (fix applied, `f3bca21`)

- `s3_streaming_trailer` 11 passed. `s3_http_wire` 19 passed (it includes `streaming_interop`).
  `s3_put_object_ceiling` 11 passed. `cargo test -p wyrd-gateway-s3`: 99 unit tests passed,
  which includes `streaming/tests.rs`.
- #668's suites on this base, since its multipart body check calls `decode`
  (`crates/gateway-s3/src/multipart.rs:301-302`): `s3_multipart_sessions` 12,
  `multipart_gateway_seam` 7, `s3_multipart_routing` 11, all passed.

### Why `cargo test` under `timeout`, not `run-verify.sh`

The configured per-fix runner, `engine/scripts/run-verify.sh`, adds a git worktree beside the
repo (`../wyrd-verify-l0`) off the primary checkout. That is outside the two roots I may write
to (the cycle worktree and the bundle), so I ran the single test target with `cargo test`
under a hard `timeout 900`. Check's C4-verify runs `run-verify.sh` itself. The whole-gate run
below uses the configured runner.

### Gate and commit hooks

- `cargo fmt --all` applied. `typos` 1.48.0 is clean on all five touched text files (the
  brief's one external dependency is present).
- `./engine/xtask.sh ci` (the configured C4-ci runner: fmt, clippy `-D warnings`, build,
  workspace tests, DST under `--cfg madsim`, the statics gate, `cargo deny`, conformance) on
  the worktree with the final patch, under `timeout 2400`: **`xtask ci: all checks passed`,
  exit 0.** All 7 tests of the new file ran and passed inside it.
- The DST build still does not compile `wyrd-gateway-s3` (`crates/dst/Cargo.toml:19-74`), so
  the madsim run does not cover this decoder. G above is the seeded coverage for it.

## Refute-your-own-test (forced)

- **(a) Genuine red?** Yes. With the production diff reverted, 6 of 7 fail by assertion (A,
  B, D, E, F, G), and C, the guard, passes as designed. Each half of the fix also goes red
  on its own when only that half is reverted (above). G alone fails 214 of 256 seeds on the
  base.
- **(b) Production path?** Yes. A–C drive the real `S3Gateway::serve` router, SigV4 verifier,
  `streaming::decode`, `DeclaredLengthSource` and `Gateway::put_object_streaming` over real
  TCP, with the redb and fs stores. D–G call the production `streaming::decode` directly.
  The only test-made part is the byte source, and controlling it is the point of those legs.
- **(c) Fixture includes the fault?** Yes. A puts real extra bytes on the wire inside
  `Content-Length`. B sends a real short body, holds the socket open, then really half-closes
  it. D's source really stays pending, once mid-header and once with chunks queued ahead of
  the consumer. E's source really stays pending, then really ends or errors with a nested
  cause. F's source really panics. G's seeds include all four resolutions at every frame
  position, the post-terminator wait among them.

## Judgement calls the human should see

- **Decoder without a task.** This is the main change from iteration 2. It changes how the
  reader is owned, which the brief puts in scope ("who owns the reader it starts"), and
  removes the base's read-ahead. See *What the removal costs* above.
- **Mid-body transport errors change answer** (unchanged from iteration 2, still in
  `deferred-findings.json`). Every source error is wrapped as `IncompleteBody`, so a
  connection reset mid-chunk now answers `400 IncompleteBody` where the base fell through to
  `500 InternalError`. That includes the `-TRAILER` framings. It matches #668's multipart
  body check (`multipart.rs:282-288`).
- **Rubric, "a new destructive or concurrent path lands with seeded Tier-0 DST coverage".**
  This patch adds no concurrent path. It removes the base's spawned reader. G is seeded
  coverage at the decoder over the orders that remain (transport events against consumer
  polls). It is not a madsim test, because there is no task for madsim's scheduler to vary.
  If the reviewer still wants a madsim leg, that is the harness work costed above, and it
  should be its own issue.
- **T4 prior art** (also repeated from iteration 2, not build work). The reviewer's checkout
  has a single synthetic commit and cannot see history. From the real history:
  `git log --oneline 20d7937 -- crates/gateway-s3/src/streaming.rs crates/gateway-s3/src/streaming/`
  shows `fbc8e08` (module split), `1a7eff0` (#671), `a6c03d6`/`e25e8eb`/`4e03e0a` (#505) and
  `47bd35c` (#448). None changes the no-trailer terminator or who owns the reader. Iteration
  2's `gh pr list --state all` search found #448, #595, #899, #1149 (merged) and #1187 (open,
  #668), with none closed unmerged.
- **Departure from the sign-off text (restate at sign-off, as the brief asks):** the "progress
  signal" from #669's sign-off is not built. The brief's Scope excludes it, and the human
  accepted that exclusion in `results/issue_669/split-proposal.md` (child-1) on 2026-12-11.
