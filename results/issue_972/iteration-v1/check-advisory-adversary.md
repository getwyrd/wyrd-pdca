# Adversarial review: issue 972, plain GET accepts only 200

I could not refute the code fix or its red→green proof. One finding stands: the living architecture doc is now wrong.

## Findings

- NEEDS-HUMAN [impl] — `docs/design/architecture/05-building-block-view.md:344` still states the old acceptance rule, and the patch does not touch it. It says: "A successful GET is outside the budget: its body streams, and is accepted with a correct `Content-Length` or with complete chunked framing, while a close-delimited body or chunked framing cut short is a body error."
  - Failing case: a plain GET answered `206` with `Content-Length: 100` and 100 bytes meets that sentence, but `crates/validate/src/s3/response.rs:374-375` now refuses it. A `204` with no framing header used to be a body error and is now `Unreadable`.
  - The same paragraph lists what the client reports as unreadable, and the new case is missing from it.
  - Rule: `AGENTS.md:113-114` says to update the living architecture "whenever the system changes", and `AGENTS.md:171-174` makes docs currency a merge requirement. Whether a client library method is an "API operation" is arguable. That the sentence is now false is not.
  - This is what the three blocking `T4-batch-review` findings report, so that red is warranted, not noise. The brief's scope names only the two source doc texts, which probably explains the miss.
  - Fix: say that a plain GET's object is a `200` only and any other 2xx is unreadable. Keep the ranged and conditional GETs as they are, since they still stream any 2xx.

## Attempted, not refuted

- **Red→green evidence.** I re-ran both legs in a scratch copy.
  - With the fix, `s3_client_get_status` passes 4 of 4 and `s3_client_nonconforming_responses` passes 28 of 28.
  - With `crates/validate/src` reverted and the tests kept, `crates/validate/tests/s3_client_get_status.rs:255` fails on all seven cases. Six come back as whole objects, and the `204` with no framing header comes back as `Body(LengthUndeclared)`.
  - The test drives the production `S3Client` over loopback. It matches the client's own sentence, not the bare status number, so the SDK's debug output cannot satisfy it.
- **Edited expectations** (`crates/validate/tests/s3_client_nonconforming_responses.rs:1583-1609`). They are tighter, not looser. The GET cases now pin the status, request id and refusal text, and the PUT and DELETE cases gained a detail check they lacked. All six GET cases are red on the base.
- **Inputs the patch does not test.** I probed the patched client with each of these to a plain GET:
  - Refused as `Unreadable` with the right status: a `206` whose body never arrives on a connection held open (refused in about 2 ms, not at a deadline), a `206` with an unparseable `Last-Modified`, with `Transfer-Encoding: gzip`, with a checksum header or with an `<Error>` body, and a `103` followed by a `206`.
  - A `204` with no request id reports `None` for it.
  - Unchanged: a `100` followed by a `200` is still the object, and a `304` is still a `Service` error.
- **`200` with `Content-Range: bytes 0-2/3000` and 3 bytes.** It is still returned as a 3-byte object. I do not count this against the patch: the brief's criterion is the status alone, and RFC 9110 §14.4 gives `Content-Range` no meaning on a `200`.
- **Spill-over to other verbs.** `ResponseGuard::streaming_success` has one caller, `crates/validate/src/s3.rs:374`. The ranged, conditional and `smoke` GETs use a different interceptor (`crates/validate/src/s3/verbs.rs:249-310`), so the new rule cannot reach them.
- **Panic path.** The `expect` at `crates/validate/src/s3.rs:390` relies on the framing slot being filled. A non-`200` returns an error before the SDK can produce an output, so the slot is always filled when it is read.
- **Flakiness.** The new test binary ran 150 times in sequence and 200 times at 32 in parallel with no failure.

## Context for sign-off

- No scenario calls `S3Client::get_object` today. `smoke` reads whole objects through `get_object_fetched` (`crates/validate/src/smoke.rs:755`), and the capability matrix judges that status. The fix therefore protects the client's contract and later scenarios, and does not change what `smoke` reports. This matches the brief's scope.
- `C5-mutants` is still pending, and I ran no mutation sweep.

<!-- pdca:leaf-complete -->
