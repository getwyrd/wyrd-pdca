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
- C4 per-fix red->green: this patch's test red pre-fix, green post-fix: pass — run-verify.sh: PASS — red without the fix, green with it (5 test(s) ran red).
- C4 diff coverage: changed lines executed by the patch's tests: fail — diff coverage not measured — patch.diff does not apply on origin/main
- C5 surviving mutants on the bundle diff (cargo mutants --in-diff): pending — deferred to the settled round (rounds = "settled")

## 4. Conformance (Check — stack)
- T1 Structure: none — (no gate configured)
- T2 Shape: none — (no gate configured)
- T3 Runtime: none — (no gate configured)
- T4 batched multi-pass rubric review (3x codex, union, triaged): fail — review-branch: 3 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_1192/review-
- T4 contribution artifacts complete (user-impact opener + tracker id in both): deferred — pr-description.md not drafted yet — the substantive T4 audit of the contribution artifacts runs at publish
- T4 tikv feature compiles (crate + server selection arms): pass —     Finished `dev` profile [unoptimized + debuginfo] target(s) in 14.02s
- T5 Judgment: none — reviewer + human sign-off
- T5 judgment: → see §5.

## 5. Advisory review (artifact-only, decorrelated)
Reviewer ran without build-notes.md. Summary:

Review #1192: the aws-chunked transport-end and reader-lifetime fix passes independent regressions; its broader trailer error mapping and prior-art confirmation need human decisions.

| Item | Verdict | Basis |
|------|---------|-------|
| C1 Spec | PASS | Five falsifiable cases cover rejection, nonpublication, valid-body completion and consumer cancellation; the declared `typos` dependency ran successfully (brief.md:23; brief.md:94; gate-logs/C4-ci.log:11). |
| C2 Reproduction (red pre-fix) | PASS | Stashing the production changes while retaining the new test reproduced four assertion failures and one passing valid-body guard on the supplied pre-fix base (reviewer-red.log:273; reviewer-red.log:301; reviewer-state.log:3). |
| C3 Change | NEEDS-HUMAN | Approve the broader trailer transport-error response or narrow its scope — the shared error conversion also changes signed/unsigned `-TRAILER` transport failures to `400 IncompleteBody`, although trailer behavior is excluded (target/crates/gateway-s3/src/streaming.rs:372; target/crates/gateway-s3/src/error.rs:260; brief.md:90). |
| C4 Verification (red→green) | PASS | Restoring the patch gives 5/5 new tests and 60/60 existing tests passing; the frozen full CI also passed, while its failed coverage invocation produced no measurement (reviewer-green.log:13; reviewer-decoder-units.log:46; gate-logs/C4-ci.log:5638; gate-logs/C4-diff-cov.log:10). |
| C5 Causal adequacy | PASS | Both reported causes are addressed at the shared decoder seam: publication waits for actual transport completion and consumer drop releases the reader; no capability probe or symptom guard was introduced (target/crates/gateway-s3/src/streaming.rs:275; target/crates/gateway-s3/src/streaming.rs:485; reviewer-green.log:7). |
| T1 Structure | PASS | The fix preserves the shared decoder API, lazy startup and bounded channel without adding backend coupling or global state (target/crates/gateway-s3/src/streaming.rs:224; target/crates/gateway-s3/src/streaming.rs:261). |
| T2 Shape | PASS | The new client refusal remains a typed, sanitized error, and the changed wire contract is documented in the living architecture; formatting and package Clippy pass (target/crates/gateway-s3/src/error.rs:260; target/docs/design/architecture/05-building-block-view.md:137; reviewer-clippy.log:70). |
| T3 Runtime | PASS | Actual loopback tests preserve absent and existing objects after rejected PUTs, keep incomplete requests pending, complete valid PUTs promptly and release a stalled source after consumer drop (target/crates/server/tests/s3_aws_chunked_body_end.rs:334; target/crates/server/tests/s3_aws_chunked_body_end.rs:366; reviewer-green.log:7). |
| T4 Contribution | NEEDS-HUMAN | Confirm affected-path prior art across merged and closed/rejected work — the brief records a path-based search, but this artifact-only checkout has one synthetic commit and no remote, so that history cannot be independently corroborated (brief.md:117; reviewer-state.log:7; reviewer-state.log:19). |
| T5 Judgment | PASS | The real router/transport tests and independently reproduced assertions support the requested guarantees; the repeated timeout findings belong to the settled #1191 deferral and must not reopen this patch's scope (target/crates/server/tests/s3_aws_chunked_body_end.rs:79; brief.md:85; target/AGENTS.md:215). |
| Validation — fitness-to-purpose | NEEDS-HUMAN | Decide whether the demonstrated completeness and cancellation guarantees satisfy #1192's intended use, and clear applicable project human-only checks — `INTEGRATION.md` §4 was not supplied or present in the target (brief.md:67; reviewer-state.log:48). |

