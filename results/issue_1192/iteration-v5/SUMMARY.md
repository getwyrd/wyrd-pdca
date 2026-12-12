# Result — issue 1192 / aws-chunked-body-end

## 1. Spec (from brief.md)              ← Check verifies against THIS
- Defect: the `aws-chunked` decoder (`crates/gateway-s3/src/streaming.rs:196-223`) has two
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
- Success criterion: the NEW file `crates/server/tests/s3_aws_chunked_body_end.rs` passes,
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
- Repo + branch target: getwyrd/wyrd @ main
- Scope: the decoder in `crates/gateway-s3/src/streaming.rs`: where a decoded body may report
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

## 2. Disposition claimed               ← sign-off confirms or overrides
- Outcome: likely-fix
- Confidence: medium
- Recommendation: (set by Do)

## 3. Correctness (Check — chain)
- C1 Spec: none — brief.md
- C2 Reproduction (red pre-fix): none — (no gate configured)
- C3 Change: none — patch.diff
- C4 Wyrd gate: cargo xtask ci (fmt/clippy/build/test/deny/conformance): pass — xtask ci: all checks passed
- C4 per-fix red->green: this patch's test red pre-fix, green post-fix: pass — run-verify.sh: PASS — red without the fix, green with it (7 test(s) ran red).
- C4 diff coverage: changed lines executed by the patch's tests: pass — diff coverage 100.0% — 35 of 35 instrumentable changed lines executed (floor 80%); 35 of 109 changed lines were instrume
- C5 surviving mutants on the bundle diff (cargo mutants --in-diff): pending — deferred to the settled round (rounds = "settled")

## 4. Conformance (Check — stack)
- T1 Structure: none — (no gate configured)
- T2 Shape: none — (no gate configured)
- T3 Runtime: none — (no gate configured)
- T4 batched multi-pass rubric review (3x codex, union, triaged): pass — review-branch: 0 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_1192/review-
- T4 contribution artifacts complete (user-impact opener + tracker id in both): deferred — pr-description.md not drafted yet — the substantive T4 audit of the contribution artifacts runs at publish
- T4 tikv feature compiles (crate + server selection arms): pass —     Finished `dev` profile [unoptimized + debuginfo] target(s) in 14.04s
- T5 Judgment: none — reviewer + human sign-off
- T5 judgment: → see §5.

## 5. Advisory review (artifact-only, decorrelated)
Reviewer ran without build-notes.md. Summary:

Review #1192: require S3 aws-chunked bodies to reach transport EOF before publication and release their reader when the consumer stops.

No implementation defect found: the independent run reproduces six assertion failures before the fix and passes all seven tests afterward. Prior-art corroboration and fitness-to-purpose remain human sign-off decisions. The local full-CI rerun has a target-metadata caveat detailed below.

