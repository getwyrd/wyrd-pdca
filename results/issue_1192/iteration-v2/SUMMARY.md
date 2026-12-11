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
- C4 per-fix red->green: this patch's test red pre-fix, green post-fix: pass — run-verify.sh: PASS — red without the fix, green with it (6 test(s) ran red).
- C4 diff coverage: changed lines executed by the patch's tests: pass — diff coverage 97.8% — 44 of 45 instrumentable changed lines executed (floor 80%); 45 of 137 changed lines were instrumen
- C5 surviving mutants on the bundle diff (cargo mutants --in-diff): pending — deferred to the settled round (rounds = "settled")

## 4. Conformance (Check — stack)
- T1 Structure: none — (no gate configured)
- T2 Shape: none — (no gate configured)
- T3 Runtime: none — (no gate configured)
- T4 batched multi-pass rubric review (3x codex, union, triaged): fail — review-branch: 2 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_1192/review-
- T4 contribution artifacts complete (user-impact opener + tracker id in both): deferred — pr-description.md not drafted yet — the substantive T4 audit of the contribution artifacts runs at publish
- T4 tikv feature compiles (crate + server selection arms): pass —     Finished `dev` profile [unoptimized + debuginfo] target(s) in 13.93s
- T5 Judgment: none — reviewer + human sign-off
- T5 judgment: → see §5.

## 5. Advisory review (artifact-only, decorrelated)
Reviewer ran without build-notes.md. Summary:

The #1192 fix for premature `aws-chunked` completion and orphaned decoder readers passes independent red→green verification; seeded reader-lifecycle coverage remains missing.

| Item | Verdict | Basis |
|------|---------|-------|
| C1 Spec | PASS | Premature publication and retained request bodies have falsifiable acceptance criteria through the real PUT path and public decoder; the deadline boundary is explicit (`brief.md:23`, `brief.md:81`). |
| C2 Reproduction (red pre-fix) | PASS | Stashing production changes while retaining the unchanged test reproduces five assertion failures, with the well-formed control passing; neither compilation nor environment failure supplied the red (`reviewer-red-green.log:10`, `reviewer-red-green.log:56`). |
| C3 Change | PASS | The correction reaches shared decoder consumers, preserves transport diagnoses, and documents the observable HTTP contract within the agreed scope (`crates/gateway-s3/src/streaming.rs:248`, `crates/gateway-s3/src/error.rs:263`, `docs/design/architecture/06-runtime-view.md:24`). |
| C4 Verification (red→green) | PASS | Restoring the patch gives 6/6 passing tests; the required existing server suites give 41 passes and gateway tests give 99 passes, with scanner and Clippy reruns clean (`reviewer-red-green.log:92`, `reviewer-regression.log:27`, `reviewer-regression.log:44`, `reviewer-regression.log:61`, `reviewer-regression.log:190`, `reviewer-regression.log:270`, `reviewer-scanners.log:1`). |
| C5 Causal adequacy | PASS | The observed failures trace to premature EOF and detached reader ownership; transport completion and reader success now govern clean completion, with no capability probe masking a load-time cause (`crates/gateway-s3/src/streaming.rs:304`, `crates/gateway-s3/src/streaming.rs:317`, `crates/gateway-s3/src/streaming.rs:532`). |
| T1 Structure | PASS | Ownership and framing remain in the shared gateway decoder, with concrete stores confined to the integration fixture and no new dependency direction (`crates/gateway-s3/src/streaming.rs:295`, `crates/gateway-s3/Cargo.toml:11`, `crates/server/tests/s3_aws_chunked_body_end.rs:62`). |
| T2 Shape | PASS | The public decode contract remains compatible with the base; the private task owner and separate source-carrying error keep lifecycle and diagnosis explicit (`crates/gateway-s3/src/streaming.rs:158`, `crates/gateway-s3/src/streaming.rs:248`, `crates/gateway-s3/src/streaming.rs:295`). |
| T3 Runtime | PASS | Exercised cases preserve prior objects, wait for transport completion, release a pending source on consumer drop, and reject reader failure; bounded buffering remains, and the deadline deferral is settled under #1191 (`crates/server/tests/s3_aws_chunked_body_end.rs:341`, `crates/server/tests/s3_aws_chunked_body_end.rs:373`, `crates/gateway-s3/src/streaming.rs:255`, `crates/gateway-s3/src/streaming.rs:531`). |
| T4 Contribution | NEEDS-HUMAN | Corroborate the affected-path prior-art disposition across merged and closed/rejected work — the brief records a path-based search, but the supplied history contains only one synthetic commit and no remote, so that conclusion cannot be independently established here (`brief.md:117`, `reviewer-state.log:7`, `reviewer-state.log:12`). |
| T5 Judgment | NEEDS-HUMAN [impl] | Add seeded Tier-0 coverage of reader cancellation and completion interleavings — ordinary Tokio tests leave the new abort/join lifecycle outside the mandatory concurrency coverage rule (`AGENTS.md:203`, `crates/gateway-s3/src/streaming.rs:304`, `crates/server/tests/s3_aws_chunked_body_end.rs:480`, `crates/server/tests/s3_aws_chunked_body_end.rs:629`). |
| Validation — fitness-to-purpose | NEEDS-HUMAN | Decide whether the demonstrated PUT and decoder behavior is sufficient for this shared-decoder prerequisite — automated acceptance checks establish the specified outcomes, while fitness for the intended rollout remains a human judgment; the accepted split excludes progress reporting (`brief.md:97`, `brief.md:126`, `reviewer-red-green.log:92`). |

