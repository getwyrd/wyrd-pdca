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
- C4 diff coverage: changed lines executed by the patch's tests: pass — diff coverage 100.0% — 33 of 33 instrumentable changed lines executed (floor 80%); 33 of 112 changed lines were instrume
- C5 surviving mutants on the bundle diff (cargo mutants --in-diff): fail — 15 mutants tested in 11m: 2 missed, 9 caught, 2 unviable, 2 timeouts

## 4. Conformance (Check — stack)
- T1 Structure: none — (no gate configured)
- T2 Shape: none — (no gate configured)
- T3 Runtime: none — (no gate configured)
- T4 batched multi-pass rubric review (3x codex, union, triaged): pass — review-branch: 0 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_1192/review-
- T4 contribution artifacts complete (user-impact opener + tracker id in both): deferred — pr-description.md not drafted yet — the substantive T4 audit of the contribution artifacts runs at publish
- T4 tikv feature compiles (crate + server selection arms): pass —     Finished `dev` profile [unoptimized + debuginfo] target(s) in 14.02s
- T5 Judgment: none — reviewer + human sign-off
- T5 judgment: → see §5.

## 5. Advisory review (artifact-only, decorrelated)
Reviewer ran without build-notes.md. Summary:

Review of #1192 — make aws-chunked completion follow the transport and release its reader with its consumer: no implementation defect found; prior-art corroboration and fitness-to-purpose remain human decisions.

| Item | Verdict | Basis |
|------|---------|-------|
| C1 Spec | PASS | The acceptance boundary is explicit and falsifiable: exact refusal codes, no publication or overwrite, waiting for transport completion, prompt valid uploads, and source release (brief.md:22; brief.md:81). |
| C2 Reproduction (red pre-fix) | PASS | The new test compiles against the supplied pre-fix base and independently fails six assertions; the valid-upload control passes, distinguishing the defects from build or host failures (reviewer-red.log:3; reviewer-red.log:61). |
| C3 Change | PASS | The corrected acceptance and ownership guarantees apply at the shared decoder boundary within the authorized scope, and the observable HTTP behavior is documented (crates/gateway-s3/src/streaming.rs:253; crates/gateway-s3/src/streaming.rs:478; crates/gateway-s3/src/error.rs:263; docs/design/architecture/06-runtime-view.md:24). |
| C4 Verification (red→green) | PASS | Independent stash/restore verification changes six assertion failures to seven passes; another 140 existing tests and affected-crate Clippy pass, with the original tracked patch restored byte-for-byte (reviewer-rerun.log:5; reviewer-restored-green.log:15; reviewer-existing-server.log:26; reviewer-gateway.log:127; reviewer-clippy.log:225). |
| C5 Causal adequacy | PASS | Both causes are removed at their source: transport completion determines EOF and consumer ownership determines lifetime; no capability probe masks an eager side effect, and fault/drop assertions discriminate the failures (crates/gateway-s3/src/streaming.rs:258; crates/gateway-s3/src/streaming.rs:626; crates/server/tests/s3_aws_chunked_body_end.rs:502; crates/server/tests/s3_aws_chunked_body_end.rs:600). |
| T1 Structure | PASS | Existing gateway seams and dependency direction remain intact, with no detached worker or new shared mutable state; the statics scanner independently passes (crates/gateway-s3/src/streaming.rs:253; crates/gateway-s3/Cargo.toml:39; reviewer-scanners.log:4). |
| T2 Shape | PASS | The production change is confined to stream ownership, completion and transport-error classification, with shared EOF logic and removal of the unused dependency; formatting and dependency checks pass (crates/gateway-s3/src/streaming.rs:616; crates/gateway-s3/src/error.rs:263; reviewer-scanners.log:11). |
| T3 Runtime | PASS | Source release, bounded parsing, valid-upload progress and unchanged existing streaming behavior are exercised; the front-door deadline is an explicitly settled #1191 deferral (crates/gateway-s3/src/streaming.rs:339; crates/gateway-s3/src/streaming.rs:477; crates/server/tests/s3_aws_chunked_body_end.rs:429; reviewer-existing-server.log:61). |
| T4 Contribution | NEEDS-HUMAN | Confirm the affected-path merged and closed/rejected prior-art disposition — the brief records that search, but this target contains one synthetic commit and no remote or PR records, so duplicate or previously rejected work cannot be independently excluded (brief.md:117; reviewer-state.log:12; reviewer-state.log:17). |
| T5 Judgment | PASS | Preserved objects, nested error causes, panic propagation, repeated terminal polls and 256 deterministic transport/consumer event orders cover the changed invariants; no builder-fixable concern is established (crates/server/tests/s3_aws_chunked_body_end.rs:364; crates/server/tests/s3_aws_chunked_body_end.rs:638; crates/server/tests/s3_aws_chunked_body_end.rs:685; crates/server/tests/s3_aws_chunked_body_end.rs:796). |
| Validation — fitness-to-purpose | NEEDS-HUMAN | Accept the demonstrated completion and resource-lifetime guarantees for #1192's intended users — executable checks establish these invariants, while release fitness remains a human decision within the already accepted deadline/progress-signal exclusions (brief.md:85; brief.md:126; docs/design/architecture/06-runtime-view.md:24). |

