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
- T4 tikv feature compiles (crate + server selection arms): pass —     Finished `dev` profile [unoptimized + debuginfo] target(s) in 13.92s
- T5 Judgment: none — reviewer + human sign-off
- T5 judgment: → see §5.

## 5. Advisory review (artifact-only, decorrelated)
Reviewer ran without build-notes.md. Summary:

Review of #1192: make S3 `aws-chunked` acceptance wait for transport completion and release the reader with its consumer; independent red→green verification found no implementation defect.

| Item | Verdict | Basis |
|------|---------|-------|
| C1 Spec | PASS | The contract is falsifiable: exact refusal codes, preservation of existing objects, delayed publication, valid-body success and source release are specified; deadlines and progress reporting have explicit scope dispositions (`brief.md:23`, `brief.md:81`, `brief.md:123`). |
| C2 Reproduction (red pre-fix) | PASS | With tracked changes stashed and the added test retained, the base compiled and produced six assertion failures plus the valid-body pass, independently confirming both reported faults (`reviewer-red.log:262`, `reviewer-red.log:317`, `reviewer-stash.log:1`). |
| C3 Change | PASS | The change reaches shared-decoder callers without changing the gateway trait boundary, and the altered wire behavior is documented in the living architecture (`target/crates/gateway-s3/src/dispatch.rs:305`, `target/crates/gateway-s3/src/multipart.rs:302`, `target/docs/design/architecture/06-runtime-view.md:24`). |
| C4 Verification (red→green) | PASS | After restoring the patch, all seven new tests, 41 existing server regressions and 99 gateway tests passed independently; scanners and warning-denied Clippy also passed (`reviewer-green.log:15`, `reviewer-green.log:40`, `reviewer-green.log:57`, `reviewer-green.log:74`, `reviewer-gateway.log:126`, `reviewer-scanners.log:1`, `reviewer-clippy.log:223`). |
| C5 Causal adequacy | PASS | Premature completion and detached ownership are removed at their shared cause: transport completion controls success, and the consumer owns the decoder; no optional-capability probe or symptom guard was introduced (`target/crates/gateway-s3/src/streaming.rs:249`, `target/crates/gateway-s3/src/streaming.rs:475`, `target/crates/gateway-s3/src/streaming.rs:623`). |
| T1 Structure | PASS | Protocol validation remains within the existing S3 adapter, with one transport-end check shared by both framings and no new backend dependency (`target/crates/gateway-s3/src/streaming.rs:613`, `target/crates/gateway-s3/src/streaming.rs:623`, `target/crates/gateway-s3/Cargo.toml:23`). |
| T2 Shape | PASS | The public stream signature and incremental parsing contract remain compatible; transport failures retain their diagnostic cause while receiving the specified client response (`target/crates/gateway-s3/src/streaming.rs:233`, `target/crates/gateway-s3/src/streaming.rs:164`, `target/crates/gateway-s3/src/error.rs:263`). |
| T3 Runtime | PASS | Tests establish prompt valid-body completion, pending-source retention only while consumed, and release after consumer drop; bounded parsing remains in place and the deadline deferral is settled under #1191 (`target/crates/server/tests/s3_aws_chunked_body_end.rs:428`, `target/crates/server/tests/s3_aws_chunked_body_end.rs:501`, `target/crates/gateway-s3/src/streaming.rs:336`, `target/crates/gateway-s3/src/streaming.rs:474`). |
| T4 Contribution | NEEDS-HUMAN | Confirm the affected-path merged and closed/rejected prior-art disposition — the brief records that search, but the supplied history has one synthetic commit, no remote and no PR records, so duplicate or previously rejected work cannot be independently excluded (`brief.md:117`, `reviewer-prior-art.log:4`, `reviewer-prior-art.log:10`, `reviewer-prior-art.log:16`). |
| T5 Judgment | PASS | The tests exercise forbidden outcomes through the production router and decoder; 256 seeded delivery/poll sequences cover end, extra data, failure and drop, while the implementation eliminates the earlier spawned-task lifecycle (`target/crates/server/tests/s3_aws_chunked_body_end.rs:340`, `target/crates/server/tests/s3_aws_chunked_body_end.rs:777`, `target/crates/server/tests/s3_aws_chunked_body_end.rs:868`, `target/crates/gateway-s3/src/streaming.rs:254`). |
| Validation — fitness-to-purpose | NEEDS-HUMAN | Accept fitness for the intended clients and the #669 child’s purpose — the specified behavior is independently demonstrated, while whether this bounded fix suffices to close #1192 remains a sign-off decision (`brief.md:23`, `brief.md:97`, `brief.md:123`, `reviewer-green.log:15`). |

