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
- T4 tikv feature compiles (crate + server selection arms): pass —     Finished `dev` profile [unoptimized + debuginfo] target(s) in 13.84s
- T5 Judgment: none — reviewer + human sign-off
- T5 judgment: → see §5.

## 5. Advisory review (artifact-only, decorrelated)
Reviewer ran without build-notes.md. Summary:

Review of #1192 — make aws-chunked completion follow the transport and release its reader with its consumer: implementation passes; prior-art corroboration and fitness-to-purpose remain human decisions.

| Item | Verdict | Basis |
|------|---------|-------|
| C1 Spec | PASS | Acceptance is falsifiable through exact S3 replies, publication checks, pending transport, and source release; the agreed child scope is explicit (`brief.md:23`, `brief.md:81`, `brief.md:126`). |
| C2 Reproduction (red pre-fix) | PASS | Independently stashing production changes while retaining the new test produced six assertion failures and one passing valid-body control, with no build failure (`reviewer-red.log:262`, `reviewer-red.log:317`). |
| C3 Change | PASS | The shared decoder addresses both scoped faults for all callers, with the necessary client-error classification and living architecture update; restored files match every patch blob (`crates/gateway-s3/src/streaming.rs:249`, `crates/gateway-s3/src/error.rs:263`, `docs/design/architecture/06-runtime-view.md:24`, `reviewer-state.log:21`). |
| C4 Verification (red→green) | PASS | Independent red→green succeeded: all seven new tests, 41 required server regressions, and 99 gateway tests pass; local validators also pass, with full CI and coverage supported by frozen logs (`reviewer-green.log:15`, `reviewer-green.log:40`, `reviewer-green.log:57`, `reviewer-green.log:74`, `reviewer-checks.log:137`, `gate-logs/C4-ci.log:5640`). |
| C5 Causal adequacy | PASS | Clean completion now requires transport EOF, and consumer ownership removes the detached-reader cause; no optional-capability probe masks the fault, and transport causes survive (`crates/gateway-s3/src/streaming.rs:254`, `crates/gateway-s3/src/streaming.rs:475`, `crates/gateway-s3/src/streaming.rs:623`, `crates/gateway-s3/src/streaming.rs:164`). |
| T1 Structure | PASS | The correction stays within the existing gateway seam, adds no task or shared mutable global, and preserves the public stream contract (`crates/gateway-s3/src/streaming.rs:233`, `crates/gateway-s3/src/streaming.rs:249`, `reviewer-checks.log:223`). |
| T2 Shape | PASS | A shared end check avoids divergent framing rules, and the separate source-bearing error preserves existing comparable parser errors; formatting and clippy pass (`crates/gateway-s3/src/streaming.rs:156`, `crates/gateway-s3/src/streaming.rs:613`, `reviewer-checks.log:5`, `reviewer-checks.log:218`). |
| T3 Runtime | PASS | Valid uploads remain prompt, incomplete uploads do not publish, and dropping pending or partially consumed decoding releases the source; bounded chunk buffering remains intact (`crates/server/tests/s3_aws_chunked_body_end.rs:372`, `crates/server/tests/s3_aws_chunked_body_end.rs:428`, `crates/server/tests/s3_aws_chunked_body_end.rs:501`, `crates/gateway-s3/src/streaming.rs:336`). |
| T4 Contribution | NEEDS-HUMAN | Corroborate the affected-path prior-art disposition across merged and closed/rejected work — the brief records that search, but this artifact-only target exposes one synthetic commit and no remote, so duplicate or previously rejected work cannot be independently excluded (`brief.md:117`, `reviewer-state.log:5`, `reviewer-state.log:8`, `reviewer-state.log:18`). |
| T5 Judgment | PASS | The former abort/join concurrency concern is removed with the task; 256 seeded transport/consumer schedules plus panic and cause-chain checks exercise the remaining lifecycle, and the deadline deferral is settled under the rubric (`crates/server/tests/s3_aws_chunked_body_end.rs:667`, `crates/server/tests/s3_aws_chunked_body_end.rs:777`, `crates/gateway-s3/src/streaming.rs:254`, `crates/gateway-s3/src/streaming.rs:474`, `AGENTS.md:215`). |
| Validation — fitness-to-purpose | NEEDS-HUMAN | Accept the demonstrated S3 completion and cancellation behavior as sufficient for #1192's agreed child scope — automated evidence establishes A–E, while the accepted exclusion of progress reporting remains part of the sign-off context (`brief.md:23`, `brief.md:126`, `reviewer-green.log:15`). |

