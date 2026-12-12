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