No implementation iteration is requested. The evidence supports the specified body-end and lifetime invariants; the outstanding decisions concern prior-art provenance and fitness-to-purpose.

Independent verification used the disposable target’s synthetic base `6374fc0`, identified as pre-fix `f3bca219dcfb3ea62eccba925e7c4ef96b1b9a8a`. `git stash push` retained the untracked regression test, and `git stash pop` restored the patch. The restored tree passes `git apply --reverse --check ../patch.diff` (`reviewer-state.log:7`, `reviewer-stash.log:1`, `reviewer-prior-art.log:13`). All source citations above were read in the supplied `target/`; no other checkout was consulted.

The independently executed commands, from `target/`, were:

- Pre-fix: `cargo test --offline --locked -p wyrd-server --test s3_aws_chunked_body_end` — one passed, six assertion failures.
- Post-fix: `cargo test --offline --locked -p wyrd-server --test s3_aws_chunked_body_end --test s3_streaming_trailer --test s3_http_wire --test s3_put_object_ceiling` and `cargo test --offline --locked -p wyrd-gateway-s3` — 147 tests passed in total.
- `cargo clippy --offline --locked -p wyrd-gateway-s3 -p wyrd-server --all-targets -- -D warnings`, `cargo fmt --all -- --check`, `typos`, `python3 docs/publishing/tools/lint_docs.py`, `git diff --check` and `cargo machete` — all passed. Cargo build output and temporary test storage were directed beneath this review sandbox. The brief’s external dependency, `typos`, was exercised directly (`reviewer-state.log:11`, `reviewer-scanners.log:1`).

The remaining gate adjudications use the frozen logs, rather than claiming independent full-gate reruns:

- **C4-ci — PASS:** captured output shows workspace Clippy/build/tests, dependency policy checks, conformance, statics and DST completing successfully (`gate-logs/C4-ci.log:32`, `gate-logs/C4-ci.log:4955`, `gate-logs/C4-ci.log:4978`, `gate-logs/C4-ci.log:5640`). Explicitly ignored external-service tests are not claimed as exercised.
- **C4-verify — PASS:** the frozen six-failure/one-pass base and seven-pass patched result agree with the independent rerun (`gate-logs/C4-verify.log:15`, `gate-logs/C4-verify.log:72`).
- **C4-diff-cov — PASS:** 35 of 35 instrumentable changed lines executed; 74 other changed lines were unscored. This is not a claim of coverage for every changed line (`gate-logs/C4-diff-cov.log:152`, `gate-logs/C4-diff-cov.log:165`).
- **T4-batch-review — PASS:** all three captured passes reported no findings; the combined result records zero blocking findings (`gate-logs/T4-batch-review.log:10`, `gate-logs/T4-batch-review.log:13`).
- **host-tikv — PASS:** both feature-enabled Clippy commands completed; this establishes compilation, not a live TiKV exercise (`gate-logs/host-tikv.log:2`, `gate-logs/host-tikv.log:111`, `gate-logs/host-tikv.log:210`).
- **T4-contribution — N/A:** publication artifacts are absent by design; the substantive audit must rerun at publish (`gate-logs/T4-contribution.log:10`).
- **C5-mutants — pending:** explicitly scheduled for the settled round; no mutation result is asserted or inferred from this bundle (`check-gates.json:66`). The C5 verdict above rests on the inspected causal change and the independent regressions.

The prior deadline finding remains settled by `deferred: #1191` (`target/crates/gateway-s3/src/streaming.rs:474`, `target/AGENTS.md:215`). The accepted #669 split excludes a decoder progress signal (`brief.md:123`, `brief.md:127`); that exclusion is carried forward for sign-off, without reopening it as a defect. The prior-art decision belongs at human sign-off: corroborate the affected-path merged and closed/rejected dispositions recorded in the brief, using repository history unavailable in this artifact-only bundle.

