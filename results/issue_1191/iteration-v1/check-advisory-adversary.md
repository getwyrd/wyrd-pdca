# Adversarial review: issue 1191, s3-request-body-idle-bound

**Outcome: not refuted.** I re-ran the proof in both directions and found one input the patch's wording does not cover. It is contrived and changes nothing stored. No finding needs a human decision or a rebuild.

## What broke

- **"Never cuts off one that keeps sending" is not literally true for `Transfer-Encoding: chunked`** (`crates/gateway-s3/src/multipart_body.rs:7-10`, `docs/design/architecture/06-runtime-view.md:26`). `RequestBody::of` (`multipart_body.rs:133`) reads above hyper's chunked decoder, so transport framing bytes do not count as sending.
  - Failing case, run against the patched gateway: a signed DeleteObjects sent one data byte, then trickled the next chunk-size line one byte every 8 s. It was refused `400 RequestTimeout`, though it was never silent for more than 8 s. The same request with its framing sent in one write answered `200`.
  - The victim key was still there afterwards, so the request failed closed.
  - Reach is small. Single-shot PutObject requires a `Content-Length`, and `aws-chunked` framing does count as sending. UploadPart measured at the same layer before this patch.
  - Not raised as NEEDS-HUMAN: no ordinary client sends this way. If the text is touched again, "body bytes" is more exact than "bytes".

## What I tried and could not refute

- **Red→green evidence.** In a scratch copy, the new test passed 4 of 4 with the fix (32 s). With only `crates/gateway-s3` reverted it failed by assertion, 17 of 17 silent clients unanswered after 60 s. That matches `gate-logs/C4-verify.log`. The other three tests pass on the base too, as the file says: they are controls, not evidence of the fix.
- **Production path.** The test drives the real router, SigV4 verifier, decoder and write path over loopback sockets (`crates/server/tests/s3_request_body_idle.rs`). `the_same_requests_sent_whole_are_served` shows each mutating request does change state when sent whole, so "nothing changed" is not vacuous.
- **A route that escapes the bound.** `dispatch` wraps the body once, before routing (`crates/gateway-s3/src/dispatch.rs:55`), and every handler takes `RequestBody`. I found no other reader of the raw body in the crate's production code.
- **Other stall shapes, run against the patched gateway.** Both of these answered `400 RequestTimeout` at 30 s and closed the connection:
  - a head with no body byte at all;
  - a chunked body whose last chunk never comes.
- **Requests that never read the body.** A PUT to an absent bucket and a GET that declares a body answered in about 8 ms and closed the connection.
- **A slow store mistaken for a silent client.** `stream_write_data` awaits each read to completion before it stores a chunk (`crates/core/src/write.rs:874`), so no armed bound runs while a chunk is being written.
- **Stalls in the `aws-chunked` trailer section.** By reading, not by a run: every decoder read goes through `fill_bounded`, which wraps the source error where `request_body_error` looks for it (`crates/gateway-s3/src/error.rs:348`).
- **Torn-body answers.** Status and code are pinned per route by `a_torn_body_keeps_each_routes_answer`, which passes before and after the fix. The `aws-chunked` client message is the same text in both classifier arms.
- **Weak unit tests.** `C5-mutants` is still pending, so I ran one narrow sweep over `RequestBody*` and `buffer_capped`: 39 mutants, 12 caught, 27 unviable, none survived. It does not replace the gate's sweep of the whole diff.
- **Leftovers.** No `deferred: #1191` marker remains, and I found no other text still saying the wait is unbounded.

## Limits of this pass

- I did not re-run the full `cargo xtask ci`. The UploadPart results come from `gate-logs/C4-ci.log`, where its stalled and slow-body tests both pass.

<!-- pdca:leaf-complete -->