The requested behavior is independently verified; no in-scope implementation defect was confirmed. The remaining substantive scope decision is the trailer error response, while prior-art corroboration and fitness remain human responsibilities. This report is advisory and does not change the frozen gate results.

**Scope evidence.** The source-level consequence is broader than the new no-trailer EOF check. `fill_bounded` previously propagated the original transport error; it now wraps every source error, without a framing-mode condition (patch.diff:181; target/crates/gateway-s3/src/streaming.rs:372). Both framing modes use that function, including the trailer EOF path at target/crates/gateway-s3/src/streaming.rs:623. An ordinary Axum body error previously reached the classifier's `500 InternalError` fallback; the wrapper now selects `400 IncompleteBody` (target/crates/gateway-s3/src/dispatch.rs:294; target/crates/gateway-s3/src/error.rs:292; target/crates/gateway-s3/src/error.rs:260). This is a scope decision, not a demonstrated correctness failure. The passing trailer suite does not establish that this particular error response stayed unchanged.

**Independent evidence.** The supplied target's synthetic base represents `f3bca219dcfb3ea62eccba925e7c4ef96b1b9a8a`. I stashed the five tracked patch files, kept the untracked regression test, ran `cargo test --offline --locked -p wyrd-server --test s3_aws_chunked_body_end`, then restored the stash. The red leg compiled and failed only assertions: A accepted trailing bytes, B answered early, D retained its source, and E ended early; C passed (reviewer-red.log:262). The restored patch passed all five, plus `s3_http_wire` (19), `s3_put_object_ceiling` (11), `s3_streaming_trailer` (11), and `wyrd-gateway-s3`'s `streaming::tests` (19), unchanged (reviewer-green.log:13; reviewer-green.log:38; reviewer-green.log:55; reviewer-green.log:72; reviewer-decoder-units.log:46). I also reran `typos`, `cargo fmt --all -- --check`, documentation lint, package Clippy, and `git diff --check`; all passed. Reverse application validation confirms the original patch remains restored (reviewer-state.log:25). All reviewer artifacts stayed inside the harness cwd.

Independent LLVM coverage from the five new tests measured **18/23 changed executable production lines**: 13/18 in `streaming.rs` and 5/5 in `error.rs` (reviewer-coverage-summary.log:2; reviewer-coverage-summary.log:21). The misses are the new error-display formatting and the extracted trailer call (target/crates/gateway-s3/src/streaming.rs:137; target/crates/gateway-s3/src/streaming.rs:623). This establishes coverage of the cancellation, no-trailer EOF and client-error paths; it is not a claim that the original coverage gate or every changed line passed.

**Frozen gate dispositions.** Every named log was present and readable. Instance-scoped wrappers were adjudicated from those logs rather than treated as missing target tools.