<!-- pdca:leaf-complete -->

### Advisory — adversary

# Adversarial review — #1192 (aws-chunked body ends where its transport ends)

**Bottom line: I tried to refute the fix and could not.** I re-ran the red→green proof myself and added five raw-socket probe tests. Every well-formed request I tried is still answered promptly, and every malformed one is refused with nothing written. One design point goes to the human (below). It does not block this patch.

## Finding for the human

- NEEDS-HUMAN [human] — `crates/gateway-s3/src/streaming.rs:361` together with `crates/gateway-s3/src/error.rs:263`: `decode` now wraps **every** source error as `IncompleteBody`, and the S3 `classify` matches that wrapper (a top-level downcast only) before it checks `GatewayError` (`error.rs:270`). The old doc promised "a source error propagates unchanged"; that promise is gone. Nothing fails today: PutObject's source yields only axum body errors (`crates/gateway-s3/src/dispatch.rs:293-296`), and the multipart body check's source yields none (`crates/gateway-s3/src/multipart.rs:301`). The concrete future case is the dependent child #1194. `brief.md:91-93` says UploadPart may bound a quiet client "on the raw body before the decoder". If that bound, or #1191's deadline, yields a typed error, the client gets `400 IncompleteBody` instead of that error's own code. And if a `TransientFault` or `CommitUnknownResult` ever came through, the wire answer would be a 4xx while `wyrd_traits::classify` (`crates/traits/src/lib.rs:786-803`, which walks the whole cause chain) records it as Transient or Indeterminate. The decision: either accept this and note it on #1194, or make `classify` look inside `IncompleteBody`'s source for a typed error first. Tagged [human] because there is no failing input on this tree, and the choice belongs to the sibling's design.

## Claims in the gate record that don't match the evidence (no action needed)

- `check-gates.json:48` says "7 test(s) ran red". The frozen log says `1 passed; 6 failed` (`gate-logs/C4-verify.log:72`). My re-run matched the log: 6 red, and leg C (the guard the brief expects to pass on both trees, `brief.md:60-61`) green. This is a counting bug in the gate script. The verdict stands.
- `gate-logs/T4-batch-review.log:10-12`: the three review passes came back clean after only 558–1455 reasoning tokens each. That is thin evidence on its own, but my independent pass also found nothing blocking.

## Refutation attempts that failed (evidence)

- **Red→green, re-run.** I copied the target to scratch, restored the four production files to the base commit (`7438cdf`, which is `f3bca219`) and kept the new test. Result: 6/7 fail by assertion, with the same messages and lines as `gate-logs/C4-verify.log` (A `200` instead of `400`, B answered inside the 1 s window, D source never released, E/F/G clean end). With the fix applied: 7/7 pass. No build error masks the red leg.
- **Does PutObject really reach the new wait?** A consumer that stopped at the declared length would never poll past the terminator, so `streaming.rs:475` would be dead code in production. It isn't: `DeclaredLengthSource` polls its inner stream until it ends (`crates/server/src/lib.rs:1003-1011`), and `stream_write_data` loops until `None` (`crates/core/src/write.rs:585`). Legs A–C therefore exercise the real path. Legs D–G call the public `decode`, not a copy of it.
- **Probes (raw TCP, each run on both trees):**
  - Keep-alive client, exact `Content-Length`: `200` within 3 s.
  - The aws-chunked framing carried over `Transfer-Encoding: chunked` (HTTP chunked transfer), split across two HTTP chunks: `200`.
  - `Expect: 100-continue`: `100`, then `200`.
  - A GET pipelined right behind an exact-length PUT (both requests in one write): two `200`s. The decoder does not mistake the next request for trailing bytes.
  - Bytes after the aws terminator inside an HTTP-chunked body: `400 InvalidRequest` and the key stays `404`. On the base this answers `200`, so it goes red→green.

  The first four pass on both trees, so the fix doesn't make real SDK-style requests wait.