Source citations resolve under `$PDCA_TARGET`; brief and evidence citations resolve beside this report. The target is self-contained and the patch reverse-check succeeds (reviewer-state.log:1; reviewer-state.log:22). No source fix was made during review.

The independent execution supports the implementation verdict. On the supplied synthetic base `3457147` (labelled pre-fix `f3bca219dcfb3ea62eccba925e7c4ef96b1b9a8a`), I stashed the tracked production changes while retaining the added regression test, ran `cargo test --offline --locked -p wyrd-server --test s3_aws_chunked_body_end`, restored the stash, and reran the same command. The first run compiled and produced six assertion failures plus one pass; the restored run passed all seven tests. Failures covered premature completion/publication, trailing-byte acceptance, retained source ownership, panic-as-clean-end and the seeded end invariant (reviewer-red.log:17; reviewer-red.log:61; reviewer-restored-green.log:15).

The existing suites also passed independently: `s3_http_wire` 19, `s3_put_object_ceiling` 11, `s3_streaming_trailer` 11, and `wyrd-gateway-s3` 99 tests. Affected-crate Clippy with warnings denied, workspace formatting, `typos`, documentation lint, statics, conformance and cargo-machete passed. The brief's named external dependency, `typos`, was present as the real CLI and executed successfully; this review does not substitute a shim or code-read for that dependency (brief.md:94; reviewer-scanners.log:1).

Frozen gate adjudication remains distinct from those independent runs:

- **C4-ci — PASS:** captured output shows the full CI sequence completed, including real `typos`, documentation rendering, workspace checks, dependency scans, conformance and DST; I independently reran the relevant tests/scanners above, not the entire instance-root wrapper (gate-logs/C4-ci.log:11; gate-logs/C4-ci.log:5640).
- **C4-verify — PASS:** its six assertion failures and seven post-fix passes agree with the independent rerun (gate-logs/C4-verify.log:14; gate-logs/C4-verify.log:71).
- **C4-diff-cov — PASS:** the captured measurement covers 33/33 instrumentable changed lines; 79 other changed lines were unscored. This is measured-line coverage, not proof that every changed line or branch was exercised (gate-logs/C4-diff-cov.log:152; gate-logs/C4-diff-cov.log:165).
- **C5-mutants — FAIL, advisory:** the log reports 2 missed, 9 caught, 2 unviable and 2 timed-out mutants. The survivors remove `IncompleteBody` display text or its `source()`. The display wording does not determine the required HTTP response; the nested-cause assertions explicitly protect the source chain and passed in the independent server run. The log does not identify per-mutant test selection, so the survivor discrepancy is unresolved; I do not claim the mutation gate passed or was independently rerun. It establishes no production defect in the reviewed implementation (gate-logs/C5-mutants.log:13; crates/gateway-s3/src/error.rs:263; crates/server/tests/s3_aws_chunked_body_end.rs:638; crates/server/tests/s3_aws_chunked_body_end.rs:920).
- **T4-batch-review — PASS:** the captured three-pass review reports zero blocking findings (gate-logs/T4-batch-review.log:10).
- **T4-contribution — N/A:** publication artifacts are absent by design; their substantive audit is deferred to the mandatory publish rerun, not to human clearance (gate-logs/T4-contribution.log:10).
- **host-tikv — PASS:** the captured output shows both requested feature builds finishing successfully; it proves compilation, not a live TiKV service test (gate-logs/host-tikv.log:111; gate-logs/host-tikv.log:210).

