# Adversarial review: issue 972

**Verdict: the fix itself is not refuted.** I found one hole in the tests, which the patch opened, and one doc nit.

- NEEDS-HUMAN [impl] — `crates/validate/tests/s3_client_nonconforming_responses.rs:1583-1590`: the patch removes the only test that a `204` framing a body is refused as `BodyError::Framing` on a GET. `get_object` now stops at the status, so its cases no longer reach the `204` arm of `Framing::of` (`crates/validate/src/s3/response.rs:143`). Ranged and conditional GETs still depend on that arm, and the patch documents the behaviour for them at `crates/validate/src/s3/error.rs:185-187`, with no test behind it.
  - **Failing case:** I changed the arm to `204 => !get && !matches!(framing, …)`, which stops refusing these responses on GETs. With the patch, the whole `wyrd-validate` suite passes. On the base source and tests, the same change fails `a_204_with_body_framing_is_refused` (`204-chunked-nothing-sent [GET]: accepted as a 0-byte object of 5`).
  - **Not covered elsewhere:** the HEAD `204` case (`crates/validate/tests/s3_client_smoke_verbs.rs:4278`) sends `gzip, chunked`, which is untrusted whatever the status. The deferred `C5-mutants` gate works on the diff, and this line is not in it.
  - **Severity:** low. Behaviour is correct today: `get_object_range` answered `204` with `Content-Length: 5`, or with `Transfer-Encoding: chunked`, returns `BodyError::Framing`.
  - **Fix:** add a ranged GET answered `204` with `Transfer-Encoding: chunked` and nothing after the head, expecting `BodyError::Framing`.
- Doc nit, no action needed for acceptance: `crates/validate/src/s3/answer.rs:208-211` still says framing is refused "as `S3Client::get_object` refuses it" and lists a `204` that frames a body. `get_object` now refuses that `204` for its status. The patch corrected the same statement in `s3/error.rs` but not here.

## Attempted and not refuted

- **Red→green evidence:** reproduced in a scratch copy. With `crates/validate/src` reverted, `s3_client_get_status` has 1 failure and 3 passes: six of the seven 2xx cases come back as whole objects, and the unframed `204` as `LengthUndeclared`. With the fix, 4 of 4 pass, as do all 28 tests in `s3_client_nonconforming_responses`. The tests drive the production `S3Client` over loopback, and they match the client's own wording, not a bare status number that the SDK's report would quote anyway.
- **Other inputs to the status check** (`crates/validate/src/s3/response.rs:374`): each of these is `Unreadable` with the right status, request id and wording:
  - `205`, `226`, and a `206` with no reason phrase;
  - a `206` whose `Content-Range` covers the whole object;
  - a `206` with a valid or malformed `x-amz-checksum-crc32`, or a malformed `Last-Modified`;
  - a `206` with `gzip, chunked`, with no framing header, or cut short;
  - a `204` followed by stray bytes.
- **A `200` carrying `Content-Range: bytes 0-99/3000`:** still returned as a 100-byte object. This is not a defect in the patch: the brief's criterion is the status alone, and RFC 9110 §14.4 gives `Content-Range` no meaning on a `200`.
- **Spill-over to other verbs:** none found. `ResponseGuard::streaming_success` is used only by `get_object`; `smoke`'s whole GET uses `get_object_fetched` (`crates/validate/src/s3/verbs.rs:249`), which the brief leaves out of scope.
- **Iteration 1 carry-forward:** addressed. `docs/design/architecture/05-building-block-view.md:344` now separates the plain GET's `200` rule from the other GETs, and it matches the code.

<!-- pdca:leaf-complete -->