- **Multipart body check** (`multipart.rs:301-307`): its source is a finite `iter`, so `expect_transport_end` (`streaming.rs:623-633`) sees the end at once. Bytes after the terminator are now refused there too. The invariant holds on that path by construction. The brief puts multipart verbs out of scope, so a missing test there is not a finding.
- **A clean `None` after an error.** Once the decoder has failed, `unfold` holds `None`, so the next poll reports a clean end (`streaming.rs:257`, `:262`). No consumer polls again after an `Err`: `write.rs:586` (`item?`), `lib.rs:999-1001` and `multipart.rs:304-305` all stop at the first error. The base's closed channel behaved the same way. Not reachable.
- **A transport that panics** now unwinds through the handler before `commit_written` (`lib.rs:485`), so nothing is committed. hyper's body does not panic on client input.
- **Unbounded wait after the terminator** (`streaming.rs:474-476`, `:622`): marked `deferred: #1191` in the code, so it counts as settled under the rubric. Not re-raised. A stall after the terminator under `Content-Length` can only end in a `400` (extra bytes, or a short close), never a commit. It is no worse than the existing mid-chunk stall.
- **Seeded Tier-0 DST rule:** the patch removes the spawned task (`streaming.rs:253-265`), so there is no new concurrent path for the rule to cover. Not raised.
- **Throughput:** decoding no longer overlaps with store writes. The old channel let the reader run up to 4 chunks ahead; the kernel socket buffer now does part of that job. This is a performance trade, not a correctness fault, and I have no measurement, so it is not a finding.

<!-- pdca:leaf-complete -->

### Advisory — code-review

No findings on either advisory lens.

- Correctness: no introduced defect found in stream ownership and cancellation (`crates/gateway-s3/src/streaming.rs:249`), transport-end validation (`crates/gateway-s3/src/streaming.rs:623`), or error classification and cause preservation (`crates/gateway-s3/src/error.rs:263`, `crates/gateway-s3/src/streaming.rs:166`).
- Reuse, simplification and efficiency: the consumer-driven stream removes the reader task and channel; both framing variants reuse the same end check (`crates/gateway-s3/src/streaming.rs:254`, `crates/gateway-s3/src/streaming.rs:613`). No actionable cleanup found.

Reviewed the new wire and decoder tests, including the seeded campaign (`crates/server/tests/s3_aws_chunked_body_end.rs:789`). Frozen gate evidence reports seven tests passing with the fix, six assertion failures and one passing guard without it, passing existing decoder suites, and 35/35 instrumentable changed lines covered. Tests were not rerun in this read-only review. The body deadline remains explicitly deferred to #1191.

<!-- pdca:leaf-complete -->

### Advisory — security-review

Assets: stored object bytes, metadata/namespace and the commit point (§14.1); boundaries: Internet → S3 gateway (L1) → storage write/commit path (§14.2), including gateway resource availability and dependency trust.

No security findings. This diff strengthens existing defences; no weakened mitigation or missing abuse-case test was identified.

- `crates/gateway-s3/src/streaming.rs:249` makes the consumer own the decoder and source; dropping it releases the body without a detached reader. `crates/gateway-s3/src/streaming.rs:475` requires transport EOF after the terminator and rejects extra bytes or transport failures before publication. Signature verification and allocation bounds remain intact. These strengthen §14.5 “Write-path DoS / resource exhaustion” and “Torn write / half-commit observable.” The body deadline is explicitly deferred to #1191 at `crates/gateway-s3/src/streaming.rs:49`.
- `crates/gateway-s3/src/error.rs:263` returns a generic `400 IncompleteBody`; `crates/gateway-s3/src/streaming.rs:164` preserves the transport cause for existing logging without exposing it in the response (§14.4 Gateway information disclosure). `crates/gateway-s3/Cargo.toml:39` removes the decoder's `tokio-stream` dependency; no dependency or build trust is added (§14.5 “Supply-chain compromise”).
- `crates/server/tests/s3_aws_chunked_body_end.rs:340`, `:372`, `:501`, `:667` and `:789` cover refusal without publication or overwrite, source release, panic-before-EOF and 256 seeded transport/consumer sequences (§14.6–§14.7). Existing signature, checksum and size-bound assertions remain. Frozen gate evidence records all seven new tests passing, six failing without the fix, and the existing decoder/wire suites passing. The living runtime description is updated at `docs/design/architecture/06-runtime-view.md:24`; no threat-model mismatch was identified.

