# Adversarial review: issue 1105 (refused-reply-is-not-no-response)

**I could not refute the fix for the brief's defect.** I rebuilt it in a scratch copy and attacked it there. One finding needs a human decision. It concerns whole HTTP answers, which the brief does not cover, not refused replies.

## Finding

- NEEDS-HUMAN [human] — **A valid, readable S3 refusal sent during an upload is classed as an "unusable reply", its error code is dropped, and `smoke` would call it INCONCLUSIVE instead of FAIL.**
  - **Where:** `crates/validate/src/s3/wire.rs:238` (`ReplyFault::RequestCut`), mapped at `crates/validate/src/smoke/observe.rs:126`.
  - **Failing case:** an endpoint reads the head of a PUT, answers `403 Forbidden` with `<Error><Code>AccessDenied</Code></Error>`, and closes.
    - 1 MiB and 4 MiB PUTs: 300 of 300 each gave `the endpoint answered HTTP 403, but the connection failed before the client had sent its whole request: … Connection reset by peer`. `AccessDenied` is lost, although the client has read those bytes.
    - 64 KiB PUT in 16 KiB pieces: 298 of 300 gave `S3 error response: HTTP 403, code AccessDenied` and 2 gave the text above. The same answer is classified by a race.
  - **Why it is not settled by the brief:** the brief keeps `smoke` INCONCLUSIVE "for a reply with no readable head", because the matrix has no rule for "an answer without a status". This reply has a readable head and a status.
  - **The patch's own reason is false here:** `crates/validate/src/matrix.rs:547` says an `UnusableReply` "has no status to judge, so it is judged as" no answer, and `observe.rs:103` says it "has no head either". `BeforeRequest` and `RequestCut` both carry a parsed status. The invariant at `matrix.rs:9` is that the verdict never claims less than the answers prove.
  - **How much it matters today:** little for `smoke`. Its objects stop at 64 KiB, and at that size in one 64 KiB piece all 300 PUTs gave the proper `403 AccessDenied`. I did not get the INCONCLUSIVE verdict out of the binary; it follows from the mapping. It will matter to any later scenario with larger objects. It is not a regression: the base says `NoResponse` for this case.
  - **Decision:** either accept it, and have those two comments corrected (a follow-up issue could cover the rest), or require a whole 4xx/5xx head to be reported as the S3 error it is.

## Attempted, could not refute

- **Red→green evidence.** Reproduced independently. With the fix, 8 of 8 pass. On the base commit with only the test added, 4 of 8 fail, each because the error is `NoResponse` or the text says "no answer". The (b) and (c) tests pass on both sides, as the brief predicts. The test drives the production `S3Client` and the real binary over loopback TCP, with no parallel re-implementation, and names no variant the patch adds.
- **Iteration 1, finding 1: a PUT hung up on with garbage** (`wire.rs:227`). Fixed. 4 MiB uploads answered `NOT HTTP` and then closed or reset were reported as answered, with the parser's reason, in 300 of 300 runs. With nothing sent, 300 of 300 stayed `NoResponse`.
- **Iteration 1, finding 2: a valid reply before the request called "not HTTP"** (`wire.rs:235`). Fixed. Over 800 calls to an endpoint that sends a 503 on accept, none was called unreadable or `NoResponse`. Over 800 calls to one that sends a `220 mail ready` banner, all gave the parser's reason.
- **Other replies, on every verb.** A TLS alert, `HTTP/2.0`, a lone NUL, two bytes of garbage with no newline, status `099`, a bad or conflicting `Content-Length`, a refused header followed by a cut, garbage after `100 Continue`, and a head too large to hold: none was reported as `NoResponse` while the connection stayed up long enough to deliver the refused bytes. For HEAD, a bad `Content-Length` is reported as an answer with a framing fault. A non-UTF-8 header value is not turned into `NoResponse` either.
- **Weak tests.** `C5-mutants` is still pending, so I hand-mutated the new arms. Three mutants compiled and all were killed: `UnusableReply` dropped from `ends_the_run` (`smoke.rs:1209`), the `is_canceled` guard disabled (`wire.rs:235`), and the follow-up text put back to "no answer" (`matrix.rs:1434`). A fourth, ignoring the method in `parsed`, did not compile, so it shows nothing.
- **Flakiness.** The hang-up tests rely on a 200 ms wait. The new test file passed 60 of 60 runs with 48 busy loops on 32 cores.

## Note, no action needed

- An endpoint that sends only `100 Continue` and then closes is still "no response from the endpoint". `wire.rs:218` documents this and a unit test pins it. The public doc at `crates/validate/src/s3/error.rs:40` does not mention interim heads.

<!-- pdca:leaf-complete -->