| Item | Verdict | Basis |
|------|---------|-------|
| C1 Spec | PASS | Acceptance is falsifiable through real HTTP framing, exact refusal codes, preservation of existing objects, and controlled transport/cancellation timing; deadline and progress-reporting exclusions are explicit (`brief.md:23`, `brief.md:81`). |
| C2 Reproduction (red pre-fix) | PASS | With production changes stashed and the added test retained, the base compiles and fails six assertions while the valid-body guard passes; this independently reproduces both reported faults (`reviewer-rerun.log:4`, `reviewer-rerun.log:321`). |
| C3 Change | PASS | The shared entry point covers both existing callers, and the changed client-visible refusal is documented in the living architecture; the target matches the supplied patch (`crates/gateway-s3/src/dispatch.rs:305`, `crates/gateway-s3/src/multipart.rs:302`, `docs/design/architecture/06-runtime-view.md:24`, `reviewer-state.log:14`). |
| C4 Verification (red→green) | PASS | Restoring the patch gives 7/7 passing tests, and the required existing S3 suites pass independently; frozen full-CI evidence supplies the advisory audit unavailable in the synthetic target, as explained below (`reviewer-rerun.log:358`, `reviewer-ci.log:3574`, `gate-logs/C4-ci.log:5640`). |
| C5 Causal adequacy | PASS | Both inherited causes are addressed at the shared decoder: clean completion requires actual transport end, and ownership prevents an independent reader surviving its consumer; no capability probe or symptom-only guard was introduced (`crates/gateway-s3/src/streaming.rs:249`, `crates/gateway-s3/src/streaming.rs:475`, `crates/gateway-s3/src/streaming.rs:623`). |
| T1 Structure | PASS | Protocol handling remains inside gateway-s3 with the existing gateway trait boundary; removing the channel also removes its direct dependency, without introducing shared mutable state (`crates/gateway-s3/src/dispatch.rs:305`, `crates/gateway-s3/Cargo.toml:39`, `reviewer-ci.log:4329`). |
| T2 Shape | PASS | The public stream contract and bounded parser remain intact, transport failures retain their diagnostic causes, and formatting/Clippy checks pass (`crates/gateway-s3/src/streaming.rs:164`, `crates/gateway-s3/src/streaming.rs:233`, `crates/gateway-s3/src/streaming.rs:336`, `reviewer-ci.log:25`). |
| T3 Runtime | PASS | Executed tests establish refusal without publication or overwrite, waiting while transport is pending, prompt valid completion, and source release on consumer drop; existing wire/trailer/ceiling behavior remains green (`reviewer-rerun.log:349`, `reviewer-ci.log:3574`, `reviewer-ci.log:3694`, `reviewer-ci.log:3741`). |
| T4 Contribution | NEEDS-HUMAN | Corroborate the affected-path prior-art disposition across merged and closed/rejected work — the brief records that search, but this target contains one synthetic commit and no remote or PR records, so independent confirmation is unavailable (`brief.md:117`, `reviewer-state.log:6`, `reviewer-state.log:11`). |
| T5 Judgment | PASS | Timing and ownership behavior have executable coverage, including 256 seeded transport/consumer schedules; the detached concurrent path is removed, and the deadline deferral to #1191 and accepted progress-signal exclusion remain settled (`crates/server/tests/s3_aws_chunked_body_end.rs:780`, `crates/gateway-s3/src/streaming.rs:474`, `brief.md:126`). |
| Validation — fitness-to-purpose | NEEDS-HUMAN | Accept the demonstrated in-process, local-store behavior as sufficient for this shared-decoder prerequisite — deployment fitness remains a human decision, with complete-CI assurance relying on frozen evidence for the metadata omitted from this target (`brief.md:97`, `docs/design/architecture/06-runtime-view.md:24`, `reviewer-ci.log:4988`). |

Source citations are relative to `$PDCA_TARGET`; brief and log citations are relative to this report. The synthetic target identifies its original base as `f3bca219dcfb3ea62eccba925e7c4ef96b1b9a8a`. Reverse-application checking succeeds, the patch is restored, and no reviewer stash remains (`reviewer-state.log:4`, `reviewer-state.log:14`, `reviewer-state.log:26`). No `INTEGRATION.md` was supplied or found in the target (`reviewer-state.log:28`).

Independent verification supports the behavior directly:

- The unchanged new test file compiles on both sides: **1 pass / 6 assertion failures before**, **7 passes after**. The pre-fix failures include premature success, premature stream EOF, and a retained source; no compilation failure is counted as reproduction (`reviewer-rerun.log:321`, `reviewer-rerun.log:358`).
- The full CI attempt independently passed typos, docs lint/render/link audit, formatting, Clippy, build, the required S3 suites, conformance, statics, and DST. The S3 wire, ceiling, and trailer suites passed 19, 11, and 11 tests respectively; gateway-s3 unit tests passed 99 (`reviewer-ci.log:6`, `reviewer-ci.log:2609`, `reviewer-ci.log:3574`, `reviewer-ci.log:3694`, `reviewer-ci.log:3741`, `reviewer-ci.log:4326`). Both TiKV feature-check commands also exited zero (`reviewer-tikv.log:104`, `reviewer-tikv.log:205`).
- **The local full CI command exited 1 because the synthetic target omits the advisory-db gitlink.** Its metadata test and advisory-pin preparation therefore fail (`reviewer-ci.log:4306`, `reviewer-ci.log:4988`). The entry is absent from both HEAD and the index, and this patch does not change it (`reviewer-state.log:29`). This is a target-state limitation. The frozen gate log actually records the pinned database, successful dependency audits, and full CI completion (`gate-logs/C4-ci.log:4932`, `gate-logs/C4-ci.log:4974`, `gate-logs/C4-ci.log:5640`); the local rerun is not represented as fully green. The declared external dependency, typos, ran both locally and in the frozen gate (`brief.md:94`, `reviewer-ci.log:6`, `gate-logs/C4-ci.log:11`).