Read-only review of the target and supplied evidence; no build or test suite was run.
<!-- pdca:leaf-complete -->

## 6. NEEDS-HUMAN — items the human must clear before sign-off
- [ ] T4 Contribution — Confirm the affected-path merged and closed/rejected prior-art disposition — the brief records that search, but the supplied history has one synthetic commit, no remote and no PR records, so duplicate or previously rejected work cannot be independently excluded (`brief.md:117`, `reviewer-prior-art.log:4`, `reviewer-prior-art.log:10`, `reviewer-prior-art.log:16`).
- [ ] Validation — fitness-to-purpose — Accept fitness for the intended clients and the #669 child’s purpose — the specified behavior is independently demonstrated, while whether this bounded fix suffices to close #1192 remains a sign-off decision (`brief.md:23`, `brief.md:97`, `brief.md:123`, `reviewer-green.log:15`).
- [ ] `crates/gateway-s3/src/streaming.rs:361` together with `crates/gateway-s3/src/error.rs:263`: `decode` now wraps **every** source error as `IncompleteBody`, and the S3 `classify` matches that wrapper (a top-level downcast only) before it checks `GatewayError` (`error.rs:270`). The old doc promised "a source error propagates unchanged"; that promise is gone. Nothing fails today: PutObject's source yields only axum body errors (`crates/gateway-s3/src/dispatch.rs:293-296`), and the multipart body check's source yields none (`crates/gateway-s3/src/multipart.rs:301`). The concrete future case is the dependent child #1194. `brief.md:91-93` says UploadPart may bound a quiet client "on the raw body before the decoder". If that bound, or #1191's deadline, yields a typed error, the client gets `400 IncompleteBody` instead of that error's own code. And if a `TransientFault` or `CommitUnknownResult` ever came through, the wire answer would be a 4xx while `wyrd_traits::classify` (`crates/traits/src/lib.rs:786-803`, which walks the whole cause chain) records it as Transient or Indeterminate. The decision: either accept this and note it on #1194, or make `classify` look inside `IncompleteBody`'s source for a typed error first. Tagged [human] because there is no failing input on this tree, and the choice belongs to the sibling's design.
- [ ] C5 surviving mutants on the bundle diff (cargo mutants --in-diff) NEVER RAN — deferred to the settled round, which did not run on this patch; `pdca run <id>` runs it
- [ ] **The acceptance cases do not prove the promised wait for transport completion.** `brief.md:77-78` promises that a client which has sent its aws-chunked terminator but still owes declared bytes "waits" while its connection stays open. A–C (`brief.md:28-38`) specify final outcomes only: B immediately half-closes, and C supplies the complete body. D drops the consumer mid-chunk (`brief.md:39-43`). None requires observing the post-terminator pending state. A decoder that mistakes temporary unavailability for an incomplete body could satisfy those cases yet violate the promised behavior. The distinction matters at `crates/gateway-s3/src/streaming.rs:309-321`, where awaiting the source, receiving an error, and receiving EOF are separate outcomes. Revise the criterion to include a controlled source held pending after the terminator, with the consumer still alive, and assert that neither success nor failure is emitted until the source resolves. Also require no publication during that wait. This tests the stated contract without adding the deferred body deadline.
- [ ] **The claimed reversal of the parent scope constraint cannot be checked from the supplied record.** `brief.md:109-110` says the "2026-12-10 sign-off" moved these faults here and lifted "single-PUT behaviour is out of scope"; `brief.md:99-104` relies on prior #669 artifacts to explain why another fix is needed. This run contains no `notes.json`, `sources/`, or `dependency-state.json`, and those prior artifacts are not among the supplied inputs. The target source confirms the present defects, but cannot establish that tracker decision or reveal qualifications attached to it. Include the relevant sign-off excerpt and attributable comment reference in the revised brief (or supply the missing tracker material). This is an evidence gap, not a finding that the scope reversal was unauthorized.
- [ ] C3 Change — Approve the broader trailer transport-error response or narrow its scope — the shared error conversion also changes signed/unsigned `-TRAILER` transport failures to `400 IncompleteBody`, although trailer behavior is excluded (target/crates/gateway-s3/src/streaming.rs:372; target/crates/gateway-s3/src/error.rs:260; brief.md:90).
- [ ] `crates/gateway-s3/src/streaming.rs:372`: the mapping to `IncompleteBody` sits in the shared `fill_bounded`, so it applies to every framing at every position. A torn `-TRAILER` body (mid-chunk, mid-trailer, or after the trailer block) now answers `400 IncompleteBody`, where it answered `500 InternalError` before (the `_` arm at `crates/gateway-s3/src/error.rs:292`). The brief lists "the `-TRAILER` framings' behaviour" as out of scope, yet also asks the end rule to hold on every path. The change is consistent and probably wanted, but no test sends a source error through a `-TRAILER` framing (every new leg uses `trailer: None`), and the diff-coverage gate did not run. A torn signed or `UNSIGNED-PAYLOAD` PutObject still answers `500` (`dispatch.rs:319-341` passes the raw body straight through), so a torn aws-chunked PUT and a torn signed PUT now get different answers. The human should confirm both at sign-off, as the brief already asks for the progress-signal departure.
- [ ] `gate-logs/T4-batch-review.log` (the only gating red), against `crates/server/tests/s3_aws_chunked_body_end.rs:480`. Both "blocking" findings are the same one: the abort/join lifecycle lacks "seeded Tier-0 DST coverage" under the *Test fidelity* rubric class. Meeting that is not possible inside this brief. `crates/dst/Cargo.toml:19-65` has no `wyrd-gateway-s3` or `wyrd-server` dependency, so no DST harness reaches this decoder today. The spawned reader is not new either: the base already spawned it (brief `streaming.rs:204`; now `:256`). The patch changes who owns an existing task; it does not add a new concurrent path. Satisfying the finding means building a madsim harness for the S3 gateway, outside the brief's decoder-only Scope. A human should either record a decline with a tracking issue (the rubric's "Out of scope: decline-with-issue-reference") or widen the scope. Rebuilding the patch will not turn this row green.
- [ ] `crates/gateway-s3/src/streaming.rs:361` together with `crates/gateway-s3/src/error.rs:263`: the patch changes how the `-TRAILER` framings answer a torn body. The brief puts "the `-TRAILER` framings' behaviour" out of scope (`brief.md:89-90`). Concrete case, which I probed on both trees: a `STREAMING-UNSIGNED-PAYLOAD-TRAILER` PutObject whose `Content-Length` is 10 bytes more than its framing, after which the client half-closes. The base answers `500 InternalError`; the patch answers `400 IncompleteBody`. A tear in the middle of the body gives the same pair. Nothing in the patch pins this answer: leg B covers only the no-trailer framing. A torn plain signed PUT also still answers `500 InternalError` (I probed it). That body never reaches the decoder (`crates/gateway-s3/src/dispatch.rs:293-296`), so it falls to the `_` arm at `crates/gateway-s3/src/error.rs:295-299` and is logged at error level as "the gateway failed the request". So after this patch, the same client fault gets 400 or 500 depending on the payload mode. The change is arguably an improvement, and it follows from the shared `fill_bounded`. But it was not stated, and nothing tests it. The human should either accept it at sign-off (and have the builder add a `-TRAILER` torn-body test) or narrow the change to the no-trailer path.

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
- Iteration delta (if iterating): Auto-iterate (round 4): rebuilding for the implementation-level findings — T4 Contribution — Confirm the affected-path merged and closed/rejected prior-art disposition — the brief records that search, but the supplied history has one synthetic commit, no remote and no PR records, so duplicate or previously rejected work cannot be independently excluded (`brief.md:117`, `reviewer-prior-art.log:4`, `reviewer-prior-art.log:10`, `reviewer-prior-art.log:16`).. Deferred, not addressed here: 3 finding(s) that need human judgment, held in deferred-findings.json for the human at handover — not build work
- By / date: auto-iterate / 2026-12-10

## 10. Act candidates (hints for the next Act review)
- Plan advisory: 2 finding(s); brief revised: yes (plan-advisory-*.md)
- (empty is the common case)