Prior-art corroboration is the remaining evidence decision, not an implementation repair. I queried history by every affected path; only the synthetic base was returned (reviewer-state.log:17). The human should corroborate the brief's merged #595/#899 and closed/rejected-work disposition against repository history. The accepted absence of a front-door deadline (#1191) and decoder progress signal is carried forward without reopening either deferral (brief.md:117; brief.md:126; crates/gateway-s3/src/streaming.rs:477).

<!-- pdca:leaf-complete -->

### Advisory — adversary

# Adversarial review — #1192 (aws-chunked body end), round 6

**Bottom line: I could not refute the fix.** The red→green evidence is real and exercises the
production path. Probes I ran at the wire and at the decoder all behaved as the brief
requires. One sign-off item for the human (a wire change to the `-TRAILER` framings, which the
brief listed as out of scope) and two non-blocking notes.

## The evidence

- The RED leg ran this exact test file. The panic lines in `gate-logs/C4-verify.log`
  (`:358`, `:394`, `:542`, `:600`, `:716`, `:864`) are the assertions of legs A, B, D, E, F
  and G in `crates/server/tests/s3_aws_chunked_body_end.rs`. All six fail on an assertion,
  not a build error. Leg C is the guard and is green on both trees. I rebuilt the patched
  tree in scratch and the suite passed, 7/7.
- Production reach holds. On the PUT path the decoder's end check is actually reached:
  `DeclaredLengthSource` (`crates/server/src/lib.rs:989-1010`) and `stream_write_data`
  (`crates/core/src/write.rs:585`) both poll until `None`, so the post-terminator read at
  `crates/gateway-s3/src/streaming.rs:478` runs. This is not a mirror of production.

## Findings

- NEEDS-HUMAN [human] — `crates/gateway-s3/src/streaming.rs:364` with `crates/gateway-s3/src/error.rs:263`: the patch changes how the **`-TRAILER` framings** answer a torn transport, and the brief's Scope lists "the `-TRAILER` framings' behaviour" as out of scope. Probe P1: an unsigned `STREAMING-UNSIGNED-PAYLOAD-TRAILER` body with its whole trailer block, then a `ConnectionReset` from the source. On the patched tree the decoder yields `IncompleteBody`, answered `400 IncompleteBody` and logged at `warn`. On the base the raw error passed through unchanged (`Some(Err(err)) => Err(err)`), fell to `classify`'s `_` arm and was answered `500 InternalError` at `error`. The same change applies to a torn transport mid-body in every framing. The brief's clause "that answer is in scope, limited to errors the decoder reports" arguably covers it, and the module doc (`streaming.rs:39-47`) and `docs/design/architecture/06-runtime-view.md:24` both state it. But no test pins the new answer for a `-TRAILER` body, which is the framing current AWS SDKs send by default. Confirm at sign-off that this is wanted. If it is, a one-leg test on the trailer path would pin it.