Source citations resolve against `$PDCA_TARGET`; evidence citations resolve in this review directory. The supplied target identifies its base as `f3bca219dcfb3ea62eccba925e7c4ef96b1b9a8a` in synthetic commit `0a8d881`. Reverse-application validation succeeds, and the stash cycle restored the tracked diff and new test byte-for-byte; no reviewer source changes remain (`reviewer-state.log:5`, `reviewer-state.log:15`, `reviewer-state.log:23`).

**One implementation finding remains.** The two findings in the frozen batch-review log describe the same missing seeded coverage (`gate-logs/T4-batch-review.log:13`). Independent inspection confirms that D, E and F use ordinary `#[tokio::test]` runtimes, and a search of `crates/dst` finds no decoder coverage (`reviewer-state.log:27`); its manifest also has no gateway decoder dependency (`crates/dst/Cargo.toml:19`). Exercise the actual decoder under a seeded harness across cancellation while a read is pending, cancellation under channel backpressure, and reader completion/failure. Assert source release and no successful end after reader failure. This is a test-fidelity gap, not an observed runtime regression; it is routed once through T5.

**The behavioral proof is independently reproduced.** The pre-fix run compiled and produced five failing tests out of six; the restored run passed all six. This confirms exact malformed/incomplete responses, preservation of absent and existing keys, prompt valid uploads, cancellation, delayed transport completion, nested error causes, and reader failure. The three existing server suites and the gateway suite also pass unchanged. The declared external dependency, `typos`, was present and executed successfully (`brief.md:94`, `reviewer-scanners.log:5`).

**Frozen gate evidence has bounded conclusions.** Instance-scoped wrappers were assessed from their captured logs; the scoped commands above were rerun directly in the disposable target.

