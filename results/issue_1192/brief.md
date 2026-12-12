# s3: an aws-chunked body ends where its transport ends, and its reader stops with its consumer (508.4a)

> Do reads ONLY this file. First of three children of #669 (508.4), split on 2026-12-11. The
> `aws-chunked` decoder is shared: PutObject uses it today, #668's multipart body check uses it, and
> UploadPart (a sibling child) will. This child fixes it once and proves it through PutObject and at
> the decoder. Line numbers are getwyrd/wyrd `origin/main` @ `20d7937`; re-locate them on your base.

- **Slug:** aws-chunked-body-end
- **Track:** alpha
- **Kind:** bug
- **Defect:** the `aws-chunked` decoder (`crates/gateway-s3/src/streaming.rs:196-223`) has two
  faults that every caller inherits.
  (1) **It reports a clean end before the transport has ended.** Under the plain no-trailer framing
  (`STREAMING-AWS4-HMAC-SHA256-PAYLOAD`), the terminating zero-length chunk returns end-of-body at
  once (`:421-431`), without reading on. Bytes the client sends after the terminator, inside its
  `Content-Length`, are dropped and the PUT answers `200`. A body whose `Content-Length` declares
  more than its framing carries is committed before the rest arrives, or whether or not it ever
  does. The `-TRAILER` framings already refuse trailing bytes (`:563-573`).
  (2) **Its reader outlives its consumer.** `decode` spawns the reader and drops its handle
  (`:204`). The reader notices its consumer is gone only when it next has a chunk to send
  (`:209-211`), so when the consumer stops while the client is quiet, the task keeps the request
  body and its buffers alive until the client disconnects.
- **Success criterion:** the NEW file `crates/server/tests/s3_aws_chunked_body_end.rs` passes,
  with the gateway served in-process on a loopback listener (as
  `crates/server/tests/s3_streaming_trailer.rs:94-120` does) and each request written as raw bytes
  on a TCP socket, so the test controls the framing, the `Content-Length` and when the client stops
  sending. Every answer is **exact status + exact S3 code**:
  - **(A) Bytes after the terminator.** A signed no-trailer aws-chunked PutObject whose
    `Content-Length` covers its framing plus 5 bytes after the terminating chunk → `400
    InvalidRequest`. The key is not written: a GET answers `404 NoSuchKey`, and when the key
    already held an object, GET still returns that object's bytes.
  - **(B) A body shorter than its `Content-Length`: held open, then closed.** A signed no-trailer
    PutObject whose `Content-Length` is 10 bytes more than the framing it sends. The client sends
    the whole framing, terminator included, and keeps its connection open for 1 s. During that
    second no answer arrives on the PUT's connection, and a GET of the key on a second connection
    answers `404 NoSuchKey` (nothing is published while the decoder waits). Then the client shuts
    down its write half → `400 IncompleteBody`, and the key is not written (as A).
  - **(C) The well-formed body still works.** The same PutObject with `Content-Length` exactly its
    framing → `200` within 5 s, and GET returns the bytes. This guards against a fix that waits for
    bytes the `Content-Length` says are not coming.
  - **(D) The reader stops with its consumer.** At the decoder, through the public
    `wyrd_gateway_s3::streaming::decode` and `wyrd_gateway_s3::sigv4::StreamingContext`
    (`crates/gateway-s3/src/sigv4.rs:74`): give it a source that yields part of a chunk and then
    stays pending, and that signals when it is dropped. Poll the decoded stream once, drop it, and
    assert the source is dropped within 1 s.
  - **(E) The decoder waits for the transport after the terminator.** At the decoder, as D: a
    source that yields one complete signed no-trailer framing, terminator included, and then stays
    pending until the test releases it. Take the decoded bytes, then assert that for 500 ms the
    decoded stream yields neither its end nor an error, with the stream still held (a decoder that
    takes a pending source for a finished one fails here). Release the source with its end → the
    decoded stream ends cleanly. In a second run, release it with an error (a `BoxError`) → the
    decoded stream yields an error, never a clean end.
  - The suites that already drive this decoder pass unchanged:
    `crates/server/tests/s3_streaming_trailer.rs`, `crates/server/tests/s3_http_wire.rs` (its
    `streaming_interop` module), `crates/server/tests/s3_put_object_ceiling.rs` and the unit tests in
    `crates/gateway-s3/src/streaming/tests.rs`.