- **C4-ci — PASS:** captured output shows formatting, Clippy, builds/tests, dependency checks, conformance and DST completion; `typos` ran, so the brief's external dependency is discharged (gate-logs/C4-ci.log:11; gate-logs/C4-ci.log:4953; gate-logs/C4-ci.log:4976; gate-logs/C4-ci.log:5638).
- **C4-verify — PASS:** the frozen log agrees with the independent result: four failed tests and one passing guard pre-fix, then five passing post-fix (gate-logs/C4-verify.log:14; gate-logs/C4-verify.log:56).
- **C4-diff-cov — unmeasured/base-state caveat:** the gate stopped because its patch did not apply to `origin/main`; that output supplies neither coverage nor a compile defect. The supplied disposable target applies the exact patch and compiles; the independent measurement above does not rewrite the frozen result (gate-logs/C4-diff-cov.log:10; reviewer-state.log:25).
- **T4-batch-review — findings declined as settled/out of scope:** all three entries repeat the missing body deadline. The brief expressly assigns that to #1191, and the standing protocol forbids re-raising tracked deferrals (gate-logs/T4-batch-review.log:13; brief.md:85; target/AGENTS.md:215). No new review agents were launched.
- **T4-contribution — N/A:** publication artifacts are absent by design; the substantive contribution audit is owed at publish, not a human-clearance item now (gate-logs/T4-contribution.log:10).
- **host-tikv — PASS from frozen evidence:** both requested feature selections completed Clippy successfully; this establishes compilation, not a live TiKV service test (gate-logs/host-tikv.log:111; gate-logs/host-tikv.log:210).
- **C5-mutants — N/A this round:** the row is pending for the settled round; no mutation result is claimed (check-gates.json:66).

<!-- pdca:leaf-complete -->

### Advisory — adversary

# Adversarial review — issue #1192 (aws-chunked body end + reader ownership)

Bottom line: I could not break the fix on any input a client can send. I re-ran the red→green proof myself and it holds. Four smaller items remain: three the builder can fix in one more round (one of them clears the red gating T4 row), and one scope question for sign-off.

## The evidence (attempted to refute; could not)

- `crates/server/tests/s3_aws_chunked_body_end.rs:351,387,505,545` — I re-ran the proof in a scratch copy of `$PDCA_TARGET` (base `f3bca219`). **Green:** 5/5 pass. **Red** (production files reverted, test kept): A, B, D and E fail **by assertion** at exactly these lines, the same as `gate-logs/C4-verify.log`, and C passes on both legs as the brief intends. A–C go through the real path: `crates/gateway-s3/src/dispatch.rs:292-313` → `streaming::decode` → `put_object_streaming` with `DeclaredLengthSource` (`crates/server/src/lib.rs:971-1013`), which polls the decoded stream until it ends, so the decoder's end rule decides the commit. D and E call the public `decode` with sources the test controls. In D the drop flag is owned by the source's closure, so it really does prove the task let go of the source. I found no tautology, mock, or copy of production code.
- Probes that also held with the fix (all written as extra tests in scratch, now deleted):
  - Trailing bytes sent in a separate TCP write 300 ms after the terminator → `400 InvalidRequest`, key not written. This exercises the read-more path in `expect_transport_end` (`crates/gateway-s3/src/streaming.rs:632-641`), not just bytes already buffered.
  - aws-chunked inside HTTP `Transfer-Encoding: chunked` with the HTTP terminator delayed 300 ms → `200` and an exact round trip. An extra HTTP chunk after the aws terminator → `400 InvalidRequest`.
  - An empty transport frame after the terminator → a clean end.
- `crates/gateway-s3/src/multipart.rs:301-307` — the multipart body check gets the fix without any change of its own. It decodes an already-buffered body, so the new end rule just sees the source's end. The brief's "every path" invariant holds here.
- `crates/core/src/write.rs:265-270,312-317` — the fix adds a new wait, controlled by the client, between the last written chunk and the commit. Can a stall there outlive the chunk leases and publish missing fragments? No. Both commit functions check that every chunk's lease is still live, so a lapsed upload fails closed with `409`. Aborting the reader (`streaming.rs:274-277`) is also safe: the task only reads and decodes, so it has no half-written state to undo.

## Findings