No builder-fixable defect was identified. Source citations above are relative to `$PDCA_TARGET`; evidence and brief citations are relative to this review directory. The disposable target represents base `f3bca219dcfb3ea62eccba925e7c4ef96b1b9a8a`; after the stash/pop experiment, all six changed-file hashes match `patch.diff` (`reviewer-state.log:3`, `reviewer-state.log:21`). No implementation edits were made.

The independent runs establish the requested behavior through the real loopback gateway and public decoder. The pre-fix test compiled and failed on early completion, premature publication, source retention, panic-as-clean-end, and the seeded end rule. After restoration, `cargo test --offline --locked -p wyrd-server --test s3_aws_chunked_body_end --test s3_streaming_trailer --test s3_http_wire --test s3_put_object_ceiling` passed all 48 tests, and `cargo test --offline --locked -p wyrd-gateway-s3` passed 99 tests. These runs used build and temporary directories inside this sandbox (`reviewer-red.log:317`, `reviewer-green.log:15`, `reviewer-green.log:74`, `reviewer-checks.log:137`).

Independent validators passed: `typos`, `cargo fmt --all -- --check`, docs lint, gateway clippy with warnings denied, and `cargo xtask statics`, `blackbox-guard`, and `conformance`. The brief's named external dependency, `typos`, was present and exercised; no substitute was used (`brief.md:94`, `reviewer-checks.log:1`, `reviewer-checks.log:147`, `reviewer-checks.log:220`).

The remaining gate dispositions rely on the supplied captured output, not on treating an absent instance wrapper as a defect:

- **C4-ci — PASS from frozen evidence:** the log records spelling, docs lint/render, workspace fmt/clippy/build/tests, dependency checks, conformance, structural scans, and madsim checks ending successfully. The complete CI wrapper was not independently rerun (`gate-logs/C4-ci.log:11`, `gate-logs/C4-ci.log:4924`, `gate-logs/C4-ci.log:4986`, `gate-logs/C4-ci.log:5640`).
- **C4-diff-cov — PASS from frozen evidence:** 35 of 35 instrumentable changed lines executed; 74 other changed production lines were unscored. This is line coverage, not proof of every behavior (`gate-logs/C4-diff-cov.log:152`, `gate-logs/C4-diff-cov.log:165`).
- **T4-batch-review — PASS from frozen evidence:** three completed passes report no findings (`gate-logs/T4-batch-review.log:10`).
- **host-tikv — PASS from frozen evidence:** both real feature-enabled clippy commands completed; this supports compilation, not a live TiKV deployment claim (`gate-logs/host-tikv.log:2`, `gate-logs/host-tikv.log:111`, `gate-logs/host-tikv.log:210`).
- **T4-contribution — N/A:** publication artifacts are absent by design; their substantive audit must rerun at publish (`gate-logs/T4-contribution.log:10`). This deferred row is not a human finding.
- **C5-mutants — N/A this round:** `check-gates.json` schedules mutation analysis for the settled round and supplies no executed result; no mutation-resistance claim is made.

The outstanding prior-art decision is evidentiary, not an implementation defect. The brief identifies an affected-path search covering merged work and open/closed PRs, but the available path-filtered history returns only the synthetic base. `INTEGRATION.md` is absent from the supplied target, so no additional project-specific human-only list was available (`brief.md:117`, `reviewer-state.log:18`, `reviewer-state.log:27`). The #1191 body-deadline deferral is recorded in source and is not re-raised.