- **Falsifiability:** assertion-red, in-process, on `origin/main`. A and B answer `200` and write
  the key on the base (the terminator returns at once, `:421-431`); B's `200` arrives inside its
  1 s wait. E's decoded stream ends at the terminator on the base, inside its 500 ms. D's source is
  never dropped on the base: the spawned reader holds it and waits on it forever (`:204-221`). C
  is a guard and is green on both. The test may use only the base's public API (`decode`, `StreamingContext`, the
  SigV4 signing helpers), so the RED leg fails by assertion, never by a build error. The C4 verify
  gate classifies the new file as an added test in crate `crates/server` (dry-run of
  `run-verify.sh --classify` on 2026-12-11). Unit tests added to `crates/gateway-s3/src/streaming/tests.rs`
  would NOT earn a red: that file is classified as production and is reverted with the fix. Record
  the base commit and the RED leg's counts in `build-notes.md`.
- **Invariant to restore:** a streamed request body is accepted only when the transport has
  delivered exactly what its framing describes: nothing after the terminating chunk, and no
  declared byte missing. (RFC 9112 §6.3, item 5: with `Content-Length`, a message is complete only
  when that many octets have arrived; a connection closed first is an incomplete message. The
  `-TRAILER` path already applies the trailing-bytes half, `streaming.rs:563-573`.) No task that
  reads a request body outlives the consumer it reads for (wyrd `AGENTS.md:196-198`, *Await
  discipline*: "spawned helper tasks are aborted on drop"). Both hold on **every** path that
  decodes aws-chunked: PutObject today, #668's multipart body check (`crates/gateway-s3/src/multipart.rs:302`
  on `f69e011`), and UploadPart next. Guarding the PutObject arm alone does not meet it.
- **Repo + branch target:** getwyrd/wyrd @ main
- **Reproduction:** on `origin/main`, a signed `STREAMING-AWS4-HMAC-SHA256-PAYLOAD` PUT with five
  bytes after `0;chunk-signature=…\r\n\r\n`, counted in `Content-Length`, answers `200` and GET
  returns the object. (From reading `streaming.rs:421-431`; iteration-v2 of #669 showed the same
  framing going red on the base for UploadPart, `results/issue_669/iteration-v2/build-notes.md` item 2.)
- **Scope:** the decoder in `crates/gateway-s3/src/streaming.rs`: where a decoded body may report
  its end, and who owns the reader it starts. If a transport that ends short of its
  `Content-Length` needs its own client-fault answer, that answer is in scope, limited to errors the
  decoder reports (`crates/gateway-s3/src/error.rs:208-290` is where answers are chosen).
  / out of scope: a deadline on a client that goes quiet mid-body. PutObject has none today, since
  the front door runs `axum::serve` with no request or body timeout (`crates/gateway-s3/src/lib.rs:287`).
  After this fix, a PutObject that declares more than it sends and keeps its connection open waits,
  exactly as one that stalls mid-chunk already does; the front-door body deadline is
  #1191. Also out of scope: the answer to a torn signed or `UNSIGNED-PAYLOAD`
  PutObject (those do not pass through the decoder); the `-TRAILER` framings' behaviour; chunk
  signature and checksum logic; every multipart verb; letting a caller see transport progress
  through the decoder (UploadPart's quiet-client bound can be measured on the raw body before the
  decoder, as #669's iteration-v2 did, so nothing here would use it).
- **External dependencies:** `typos`
- **Test file:** `crates/server/tests/s3_aws_chunked_body_end.rs` (NEW)
- **Verification posture:** DEFAULT, in-process, red then green at Check.
- **Production reach:** the tests drive the real router, SigV4 verifier, decoder and PUT write path
  in-process; only the stores are local.
- **Difficulty:** medium
- **Depends on:**
- **Conflicts with:**
- **Ordering note:** wave 1 of #669's split, in parallel with the ListMultipartUploads child; no
  shared file. Builds on `main`, not on #668: #668's multipart body check calls the same `decode`,
  so it takes this fix when both are on `main`. The UploadPart child, #1194, depends on this one; the ListMultipartUploads child is #1193.
- **Citations expected:** cite `path:line` on your base for every change. Mirror: the `-TRAILER`
  branch's trailing-bytes refusal (`streaming.rs:563-573`) for the end rule, and the
  raw-socket harness of `crates/server/tests/s3_streaming_trailer.rs` (`start_gateway` `:106`,
  `send` `:139`, `parse_response` `:168`, client-side chunk signing `client_sign_chunk` `:332` and
  `streaming_seed` `:360`) for the test. Salvage (an optional aid; every leg is stated in full
  above; paths from your working directory, the bundle dir `results/issue_1192/`):
  `../issue_669/s3_multipart_parts.rs`,
  `an_aws_chunked_part_is_taken_only_from_a_body_that_ends_where_its_framing_ends` (`:1688`), with
  its `ChunkedPart` frame builder (`:881`): the same two cases on UploadPart. Iteration-v2 of #669
  (`../issue_669/iteration-v2/patch.diff`, `streaming.rs`) fixed both faults for UploadPart
  only, behind a second entry point, and left PutObject on the old path; this child fixes the
  decoder for every caller.
- **Prior-art check (triage cycles):** searched by path (`crates/gateway-s3/src/streaming.rs`):
  merged #505 (PR #595, trailer framings, which added the trailing-bytes refusal for `-TRAILER`
  only), #671 (PR #899, decoded-length checks), the module split `fbc8e08`; no open or closed PR
  changes the no-trailer terminator or the reader's ownership. #669 iterations 1 and 2 found both
  faults (T4, adversary and security lenses) and fixed them for UploadPart only. **The decision
  that moved them here**, #669's sign-off (`results/issue_669/iteration-v2/SUMMARY.md` §9, outcome
  iterated-to-Plan, "By / date: Eduard Ralph / 2026-12-10"), verbatim: "1. aws-chunked decoder fix
  (transport end-of-body, cancel on drop, progress signal) as a prerequisite child on streaming.rs,
  tested through PutObject or at the decoder level; relax "single-PUT behaviour is out of scope"
  for it." One departure from that text: the "progress signal" is out of scope here (Scope says
  why). The human accepted the split proposal carrying that exclusion on 2026-12-11
  (`results/issue_669/split-proposal.md`, child-1); restate it at sign-off.