- NEEDS-HUMAN [impl] — `crates/gateway-s3/src/streaming.rs:485`: the gating T4 row is red. Its three "blocking" findings are really one: the new wait after the terminator has no deadline. The brief deliberately puts that deadline out of scope and assigns it to #1191. On substance this adds no new problem: a client can already stall forever mid-chunk, because `axum::serve` runs with no body timeout (`crates/gateway-s3/src/lib.rs:303`). But the patch never records the deferral in the code. `grep 1191 crates/gateway-s3/src` finds nothing, so under the rubric's reviewer protocol the finding is not settled and T4 stays red. Fix: add a `// deferred: #1191` marker at `:485`, and mention the unbounded wait in the module doc's *Where the body ends* section (`:36-43`).
- NEEDS-HUMAN [impl] — `crates/gateway-s3/src/streaming.rs:269-271` (`Decoding::poll_next`), against the claim at `:221-223` ("the stream ends cleanly only once the transport has ended"): a closed channel is reported as a clean end, however the reader task ended. Concrete case (my probe P2): a source that yields one complete, well-formed signed framing and then panics on its next poll (inside `expect_transport_end`). The consumer gets all 300 bytes and then `None`. Through PutObject, `DeclaredLengthSource` sees `seen == declared` and returns `None` (`crates/server/src/lib.rs:1004-1011`), so the object commits even though the transport end was never seen. The base behaves the same way (P2 gives a clean end there too), and I found no client input that makes hyper's body panic, so the severity is low. But the patch now holds the `JoinHandle` (`:261-264`). When `rx` returns `None` it could poll `task` and turn a `JoinError` (panic or cancel) into an `Err`. That is the "where a decoded body may report its end" surface the brief puts in scope.
- NEEDS-HUMAN [impl] — `crates/gateway-s3/src/streaming.rs:372`: `IncompleteBody(err.to_string())` drops the transport error's cause chain. hyper 1.13 prints only its short description (hyper `src/error.rs:612-615`, e.g. "error reading a body from connection"), and axum-core 0.5.6 prints the same. The real I/O cause, such as `Connection reset by peer`, is only reachable through `source()`. Before the patch the raw error reached the error log, whose `CauseChain` prints every `source()` (`crates/gateway-s3/src/error.rs:73-85`). `StreamingError` has an empty `impl std::error::Error` (`streaming.rs:144`), so the log now stops at "the request body did not arrive whole: error reading a body from connection". Concrete case: a client that resets the connection mid-body loses its root cause from the operator's log. Fix: keep the original error as `source()`. The `PartialEq` derive on `StreamingError` (`:96`) is why a `String` was used, so this needs a small wrapper type or a dropped derive.
- NEEDS-HUMAN [human] — `crates/gateway-s3/src/streaming.rs:372`: the mapping to `IncompleteBody` sits in the shared `fill_bounded`, so it applies to every framing at every position. A torn `-TRAILER` body (mid-chunk, mid-trailer, or after the trailer block) now answers `400 IncompleteBody`, where it answered `500 InternalError` before (the `_` arm at `crates/gateway-s3/src/error.rs:292`). The brief lists "the `-TRAILER` framings' behaviour" as out of scope, yet also asks the end rule to hold on every path. The change is consistent and probably wanted, but no test sends a source error through a `-TRAILER` framing (every new leg uses `trailer: None`), and the diff-coverage gate did not run. A torn signed or `UNSIGNED-PAYLOAD` PutObject still answers `500` (`dispatch.rs:319-341` passes the raw body straight through), so a torn aws-chunked PUT and a torn signed PUT now get different answers. The human should confirm both at sign-off, as the brief already asks for the progress-signal departure.
- NEEDS-HUMAN [impl] — `gate-logs/C4-diff-cov.log` / `docs/design/architecture/05-building-block-view.md:137`: the patch does not apply on the current `origin/main` (bundle is stale), so the red→green proof and CI ran on `f3bca219`, not on what will merge. The docs hunk rewrites a whole one-line paragraph that the parallel sibling #1193 probably also edits; I could not confirm which hunk conflicts. Fix: rebase, then re-run C4-verify and diff coverage.