- **C4-ci — PASS from captured evidence:** the log shows actual spelling/docs checks, formatting, Clippy, build, workspace tests, dependency checks and the existing DST suite, ending in success (`gate-logs/C4-ci.log:11`, `gate-logs/C4-ci.log:4924`, `gate-logs/C4-ci.log:5230`, `gate-logs/C4-ci.log:5640`). This is not a claim that the full CI orchestration was independently rerun.
- **C4-verify — PASS, independently corroborated:** the captured result is six tests executed on the red leg, of which five failed; its summary must not be read as six failing tests (`gate-logs/C4-verify.log:63`, `reviewer-red-green.log:56`).
- **C4-diff-cov — PASS from captured evidence:** 44 of 45 instrumentable changed lines executed (97.8%); 92 other changed production lines were unscored. This does not establish seeded scheduling coverage (`gate-logs/C4-diff-cov.log:165`, `gate-logs/C4-diff-cov.log:179`).
- **host-tikv — PASS from captured evidence:** both requested feature-specific Clippy invocations compiled successfully; this gate supplies compile evidence, not a live TiKV service test (`gate-logs/host-tikv.log:2`, `gate-logs/host-tikv.log:210`).
- **T4-batch-review — FAIL as recorded:** its two reports consolidate into the single grounded T5 test-fidelity finding above (`gate-logs/T4-batch-review.log:13`).
- **T4-contribution — N/A at Check:** contribution artifacts are intentionally drafted later; substantive auditing is owed at publish, not to a human clearing a missing-artifact finding (`gate-logs/T4-contribution.log:10`).
- **C5-mutants — pending:** the input explicitly schedules mutation analysis for the settled round; no mutation result is asserted here (`check-gates.json:67`).

The previous cause-chain and reader-panic concerns are addressed and exercised (`crates/server/tests/s3_aws_chunked_body_end.rs:584`, `crates/server/tests/s3_aws_chunked_body_end.rs:651`). The unbounded body wait is explicitly tracked in #1191 and is not re-raised (`crates/gateway-s3/src/streaming.rs:531`, `AGENTS.md:215`). No `INTEGRATION.md` is present in the supplied target, so no additional project-specific human-only checklist is asserted (`reviewer-state.log:29`). This report is advisory; it does not change the recorded gate results or gate acceptance.

<!-- pdca:leaf-complete -->

### Advisory — adversary

# Adversarial review — #1192 (aws-chunked body end, reader owned by its consumer)

**Verdict: I could not refute the fix.** I re-ran the red→green proof myself and added five probes aimed at breaking it. All of them behave correctly. The only open item is the gating T4 red. It asks for DST (deterministic simulation) coverage that no harness in the repo can provide today, so it is a scope decision for a human, not a defect in the patch.

## The evidence — re-run, not taken on trust

- **Red→green reproduced independently** on a scratch copy of `$PDCA_TARGET`. With the fix, `cargo test -p wyrd-server --test s3_aws_chunked_body_end`: 6/6 pass. After reverting only the production files (`Cargo.lock`, `crates/gateway-s3/{Cargo.toml,src/error.rs,src/streaming.rs}`, docs) and keeping the test, A, B, D, E and F fail **by assertion**: `crates/server/tests/s3_aws_chunked_body_end.rs:353` (`(200, None)` vs `(400, InvalidRequest)`), `:389` (answered inside the 1 s hold), `:507` (source never dropped), `:547` (`Ok(None)` at the terminator), `:651` (clean `None` after a panicking reader). C is green on both, as the brief intends. This matches `gate-logs/C4-verify.log`.
- **The tests use the production path.** A–C drive `S3Gateway::serve` over loopback, which runs the real router, SigV4 check, `streaming::decode` (`crates/gateway-s3/src/dispatch.rs:293-305`) and `Gateway::put_object_streaming` with `DeclaredLengthSource` (`crates/server/src/lib.rs:1003-1010`). D–F call the public `decode`. The only re-implementation is the client-side chunk signer, and it cannot hide a decoder defect: C would fail if it disagreed with the server's verifier.
- **Could B pass for the wrong reason?** `IncompleteBody` is also the code for `GatewayError::LengthMismatch` (`crates/gateway-s3/src/error.rs:290-294`). But a decoder that turned the short transport into a clean end would give `seen == declared` and a `200`. A decoder that passed the raw hyper error through would give `500` (my P1 on the base: `500 InternalError`). So B's `400 IncompleteBody` can only come from the new mapping at `streaming.rs:418` → `error.rs:263-269`.
- Not a finding, but `check-gates.json`'s C4-verify line says "6 test(s) ran red". The log shows 5 red plus the C guard green. This is the harness's wording, not something the builder claimed.

## The fix — refutation attempts (all failed to break it)

