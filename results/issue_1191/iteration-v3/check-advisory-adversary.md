# Adversarial review: issue 1191 / s3-request-body-idle-bound

**Result: the fix was not refuted.** One test weakness is worth fixing, and one doc sentence claims slightly too much.

## Findings

- NEEDS-HUMAN [impl] — `crates/server/tests/s3_request_body_idle.rs:556`: no test holds the bound to 30 s from above. The quiet legs only reject an answer that comes *before* `IDLE` (`waited < IDLE`), and otherwise accept anything within `PATIENCE`, 60 s (`:70`). The UploadPart test is also lower-bound only (`crates/server/tests/s3_multipart_parts.rs:2115`, cap 90 s at `:141`). **Concrete case, run:** I set `REQUEST_BODY_IDLE` (`crates/gateway-s3/src/multipart_body.rs:57`) to 55 s in a scratch copy. Everything still passed: gateway-s3 lib 158, server lib 105, `s3_multipart_parts` 21, `s3_request_body_idle` 4. The brief's criterion is an answer "once it has sent nothing for 30 s", so the green run proves "between 30 s and 60 s". An upper limit on `waited` in `Leg::fault` (for example `IDLE` plus 15 s) closes it. Low severity: the shipped constant is correct.

- `crates/gateway-s3/src/multipart_body.rs:13-14` and `docs/design/architecture/06-runtime-view.md:26` say the bound "never cuts off" a client that keeps sending. That is true of body bytes, not of HTTP `Transfer-Encoding: chunked` framing bytes, which hyper does not surface as body data. **Concrete cases, run:** a signed DeleteObjects with `Transfer-Encoding: chunked`, all gaps 12 s or less, was refused `400 RequestTimeout` at 30 s in two forms: (a) whole body, then `0\r\n`, then three trailer lines 12 s apart; (b) a chunk-size line whose extension arrives one byte per 12 s. The same request with its *data* sent in four chunks 12 s apart answered `200`. No rebuild is asked for on this alone: no ordinary client spreads one framing element over 30 s, and it is the rule UploadPart already had, which the brief told Do to reuse. If the file is touched anyway, "keeps sending body bytes" would be exact.

## Attempted, could not refute

- **Red to green, re-run independently.** With the fix: 4 passed in 36 s. With `crates/gateway-s3` put back to the base and the test kept: 2 failed, 2 passed. All 13 route legs were named as never answered, as was the PUT quiet past its first stored chunk (`s3_request_body_idle.rs:739`, `:797`). The failures are the asserted defect, not a compile error. The two that pass on the base are controls (slow client, torn body), so they show unchanged behaviour and not the fix.
- **Production path.** The test drives the real router, SigV4 check, decoder and write path over loopback. It has no mock of the body or the timer.
- **A route that escapes the bound.** `dispatch` wraps the body once, before auth and routing (`crates/gateway-s3/src/dispatch.rs:54`), and I found no other read of a request body in the crate.
- **Silent clients the tests do not cover, run over a socket.** `Expect: 100-continue` with no body byte ever sent: `100 Continue`, then `400 RequestTimeout` and close at 30.0 s. Requests answered without reading the body (bad signature `403`, absent bucket `404`, a listing sent with an unfinished body `200`): answered and closed within 2 ms.
- **A false stall while the gateway is busy.** `stream_write_data` awaits the body and the chunk write in sequence (`crates/core/src/write.rs`), so no read is left waiting, with its timer armed, during a slow chunk write.
- **Error mapping.** `torn_put` (`dispatch.rs:565`) keeps the base's `500 InternalError` for a torn single-shot PUT: the torn-body test passes on base and fix alike. `DeclaredLengthSource` passes the body's error on unwrapped, so its downcast works.
- **Markers.** No `deferred: #1191` is left under `crates/` or `docs/`.

## Limits of this pass

- `C5-mutants` is still `pending` in `check-gates.json`, so no mutation sweep has covered this diff. I ran only the one hand mutation above.
- I did not check an `aws-chunked` PutObject sent with `Transfer-Encoding: chunked` for the framing case in the second finding.
- `$PDCA_SCRATCH` was read-only in my sandbox, so the scratch build went under `$TMPDIR`. It has been removed.

<!-- pdca:leaf-complete -->