## Unwarranted claims in the gate record (advisory)

- `check-gates.json` row C4-verify reads "5 test(s) ran red". Its own log shows 4 failed and 1 passed on the red leg (`1 passed; 4 failed`). C is a guard that is meant to pass on both legs. The proof is sound; the summary line overstates it. This is harness wording, not a builder defect.

<!-- pdca:leaf-complete -->

### Advisory — code-review

- NEEDS-HUMAN [impl] — `crates/gateway-s3/src/streaming.rs:372`: Preserve the transport error's cause chain. Replacing the original `BoxError` with `IncompleteBody(err.to_string())` discards every nested cause, and `StreamingError` exposes no `source()` (`crates/gateway-s3/src/streaming.rs:144`). Consequently, the existing `cause_chain` logging at `crates/gateway-s3/src/error.rs:155` becomes empty for these failures; a layered body error whose diagnosis lives in its source now loses that diagnosis. Retain the original error as the source while keeping the generic `400 IncompleteBody` response, and verify that a nested cause survives decoding.

No other introduced correctness bugs or actionable reuse, simplification, or efficiency findings identified. The shared transport-end check and abort-on-drop ownership are consistent with the brief.

Validation used the frozen evidence: C4-verify shows four assertion failures before the fix and all five tests passing afterward; C4-ci passes the existing decoder suites. Diff coverage was not measured because the patch did not apply to origin/main. The batch review's timeout findings concern the explicit #1191 deferral and are not re-raised here. No tests were rerun or target files modified.

<!-- pdca:leaf-complete -->

### Advisory — security-review

Assets: stored object bytes, metadata/namespace, and commit visibility; boundaries: Internet → S3 gateway (L1), and L1 → storage write/commit path.

No security findings in this diff. It strengthens request-body validation and reader-task ownership without weakening an existing defence.

- `crates/gateway-s3/src/streaming.rs:485` requires transport completion before reporting a clean end; `crates/gateway-s3/src/streaming.rs:632` preserves the trailer path's trailing-byte refusal. Transport errors remain errors, with a fixed client-facing message at `crates/gateway-s3/src/error.rs:260`. Signature verification and allocation bounds remain intact (§14.2 Internet / gateway boundary; §14.4 Gateway tampering and information disclosure; §14.5 Torn write / half-commit observable).
- `crates/gateway-s3/src/streaming.rs:274` aborts the reader when its consumer is dropped, retaining bounded-channel backpressure. The added regressions at `crates/server/tests/s3_aws_chunked_body_end.rs:334`, `:366`, `:479`, and `:523` assert rejection without publication or overwrite, waiting for transport completion, propagation of transport failure, and source release on consumer drop. Existing trailer rejection assertions remain at `crates/gateway-s3/src/streaming/tests.rs:507` (§14.5 Write-path DoS / resource exhaustion; §14.6–14.7 abuse-case verification and torn-write coverage).
- `crates/gateway-s3/Cargo.toml:40` and the matching lockfile change remove a dependency; no dependency, feature, build script, or CI action is added. The living architecture records the strengthened body-completion and cancellation contract at `docs/design/architecture/05-building-block-view.md:137`; no changed asset or trust boundary requires a threat-model correction (§14.5 Supply-chain compromise; §14.2 trust boundaries).

Read-only review; no builds or tests run. Frozen evidence reports CI passing and all five new tests green, with four failing assertions and one passing control before the fix. Diff coverage was not measured because the patch did not apply to the gate's origin/main. The frozen batch review's timeout findings concern the front-door body deadline explicitly deferred to #1191 in the brief; they are not re-raised here under the standing deferral rule.
<!-- pdca:leaf-complete -->