- **Trailing bytes sent late, in a separate write** (P2): framing, a 300 ms pause, then `extra`, all inside `Content-Length` → `400 InvalidRequest`, key unwritten (base: `200`). The wait at `crates/gateway-s3/src/streaming.rs:680-690` catches bytes in a later frame, not only those in the same read.
- **Keep-alive pipelining** (P3): a well-formed PUT with no `connection: close`, followed by a GET of the same key in one TCP write → both answered, PUT `200`. The wait for the transport's end stops at the `Content-Length` boundary, not at connection close, so pooled SDK connections do not stall.
- **`Transfer-Encoding: chunked` carrying the aws-chunked body** (P4) → `200` within 5 s.
- **Polling after the end** (P5) → `None`. `Flatten` never re-polls `Decoding` once it has ended, which is why `streaming.rs:309` is the one line diff coverage misses. That line is harmless defensive code.
- **Reader panics or is cancelled** (by reading `streaming.rs:304-314`): queued items drain first, then a closed channel waits on the `JoinHandle`, and a `JoinError` becomes an error item (`500` via the `_` arm at `error.rs:295-299`), never a clean end. Abort on drop (`:317-323`) is a no-op on a finished task. No ordering hole found.
- **Every caller inherits the fix**: the multipart body check (`crates/gateway-s3/src/multipart.rs:301-307`) feeds `decode` a one-item in-memory stream that ends, so trailing bytes there are now refused too, and the wait cannot hang.
- The post-terminator wait has no deadline. It is marked `deferred: #1191` at `streaming.rs:531` and `:679` and in the module doc at `:45-50`. Under the rubric's reviewer protocol that is settled, so I do not raise it.

## Where a claim goes further than the tests

- `crates/gateway-s3/src/streaming.rs:418`: the patch maps **every** source error to `IncompleteBody`, not only a failure after the terminator. That covers a mid-chunk disconnect and the `-TRAILER` framings too. My P1 (client half-closes mid-chunk) goes from `500 InternalError` at `error` level on the base to `400 IncompleteBody` at `warn` (`error.rs:128-158`) with the fix. This is in scope under the brief ("errors the decoder reports"). It is described in `docs/design/architecture/06-runtime-view.md:24` and is an improvement, since a client hang-up should not page the operator as a gateway failure. But no test in the patch pins the mid-chunk or `-TRAILER` case; leg B covers only the after-terminator case. I am not tagging this: it goes through the same line B already covers, so it is not worth a rebuild on its own. If Do iterates for another reason, a mid-chunk half-close leg would pin it cheaply.
- NEEDS-HUMAN [human] — `gate-logs/T4-batch-review.log` (the only gating red), against `crates/server/tests/s3_aws_chunked_body_end.rs:480`. Both "blocking" findings are the same one: the abort/join lifecycle lacks "seeded Tier-0 DST coverage" under the *Test fidelity* rubric class. Meeting that is not possible inside this brief. `crates/dst/Cargo.toml:19-65` has no `wyrd-gateway-s3` or `wyrd-server` dependency, so no DST harness reaches this decoder today. The spawned reader is not new either: the base already spawned it (brief `streaming.rs:204`; now `:256`). The patch changes who owns an existing task; it does not add a new concurrent path. Satisfying the finding means building a madsim harness for the S3 gateway, outside the brief's decoder-only Scope. A human should either record a decline with a tracking issue (the rubric's "Out of scope: decline-with-issue-reference") or widen the scope. Rebuilding the patch will not turn this row green.

<!-- pdca:leaf-complete -->

### Advisory — code-review

- NEEDS-HUMAN [impl] — `crates/server/tests/s3_aws_chunked_body_end.rs:480`, `:524`, `:629`: the new reader abort/join lifecycle (`crates/gateway-s3/src/streaming.rs:304`, `:317`) is covered only by ordinary Tokio tests with fixed timings. The diff adds no seeded Tier-0 coverage required by the rubric for new concurrent paths. Add a seeded regression exercising consumer drop while the reader is pending or backpressured, and reader completion/failure ordering; assert source release and that task failure cannot become a clean stream end. This is one coverage gap, reported twice in the frozen T4 batch-review log.