All named gate logs were present. The instance-scoped coverage and batch-review wrappers were adjudicated from their frozen output: coverage reports **35/35 instrumentable changed lines**, with **74 changed lines unscored**, and the three review passes report no findings (`gate-logs/C4-diff-cov.log:165`, `gate-logs/T4-batch-review.log:10`). No independent coverage measurement or additional agent review is claimed.

**Contribution-artifact audit: N/A.** The PR description is intentionally drafted after Check; its substantive audit is owed at publish, exactly as the deferred gate records (`gate-logs/T4-contribution.log:10`). **Mutation evidence: pending**, scheduled for the settled round; no mutation result is credited to C5 (`check-gates.json:66`).

The T4 human item concerns historical evidence. Resolve it through affected-path merged and closed/rejected records at sign-off; no implementation iteration is requested. The accepted exclusion of a transport-progress signal should be restated at sign-off as the brief requests (`brief.md:126`).

<!-- pdca:leaf-complete -->

### Advisory — adversary

# Adversarial review: #1192 (an aws-chunked body ends where its transport ends)

**Bottom line:** I could not refute the fix against the brief's success criterion. I re-ran the red→green proof myself and it holds. My own probes found no input that gets a torn or over-long aws-chunked body committed. Two findings remain. One is a small regression in the public `decode` stream: it now panics if polled after it ends. The other is a design question about error classification that affects #1191 and #1194. Neither breaks the brief's legs.

## Evidence: re-run, not trusted

- **The red→green proof reproduces.** I copied `$PDCA_TARGET` (base `f3bca219` plus the patch) into scratch and ran `cargo test -p wyrd-server --test s3_aws_chunked_body_end`: 7/7 green. Then I reverted `crates/gateway-s3`, `Cargo.lock` and `docs` to the base, kept the test file, and ran it again. 6 tests failed, all by assertion and none by a build error: A `(200, None)`, B answered within its 1 s wait, D's source was never released, E ended cleanly at the terminator, F gave "a clean end", and G's seed 0 ended. C (the guard) passed on both trees. This matches `gate-logs/C4-verify.log`.
- **The tests exercise the production path.** Legs A–C go through the real router, then `streaming::decode(raw, ctx)` (`crates/gateway-s3/src/dispatch.rs:305`), then `put_object_streaming` (`crates/server/src/lib.rs:449`). Nothing is mirrored or copied. Legs D–G call the public `decode` (`crates/gateway-s3/src/streaming.rs:249`) directly.
- **The write path does reach the new wait before it commits.** `stream_write_data` reads until the stream ends (`crates/core/src/write.rs:585`). `DeclaredLengthSource` passes the inner end through (`crates/server/src/lib.rs:1003-1009`). So the post-terminator read at `streaming.rs:475` always finishes before `commit_written` (`crates/server/src/lib.rs:485`). No caller stops at the decoded length and skips the end check.

## Things I tried that did not break the fix

Each probe is a raw-socket test added in scratch, run on both the patched tree and the base:

- **HTTP chunked transfer coding (no `Content-Length`), well-formed body:** `200`, and GET returns all 900 bytes, on both trees. No regression for clients that use `Transfer-Encoding: chunked`.
- **Chunked transfer coding with an extra HTTP chunk after the aws terminator:** `400 InvalidRequest` and the key stays `404`. The base answered `200` and wrote the key.
- **Trailing bytes sent in a later TCP write, 300 ms after the terminator:** a GET during the wait answers `404`, then the PUT gets `400 InvalidRequest` and the key stays `404`. The base answered `200` and wrote the key.
- **Empty object (terminator only, exact `Content-Length`):** `200` within 5 s, and GET returns 0 bytes.
- **Big transport frame whose tail sits in `pending`:** `expect_transport_end` drains `pending` before it reads the socket again (`streaming.rs:343-347`, `:624-631`), so a byte after the terminator is still seen and refused. I checked this by reading the code, not by running it.
- **Cancel safety:** `unfold` keeps the in-flight `next_chunk` future inside its own state. A consumer timeout around `next()` (leg E does this) loses no decoder progress. Only dropping the whole stream drops the decoder and the body (`streaming.rs:254-265`).
- **Empty data frames:** these would make the loop at `streaming.rs:624` spin. But the front door is HTTP/1 only (`Cargo.toml:106`, `:114`), and hyper never yields an empty data frame there. The chunk-header loop (`:384-393`) has the same loop shape on the base.
- **The unbounded wait after the terminator:** carries `deferred: #1191` markers (`streaming.rs:52`, `:474`, `:622`). The rubric treats that as settled, so I did not re-raise it.
- **The seeded campaign (leg G) is a plain tokio test, not madsim DST** (DST: deterministic simulation testing). The rubric's "seeded Tier-0 DST" rule is for new concurrent paths, and this patch removes the spawned reader instead of adding one. So the rule no longer applies, and I did not count this against the fix.

## Findings

- NEEDS-HUMAN [impl] — `crates/gateway-s3/src/streaming.rs:254`: the public decoded stream now **panics if polled after it has ended**. Concrete case (my probe P4): drain `decode(stream::iter([Ok(framing)]), ctx)` to `None`, then call `next()` once more. The patched tree panics with "Unfold must not be polled after it returned `Poll::Ready(None)`". The base returns `None` again: its `once(..).flatten()` over a `ReceiverStream` kept returning `None`. The same happens after an error item, which is followed by `None` and then a panic on the next poll. No caller on this tree hits it: `DeclaredLengthSource` stops at its `finished` flag (`crates/server/src/lib.rs:983-985`), and the multipart check's `while let` stops at the end (`crates/gateway-s3/src/multipart.rs:303`). But `decode` is public, and #1194 (UploadPart) adds a new consumer. A hand-written consumer without a `finished` flag would panic the connection's task. The `Stream` contract allows a panic here, so this is low severity. The fix is one line: `.fuse()` on the `unfold`, plus a poll-after-end assertion in leg E. Rejecting it with a recorded reason is also defensible.
- NEEDS-HUMAN [human] — `crates/gateway-s3/src/streaming.rs:361` with `crates/gateway-s3/src/error.rs:263`: **every** source error is now wrapped as `IncompleteBody`, and `classify` matches `IncompleteBody` before it looks at the wrapped error. The base's stated contract, "A source error propagates unchanged" (base `streaming.rs:281`), is gone. Nothing fails on this tree: PutObject's only source errors are hyper/axum body errors (`dispatch.rs:293-296`), and the multipart check's source never fails. But the brief's own follow-ups put a bound on the raw body before the decoder: #1194's quiet-client bound, and #1191's front-door body deadline (for example, a body-timeout wrapper). Any error such a wrapper yields would answer `400 IncompleteBody` "the request body did not arrive whole", not its own code. S3 answers an idle upload with `400 RequestTimeout`. That holds unless `classify` learns to look through `IncompleteBody`'s source. A human should decide now whether the decoder owns the answer for every source error or only for plain transport faults, so that #1191 and #1194 plan for it. Otherwise one of them rediscovers it.
- Behaviour change to record at sign-off (not a refutation, so not tagged): a body **torn mid-chunk** now answers `400 IncompleteBody`, logged at `warn`. The base answered `500 InternalError`, logged at `error` as "the gateway failed the request". My probe P3 confirmed this: patched `400 IncompleteBody`, base `500 InternalError`, key `404` on both. `fill_bounded` (`streaming.rs:361`) serves every parse phase and both framings, so the `-TRAILER` framings' torn-body answer changes too. This is covered by the brief's "client-fault answer … limited to errors the decoder reports" and documented at `docs/design/architecture/06-runtime-view.md:24`. Still, anyone who alerts on 5xx will see client disconnects during uploads move to 4xx. No test asserts the mid-chunk case: leg B only covers a close after the terminator.