## 6. NEEDS-HUMAN — items the human must clear before sign-off
- [ ] C3 Change — Approve the broader trailer transport-error response or narrow its scope — the shared error conversion also changes signed/unsigned `-TRAILER` transport failures to `400 IncompleteBody`, although trailer behavior is excluded (target/crates/gateway-s3/src/streaming.rs:372; target/crates/gateway-s3/src/error.rs:260; brief.md:90).
- [ ] T4 Contribution — Confirm affected-path prior art across merged and closed/rejected work — the brief records a path-based search, but this artifact-only checkout has one synthetic commit and no remote, so that history cannot be independently corroborated (brief.md:117; reviewer-state.log:7; reviewer-state.log:19).
- [ ] Validation — fitness-to-purpose — Decide whether the demonstrated completeness and cancellation guarantees satisfy #1192's intended use, and clear applicable project human-only checks — `INTEGRATION.md` §4 was not supplied or present in the target (brief.md:67; reviewer-state.log:48).
- [ ] `crates/gateway-s3/src/streaming.rs:485`: the gating T4 row is red. Its three "blocking" findings are really one: the new wait after the terminator has no deadline. The brief deliberately puts that deadline out of scope and assigns it to #1191. On substance this adds no new problem: a client can already stall forever mid-chunk, because `axum::serve` runs with no body timeout (`crates/gateway-s3/src/lib.rs:303`). But the patch never records the deferral in the code. `grep 1191 crates/gateway-s3/src` finds nothing, so under the rubric's reviewer protocol the finding is not settled and T4 stays red. Fix: add a `// deferred: #1191` marker at `:485`, and mention the unbounded wait in the module doc's *Where the body ends* section (`:36-43`).
- [ ] `crates/gateway-s3/src/streaming.rs:269-271` (`Decoding::poll_next`), against the claim at `:221-223` ("the stream ends cleanly only once the transport has ended"): a closed channel is reported as a clean end, however the reader task ended. Concrete case (my probe P2): a source that yields one complete, well-formed signed framing and then panics on its next poll (inside `expect_transport_end`). The consumer gets all 300 bytes and then `None`. Through PutObject, `DeclaredLengthSource` sees `seen == declared` and returns `None` (`crates/server/src/lib.rs:1004-1011`), so the object commits even though the transport end was never seen. The base behaves the same way (P2 gives a clean end there too), and I found no client input that makes hyper's body panic, so the severity is low. But the patch now holds the `JoinHandle` (`:261-264`). When `rx` returns `None` it could poll `task` and turn a `JoinError` (panic or cancel) into an `Err`. That is the "where a decoded body may report its end" surface the brief puts in scope.
- [ ] `crates/gateway-s3/src/streaming.rs:372`: `IncompleteBody(err.to_string())` drops the transport error's cause chain. hyper 1.13 prints only its short description (hyper `src/error.rs:612-615`, e.g. "error reading a body from connection"), and axum-core 0.5.6 prints the same. The real I/O cause, such as `Connection reset by peer`, is only reachable through `source()`. Before the patch the raw error reached the error log, whose `CauseChain` prints every `source()` (`crates/gateway-s3/src/error.rs:73-85`). `StreamingError` has an empty `impl std::error::Error` (`streaming.rs:144`), so the log now stops at "the request body did not arrive whole: error reading a body from connection". Concrete case: a client that resets the connection mid-body loses its root cause from the operator's log. Fix: keep the original error as `source()`. The `PartialEq` derive on `StreamingError` (`:96`) is why a `String` was used, so this needs a small wrapper type or a dropped derive.
- [ ] `crates/gateway-s3/src/streaming.rs:372`: the mapping to `IncompleteBody` sits in the shared `fill_bounded`, so it applies to every framing at every position. A torn `-TRAILER` body (mid-chunk, mid-trailer, or after the trailer block) now answers `400 IncompleteBody`, where it answered `500 InternalError` before (the `_` arm at `crates/gateway-s3/src/error.rs:292`). The brief lists "the `-TRAILER` framings' behaviour" as out of scope, yet also asks the end rule to hold on every path. The change is consistent and probably wanted, but no test sends a source error through a `-TRAILER` framing (every new leg uses `trailer: None`), and the diff-coverage gate did not run. A torn signed or `UNSIGNED-PAYLOAD` PutObject still answers `500` (`dispatch.rs:319-341` passes the raw body straight through), so a torn aws-chunked PUT and a torn signed PUT now get different answers. The human should confirm both at sign-off, as the brief already asks for the progress-signal departure.
- [ ] `gate-logs/C4-diff-cov.log` / `docs/design/architecture/05-building-block-view.md:137`: the patch does not apply on the current `origin/main` (bundle is stale), so the red→green proof and CI ran on `f3bca219`, not on what will merge. The docs hunk rewrites a whole one-line paragraph that the parallel sibling #1193 probably also edits; I could not confirm which hunk conflicts. Fix: rebase, then re-run C4-verify and diff coverage.
- [ ] `crates/gateway-s3/src/streaming.rs:372`: Preserve the transport error's cause chain. Replacing the original `BoxError` with `IncompleteBody(err.to_string())` discards every nested cause, and `StreamingError` exposes no `source()` (`crates/gateway-s3/src/streaming.rs:144`). Consequently, the existing `cause_chain` logging at `crates/gateway-s3/src/error.rs:155` becomes empty for these failures; a layered body error whose diagnosis lives in its source now loses that diagnosis. Retain the original error as the source while keeping the generic `400 IncompleteBody` response, and verify that a nested cause survives decoding.
- [ ] C5 surviving mutants on the bundle diff (cargo mutants --in-diff) NEVER RAN — deferred to the settled round, which did not run on this patch; `pdca run <id>` runs it
- [ ] T4 batched multi-pass rubric review (3x codex, union, triaged) FAILED (gating) — review-branch: 3 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_1192/review-
- [ ] **The acceptance cases do not prove the promised wait for transport completion.** `brief.md:77-78` promises that a client which has sent its aws-chunked terminator but still owes declared bytes "waits" while its connection stays open. A–C (`brief.md:28-38`) specify final outcomes only: B immediately half-closes, and C supplies the complete body. D drops the consumer mid-chunk (`brief.md:39-43`). None requires observing the post-terminator pending state. A decoder that mistakes temporary unavailability for an incomplete body could satisfy those cases yet violate the promised behavior. The distinction matters at `crates/gateway-s3/src/streaming.rs:309-321`, where awaiting the source, receiving an error, and receiving EOF are separate outcomes. Revise the criterion to include a controlled source held pending after the terminator, with the consumer still alive, and assert that neither success nor failure is emitted until the source resolves. Also require no publication during that wait. This tests the stated contract without adding the deferred body deadline.
- [ ] **The claimed reversal of the parent scope constraint cannot be checked from the supplied record.** `brief.md:109-110` says the "2026-12-10 sign-off" moved these faults here and lifted "single-PUT behaviour is out of scope"; `brief.md:99-104` relies on prior #669 artifacts to explain why another fix is needed. This run contains no `notes.json`, `sources/`, or `dependency-state.json`, and those prior artifacts are not among the supplied inputs. The target source confirms the present defects, but cannot establish that tracker decision or reveal qualifications attached to it. Include the relevant sign-off excerpt and attributable comment reference in the revised brief (or supply the missing tracker material). This is an evidence gap, not a finding that the scope reversal was unauthorized.