- **Disposition hint:** likely-fix

Plan-review response (2026-12-11, revision pass): both findings hold. (1) Leg B now holds the connection open for 1 s after the terminator and asserts that no answer arrives and the key is not published in that time. New leg E proves at the decoder that a source still pending after the terminator yields neither an end nor an error until it resolves. Both are red on the base. (2) The sign-off text that moved these faults here is now quoted word for word under Prior-art, with its source, by and date. It also names the one departure, the progress signal, which the split proposal the human accepted already excluded.

## Iteration 1 — carry-forward (from the previous attempt)
- Sign-off rationale: Auto-iterate (round 1): rebuilding for the implementation-level findings — T4 Contribution — Confirm affected-path prior art across merged and closed/rejected work — the brief records a path-based search, but this artifact-only checkout has one synthetic commit and no remote, so that history cannot be independently corroborated (brief.md:117; reviewer-state.log:7; reviewer-state.log:19).; `crates/gateway-s3/src/streaming.rs:485`: the gating T4 row is red. Its three "blocking" findings are really one: the new wait after the terminator has no deadline. The brief deliberately puts that deadline out of scope and assigns it to #1191. On substance this adds no new problem: a client can already stall forever mid-chunk, because `axum::serve` runs with no body timeout (`crates/gateway-s3/src/lib.rs:303`). But the patch never records the deferral in the code. `grep 1191 crates/gateway-s3/src` finds nothing, so under the rubric's reviewer protocol the finding is not settled and T4 stays red. Fix: add a `// deferred: #1191` marker at `:485`, and mention the unbounded wait in the module doc's *Where the body ends* section (`:36-43`).; `crates/gateway-s3/src/streaming.rs:269-271` (`Decoding::poll_next`), against the claim at `:221-223` ("the stream ends cleanly only once the transport has ended"): a closed channel is reported as a clean end, however the reader task ended. Concrete case (my probe P2): a source that yields one complete, well-formed signed framing and then panics on its next poll (inside `expect_transport_end`). The consumer gets all 300 bytes and then `None`. Through PutObject, `DeclaredLengthSource` sees `seen == declared` and returns `None` (`crates/server/src/lib.rs:1004-1011`), so the object commits even though the transport end was never seen. The base behaves the same way (P2 gives a clean end there too), and I found no client input that makes hyper's body panic, so the severity is low. But the patch now holds the `JoinHandle` (`:261-264`). When `rx` returns `None` it could poll `task` and turn a `JoinError` (panic or cancel) into an `Err`. That is the "where a decoded body may report its end" surface the brief puts in scope.; `crates/gateway-s3/src/streaming.rs:372`: `IncompleteBody(err.to_string())` drops the transport error's cause chain. hyper 1.13 prints only its short description (hyper `src/error.rs:612-615`, e.g. "error reading a body from connection"), and axum-core 0.5.6 prints the same. The real I/O cause, such as `Connection reset by peer`, is only reachable through `source()`. Before the patch the raw error reached the error log, whose `CauseChain` prints every `source()` (`crates/gateway-s3/src/error.rs:73-85`). `StreamingError` has an empty `impl std::error::Error` (`streaming.rs:144`), so the log now stops at "the request body did not arrive whole: error reading a body from connection". Concrete case: a client that resets the connection mid-body loses its root cause from the operator's log. Fix: keep the original error as `source()`. The `PartialEq` derive on `StreamingError` (`:96`) is why a `String` was used, so this needs a small wrapper type or a dropped derive.; `gate-logs/C4-diff-cov.log` / `docs/design/architecture/05-building-block-view.md:137`: the patch does not apply on the current `origin/main` (bundle is stale), so the red→green proof and CI ran on `f3bca219`, not on what will merge. The docs hunk rewrites a whole one-line paragraph that the parallel sibling #1193 probably also edits; I could not confirm which hunk conflicts. Fix: rebase, then re-run C4-verify and diff coverage.; `crates/gateway-s3/src/streaming.rs:372`: Preserve the transport error's cause chain. Replacing the original `BoxError` with `IncompleteBody(err.to_string())` discards every nested cause, and `StreamingError` exposes no `source()` (`crates/gateway-s3/src/streaming.rs:144`). Consequently, the existing `cause_chain` logging at `crates/gateway-s3/src/error.rs:155` becomes empty for these failures; a layered body error whose diagnosis lives in its source now loses that diagnosis. Retain the original error as the source while keeping the generic `400 IncompleteBody` response, and verify that a nested cause survives decoding.; T4 batched multi-pass rubric review (3x codex, union, triaged) FAILED (gating) — review-branch: 3 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_1192/review-. Deferred, not addressed here: 4 finding(s) that need human judgment, held in deferred-findings.json for the human at handover — not build work
- Failing gate: C4 diff coverage: changed lines executed by the patch's tests (advisory) — diff coverage not measured — patch.diff does not apply on origin/main
- Failing gate: T4 batched multi-pass rubric review (3x codex, union, triaged) — review-branch: 3 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_1192/review-
- Full previous attempt preserved in `iteration-v1/` (patch.diff, build-notes.md, SUMMARY.md, check-*).
- Address the above; do NOT re-attempt the rejected approach unchanged. Satisfy the brief's Success criterion (the end result).