## Where the reviewer might have rationalized

Apart from one overstated count (below), I found nothing in `check-gates.json` that the evidence does not support. Earlier rounds raised four findings: the missing deferral marker, the lost cause chain, a `JoinError` read as a clean end, and the missing seeded coverage. The first two were fixed directly. The last two went away when the spawned reader was removed. The overstated count: C4-verify's summary says "7 test(s) ran red", but its own log, and my run, show 6 failed and 1 passed (the guard C, green on both trees by design). The proof is sound; only the count is wrong. C4-ci ran `typos` and every suite the brief names. C5 (mutation testing) is still pending, so whether mutants survive in the diff is not yet known.
<!-- pdca:leaf-complete -->

### Advisory — code-review

- No correctness findings in this diff. The consumer owns the decoder and source (`crates/gateway-s3/src/streaming.rs:249`); transport completion is required (`crates/gateway-s3/src/streaming.rs:475`), and transport failures retain their cause while mapping to `400 IncompleteBody` (`crates/gateway-s3/src/streaming.rs:164`, `crates/gateway-s3/src/error.rs:263`). The new regressions exercise publication, cancellation, and completion behavior (`crates/server/tests/s3_aws_chunked_body_end.rs:340`, `crates/server/tests/s3_aws_chunked_body_end.rs:501`, `crates/server/tests/s3_aws_chunked_body_end.rs:789`).
- No reuse, simplification, or efficiency findings. The patch removes the reader task/channel and reuses one transport-end check for both framing variants (`crates/gateway-s3/src/streaming.rs:254`, `crates/gateway-s3/src/streaming.rs:623`).

Validation evidence: reviewed the supplied frozen logs; no tests were rerun. CI and the existing decoder suites passed. The new suite passed all seven tests with the fix; without it, six failed by assertion and the well-formed-body guard passed. Diff coverage reports 35/35 instrumentable changed lines executed. The request-body deadline remains explicitly deferred to #1191.

<!-- pdca:leaf-complete -->

### Advisory — security-review

Assets: bulk object data, metadata/namespace and the commit point; boundaries: Internet → S3 gateway (L1) → storage publication, including gateway resource availability.

No security findings. This diff strengthens existing defenses; no weakened mitigation, new disclosure, or threat-model mismatch was identified.

The decoder owns its source and requires transport EOF after valid framing (`crates/gateway-s3/src/streaming.rs:249`, `crates/gateway-s3/src/streaming.rs:475`, `crates/gateway-s3/src/streaming.rs:623`). Errors propagate before publication; chunk signatures, decoded-length checks, allocation bounds and trailer verification remain enforced. This supports §14.5 “Torn write / half-commit observable” and “Write-path DoS / resource exhaustion.” The request-body deadline remains explicitly deferred to #1191 (`crates/gateway-s3/src/streaming.rs:474`), not a new finding.

Transport failures receive a fixed client-facing message while preserving their existing diagnostic cause chain (`crates/gateway-s3/src/error.rs:263`; §14.4 Gateway information disclosure). Removing `tokio-stream` adds no supply-chain exposure (`Cargo.lock:5038`; §14.5 Supply-chain compromise).

Abuse cases assert rejection without creating or replacing objects, and a 256-seed campaign exercises transport completion, extra bytes, faults and consumer drop (`crates/server/tests/s3_aws_chunked_body_end.rs:340`, `crates/server/tests/s3_aws_chunked_body_end.rs:372`, `crates/server/tests/s3_aws_chunked_body_end.rs:789`; §14.6–§14.7). The runtime documentation records the strengthened behavior (`docs/design/architecture/06-runtime-view.md:24`).