## 7. Proven / not proven
- Proven by which oracle: gates overall = fail (stub oracles).
- Unproven / needs manual run: anything flagged in §6.

## 8. Ready-to-ship attachments
- patch.diff
- tracker-comment.md     (ALWAYS, every tracker item)
- build-notes.md         (builder rationale — for the human, not the reviewer)

## 9. Check sign-off                     ← human completes Check here
- Disposition confirmed / overridden:
- Outcome: iterated-to-Do
- Iteration delta (if iterating): Auto-iterate (round 1): rebuilding for the implementation-level findings — T4 Contribution — Confirm affected-path prior art across merged and closed/rejected work — the brief records a path-based search, but this artifact-only checkout has one synthetic commit and no remote, so that history cannot be independently corroborated (brief.md:117; reviewer-state.log:7; reviewer-state.log:19).; `crates/gateway-s3/src/streaming.rs:485`: the gating T4 row is red. Its three "blocking" findings are really one: the new wait after the terminator has no deadline. The brief deliberately puts that deadline out of scope and assigns it to #1191. On substance this adds no new problem: a client can already stall forever mid-chunk, because `axum::serve` runs with no body timeout (`crates/gateway-s3/src/lib.rs:303`). But the patch never records the deferral in the code. `grep 1191 crates/gateway-s3/src` finds nothing, so under the rubric's reviewer protocol the finding is not settled and T4 stays red. Fix: add a `// deferred: #1191` marker at `:485`, and mention the unbounded wait in the module doc's *Where the body ends* section (`:36-43`).; `crates/gateway-s3/src/streaming.rs:269-271` (`Decoding::poll_next`), against the claim at `:221-223` ("the stream ends cleanly only once the transport has ended"): a closed channel is reported as a clean end, however the reader task ended. Concrete case (my probe P2): a source that yields one complete, well-formed signed framing and then panics on its next poll (inside `expect_transport_end`). The consumer gets all 300 bytes and then `None`. Through PutObject, `DeclaredLengthSource` sees `seen == declared` and returns `None` (`crates/server/src/lib.rs:1004-1011`), so the object commits even though the transport end was never seen. The base behaves the same way (P2 gives a clean end there too), and I found no client input that makes hyper's body panic, so the severity is low. But the patch now holds the `JoinHandle` (`:261-264`). When `rx` returns `None` it could poll `task` and turn a `JoinError` (panic or cancel) into an `Err`. That is the "where a decoded body may report its end" surface the brief puts in scope.; `crates/gateway-s3/src/streaming.rs:372`: `IncompleteBody(err.to_string())` drops the transport error's cause chain. hyper 1.13 prints only its short description (hyper `src/error.rs:612-615`, e.g. "error reading a body from connection"), and axum-core 0.5.6 prints the same. The real I/O cause, such as `Connection reset by peer`, is only reachable through `source()`. Before the patch the raw error reached the error log, whose `CauseChain` prints every `source()` (`crates/gateway-s3/src/error.rs:73-85`). `StreamingError` has an empty `impl std::error::Error` (`streaming.rs:144`), so the log now stops at "the request body did not arrive whole: error reading a body from connection". Concrete case: a client that resets the connection mid-body loses its root cause from the operator's log. Fix: keep the original error as `source()`. The `PartialEq` derive on `StreamingError` (`:96`) is why a `String` was used, so this needs a small wrapper type or a dropped derive.; `gate-logs/C4-diff-cov.log` / `docs/design/architecture/05-building-block-view.md:137`: the patch does not apply on the current `origin/main` (bundle is stale), so the red→green proof and CI ran on `f3bca219`, not on what will merge. The docs hunk rewrites a whole one-line paragraph that the parallel sibling #1193 probably also edits; I could not confirm which hunk conflicts. Fix: rebase, then re-run C4-verify and diff coverage.; `crates/gateway-s3/src/streaming.rs:372`: Preserve the transport error's cause chain. Replacing the original `BoxError` with `IncompleteBody(err.to_string())` discards every nested cause, and `StreamingError` exposes no `source()` (`crates/gateway-s3/src/streaming.rs:144`). Consequently, the existing `cause_chain` logging at `crates/gateway-s3/src/error.rs:155` becomes empty for these failures; a layered body error whose diagnosis lives in its source now loses that diagnosis. Retain the original error as the source while keeping the generic `400 IncompleteBody` response, and verify that a nested cause survives decoding.; T4 batched multi-pass rubric review (3x codex, union, triaged) FAILED (gating) — review-branch: 3 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_1192/review-. Deferred, not addressed here: 4 finding(s) that need human judgment, held in deferred-findings.json for the human at handover — not build work
- By / date: auto-iterate / 2026-12-10

## 10. Act candidates (hints for the next Act review)
- Plan advisory: 2 finding(s); brief revised: yes (plan-advisory-*.md)
- (empty is the common case)