- Note, not blocking (for #1194): `streaming.rs:364` wraps **every** source error as `IncompleteBody`, and `error.rs:263` matches that wrapper before the `GatewayError` arms. Nothing is masked on this tree: the only sources are the raw hyper body (`crates/gateway-s3/src/dispatch.rs:293-296`) and a buffered `iter` (`crates/gateway-s3/src/multipart.rs:301`), whose errors are all transport faults. But the brief says #1194 will bound UploadPart's quiet client "on the raw body before the decoder". If that bound surfaces as an error item in the source stream, it will be answered `400 IncompleteBody` rather than its own code. #1194 should check for its own error before this arm, or avoid routing it through the source.

- Note, not blocking: leg F (`crates/server/tests/s3_aws_chunked_body_end.rs:711`) accepts **any** panic of the consumer. Mutant run: I replaced the no-trailer `expect_transport_end` call (`streaming.rs:478`) with `panic!("MUTANT …")`, so the source's end is never read. Leg F alone still passes on the mutant's own panic. The suite still holds: A, B, C, E and G all fail on that mutant. But F's message ("unwound with the transport's panic") claims more than F checks. Optional fix: compare the panic payload with the source's message.

## Attempts that did not refute the fix

1. **HTTP `Transfer-Encoding: chunked` transport** (no `Content-Length`; the new tests do not cover this). Through the live gateway, five extra bytes after the aws terminator gave `400 InvalidRequest`. When the client paused between the aws terminator and the HTTP terminator, no answer came for 800 ms and a GET answered `404 NoSuchKey`. After the HTTP terminator the PUT answered `200` and GET returned the exact bytes.
2. **Keep-alive pipelining.** An exact-length aws-chunked PUT without `connection: close`, followed in the same write by a signed GET, answered `200` and then `200`. The read after the terminator does not consume the next request and does not hang.
3. **Trailing bytes hidden in the `pending` tail.** A 17 MiB object sent as a single transport frame (larger than `MAX_BUF_SIZE`), with `xyz` after the framing, was refused at `streaming.rs:632-633`, not ended cleanly.
4. **Empty data frames between the terminator and the end** gave a clean end with every byte.
5. **A source that is always ready with empty frames** after the terminator spins inside one poll. I did not file this: hyper's HTTP/1 body never yields empty data frames, HTTP/2 empty DATA frames arrive at network pace, and the same loop already exists in the chunk-header fill.
6. **Drop and poll-after-end.** `fuse()` (`streaming.rs:268`) and the `None` state after an error (`:264`) end the stream for good and drop the source at the first error. Dropping the stream drops the source synchronously, because no task is spawned.
7. **#671 laziness is kept.** `Decoder::new` (`:257`) reads nothing, so a PUT refused from its headers never polls the body.
8. **The unbounded wait after the terminator** is deferred to #1191 with in-code markers (`streaming.rs:52`, `:477`, `:625`). That is settled under the reviewer protocol, so I did not re-raise it.
9. **Seeded Tier-0 coverage.** The patch removes the spawned task, so the new path is no longer concurrent. Leg G is a seeded campaign that polls with a no-op waker, which is deterministic. I did not raise this.
10. **Throughput.** Decoding no longer overlaps store writes: the old 4-deep channel let the decoder run ahead. This is not a correctness issue and was not measured, so I did not file it.

## The reviewer's verdict

I found no unwarranted claim in `check-gates.json`. C4-verify, C4-ci (including the
`streaming_interop`, `s3_streaming_trailer` and `s3_put_object_ceiling` suites) and the
three clean T4 passes are consistent with what I reproduced. C5 mutants are deferred; the one
mutant I ran was killed by the suite. The toolchain was available, so this verdict is not
provisional. My scratch copy has been removed.
<!-- pdca:leaf-complete -->

### Advisory — code-review

No findings on either advisory lens: no introduced correctness bug or actionable reuse, simplification, or efficiency issue found in this diff.

Reviewed stream ownership and fused completion (`crates/gateway-s3/src/streaming.rs:253`), preserved transport-error causes (`crates/gateway-s3/src/streaming.rs:164`, `crates/gateway-s3/src/streaming.rs:364`), shared transport-end validation (`crates/gateway-s3/src/streaming.rs:626`), and HTTP classification (`crates/gateway-s3/src/error.rs:263`). The new wire and decoder tests exercise rejection without publication, pending transport, consumer drop, error propagation, repeated completion polls, and seeded event orders (`crates/server/tests/s3_aws_chunked_body_end.rs:341`, `crates/server/tests/s3_aws_chunked_body_end.rs:809`).

Validation used the frozen gate logs: all seven new tests pass; six fail by assertion on the base, with the well-formed guard passing. Existing decoder, trailer, HTTP-wire, and PUT-ceiling suites pass. All 13 diff hunks match the read-only target. Tests were not rerun during this review.

<!-- pdca:leaf-complete -->

### Advisory — security-review

Assets: stored object data, metadata/namespace and commit-point integrity (§14.1); boundaries: Internet → S3 gateway (L1) and gateway → storage write path (§14.2).

No diff-scoped security findings. The patch strengthens body validation and resource ownership; no weakened defence or new disclosure was identified.

- `crates/gateway-s3/src/streaming.rs:478` requires transport completion after the signed terminator; `crates/gateway-s3/src/streaming.rs:626` rejects trailing bytes. Transport failures remain errors, and the write path propagates them before committing (`crates/server/src/lib.rs:450`). This strengthens §14.5 “Torn write / half-commit observable.” Signature verification, chunk limits and cumulative trailer limits remain intact.
- `crates/gateway-s3/src/streaming.rs:258` makes the decoder own its source without a detached reader, so consumer drop releases the body; `:268` also preserves safe polling after completion. This strengthens §14.5 “Write-path DoS / resource exhaustion.” The request-body deadline remains explicitly deferred to #1191 (`crates/gateway-s3/src/streaming.rs:49`), not a new finding.
- `crates/gateway-s3/src/error.rs:263` returns a fixed `IncompleteBody` message while retaining the transport cause for existing operator logging (§14.4 information disclosure). The manifest/lockfile changes only remove the gateway's `tokio-stream` dependency (`crates/gateway-s3/Cargo.toml:39`, `Cargo.lock:5038`); they do not widen the supply chain (§14.5 “Supply-chain compromise”).
- Abuse-case assertions cover rejection without creating or replacing objects (`crates/server/tests/s3_aws_chunked_body_end.rs:341`, `:373`), source release, failed transport completion, and 256 seeded delivery/completion/drop cases (`:502`, `:578`, `:686`, `:809`), supporting §14.6–§14.7. Frozen C4 evidence records all seven tests passing with the fix, six assertion failures on the base, and the existing decoder, trailer, wire and ceiling suites passing. The living runtime description is updated (`docs/design/architecture/06-runtime-view.md:24`); no new threat-model mismatch was identified.

Read-only review of the supplied diff/evidence and target source; no builds or tests were run.
<!-- pdca:leaf-complete -->

## 6. NEEDS-HUMAN — items the human must clear before sign-off
- [x] T4 Contribution — Confirm the affected-path merged and closed/rejected prior-art disposition — the brief records that search, but this target contains one synthetic commit and no remote or PR records, so duplicate or previously rejected work cannot be independently excluded (brief.md:117; reviewer-state.log:12; reviewer-state.log:17).
- [x] Validation — fitness-to-purpose — Accept the demonstrated completion and resource-lifetime guarantees for #1192's intended users — executable checks establish these invariants, while release fitness remains a human decision within the already accepted deadline/progress-signal exclusions (brief.md:85; brief.md:126; docs/design/architecture/06-runtime-view.md:24).
- [x] `crates/gateway-s3/src/streaming.rs:364` with `crates/gateway-s3/src/error.rs:263`: the patch changes how the **`-TRAILER` framings** answer a torn transport, and the brief's Scope lists "the `-TRAILER` framings' behaviour" as out of scope. Probe P1: an unsigned `STREAMING-UNSIGNED-PAYLOAD-TRAILER` body with its whole trailer block, then a `ConnectionReset` from the source. On the patched tree the decoder yields `IncompleteBody`, answered `400 IncompleteBody` and logged at `warn`. On the base the raw error passed through unchanged (`Some(Err(err)) => Err(err)`), fell to `classify`'s `_` arm and was answered `500 InternalError` at `error`. The same change applies to a torn transport mid-body in every framing. The brief's clause "that answer is in scope, limited to errors the decoder reports" arguably covers it, and the module doc (`streaming.rs:39-47`) and `docs/design/architecture/06-runtime-view.md:24` both state it. But no test pins the new answer for a `-TRAILER` body, which is the framing current AWS SDKs send by default. Confirm at sign-off that this is wanted. If it is, a one-leg test on the trailer path would pin it.
- [x] settled round INTERRUPTED before its re-review and SUMMARY finished — `pdca run <id>` completes it
- [x] **The acceptance cases do not prove the promised wait for transport completion.** `brief.md:77-78` promises that a client which has sent its aws-chunked terminator but still owes declared bytes "waits" while its connection stays open. A–C (`brief.md:28-38`) specify final outcomes only: B immediately half-closes, and C supplies the complete body. D drops the consumer mid-chunk (`brief.md:39-43`). None requires observing the post-terminator pending state. A decoder that mistakes temporary unavailability for an incomplete body could satisfy those cases yet violate the promised behavior. The distinction matters at `crates/gateway-s3/src/streaming.rs:309-321`, where awaiting the source, receiving an error, and receiving EOF are separate outcomes. Revise the criterion to include a controlled source held pending after the terminator, with the consumer still alive, and assert that neither success nor failure is emitted until the source resolves. Also require no publication during that wait. This tests the stated contract without adding the deferred body deadline.
- [x] **The claimed reversal of the parent scope constraint cannot be checked from the supplied record.** `brief.md:109-110` says the "2026-12-10 sign-off" moved these faults here and lifted "single-PUT behaviour is out of scope"; `brief.md:99-104` relies on prior #669 artifacts to explain why another fix is needed. This run contains no `notes.json`, `sources/`, or `dependency-state.json`, and those prior artifacts are not among the supplied inputs. The target source confirms the present defects, but cannot establish that tracker decision or reveal qualifications attached to it. Include the relevant sign-off excerpt and attributable comment reference in the revised brief (or supply the missing tracker material). This is an evidence gap, not a finding that the scope reversal was unauthorized.
- [x] C3 Change — Approve the broader trailer transport-error response or narrow its scope — the shared error conversion also changes signed/unsigned `-TRAILER` transport failures to `400 IncompleteBody`, although trailer behavior is excluded (target/crates/gateway-s3/src/streaming.rs:372; target/crates/gateway-s3/src/error.rs:260; brief.md:90).
- [x] `crates/gateway-s3/src/streaming.rs:372`: the mapping to `IncompleteBody` sits in the shared `fill_bounded`, so it applies to every framing at every position. A torn `-TRAILER` body (mid-chunk, mid-trailer, or after the trailer block) now answers `400 IncompleteBody`, where it answered `500 InternalError` before (the `_` arm at `crates/gateway-s3/src/error.rs:292`). The brief lists "the `-TRAILER` framings' behaviour" as out of scope, yet also asks the end rule to hold on every path. The change is consistent and probably wanted, but no test sends a source error through a `-TRAILER` framing (every new leg uses `trailer: None`), and the diff-coverage gate did not run. A torn signed or `UNSIGNED-PAYLOAD` PutObject still answers `500` (`dispatch.rs:319-341` passes the raw body straight through), so a torn aws-chunked PUT and a torn signed PUT now get different answers. The human should confirm both at sign-off, as the brief already asks for the progress-signal departure.
- [x] `gate-logs/T4-batch-review.log` (the only gating red), against `crates/server/tests/s3_aws_chunked_body_end.rs:480`. Both "blocking" findings are the same one: the abort/join lifecycle lacks "seeded Tier-0 DST coverage" under the *Test fidelity* rubric class. Meeting that is not possible inside this brief. `crates/dst/Cargo.toml:19-65` has no `wyrd-gateway-s3` or `wyrd-server` dependency, so no DST harness reaches this decoder today. The spawned reader is not new either: the base already spawned it (brief `streaming.rs:204`; now `:256`). The patch changes who owns an existing task; it does not add a new concurrent path. Satisfying the finding means building a madsim harness for the S3 gateway, outside the brief's decoder-only Scope. A human should either record a decline with a tracking issue (the rubric's "Out of scope: decline-with-issue-reference") or widen the scope. Rebuilding the patch will not turn this row green.
- [x] `crates/gateway-s3/src/streaming.rs:361` together with `crates/gateway-s3/src/error.rs:263`: the patch changes how the `-TRAILER` framings answer a torn body. The brief puts "the `-TRAILER` framings' behaviour" out of scope (`brief.md:89-90`). Concrete case, which I probed on both trees: a `STREAMING-UNSIGNED-PAYLOAD-TRAILER` PutObject whose `Content-Length` is 10 bytes more than its framing, after which the client half-closes. The base answers `500 InternalError`; the patch answers `400 IncompleteBody`. A tear in the middle of the body gives the same pair. Nothing in the patch pins this answer: leg B covers only the no-trailer framing. A torn plain signed PUT also still answers `500 InternalError` (I probed it). That body never reaches the decoder (`crates/gateway-s3/src/dispatch.rs:293-296`), so it falls to the `_` arm at `crates/gateway-s3/src/error.rs:295-299` and is logged at error level as "the gateway failed the request". So after this patch, the same client fault gets 400 or 500 depending on the payload mode. The change is arguably an improvement, and it follows from the shared `fill_bounded`. But it was not stated, and nothing tests it. The human should either accept it at sign-off (and have the builder add a `-TRAILER` torn-body test) or narrow the change to the no-trailer path.
- [x] `crates/gateway-s3/src/streaming.rs:361` together with `crates/gateway-s3/src/error.rs:263`: `decode` now wraps **every** source error as `IncompleteBody`, and the S3 `classify` matches that wrapper (a top-level downcast only) before it checks `GatewayError` (`error.rs:270`). The old doc promised "a source error propagates unchanged"; that promise is gone. Nothing fails today: PutObject's source yields only axum body errors (`crates/gateway-s3/src/dispatch.rs:293-296`), and the multipart body check's source yields none (`crates/gateway-s3/src/multipart.rs:301`). The concrete future case is the dependent child #1194. `brief.md:91-93` says UploadPart may bound a quiet client "on the raw body before the decoder". If that bound, or #1191's deadline, yields a typed error, the client gets `400 IncompleteBody` instead of that error's own code. And if a `TransientFault` or `CommitUnknownResult` ever came through, the wire answer would be a 4xx while `wyrd_traits::classify` (`crates/traits/src/lib.rs:786-803`, which walks the whole cause chain) records it as Transient or Indeterminate. The decision: either accept this and note it on #1194, or make `classify` look inside `IncompleteBody`'s source for a typed error first. Tagged [human] because there is no failing input on this tree, and the choice belongs to the sibling's design.
- [x] `crates/gateway-s3/src/streaming.rs:361` with `crates/gateway-s3/src/error.rs:263`: **every** source error is now wrapped as `IncompleteBody`, and `classify` matches `IncompleteBody` before it looks at the wrapped error. The base's stated contract, "A source error propagates unchanged" (base `streaming.rs:281`), is gone. Nothing fails on this tree: PutObject's only source errors are hyper/axum body errors (`dispatch.rs:293-296`), and the multipart check's source never fails. But the brief's own follow-ups put a bound on the raw body before the decoder: #1194's quiet-client bound, and #1191's front-door body deadline (for example, a body-timeout wrapper). Any error such a wrapper yields would answer `400 IncompleteBody` "the request body did not arrive whole", not its own code. S3 answers an idle upload with `400 RequestTimeout`. That holds unless `classify` learns to look through `IncompleteBody`'s source. A human should decide now whether the decoder owns the answer for every source error or only for plain transport faults, so that #1191 and #1194 plan for it. Otherwise one of them rediscovers it.

## 7. Proven / not proven
- Proven by which oracle: gates overall = pass (stub oracles).
- Unproven / needs manual run: anything flagged in §6.

## 8. Ready-to-ship attachments
- patch.diff
- tracker-comment.md     (ALWAYS, every tracker item)
- build-notes.md         (builder rationale — for the human, not the reviewer)

## 9. Check sign-off                     ← human completes Check here
- Disposition confirmed / overridden:
- Outcome: merged-wider
- Iteration delta (if iterating):
- By / date: Eduard Ralph / 2026-12-10

## 10. Act candidates (hints for the next Act review)
- Plan advisory: 2 finding(s); brief revised: yes (plan-advisory-*.md)
- (empty is the common case)
- #1191/#1194: the decoder now wraps every source error as IncompleteBody (400) and classify matches it first — a body-timeout error routed through the source must be checked before that arm, or classify taught to look inside; also add a torn `-TRAILER` body test (now 400, untested).
