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