No additional production correctness defects or actionable reuse, simplification, or efficiency findings found. Reviewed the target source and frozen gate evidence; tests were not rerun. The request-body deadline remains explicitly deferred to #1191.

<!-- pdca:leaf-complete -->

### Advisory — security-review

Assets: bulk-data integrity, metadata/namespace and the commit point; boundaries: Internet clients → S3 gateway (L1) → storage write path (§14.1–§14.2).

- NEEDS-HUMAN [impl] — Missing seeded abuse-case coverage for the new reader lifecycle. `crates/gateway-s3/src/streaming.rs:304` joins the reader before reporting completion, and `crates/gateway-s3/src/streaming.rs:317` aborts it on consumer drop. Their regressions at `crates/server/tests/s3_aws_chunked_body_end.rs:480` and `crates/server/tests/s3_aws_chunked_body_end.rs:629` use ordinary Tokio tests; no seeded DST test exercises this lifecycle. §14.6 requires seed-reproducible abuse cases, and `AGENTS.md:203` requires Tier-0 coverage for new concurrent paths. Add seeded coverage for dropping the consumer while the source is pending and for reader failure before transport EOF, asserting source release and an error rather than clean completion. These protect §14.5 “Write-path DoS / resource exhaustion” and “Torn write / half-commit observable.” This is a coverage gap, also identified in the frozen T4 log; no runtime weakening was demonstrated.

No other security findings. The transport-end check at `crates/gateway-s3/src/streaming.rs:532` strengthens incomplete-body rejection while preserving signature verification, buffer bounds and trailer checks (§14.4 Gateway tampering; §14.5 external-principal impersonation and torn writes). The new response at `crates/gateway-s3/src/error.rs:263` exposes a fixed message while retaining the transport cause for existing logging (§14.4 Information disclosure). No dependency or CI trust expansion appears in the diff. The body-deadline deferral to #1191 at `crates/gateway-s3/src/streaming.rs:531` remains settled.

Reading-only review: no build or tests run. Frozen C4 evidence records all six new tests passing, five failing by assertion with the production fix reverted, and the existing decoder, trailer, HTTP-wire and PUT-ceiling suites passing. The new wire tests assert rejection and preservation of absent or existing objects (`crates/server/tests/s3_aws_chunked_body_end.rs:336`, `crates/server/tests/s3_aws_chunked_body_end.rs:368`; §14.6 interrupted writes).
<!-- pdca:leaf-complete -->

