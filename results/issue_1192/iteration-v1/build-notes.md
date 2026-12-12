# Build notes — #1192 (508.4a): an aws-chunked body ends where its transport ends

**Base:** `pdca-integration/main-rc66e359f574e` @ `f3bca219dcfb3ea62eccba925e7c4ef96b1b9a8a`
("pdca-integrate: issue_668"; the bundle's `stack-base`/`stack-base-tip`). It already carries
#668, so `multipart.rs:302` (the multipart body check) is on this base and takes the fix.
All `path:line` below are on the **patched** worktree unless marked "base".

## What changed

1. **The reader is owned by its stream** — `crates/gateway-s3/src/streaming.rs:232` keeps the
   `JoinHandle` (base `:204` dropped it); the channel and the handle go into a new `Decoding`
   stream (`:261-278`) whose `Drop` aborts the task. `ReceiverStream` is gone, so the
   now-unused `tokio-stream` dependency is removed from `crates/gateway-s3/Cargo.toml`
   (`cargo machete` would otherwise flag it; `Cargo.lock` loses one line).
2. **The no-trailer terminator reads the transport to its end** — `streaming.rs:481-487`: after
   `check_decoded_length`, `expect_transport_end("bytes present after the terminating
   aws-chunked chunk")`. That helper (`:627-642`) is the `-TRAILER` path's trailing-bytes loop
   (base `:563-573`) moved verbatim into a method; the trailer path now calls it (`:623-624`)
   with its original message, so its behaviour is unchanged.
3. **A transport failure is a client fault** — `fill_bounded` (`:372`) wraps a source error
   as new `StreamingError::IncompleteBody(String)` (`:116-121`, Display `:137-139`), and
   `error.rs:257-264` maps it to `400 IncompleteBody` — the same answer `multipart.rs:281-287`
   already gives a body that "did not arrive whole". Before, the hyper error fell through to
   `error.rs`'s `_` arm: `500 InternalError`.
4. **Docs currency** — one sentence in `docs/design/architecture/05-building-block-view.md:137`
   (the paragraph on the PUT's declared length) stating both answers and the drop rule.

## Why this shape

- Fixing the decoder itself, not adding a second entry point: #669 iteration-v2 added
  `decode_to_end` for UploadPart and left PutObject on the old path; the brief's Invariant says
  the rule holds on **every** path, so there is one `decode` and one rule. The `Ending` enum from
  iteration-v2 is therefore not needed.
- The wait after the terminator costs nothing for a well-formed body: hyper's body stream
  ends exactly at `Content-Length`, so the next poll returns `None` immediately. Leg C proves
  it (answered well inside 5 s; the whole file runs in ~2.3 s).
- `IncompleteBody` holds a `String`, not the `BoxError`, so `StreamingError` keeps its
  `PartialEq, Eq` derive, which `streaming/tests.rs` relies on (`assert_eq!(…,
  Some(&StreamingError::ChunkSignature))`). Cost of the loss: `wyrd_traits::classify`
  (`crates/traits/src/lib.rs:786`) classed a hyper error as `Terminal` before and classes the
  wrapper as `Terminal` now, so the metrics class does not change; the transport's text is kept
  in the message for the log.
- `expect_transport_end` stops at the first byte past the framing rather than reading to EOF,
  exactly as the trailer loop did: a client that sends garbage then stalls is refused at once.

### Behaviour changes the reviewer may notice (deliberate)

- **A torn body mid-chunk** (transport closes inside a chunk) now answers `400 IncompleteBody`
  instead of `500 InternalError`, on PutObject and on both `-TRAILER` framings, because the
  source-error mapping lives in `fill_bounded`, which every phase uses. The brief puts "a
  client-fault answer for a transport that ends short of its `Content-Length`, limited to
  errors the decoder reports" in scope; a short transport mid-chunk is the same fault, and
  giving it a different answer from one short after the terminator would be inconsistent. The
  `-TRAILER` framings' parsing, trailer checks and trailing-bytes refusal are untouched.
- **The multipart body check** (`multipart.rs:302`) feeds the decoder a one-item
  `stream::iter`, which ends at once, so it now also refuses bytes after a no-trailer
  terminator (`400 InvalidRequest`) — this is the Invariant's "every path" holding there.

## Ruled out

- **Guarding the PutObject arm in `dispatch.rs`** (read the raw body to its end around the
  decoder): the brief says guarding PutObject alone does not meet the Invariant, and it would
  leave #668's and UploadPart's callers on the faulty decoder.
- **Polling `tx.closed()` in a `select!` inside the task** instead of aborting: it fixes the
  drop case too, but needs a `select!` around every `next_chunk` await (~10 lines) and still
  relies on the task noticing; aborting from `Drop` is ~20 lines, needs no change in the loop,
  and is the rubric's literal rule ("spawned helper tasks are aborted on drop").

## Test — `crates/server/tests/s3_aws_chunked_body_end.rs` (NEW)

Five `#[tokio::test]`s. A–C run the real `S3Gateway` on a loopback listener over
`Gateway<RedbMetadataStore, FsChunkStore, MemCoordination>` (harness mirrors
`s3_streaming_trailer.rs:106-185`), writing raw bytes so the test controls framing,
`Content-Length` and the half-close. D–E drive the public `wyrd_gateway_s3::streaming::decode`.
Chunk signing is written in the test from `crypto` primitives (mirrors `client_sign_chunk`), and
the file uses only API present on the base, so the RED leg compiles.

- A `bytes_after_the_terminating_chunk_are_refused_and_nothing_is_written` — fresh key → GET
  `404 NoSuchKey`; key holding a prior object → GET returns the prior bytes.
- B `a_body_short_of_its_content_length_waits_then_is_refused_incomplete` — CL = framing + 10;
  1 s with no answer and GET `404`/prior bytes meanwhile; `shutdown()` → `400 IncompleteBody`;
  key unwritten (both fresh and prior-object keys).
- C `a_well_formed_body_is_still_accepted_promptly` — guard, 200 within 5 s, round-trip.
- D `dropping_the_decoded_stream_releases_a_source_that_sends_nothing` — `DropFlag` held by
  a source that yields `10;chunk-sig` then pends; flag set within 1 s of the drop.
- E `the_decoded_stream_ends_only_when_its_transport_does` — two runs (end / `BoxError`);
  500 ms of neither end nor error after the bytes, then a clean end / an error.

### Runs (`cargo test -p wyrd-server --test s3_aws_chunked_body_end`, under `timeout`)

- **GREEN (fix applied):** 5 passed, 0 failed (2.28 s; re-run after `cargo fmt`).
- **RED (production files reverted to base, formatted test file kept):** 1 passed, 4 failed — all by
  assertion, no build error:
  - A: `left: (200, None) right: (400, Some("InvalidRequest"))` (`:351`).
  - B: the PUT was answered inside the 1 s hold (`:387`).
  - D: "the reader still holds the source 1 s after its decoded stream was dropped" (`:505`).
  - E: the decoded stream ended inside the 500 ms wait (`:545`).
  - C passed (guard, green on both, as the brief predicts).
- **Existing suites, fix applied:** `s3_streaming_trailer` 19/19, `s3_http_wire` 11/11
  (incl. `streaming_interop`), `s3_put_object_ceiling` 11/11, `wyrd-gateway-s3` unit tests
  99/99 (incl. `streaming/tests.rs`); the whole `wyrd-server` + `wyrd-gateway-s3` test set green.
- `cargo clippy -p wyrd-gateway-s3 -p wyrd-server --all-targets -D warnings` clean;
  `cargo fmt --all` applied; `cargo machete crates/gateway-s3` clean; `typos` clean on every
  touched file; `gitleaks stdin` clean on the new test and `streaming.rs` (the repo's
  pre-commit hook is gitleaks + a machine-local-file guard). I did not run the full
  `cargo xtask ci` (DST / statics / deny legs); Check's gates do.

## Refuting my own test

- **(a) Genuine red?** Yes. With the production diff reverted (`git checkout -- Cargo.lock
  crates/gateway-s3`, test file kept) four of five tests fail by assertion with the messages
  above; re-applying the diff turns them green. C is a guard and is meant to be green on both.
- **(b) Production path?** Yes. A–C go through the real router, `sigv4::verify`,
  `streaming::decode`, `Gateway::put_object_streaming` and the redb/fs stores over TCP;
  D–E call the production `decode` itself. The only test-side code is the client: request
  framing and an independent chunk signer, which the gateway re-verifies.
- **(c) Fixture includes the fault?** Yes. A sends the 5 trailing bytes inside
  `Content-Length`; B really holds the socket open and then half-closes it, so hyper's body
  errors for real; D's source really pends forever and only the abort can drop it; E's source
  really stays pending after the terminator and then really ends / fails.

## For the human at sign-off

- The brief's departure from the #669 sign-off text stands: no "progress signal" here (the
  split proposal you accepted excluded it; Scope explains why). Please restate it at sign-off.
- After this fix, a PutObject that declares more than it sends and keeps its connection open
  waits indefinitely, like one that stalls mid-chunk already does; the front-door body deadline
  is #1191 (out of scope here).
- No DST model was changed: the fix adds no new destructive or concurrent write path, and I
  found no sim model of this decoder to keep in step.