<!-- pdca:leaf-complete -->

### Advisory — adversary

# Adversarial review — issue #1192 (aws-chunked body end, reader lifetime)

Verdict: **could not refute the fix.** I re-ran the red→green proof myself and ran nine extra probes against the patched tree. None of them broke it. One scope item needs a human decision.

- NEEDS-HUMAN [human] — `crates/gateway-s3/src/streaming.rs:361` together with `crates/gateway-s3/src/error.rs:263`: the patch changes how the `-TRAILER` framings answer a torn body. The brief puts "the `-TRAILER` framings' behaviour" out of scope (`brief.md:89-90`). Concrete case, which I probed on both trees: a `STREAMING-UNSIGNED-PAYLOAD-TRAILER` PutObject whose `Content-Length` is 10 bytes more than its framing, after which the client half-closes. The base answers `500 InternalError`; the patch answers `400 IncompleteBody`. A tear in the middle of the body gives the same pair. Nothing in the patch pins this answer: leg B covers only the no-trailer framing. A torn plain signed PUT also still answers `500 InternalError` (I probed it). That body never reaches the decoder (`crates/gateway-s3/src/dispatch.rs:293-296`), so it falls to the `_` arm at `crates/gateway-s3/src/error.rs:295-299` and is logged at error level as "the gateway failed the request". So after this patch, the same client fault gets 400 or 500 depending on the payload mode. The change is arguably an improvement, and it follows from the shared `fill_bounded`. But it was not stated, and nothing tests it. The human should either accept it at sign-off (and have the builder add a `-TRAILER` torn-body test) or narrow the change to the no-trailer path.
- One claim in `check-gates.json` is wrong. The C4-verify row says "7 test(s) ran red". The frozen log (`gate-logs/C4-verify.log`) and my own re-run both show **6 failed, 1 passed** on the base. The test that passes is leg C, the guard the brief says is green on both trees. The proof is sound; only the gate's count is wrong. This comes from the harness, not the patch.
- I re-ran red→green myself in a scratch copy. With the patch, 7/7 pass. With `crates/gateway-s3` and `Cargo.lock` reverted to base, 6 fail by assertion, each at the property it is meant to catch:
  - `crates/server/tests/s3_aws_chunked_body_end.rs:357`: A gets `200`, not `400 InvalidRequest`.
  - `:393`: B is answered within its 1 s hold.
  - `:541`: in D, the source is still held after the stream is dropped.
  - `:583`: in E, the stream returns `Ok(None)` at the terminator.
  - `:697`: F gets a clean end.
  - `:844`: G seed 0 shows `Ended`.

  C passes on both trees. Legs A–C run the real `S3Gateway::serve` over the real `Gateway`, and D–G call the public `decode`. Only the client-side chunk signer is test code. If it diverged from the production verifier, C would fail with a 403; it could not pass by mistake.