## Iteration 2 — carry-forward (from the previous attempt)
- Sign-off rationale: Auto-iterate (round 2): rebuilding for the implementation-level findings — T4 Contribution — Corroborate the affected-path prior-art disposition across merged and closed/rejected work — the brief records a path-based search, but the supplied history contains only one synthetic commit and no remote, so that conclusion cannot be independently established here (`brief.md:117`, `reviewer-state.log:7`, `reviewer-state.log:12`).; T5 Judgment — Add seeded Tier-0 coverage of reader cancellation and completion interleavings — ordinary Tokio tests leave the new abort/join lifecycle outside the mandatory concurrency coverage rule (`AGENTS.md:203`, `crates/gateway-s3/src/streaming.rs:304`, `crates/server/tests/s3_aws_chunked_body_end.rs:480`, `crates/server/tests/s3_aws_chunked_body_end.rs:629`).; `crates/server/tests/s3_aws_chunked_body_end.rs:480`, `:524`, `:629`: the new reader abort/join lifecycle (`crates/gateway-s3/src/streaming.rs:304`, `:317`) is covered only by ordinary Tokio tests with fixed timings. The diff adds no seeded Tier-0 coverage required by the rubric for new concurrent paths. Add a seeded regression exercising consumer drop while the reader is pending or backpressured, and reader completion/failure ordering; assert source release and that task failure cannot become a clean stream end. This is one coverage gap, reported twice in the frozen T4 batch-review log.; Missing seeded abuse-case coverage for the new reader lifecycle. `crates/gateway-s3/src/streaming.rs:304` joins the reader before reporting completion, and `crates/gateway-s3/src/streaming.rs:317` aborts it on consumer drop. Their regressions at `crates/server/tests/s3_aws_chunked_body_end.rs:480` and `crates/server/tests/s3_aws_chunked_body_end.rs:629` use ordinary Tokio tests; no seeded DST test exercises this lifecycle. §14.6 requires seed-reproducible abuse cases, and `AGENTS.md:203` requires Tier-0 coverage for new concurrent paths. Add seeded coverage for dropping the consumer while the source is pending and for reader failure before transport EOF, asserting source release and an error rather than clean completion. These protect §14.5 “Write-path DoS / resource exhaustion” and “Torn write / half-commit observable.” This is a coverage gap, also identified in the frozen T4 log; no runtime weakening was demonstrated.; T4 batched multi-pass rubric review (3x codex, union, triaged) FAILED (gating) — review-branch: 2 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_1192/review-. Deferred, not addressed here: 3 finding(s) that need human judgment, held in deferred-findings.json for the human at handover — not build work
- Failing gate: T4 batched multi-pass rubric review (3x codex, union, triaged) — review-branch: 2 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_1192/review-
- Full previous attempt preserved in `iteration-v2/` (patch.diff, build-notes.md, SUMMARY.md, check-*).
- Address the above; do NOT re-attempt the rejected approach unchanged. Satisfy the brief's Success criterion (the end result).

