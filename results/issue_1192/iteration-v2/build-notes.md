# Build notes — #1192 (iteration 2): an aws-chunked body ends where its transport ends

Base: the worktree at `f3bca219` (`pdca-integration/main-rc66e359f574e` = `origin/main`
`20d79374` + #668 `f69e011`). Line cites below are on `f3bca219` with the patch applied unless
marked `base`. `crates/gateway-s3/src/streaming.rs` is byte-identical on `20d7937` and
`f3bca21`. `error.rs` differs only above the hunk (#668's `xml_escape` doc), so its lines sit
8 lower on `f3bca21` than on `20d7937`.

`patch.diff` applies cleanly on **both** `20d7937` (`origin/main`) and `f3bca21`. I checked
this with `git apply --cached --check` against a scratch index read from each tree.

## What changed from iteration 1, finding by finding

The carry-forward had four build-level findings and one gate failure.

1. **C4 diff coverage: "patch.diff does not apply on origin/main".** Only the docs hunk failed.
   It rewrote the whole one-line paragraph at `05-building-block-view.md:137`, and #668
   rewrote that paragraph (and `:139`, `:141`) between `20d7937` and `f3bca21`. Any hunk in
   `05` between `:134` and `:144` has a changed line in its 3-line context, so no edit there
   applies on both bases. The docs change now lives in
   `docs/design/architecture/06-runtime-view.md:24`, a new paragraph at the end of §6.1 (write
   path). That file is identical on both bases in that region, since #668 only touched §6.7
   at `:98`. §6.1 is the right home: the paragraph is about what may reach the commit point.
   It also keeps clear of the sibling #1193, which will most likely edit `05:137` ("the other
   four still answer 'not implemented'").

2. **T4: the unbounded wait after the terminator, with no in-code deferral.** I added
   `deferred: #1191` markers at the wait itself (`streaming.rs:528-533`, in `next_chunk`), on
   `expect_transport_end`'s doc (`:675-679`), and in the module doc's *Where the body ends*
   section (`:46-50`). That section now says outright that the wait has no deadline and that
   the deadline belongs to the front door. The docs paragraph (`06-runtime-view.md:24`) says
   the same. The behaviour is unchanged, as the brief requires: its Scope rules the deadline
   out and assigns it to #1191.

3. **`Decoding::poll_next` reported a closed channel as a clean end however the task ended.**
   The reviewer's probe P2 was a source that panics after a full framing: the consumer got
   all its bytes and then `None`, and `DeclaredLengthSource` (`crates/server/src/lib.rs:1003-1009`)
   committed. Now `Decoding` holds `task: Option<JoinHandle<()>>` (`streaming.rs:295-299`).
   When `rx` yields `None`, `poll_next` (`:304-315`) polls the handle. `Ok(())` means a clean
   end: the task returned, so it either saw the end or already sent the error that ended the
   body. `Err(JoinError)` (a panic, or the runtime cancelling the task) becomes
   `Some(Err(JoinError))`. That error falls through `classify` to `500 InternalError`, which
   is right for a gateway fault, and it is never a clean end. The handle is set to `None` once
   joined, so a later poll returns `None` and never polls a finished `JoinHandle`. `Drop`
   (`:317-323`) aborts only a handle not yet joined. There is a timing gap: the task drops
   `tx` as its future finishes, a moment before the handle resolves. In that gap `poll_next`
   returns `Pending` with the handle's waker registered, so it cannot spin.

4. **`IncompleteBody(err.to_string())` dropped the transport error's cause chain.** I replaced
   the `StreamingError::IncompleteBody(String)` variant with a separate public error,
   `streaming::IncompleteBody(BoxError)` (`streaming.rs:145-168`). Its `Display` is a fixed
   description, and its `source()` returns the transport's own error, so `CauseChain`
   (`error.rs:73-89`) prints the whole chain again. `fill_bounded` wraps the source error as
   is (`streaming.rs:418`). `classify` answers it `400 IncompleteBody` from its own
   `downcast_ref` check (`error.rs:259-269`), after the `StreamingError` match and before the
   `GatewayError` match.
   - *Why a separate type, not a variant.* `StreamingError` derives `PartialEq, Eq`
     (`streaming.rs:104`), and a `BoxError` has no equality. The two alternatives:
     (a) **Drop the derive.** That breaks the `assert_eq!` comparisons in
     `crates/gateway-s3/src/streaming/tests.rs:182-187`, `:421-425` and `:451-454` (3 sites,
     about 9 lines). The brief requires that file's tests to "pass unchanged", so this is out.
     (b) **A wrapper with a hand-written `PartialEq`**, comparing by display text or by
     pointer. That is a made-up equality (two different resets with the same text would be
     "equal"), about 15 lines that exist only to satisfy a derive.
     The separate struct takes about 20 lines with no fake equality. It is also the more
     honest model: a transport that failed is not a *malformed* upload, which is what
     `StreamingError` documents itself as (`:103`).
   - Wrapping every source error is safe. No caller downcasts a transport error that comes
     out of `decode`: I grepped `crates/gateway-s3/src` and `crates/server/src` for
     `LengthLimitError`, `DefaultBodyLimit`, and `downcast_ref::<axum|hyper|std::io>`, with
     no hits. The two callers pass an axum body stream (`dispatch.rs:291-305`) or a
     fully-buffered `stream::iter` (`multipart.rs:301-302`, #668 only), and the iter never
     errors.

5. **T4 prior art could not be checked in the reviewer's single-commit checkout.** That is a
   limit of the reviewer's environment, so nothing in the patch can fix it. Evidence from the
   real history, so the human can confirm it:
   - `git log --oneline 20d7937 -- crates/gateway-s3/src/streaming.rs crates/gateway-s3/src/streaming/`
     shows `fbc8e08` (module split), `1a7eff0` (#671), `a6c03d6`/`e25e8eb`/`4e03e0a`
     (#505), and `47bd35c` (#448). None changes the no-trailer terminator or the reader's
     ownership.
   - `gh pr list --repo getwyrd/wyrd --state all --search …` for `aws-chunked`,
     `IncompleteBody`, `terminating chunk` and `streaming.rs` finds #448, #595, #899, #1149
     (merged) and #1187 (open, #668). None is closed unmerged, and none touches either fault.
   This matches the brief's Prior-art paragraph.

Iteration 1's other choices carry over unchanged. The no-trailer terminator now calls the
shared `expect_transport_end` (`streaming.rs:528-533`), the same rule the `-TRAILER` path has
had since #505 (base `:563-573`, now `:669-671` → `:680-691`). `decode` returns `Decoding`,
which owns and aborts its reader (`:256`, `:273-276`). The unused `tokio-stream` dependency
is dropped from `crates/gateway-s3/Cargo.toml` and one line from `Cargo.lock`
(`ReceiverStream` was its only use; `grep tokio_stream crates/gateway-s3` is empty after).

## The test — `crates/server/tests/s3_aws_chunked_body_end.rs` (new)

It has the five legs the brief specifies, plus one for finding 3 and a cause check for
finding 4:

- **A** `:336` — 5 bytes after the terminator, counted in `Content-Length` → `400
  InvalidRequest`. Fresh key → GET `404 NoSuchKey`; a key that already held an object → GET
  returns its prior bytes.
- **B** `:368` — `Content-Length` is framing + 10. The framing is sent whole, then a 1 s hold:
  no answer on the PUT's socket, and a GET on a second connection answers `404 NoSuchKey`
  (or the prior bytes). Then `shutdown()` of the write half → `400 IncompleteBody`, and the key
  is not written. Runs for both a fresh key and a key that already held an object.
- **C** `:424` — the guard: `Content-Length` equals the framing → `200` within 5 s, and GET
  round-trips the bytes.
- **D** `:481` — decoder level. The source yields half a chunk header, then stays pending
  forever and carries a drop flag. Poll, drop the decoded stream, then the source must be
  dropped within 1 s.
- **E** `:525` — decoder level. A complete signed framing, then pending: for 500 ms the
  stream yields neither its end nor an error. Release with end → `None`. Release with an
  error → `Some(Err)`. **New this iteration:** the released error is a `BodyReadFailed`
  whose display is hyper's short text and whose `source()` is
  `io::Error("connection reset by peer")`. The decoded error's cause chain must contain
  `"connection reset by peer"`.
- **F** `:630` (**new**) — decoder level. The source yields one complete framing, then panics
  on its next poll. All 300 bytes must arrive, and then `Some(Err)`, never `None`.

The file uses only API present on the base (`decode`, `StreamingContext`, `sign`,
`sign_with_payload_hash`, `signing_key_for`, `crypto::{hex, hmac_sha256, sha256}`). It never
names `streaming::IncompleteBody`, because the base doesn't have it, so the RED leg fails by
assertion and not by a build error.

### Runs (`cargo test -p wyrd-server --test s3_aws_chunked_body_end`, each under `timeout 900`)

- **GREEN, fix applied:** 6 passed, 0 failed (2.26 s).
- **RED, production diff reverted** (`git apply -R` of the `Cargo.lock`, `crates/gateway-s3`
  and `docs` hunks; the test file kept): **1 passed, 5 failed**, all by assertion:
  - A `:353`: `left: (200, None)  right: (400, Some("InvalidRequest"))`.
  - B `:389`: "the PUT must not be answered while its declared bytes have not arrived (read
    Ok(Ok(1)))": the `200` came inside the 1 s hold.
  - D `:507`: "the reader still holds the source 1 s after its decoded stream was dropped".
  - E `:547`: "must neither end nor fail while its transport is still open after the
    terminator: Ok(None)".
  - F `:651`: "must fail the stream, never end it cleanly: None".
  - C passed, as the brief predicts for the guard.
- **Partial revert, to bind this iteration's two new fixes:** I reverted only the join (in
  `poll_next`, `Poll::Ready(None)` on a closed channel) and only the cause (wrapping
  `io::Error::other(err.to_string())` in place of `err`). Result: **4 passed, 2 failed.** F
  failed (`None` after the panic), and E failed at the cause check (chain
  `["the aws-chunked request body did not arrive whole", "error reading a body from connection"]`,
  root cause missing). A, B, C and D stayed green. So each new check binds its own fix.

- **The same red and green on `origin/main` `20d7937`.** This is where C4 diff coverage
  measures, and iteration 1 never reached it. I exported `git archive 20d7937` to scratch,
  applied this exact `patch.diff` (`cmp`-identical), and built with its own target dir.
  GREEN: 6 passed, and on the same tree `s3_streaming_trailer` 11/11 and
  `s3_put_object_ceiling` 11/11. RED, production hunks reverted with `git apply -R`: 1
  passed, 5 failed, at the same assertion lines as on `f3bca21` (`:353` `(200, None)`, `:389`,
  `:507`, `:547`, `:651`).

### Suites the brief requires to pass unchanged (fix applied, `f3bca21`)

- `s3_streaming_trailer`: 11 passed. `s3_http_wire`: 19 passed (`streaming_interop`: 2 of 2).
  `s3_put_object_ceiling`: 11 passed. `cargo test -p wyrd-gateway-s3`: 99 unit tests passed
  (this includes `streaming/tests.rs`).
- #668's suites on this base, since its multipart body check calls `decode`:
  `s3_multipart_sessions` 12, `multipart_gateway_seam` 7, `s3_multipart_routing` 11, all
  passed.

### Gate and commit hooks

- `cargo fmt --all` applied. `typos` is clean on all four touched text files (the brief's one
  external dependency is present).
- `./engine/xtask.sh ci` (the configured C4-ci runner: fmt, clippy `-D warnings`, build,
  test, DST, statics, deny, conformance), run under `timeout 1800` on the worktree with the
  final patch: **`xtask ci: all checks passed`, exit 0.**
- DST: `crates/dst` does not depend on `wyrd-gateway-s3`, so the madsim build never compiles
  `decode`. Its `JoinHandle` poll and abort run on real tokio only.

## Refute-your-own-test (forced)

- **(a) Genuine red?** Yes. With the production diff reverted, 5 of 6 fail by assertion (A,
  B, D, E, F), and C, the guard, passes as designed. Each new check (F, and E's cause
  assertion) also goes red when only its own fix is reverted.
- **(b) Production path?** Yes. A–C drive the real `S3Gateway::serve` router, SigV4 verifier,
  `streaming::decode`, `DeclaredLengthSource` and `Gateway::put_object_streaming` over real
  TCP, with the redb and fs stores. D–F call the public production `streaming::decode`
  directly. Nothing is mocked except the byte source the test controls, and controlling that
  source is the point of those legs.
- **(c) Fixture includes the fault?** Yes. A puts real extra bytes on the wire inside
  `Content-Length`. B sends a real short body, holds the socket open, then really half-closes
  it. D's source really stays pending forever. E's source really stays pending, then really
  ends or errors with a nested cause. F's source really panics inside the reader task.

## Judgement calls the human should see

- **Mid-body transport errors change answer.** Every source error is now wrapped as
  `IncompleteBody`, not just one after the terminator. A connection that resets mid-chunk
  used to fall through `classify` to `500 InternalError`. It now answers `400 IncompleteBody`,
  the same answer #668's multipart body check already gives a body read that fails
  (`multipart.rs:282-288`). It is a client fault, so a 4xx is right, and it logs at `warn`
  rather than `error`.
- **A reader panic now answers `500`.** Before, the same panic produced a clean end and the
  object committed (the reviewer's P2). No client input is known to make hyper's body panic,
  so this is defence in depth.
- **Rubric, "a new destructive or concurrent path lands with seeded Tier-0 DST coverage".** I
  read this as not triggered. No new task, path or destructive operation is added: the
  existing reader task's lifetime is narrowed to its consumer's, and the stream's end is
  joined to the task's. The behaviour is pinned by D, E and F at the decoder and A–C on the
  wire. If the reviewer reads it otherwise, note that `crates/dst` does not build
  `gateway-s3` at all today.
- **Departure from the sign-off text (restate at sign-off, as the brief asks):** the "progress
  signal" from #669's sign-off is not built. The brief's Scope excludes it, and the human
  accepted that exclusion in `results/issue_669/split-proposal.md` (child-1) on 2026-12-11.
