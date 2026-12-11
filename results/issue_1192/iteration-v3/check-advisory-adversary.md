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