- Refutation attempts that failed (each probe ran on the patched tree):
  1. **Keep-alive.** Two exact-length aws-chunked PUTs on one connection, without `connection: close`: each answers `200` within 5 s and GET round-trips. A fix that waited for the connection to close would fail here.
  2. **Inside HTTP `Transfer-Encoding: chunked`, terminator held.** I held the HTTP terminator for 1 s after the aws terminator: no answer, and GET gives `404`. After `0\r\n\r\n`, the PUT answers `200` and GET returns the bytes.
  3. **Inside HTTP chunked, extra bytes.** Bytes after the aws terminator get `400 InvalidRequest`, and the key stays `404`.
  4. **Empty frame.** An empty transport frame after the terminator, followed by a pending source, keeps the stream pending; the loop at `crates/gateway-s3/src/streaming.rs:624-628` handles it. The stream ends cleanly once the source ends.
  5. **Drop and panic.** The `unfold` at `streaming.rs:254-265` owns the `Decoder`, so dropping the stream drops the request body at once. A panicking source unwinds through the consumer and never gives a clean end, which closes the iteration-1 panic case.
  6. **Leases lapsing during the new wait.** With `Content-Length`, the wait after the terminator can only end in a refusal. With HTTP chunked, a long hold followed by a clean end reaches the lease-conditional commit (`crates/core/src/write.rs:265-269`, `:313-316`). That commit fails closed rather than publishing fragments the GC (garbage collector) already reclaimed. A stall before the terminator already hits the same case on the base.
  7. **Another seam implementer turning the 400 into a 500.** `crates/server/src/lib.rs:437` is the only production `put_object_streaming`, and `DeclaredLengthSource` passes the error through unchanged (`crates/server/src/lib.rs:999-1002`).
  8. **Multipart body check** (`crates/gateway-s3/src/multipart.rs:301-302`). Its buffered `iter` source ends right after the framing, so it inherits the end rule, as the brief's "every path" invariant requires.
  9. **Unchanged suites.** `s3_streaming_trailer`, `s3_http_wire` (including `streaming_interop`), `s3_put_object_ceiling`, `s3_multipart_sessions` and the 99 gateway-s3 unit tests all pass in `gate-logs/C4-ci.log`, and `typos` ran clean.
- Not raised, per the rubric:
  - The wait after the terminator has no deadline. It is deferred to #1191, with in-code markers at `streaming.rs:52`, `:474` and `:622`, so it counts as settled.
  - Iteration 2 asked for seeded Tier-0 coverage. That no longer applies: the patch removes the spawned task, so there is no new concurrent path. G is a seeded tokio test and does not claim to be DST (deterministic simulation).
- A trade-off, not a defect: removing the reader task also removes the overlap between verifying a chunk and writing it to the store. The per-chunk SHA-256 and HMAC (keyed hash) now run on the handler task (`streaming.rs:254-265`), one after another with `lease_write_chunk` (`crates/core/src/write.rs:585-611`). On the base they ran on their own task, up to 4 chunks ahead. I have no failing case and no benchmark, so I am only noting it.
<!-- pdca:leaf-complete -->

### Advisory — code-review

- No findings on either lens: no introduced correctness bugs or actionable reuse, simplification, or efficiency issues found. Reviewed consumer-owned decoding (`crates/gateway-s3/src/streaming.rs:254`), transport-error cause preservation (`crates/gateway-s3/src/streaming.rs:361`), shared end validation (`crates/gateway-s3/src/streaming.rs:623`), and the new regression assertions (`crates/server/tests/s3_aws_chunked_body_end.rs:339`, `crates/server/tests/s3_aws_chunked_body_end.rs:789`).

Validation used the frozen gate evidence; tests were not rerun. CI passed, including the existing decoder suites. The new suite passed all seven tests with the fix; six failed by assertion on the base. Diff coverage reported 35/35 instrumentable changed lines executed. The documented deadline deferral to #1191 remains settled.

<!-- pdca:leaf-complete -->

### Advisory — security-review

Assets: stored object bytes, metadata/namespace and commit-point integrity, gateway availability; boundaries: Internet → S3 gateway (L1) → storage/commit seam (§14.1–§14.2).

No security findings. This diff strengthens request-body validation and resource ownership; no weakened defence or missing abuse-case test was identified.

