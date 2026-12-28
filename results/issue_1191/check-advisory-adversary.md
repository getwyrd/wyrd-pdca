# Adversarial review — issue 1191 / s3-request-body-idle-bound (round 4)

**Result: not refuted.** I attacked the red→green evidence, the fix and the gate claims, and found
no failing case. There is no NEEDS-HUMAN item. Everything marked "run" below was run in a scratch
copy of the target.

## The evidence

- **Red→green reproduces, and red for the right reason.** Run: with the fix, 4 of 4 pass in 36 s.
  With `crates/gateway-s3` put back to the base and the test kept, 2 of 4 fail by assertion. The
  message at `crates/server/tests/s3_request_body_idle.rs:748` names all 13 legs (ten operations,
  PutObject in four forms) as "not answered and closed within 60s". The two tests that pass on the
  base are the controls (slow client, torn body), as they should be. The test drives the real
  router, SigV4 check, decoder and write path over a socket, not a copy of them.
- **The round 3 finding is closed.** I tried to raise the bound without a test noticing. Run:
  `REQUEST_BODY_IDLE` (`crates/gateway-s3/src/multipart_body.rs:59`) at 31 s fails the
  virtual-clock test at `crates/gateway-s3/src/tests.rs:523`. At 50 s, both quiet-client tests fail
  with "not from 30s to 45s" (`crates/server/tests/s3_request_body_idle.rs:559`).
- **A total deadline would be caught.** This is the approach reverted in `e6a7b0a`. Run: with the
  reset at `crates/gateway-s3/src/multipart_body.rs:197` removed, every leg answers at 25 s and
  fails, and the slow-client control fails too.
- **The kept torn-body answers are really tested.** Run: bypassing `torn_put`
  (`crates/gateway-s3/src/dispatch.rs:565`) turns the single-shot PUT's `500 InternalError` into
  `400 IncompleteBody`, and `crates/server/tests/s3_request_body_idle.rs:886` fails.

## The fix

- **Inputs the patch's tests do not cover; none broke it.** All run over a socket. Each of these
  got `400 RequestTimeout` at about 30 s, and the object did not exist afterwards:
  - a PUT that leases a chunk, trickles for 25 s, then goes silent, so its lease lapses before the
    bound fires; the body's error is returned first (`crates/core/src/write.rs:875`)
  - an `aws-chunked` PUT over `Transfer-Encoding: chunked` whose last HTTP chunk never comes
  - a head with no body byte at all
  - an `aws-chunked` PUT of exactly one storage chunk that waits only for the transport's end
  - a stall on the second request of a keep-alive connection
- **A sender just inside the bound is served.** Run: a small PUT with two 29 s gaps answered `200`
  after 58 s.
- **No route found that reads the body around the bound.** The body is wrapped once, before
  authentication and routing (`crates/gateway-s3/src/dispatch.rs:54`), and `RequestBody::of` is the
  only production use of the raw body stream (`crates/gateway-s3/src/multipart_body.rs:122`). Run: a
  PUT to an absent bucket and a GET with a stalled body, neither of which reads the body, were
  answered and closed in under 0.1 s.
- **No call site still turns a stall into another error.** The four that buffer a body each have a
  `Stalled` arm: `crates/gateway-s3/src/bulk_delete.rs:191`, `copy.rs:409`, `multipart.rs:557` and
  `multipart_complete.rs:240`. None has a wildcard arm, so dropping it would not compile.
- **UploadPart did not regress.** Run: `s3_multipart_parts` 21 of 21, `wyrd-gateway-s3` lib 158 of
  158. This also covers the two lines the diff-coverage gate lists as missed
  (`crates/gateway-s3/src/multipart.rs:447` and `:478`): they are UploadPart's arms, which that gate
  did not run.

## The verdict and the docs

- **The architecture text claims no more than the code does.**
  `docs/design/architecture/06-runtime-view.md:26` says a slow upload may still fail on its leases
  (#1363), and that request heads and idle keep-alive connections have no such bound. The second
  point holds: `axum::serve` 0.8.9 sets no timer on its connection builder. No `deferred: #1191`
  marker is left in `crates/` or `docs/`.
- **Not settled here:** the `C5-mutants` row in `check-gates.json` is still `pending`. I ran four
  hand mutations, not a sweep, so they do not stand in for that gate.

<!-- pdca:leaf-complete -->