## Iteration 3 — carry-forward (from the previous attempt)
- Sign-off rationale: Auto-iterate (round 3): rebuilding for the implementation-level findings — T4 Contribution — Corroborate the affected-path prior-art disposition across merged and closed/rejected work — the brief records that search, but this artifact-only target exposes one synthetic commit and no remote, so duplicate or previously rejected work cannot be independently excluded (`brief.md:117`, `reviewer-state.log:5`, `reviewer-state.log:8`, `reviewer-state.log:18`).. Deferred, not addressed here: 3 finding(s) that need human judgment, held in deferred-findings.json for the human at handover — not build work
- Full previous attempt preserved in `iteration-v3/` (patch.diff, build-notes.md, SUMMARY.md, check-*).
- Address the above; do NOT re-attempt the rejected approach unchanged. Satisfy the brief's Success criterion (the end result).

## Iteration 4 — carry-forward (from the previous attempt)
- Sign-off rationale: Auto-iterate (round 4): rebuilding for the implementation-level findings — T4 Contribution — Confirm the affected-path merged and closed/rejected prior-art disposition — the brief records that search, but the supplied history has one synthetic commit, no remote and no PR records, so duplicate or previously rejected work cannot be independently excluded (`brief.md:117`, `reviewer-prior-art.log:4`, `reviewer-prior-art.log:10`, `reviewer-prior-art.log:16`).. Deferred, not addressed here: 3 finding(s) that need human judgment, held in deferred-findings.json for the human at handover — not build work
- Full previous attempt preserved in `iteration-v4/` (patch.diff, build-notes.md, SUMMARY.md, check-*).
- Address the above; do NOT re-attempt the rejected approach unchanged. Satisfy the brief's Success criterion (the end result).

## Iteration 5 — carry-forward (from the previous attempt)
- Sign-off rationale: Auto-iterate (round 5): rebuilding for the implementation-level findings — T4 Contribution — Corroborate the affected-path prior-art disposition across merged and closed/rejected work — the brief records that search, but this target contains one synthetic commit and no remote or PR records, so independent confirmation is unavailable (`brief.md:117`, `reviewer-state.log:6`, `reviewer-state.log:11`).; `crates/gateway-s3/src/streaming.rs:254`: the public decoded stream now **panics if polled after it has ended**. Concrete case (my probe P4): drain `decode(stream::iter([Ok(framing)]), ctx)` to `None`, then call `next()` once more. The patched tree panics with "Unfold must not be polled after it returned `Poll::Ready(None)`". The base returns `None` again: its `once(..).flatten()` over a `ReceiverStream` kept returning `None`. The same happens after an error item, which is followed by `None` and then a panic on the next poll. No caller on this tree hits it: `DeclaredLengthSource` stops at its `finished` flag (`crates/server/src/lib.rs:983-985`), and the multipart check's `while let` stops at the end (`crates/gateway-s3/src/multipart.rs:303`). But `decode` is public, and #1194 (UploadPart) adds a new consumer. A hand-written consumer without a `finished` flag would panic the connection's task. The `Stream` contract allows a panic here, so this is low severity. The fix is one line: `.fuse()` on the `unfold`, plus a poll-after-end assertion in leg E. Rejecting it with a recorded reason is also defensible.. Deferred, not addressed here: 3 finding(s) that need human judgment, held in deferred-findings.json for the human at handover — not build work
- Full previous attempt preserved in `iteration-v5/` (patch.diff, build-notes.md, SUMMARY.md, check-*).
- Address the above; do NOT re-attempt the rejected approach unchanged. Satisfy the brief's Success criterion (the end result).