- `crates/gateway-s3/src/streaming.rs:249` makes the decoded stream own its source, releasing it on drop without a detached reader. `crates/gateway-s3/src/streaming.rs:475` requires transport completion after the terminator and rejects surplus bytes; signature verification and allocation bounds remain intact. These strengthen §14.5 “Write-path DoS / resource exhaustion” and “Torn write / half-commit observable.” `crates/gateway-s3/src/error.rs:263` returns a generic `IncompleteBody` response while preserving diagnostic causes server-side (§14.4 Gateway information disclosure).
- `crates/server/tests/s3_aws_chunked_body_end.rs:340` and `crates/server/tests/s3_aws_chunked_body_end.rs:372` assert refusal and preservation of absent/existing objects. The seeded campaign at `crates/server/tests/s3_aws_chunked_body_end.rs:789` covers transport completion, extra bytes, faults and consumer drop (§14.6–§14.7). Frozen C4 evidence records all seven new tests passing, six assertion failures without the fix, and passing existing signature, trailer and size-limit regressions. No builds or tests were run for this review.
- `crates/gateway-s3/Cargo.toml:39` and the lockfile remove the gateway's `tokio-stream` dependency without adding dependencies or features (§14.5 “Supply-chain compromise”). `docs/design/architecture/06-runtime-view.md:24` documents the strengthened completion and ownership rules; the existing threat-model boundaries remain accurate (§14.2, §14.5).

<!-- pdca:leaf-complete -->

