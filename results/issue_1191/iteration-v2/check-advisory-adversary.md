# Adversarial review: issue 1191 (advisory)

**Result: I tried to refute the evidence, the fix and the verdict, and could not.** No NEEDS-HUMAN items. The one blocking gate row (T4-batch-review) is about test hygiene, not the fix; see the last section.

I built a scratch copy of `$PDCA_TARGET`, re-ran the red→green proof there, and added a probe test for cases the patch's own test leaves out. Each of my runs is a single run.

## The evidence

- **The red→green proof reproduces.** With the fix, all 3 tests in `crates/server/tests/s3_request_body_idle.rs` pass (36 s). With `crates/gateway-s3` put back to the base and the test kept, `a_client_that_goes_quiet_is_timed_out_on_every_route_and_changes_nothing` (`crates/server/tests/s3_request_body_idle.rs:659`) fails by assertion. It names all 13 legs as "no answer 60s after its last byte". This matches `gate-logs/C4-verify.log`.
- **It tests production code, not a copy.** The requests go over a real socket through the router, SigV4, decoder and write path. The bound is applied once, at `crates/gateway-s3/src/dispatch.rs:54`, before any route is chosen. I found no route that still receives the raw `Body`.
- **The other two tests are controls, not proof of the fix.** `a_slow_client_that_keeps_sending_is_never_cut_off` (`:718`) and `a_torn_body_keeps_the_answer_of_its_route` (`:766`) pass on the base too. That is the right result: the torn-body one shows each route's status and error code are the same before and after the fix.

## The fix: inputs that could have broken it

- **A PutObject that stalls after a storage chunk is written: holds, but the patch does not test it.** Every PutObject leg sends about 1,000 bytes, so none stalls after the write path has leased and stored a chunk (`crates/core/src/write.rs:852`). I sent half of a 3 MiB body over an existing key, then went silent, in the signed, unsigned and `aws-chunked` forms. All three got `400 RequestTimeout` at about 30.0 s, and the old object was still served. The body's error comes back unwrapped (`crates/core/src/write.rs:875`), so the error mapping sees it.
  - Two `pending:` lease records were left in the store. That is the existing design for an abandoned upload, and nothing was published. It does mean the test's "no record in the store changes" holds only for bodies under one chunk. A leg like this would be a cheap addition if the file is reopened.
- **Keep-alive connections: hold.** Every request in the patch's test sends `connection: close`, so it does not show that the connection is released otherwise. Without that header, DeleteObjects and PutObject were answered at about 30.0 s and the server closed the socket straight away.
- **Other ways to stall: hold.** I tried a head with no body bytes, `Expect: 100-continue` with no body, and `Transfer-Encoding: chunked` stopping after one chunk or just before the last chunk. All got `400 RequestTimeout` at about 30.0 s.
- **A slow backend blamed on the client: could not construct it.** The timer starts only when a read finds nothing (`crates/gateway-s3/src/multipart_body.rs`, `poll_next`). `stream_write_data` awaits each read to completion and never leaves one half-polled while it writes a chunk, so a slow chunk write is not counted.
- **Lost error distinctions: none found.** All four callers of `buffer_capped` handle a stalled client separately (`bulk_delete.rs:191`, `copy.rs:409`, `multipart.rs:557`, `multipart_complete.rs:240`). `torn_put` (`dispatch.rs:565`) keeps the existing `500` for a torn single-shot PUT, which the brief asks for and #1218 owns.
- **UploadPart: unchanged.** Its stalled-body and slow-body tests pass in `gate-logs/C4-ci.log` (lines 4679-4680).

## The verdict and the gates

- **T4-batch-review: its findings are true as written, but I found no failure behind them.** They are already on the blocking gate row, so I am not raising them again as separate items.
  - The server task's handle is discarded at `crates/server/tests/s3_request_body_idle.rs:137`. Each `#[tokio::test]` has its own runtime, which cancels the task when the test ends. Of the 15 `s3_*.rs` test files that build an `S3Gateway` directly, only 3 call `abort()`.
  - The connects and writes at `:424` and `:476` have no timeout. The claim that this lets the test hang did not show up: on the base, where no route ever answers, the run still ended by assertion in 65 s. The bodies are about 20 KB at most.
- **C5-mutants has not run.** It is deferred to the settled round, and I ran no sweep of my own, so nothing here speaks to surviving mutants.
- **The 97.5% diff coverage is not hiding a gap.** The two missed lines (`crates/gateway-s3/src/multipart.rs:447` and `:478`) are UploadPart's `aws-chunked` and unsigned arms. The patch only renames their argument, and that gate runs only the patch's own tests.

<!-- pdca:leaf-complete -->