Reading-only review. Frozen gate evidence reports seven new tests passing, six failing on the base, and the existing decoder, trailer, wire and ceiling regressions passing. No builds or tests were run for this review.
<!-- pdca:leaf-complete -->

## 6. NEEDS-HUMAN — items the human must clear before sign-off
- [ ] T4 Contribution — Corroborate the affected-path prior-art disposition across merged and closed/rejected work — the brief records that search, but this target contains one synthetic commit and no remote or PR records, so independent confirmation is unavailable (`brief.md:117`, `reviewer-state.log:6`, `reviewer-state.log:11`).
- [ ] Validation — fitness-to-purpose — Accept the demonstrated in-process, local-store behavior as sufficient for this shared-decoder prerequisite — deployment fitness remains a human decision, with complete-CI assurance relying on frozen evidence for the metadata omitted from this target (`brief.md:97`, `docs/design/architecture/06-runtime-view.md:24`, `reviewer-ci.log:4988`).
- [ ] `crates/gateway-s3/src/streaming.rs:254`: the public decoded stream now **panics if polled after it has ended**. Concrete case (my probe P4): drain `decode(stream::iter([Ok(framing)]), ctx)` to `None`, then call `next()` once more. The patched tree panics with "Unfold must not be polled after it returned `Poll::Ready(None)`". The base returns `None` again: its `once(..).flatten()` over a `ReceiverStream` kept returning `None`. The same happens after an error item, which is followed by `None` and then a panic on the next poll. No caller on this tree hits it: `DeclaredLengthSource` stops at its `finished` flag (`crates/server/src/lib.rs:983-985`), and the multipart check's `while let` stops at the end (`crates/gateway-s3/src/multipart.rs:303`). But `decode` is public, and #1194 (UploadPart) adds a new consumer. A hand-written consumer without a `finished` flag would panic the connection's task. The `Stream` contract allows a panic here, so this is low severity. The fix is one line: `.fuse()` on the `unfold`, plus a poll-after-end assertion in leg E. Rejecting it with a recorded reason is also defensible.
- [ ] `crates/gateway-s3/src/streaming.rs:361` with `crates/gateway-s3/src/error.rs:263`: **every** source error is now wrapped as `IncompleteBody`, and `classify` matches `IncompleteBody` before it looks at the wrapped error. The base's stated contract, "A source error propagates unchanged" (base `streaming.rs:281`), is gone. Nothing fails on this tree: PutObject's only source errors are hyper/axum body errors (`dispatch.rs:293-296`), and the multipart check's source never fails. But the brief's own follow-ups put a bound on the raw body before the decoder: #1194's quiet-client bound, and #1191's front-door body deadline (for example, a body-timeout wrapper). Any error such a wrapper yields would answer `400 IncompleteBody` "the request body did not arrive whole", not its own code. S3 answers an idle upload with `400 RequestTimeout`. That holds unless `classify` learns to look through `IncompleteBody`'s source. A human should decide now whether the decoder owns the answer for every source error or only for plain transport faults, so that #1191 and #1194 plan for it. Otherwise one of them rediscovers it.
- [ ] C5 surviving mutants on the bundle diff (cargo mutants --in-diff) NEVER RAN — deferred to the settled round, which did not run on this patch; `pdca run <id>` runs it
- [ ] **The acceptance cases do not prove the promised wait for transport completion.** `brief.md:77-78` promises that a client which has sent its aws-chunked terminator but still owes declared bytes "waits" while its connection stays open. A–C (`brief.md:28-38`) specify final outcomes only: B immediately half-closes, and C supplies the complete body. D drops the consumer mid-chunk (`brief.md:39-43`). None requires observing the post-terminator pending state. A decoder that mistakes temporary unavailability for an incomplete body could satisfy those cases yet violate the promised behavior. The distinction matters at `crates/gateway-s3/src/streaming.rs:309-321`, where awaiting the source, receiving an error, and receiving EOF are separate outcomes. Revise the criterion to include a controlled source held pending after the terminator, with the consumer still alive, and assert that neither success nor failure is emitted until the source resolves. Also require no publication during that wait. This tests the stated contract without adding the deferred body deadline.
- [ ] **The claimed reversal of the parent scope constraint cannot be checked from the supplied record.** `brief.md:109-110` says the "2026-12-10 sign-off" moved these faults here and lifted "single-PUT behaviour is out of scope"; `brief.md:99-104` relies on prior #669 artifacts to explain why another fix is needed. This run contains no `notes.json`, `sources/`, or `dependency-state.json`, and those prior artifacts are not among the supplied inputs. The target source confirms the present defects, but cannot establish that tracker decision or reveal qualifications attached to it. Include the relevant sign-off excerpt and attributable comment reference in the revised brief (or supply the missing tracker material). This is an evidence gap, not a finding that the scope reversal was unauthorized.
- [ ] C3 Change — Approve the broader trailer transport-error response or narrow its scope — the shared error conversion also changes signed/unsigned `-TRAILER` transport failures to `400 IncompleteBody`, although trailer behavior is excluded (target/crates/gateway-s3/src/streaming.rs:372; target/crates/gateway-s3/src/error.rs:260; brief.md:90).
- [ ] `crates/gateway-s3/src/streaming.rs:372`: the mapping to `IncompleteBody` sits in the shared `fill_bounded`, so it applies to every framing at every position. A torn `-TRAILER` body (mid-chunk, mid-trailer, or after the trailer block) now answers `400 IncompleteBody`, where it answered `500 InternalError` before (the `_` arm at `crates/gateway-s3/src/error.rs:292`). The brief lists "the `-TRAILER` framings' behaviour" as out of scope, yet also asks the end rule to hold on every path. The change is consistent and probably wanted, but no test sends a source error through a `-TRAILER` framing (every new leg uses `trailer: None`), and the diff-coverage gate did not run. A torn signed or `UNSIGNED-PAYLOAD` PutObject still answers `500` (`dispatch.rs:319-341` passes the raw body straight through), so a torn aws-chunked PUT and a torn signed PUT now get different answers. The human should confirm both at sign-off, as the brief already asks for the progress-signal departure.
- [ ] `gate-logs/T4-batch-review.log` (the only gating red), against `crates/server/tests/s3_aws_chunked_body_end.rs:480`. Both "blocking" findings are the same one: the abort/join lifecycle lacks "seeded Tier-0 DST coverage" under the *Test fidelity* rubric class. Meeting that is not possible inside this brief. `crates/dst/Cargo.toml:19-65` has no `wyrd-gateway-s3` or `wyrd-server` dependency, so no DST harness reaches this decoder today. The spawned reader is not new either: the base already spawned it (brief `streaming.rs:204`; now `:256`). The patch changes who owns an existing task; it does not add a new concurrent path. Satisfying the finding means building a madsim harness for the S3 gateway, outside the brief's decoder-only Scope. A human should either record a decline with a tracking issue (the rubric's "Out of scope: decline-with-issue-reference") or widen the scope. Rebuilding the patch will not turn this row green.
- [ ] `crates/gateway-s3/src/streaming.rs:361` together with `crates/gateway-s3/src/error.rs:263`: the patch changes how the `-TRAILER` framings answer a torn body. The brief puts "the `-TRAILER` framings' behaviour" out of scope (`brief.md:89-90`). Concrete case, which I probed on both trees: a `STREAMING-UNSIGNED-PAYLOAD-TRAILER` PutObject whose `Content-Length` is 10 bytes more than its framing, after which the client half-closes. The base answers `500 InternalError`; the patch answers `400 IncompleteBody`. A tear in the middle of the body gives the same pair. Nothing in the patch pins this answer: leg B covers only the no-trailer framing. A torn plain signed PUT also still answers `500 InternalError` (I probed it). That body never reaches the decoder (`crates/gateway-s3/src/dispatch.rs:293-296`), so it falls to the `_` arm at `crates/gateway-s3/src/error.rs:295-299` and is logged at error level as "the gateway failed the request". So after this patch, the same client fault gets 400 or 500 depending on the payload mode. The change is arguably an improvement, and it follows from the shared `fill_bounded`. But it was not stated, and nothing tests it. The human should either accept it at sign-off (and have the builder add a `-TRAILER` torn-body test) or narrow the change to the no-trailer path.
- [ ] `crates/gateway-s3/src/streaming.rs:361` together with `crates/gateway-s3/src/error.rs:263`: `decode` now wraps **every** source error as `IncompleteBody`, and the S3 `classify` matches that wrapper (a top-level downcast only) before it checks `GatewayError` (`error.rs:270`). The old doc promised "a source error propagates unchanged"; that promise is gone. Nothing fails today: PutObject's source yields only axum body errors (`crates/gateway-s3/src/dispatch.rs:293-296`), and the multipart body check's source yields none (`crates/gateway-s3/src/multipart.rs:301`). The concrete future case is the dependent child #1194. `brief.md:91-93` says UploadPart may bound a quiet client "on the raw body before the decoder". If that bound, or #1191's deadline, yields a typed error, the client gets `400 IncompleteBody` instead of that error's own code. And if a `TransientFault` or `CommitUnknownResult` ever came through, the wire answer would be a 4xx while `wyrd_traits::classify` (`crates/traits/src/lib.rs:786-803`, which walks the whole cause chain) records it as Transient or Indeterminate. The decision: either accept this and note it on #1194, or make `classify` look inside `IncompleteBody`'s source for a typed error first. Tagged [human] because there is no failing input on this tree, and the choice belongs to the sibling's design.