## 6. NEEDS-HUMAN — items the human must clear before sign-off
- [ ] T4 Contribution — Corroborate the affected-path prior-art disposition across merged and closed/rejected work — the brief records that search, but this artifact-only target exposes one synthetic commit and no remote, so duplicate or previously rejected work cannot be independently excluded (`brief.md:117`, `reviewer-state.log:5`, `reviewer-state.log:8`, `reviewer-state.log:18`).
- [ ] Validation — fitness-to-purpose — Accept the demonstrated S3 completion and cancellation behavior as sufficient for #1192's agreed child scope — automated evidence establishes A–E, while the accepted exclusion of progress reporting remains part of the sign-off context (`brief.md:23`, `brief.md:126`, `reviewer-green.log:15`).
- [ ] `crates/gateway-s3/src/streaming.rs:361` together with `crates/gateway-s3/src/error.rs:263`: the patch changes how the `-TRAILER` framings answer a torn body. The brief puts "the `-TRAILER` framings' behaviour" out of scope (`brief.md:89-90`). Concrete case, which I probed on both trees: a `STREAMING-UNSIGNED-PAYLOAD-TRAILER` PutObject whose `Content-Length` is 10 bytes more than its framing, after which the client half-closes. The base answers `500 InternalError`; the patch answers `400 IncompleteBody`. A tear in the middle of the body gives the same pair. Nothing in the patch pins this answer: leg B covers only the no-trailer framing. A torn plain signed PUT also still answers `500 InternalError` (I probed it). That body never reaches the decoder (`crates/gateway-s3/src/dispatch.rs:293-296`), so it falls to the `_` arm at `crates/gateway-s3/src/error.rs:295-299` and is logged at error level as "the gateway failed the request". So after this patch, the same client fault gets 400 or 500 depending on the payload mode. The change is arguably an improvement, and it follows from the shared `fill_bounded`. But it was not stated, and nothing tests it. The human should either accept it at sign-off (and have the builder add a `-TRAILER` torn-body test) or narrow the change to the no-trailer path.
- [ ] C5 surviving mutants on the bundle diff (cargo mutants --in-diff) NEVER RAN — deferred to the settled round, which did not run on this patch; `pdca run <id>` runs it
- [ ] **The acceptance cases do not prove the promised wait for transport completion.** `brief.md:77-78` promises that a client which has sent its aws-chunked terminator but still owes declared bytes "waits" while its connection stays open. A–C (`brief.md:28-38`) specify final outcomes only: B immediately half-closes, and C supplies the complete body. D drops the consumer mid-chunk (`brief.md:39-43`). None requires observing the post-terminator pending state. A decoder that mistakes temporary unavailability for an incomplete body could satisfy those cases yet violate the promised behavior. The distinction matters at `crates/gateway-s3/src/streaming.rs:309-321`, where awaiting the source, receiving an error, and receiving EOF are separate outcomes. Revise the criterion to include a controlled source held pending after the terminator, with the consumer still alive, and assert that neither success nor failure is emitted until the source resolves. Also require no publication during that wait. This tests the stated contract without adding the deferred body deadline.
- [ ] **The claimed reversal of the parent scope constraint cannot be checked from the supplied record.** `brief.md:109-110` says the "2026-12-10 sign-off" moved these faults here and lifted "single-PUT behaviour is out of scope"; `brief.md:99-104` relies on prior #669 artifacts to explain why another fix is needed. This run contains no `notes.json`, `sources/`, or `dependency-state.json`, and those prior artifacts are not among the supplied inputs. The target source confirms the present defects, but cannot establish that tracker decision or reveal qualifications attached to it. Include the relevant sign-off excerpt and attributable comment reference in the revised brief (or supply the missing tracker material). This is an evidence gap, not a finding that the scope reversal was unauthorized.
- [ ] C3 Change — Approve the broader trailer transport-error response or narrow its scope — the shared error conversion also changes signed/unsigned `-TRAILER` transport failures to `400 IncompleteBody`, although trailer behavior is excluded (target/crates/gateway-s3/src/streaming.rs:372; target/crates/gateway-s3/src/error.rs:260; brief.md:90).
- [ ] `crates/gateway-s3/src/streaming.rs:372`: the mapping to `IncompleteBody` sits in the shared `fill_bounded`, so it applies to every framing at every position. A torn `-TRAILER` body (mid-chunk, mid-trailer, or after the trailer block) now answers `400 IncompleteBody`, where it answered `500 InternalError` before (the `_` arm at `crates/gateway-s3/src/error.rs:292`). The brief lists "the `-TRAILER` framings' behaviour" as out of scope, yet also asks the end rule to hold on every path. The change is consistent and probably wanted, but no test sends a source error through a `-TRAILER` framing (every new leg uses `trailer: None`), and the diff-coverage gate did not run. A torn signed or `UNSIGNED-PAYLOAD` PutObject still answers `500` (`dispatch.rs:319-341` passes the raw body straight through), so a torn aws-chunked PUT and a torn signed PUT now get different answers. The human should confirm both at sign-off, as the brief already asks for the progress-signal departure.
- [ ] `gate-logs/T4-batch-review.log` (the only gating red), against `crates/server/tests/s3_aws_chunked_body_end.rs:480`. Both "blocking" findings are the same one: the abort/join lifecycle lacks "seeded Tier-0 DST coverage" under the *Test fidelity* rubric class. Meeting that is not possible inside this brief. `crates/dst/Cargo.toml:19-65` has no `wyrd-gateway-s3` or `wyrd-server` dependency, so no DST harness reaches this decoder today. The spawned reader is not new either: the base already spawned it (brief `streaming.rs:204`; now `:256`). The patch changes who owns an existing task; it does not add a new concurrent path. Satisfying the finding means building a madsim harness for the S3 gateway, outside the brief's decoder-only Scope. A human should either record a decline with a tracking issue (the rubric's "Out of scope: decline-with-issue-reference") or widen the scope. Rebuilding the patch will not turn this row green.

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
- Iteration delta (if iterating): Auto-iterate (round 3): rebuilding for the implementation-level findings — T4 Contribution — Corroborate the affected-path prior-art disposition across merged and closed/rejected work — the brief records that search, but this artifact-only target exposes one synthetic commit and no remote, so duplicate or previously rejected work cannot be independently excluded (`brief.md:117`, `reviewer-state.log:5`, `reviewer-state.log:8`, `reviewer-state.log:18`).. Deferred, not addressed here: 3 finding(s) that need human judgment, held in deferred-findings.json for the human at handover — not build work
- By / date: auto-iterate / 2026-12-10

## 10. Act candidates (hints for the next Act review)
- Plan advisory: 2 finding(s); brief revised: yes (plan-advisory-*.md)
- (empty is the common case)