## 6. NEEDS-HUMAN — items the human must clear before sign-off
- [ ] T4 Contribution — Corroborate the affected-path prior-art disposition across merged and closed/rejected work — the brief records a path-based search, but the supplied history contains only one synthetic commit and no remote, so that conclusion cannot be independently established here (`brief.md:117`, `reviewer-state.log:7`, `reviewer-state.log:12`).
- [ ] T5 Judgment — Add seeded Tier-0 coverage of reader cancellation and completion interleavings — ordinary Tokio tests leave the new abort/join lifecycle outside the mandatory concurrency coverage rule (`AGENTS.md:203`, `crates/gateway-s3/src/streaming.rs:304`, `crates/server/tests/s3_aws_chunked_body_end.rs:480`, `crates/server/tests/s3_aws_chunked_body_end.rs:629`).
- [ ] Validation — fitness-to-purpose — Decide whether the demonstrated PUT and decoder behavior is sufficient for this shared-decoder prerequisite — automated acceptance checks establish the specified outcomes, while fitness for the intended rollout remains a human judgment; the accepted split excludes progress reporting (`brief.md:97`, `brief.md:126`, `reviewer-red-green.log:92`).
- [ ] `gate-logs/T4-batch-review.log` (the only gating red), against `crates/server/tests/s3_aws_chunked_body_end.rs:480`. Both "blocking" findings are the same one: the abort/join lifecycle lacks "seeded Tier-0 DST coverage" under the *Test fidelity* rubric class. Meeting that is not possible inside this brief. `crates/dst/Cargo.toml:19-65` has no `wyrd-gateway-s3` or `wyrd-server` dependency, so no DST harness reaches this decoder today. The spawned reader is not new either: the base already spawned it (brief `streaming.rs:204`; now `:256`). The patch changes who owns an existing task; it does not add a new concurrent path. Satisfying the finding means building a madsim harness for the S3 gateway, outside the brief's decoder-only Scope. A human should either record a decline with a tracking issue (the rubric's "Out of scope: decline-with-issue-reference") or widen the scope. Rebuilding the patch will not turn this row green.
- [ ] `crates/server/tests/s3_aws_chunked_body_end.rs:480`, `:524`, `:629`: the new reader abort/join lifecycle (`crates/gateway-s3/src/streaming.rs:304`, `:317`) is covered only by ordinary Tokio tests with fixed timings. The diff adds no seeded Tier-0 coverage required by the rubric for new concurrent paths. Add a seeded regression exercising consumer drop while the reader is pending or backpressured, and reader completion/failure ordering; assert source release and that task failure cannot become a clean stream end. This is one coverage gap, reported twice in the frozen T4 batch-review log.
- [ ] Missing seeded abuse-case coverage for the new reader lifecycle. `crates/gateway-s3/src/streaming.rs:304` joins the reader before reporting completion, and `crates/gateway-s3/src/streaming.rs:317` aborts it on consumer drop. Their regressions at `crates/server/tests/s3_aws_chunked_body_end.rs:480` and `crates/server/tests/s3_aws_chunked_body_end.rs:629` use ordinary Tokio tests; no seeded DST test exercises this lifecycle. §14.6 requires seed-reproducible abuse cases, and `AGENTS.md:203` requires Tier-0 coverage for new concurrent paths. Add seeded coverage for dropping the consumer while the source is pending and for reader failure before transport EOF, asserting source release and an error rather than clean completion. These protect §14.5 “Write-path DoS / resource exhaustion” and “Torn write / half-commit observable.” This is a coverage gap, also identified in the frozen T4 log; no runtime weakening was demonstrated.
- [ ] C5 surviving mutants on the bundle diff (cargo mutants --in-diff) NEVER RAN — deferred to the settled round, which did not run on this patch; `pdca run <id>` runs it
- [ ] T4 batched multi-pass rubric review (3x codex, union, triaged) FAILED (gating) — review-branch: 2 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_1192/review-
- [ ] **The acceptance cases do not prove the promised wait for transport completion.** `brief.md:77-78` promises that a client which has sent its aws-chunked terminator but still owes declared bytes "waits" while its connection stays open. A–C (`brief.md:28-38`) specify final outcomes only: B immediately half-closes, and C supplies the complete body. D drops the consumer mid-chunk (`brief.md:39-43`). None requires observing the post-terminator pending state. A decoder that mistakes temporary unavailability for an incomplete body could satisfy those cases yet violate the promised behavior. The distinction matters at `crates/gateway-s3/src/streaming.rs:309-321`, where awaiting the source, receiving an error, and receiving EOF are separate outcomes. Revise the criterion to include a controlled source held pending after the terminator, with the consumer still alive, and assert that neither success nor failure is emitted until the source resolves. Also require no publication during that wait. This tests the stated contract without adding the deferred body deadline.
- [ ] **The claimed reversal of the parent scope constraint cannot be checked from the supplied record.** `brief.md:109-110` says the "2026-12-10 sign-off" moved these faults here and lifted "single-PUT behaviour is out of scope"; `brief.md:99-104` relies on prior #669 artifacts to explain why another fix is needed. This run contains no `notes.json`, `sources/`, or `dependency-state.json`, and those prior artifacts are not among the supplied inputs. The target source confirms the present defects, but cannot establish that tracker decision or reveal qualifications attached to it. Include the relevant sign-off excerpt and attributable comment reference in the revised brief (or supply the missing tracker material). This is an evidence gap, not a finding that the scope reversal was unauthorized.
- [ ] C3 Change — Approve the broader trailer transport-error response or narrow its scope — the shared error conversion also changes signed/unsigned `-TRAILER` transport failures to `400 IncompleteBody`, although trailer behavior is excluded (target/crates/gateway-s3/src/streaming.rs:372; target/crates/gateway-s3/src/error.rs:260; brief.md:90).
- [ ] `crates/gateway-s3/src/streaming.rs:372`: the mapping to `IncompleteBody` sits in the shared `fill_bounded`, so it applies to every framing at every position. A torn `-TRAILER` body (mid-chunk, mid-trailer, or after the trailer block) now answers `400 IncompleteBody`, where it answered `500 InternalError` before (the `_` arm at `crates/gateway-s3/src/error.rs:292`). The brief lists "the `-TRAILER` framings' behaviour" as out of scope, yet also asks the end rule to hold on every path. The change is consistent and probably wanted, but no test sends a source error through a `-TRAILER` framing (every new leg uses `trailer: None`), and the diff-coverage gate did not run. A torn signed or `UNSIGNED-PAYLOAD` PutObject still answers `500` (`dispatch.rs:319-341` passes the raw body straight through), so a torn aws-chunked PUT and a torn signed PUT now get different answers. The human should confirm both at sign-off, as the brief already asks for the progress-signal departure.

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
- Iteration delta (if iterating): Auto-iterate (round 2): rebuilding for the implementation-level findings — T4 Contribution — Corroborate the affected-path prior-art disposition across merged and closed/rejected work — the brief records a path-based search, but the supplied history contains only one synthetic commit and no remote, so that conclusion cannot be independently established here (`brief.md:117`, `reviewer-state.log:7`, `reviewer-state.log:12`).; T5 Judgment — Add seeded Tier-0 coverage of reader cancellation and completion interleavings — ordinary Tokio tests leave the new abort/join lifecycle outside the mandatory concurrency coverage rule (`AGENTS.md:203`, `crates/gateway-s3/src/streaming.rs:304`, `crates/server/tests/s3_aws_chunked_body_end.rs:480`, `crates/server/tests/s3_aws_chunked_body_end.rs:629`).; `crates/server/tests/s3_aws_chunked_body_end.rs:480`, `:524`, `:629`: the new reader abort/join lifecycle (`crates/gateway-s3/src/streaming.rs:304`, `:317`) is covered only by ordinary Tokio tests with fixed timings. The diff adds no seeded Tier-0 coverage required by the rubric for new concurrent paths. Add a seeded regression exercising consumer drop while the reader is pending or backpressured, and reader completion/failure ordering; assert source release and that task failure cannot become a clean stream end. This is one coverage gap, reported twice in the frozen T4 batch-review log.; Missing seeded abuse-case coverage for the new reader lifecycle. `crates/gateway-s3/src/streaming.rs:304` joins the reader before reporting completion, and `crates/gateway-s3/src/streaming.rs:317` aborts it on consumer drop. Their regressions at `crates/server/tests/s3_aws_chunked_body_end.rs:480` and `crates/server/tests/s3_aws_chunked_body_end.rs:629` use ordinary Tokio tests; no seeded DST test exercises this lifecycle. §14.6 requires seed-reproducible abuse cases, and `AGENTS.md:203` requires Tier-0 coverage for new concurrent paths. Add seeded coverage for dropping the consumer while the source is pending and for reader failure before transport EOF, asserting source release and an error rather than clean completion. These protect §14.5 “Write-path DoS / resource exhaustion” and “Torn write / half-commit observable.” This is a coverage gap, also identified in the frozen T4 log; no runtime weakening was demonstrated.; T4 batched multi-pass rubric review (3x codex, union, triaged) FAILED (gating) — review-branch: 2 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_1192/review-. Deferred, not addressed here: 3 finding(s) that need human judgment, held in deferred-findings.json for the human at handover — not build work
- By / date: auto-iterate / 2026-12-10

## 10. Act candidates (hints for the next Act review)
- Plan advisory: 2 finding(s); brief revised: yes (plan-advisory-*.md)
- (empty is the common case)