## 7. Proven / not proven
- Proven by which oracle: gates overall = pass (stub oracles).
- Unproven / needs manual run: anything flagged in §6.

## 8. Ready-to-ship attachments
- patch.diff
- tracker-comment.md     (ALWAYS, every tracker item)
- build-notes.md         (builder rationale — for the human, not the reviewer)

## 9. Check sign-off                     ← human completes Check here
- Disposition confirmed / overridden:
- Outcome: iterated-to-Do
- Iteration delta (if iterating): Auto-iterate (round 5): rebuilding for the implementation-level findings — T4 Contribution — Corroborate the affected-path prior-art disposition across merged and closed/rejected work — the brief records that search, but this target contains one synthetic commit and no remote or PR records, so independent confirmation is unavailable (`brief.md:117`, `reviewer-state.log:6`, `reviewer-state.log:11`).; `crates/gateway-s3/src/streaming.rs:254`: the public decoded stream now **panics if polled after it has ended**. Concrete case (my probe P4): drain `decode(stream::iter([Ok(framing)]), ctx)` to `None`, then call `next()` once more. The patched tree panics with "Unfold must not be polled after it returned `Poll::Ready(None)`". The base returns `None` again: its `once(..).flatten()` over a `ReceiverStream` kept returning `None`. The same happens after an error item, which is followed by `None` and then a panic on the next poll. No caller on this tree hits it: `DeclaredLengthSource` stops at its `finished` flag (`crates/server/src/lib.rs:983-985`), and the multipart check's `while let` stops at the end (`crates/gateway-s3/src/multipart.rs:303`). But `decode` is public, and #1194 (UploadPart) adds a new consumer. A hand-written consumer without a `finished` flag would panic the connection's task. The `Stream` contract allows a panic here, so this is low severity. The fix is one line: `.fuse()` on the `unfold`, plus a poll-after-end assertion in leg E. Rejecting it with a recorded reason is also defensible.. Deferred, not addressed here: 3 finding(s) that need human judgment, held in deferred-findings.json for the human at handover — not build work
- By / date: auto-iterate / 2026-12-10

## 10. Act candidates (hints for the next Act review)
- Plan advisory: 2 finding(s); brief revised: yes (plan-advisory-*.md)
- (empty is the common case)
