# Adversarial review — issue 972 (round 3)

**Result: could not refute the fix.** No NEEDS-HUMAN items. I re-ran the evidence in a scratch copy
of `$PDCA_TARGET`; it did not rest on the gate logs alone. The last two bullets are notes, not
requests for work.

## Attempts that failed to refute it

- **Red→green evidence: holds.** With only `crates/validate/src/s3/response.rs` reverted to the base,
  `crates/validate/tests/s3_client_get_status.rs:487` fails with all 12 answers wrongly classified,
  the issue's three as `Ok` (a 100-byte object for the `206` and the `203`, an empty one for the `204`
  with `Content-Length: 0`). With the fix, 3 of 3 pass. This matches `gate-logs/C4-verify.log`. The test
  drives the production `S3Client` over a real loopback socket, with nothing re-implemented or mocked.
- **Round-2 carry-forward (lost `204` framing coverage): really fixed.** I disabled the `204` arm of
  `Framing::of` for GETs only (`crates/validate/src/s3/response.rs:146`), with the fix in place.
  `a_204_with_body_framing_is_refused` then fails at
  `crates/validate/tests/s3_client_nonconforming_responses.rs:1650` (`Overrun` in place of `Framing`).
- **Loosened expectations: none found.** The changed plain-GET cases now require `Unreadable`, status
  204 and the client's own wording. All six fail on the base, so they are not vacuous.
- **Inputs the patch's tests do not send: all refused** at
  `crates/validate/src/s3/response.rs:377`, with the right status, request id and `HTTP <status>`
  detail. Tried: `202`, `205`, `207`, `226`; a `103` interim response before a `206`; and a `206` with a
  wrong `x-amz-checksum-crc32`, a malformed `Last-Modified`, bytes past its `Content-Length`, both
  framing headers, or two request ids. A `103` before a `200` is still the object. `300` and `304`
  still classify as `Service`.
- **`200` carrying `Content-Range: bytes 0-99/3000` and 100 bytes: still `Ok`, 100 bytes**
  (`crates/validate/src/s3/response.rs:377`). Not counted as a refutation: RFC 9110 §14.4 gives
  `Content-Range` no meaning on a `200`, and the brief limits this change to the status rule.
- **`smoke`'s own whole GET as a bypass: no leak.** `get_object_fetched`
  (`crates/validate/src/s3/verbs.rs:249`) sends no `Range` and accepts any 2xx, but the matrix holds
  that row to `200` (`crates/validate/src/matrix.rs:1058`), so a `206` there is a `protocol` finding.
  The brief puts these verbs out of scope.

## Notes, no action required

- **Reach of the fix.** No production code calls `S3Client::get_object`
  (`crates/validate/src/s3.rs:377`) today: its only callers are tests, and `smoke` uses the verb above.
  The change corrects the library contract for later scenarios. It does not change anything the
  shipped binary reports now, so the PR text should not claim that it does.
- **One doc comment is slightly behind.** `crates/validate/src/s3/answer.rs:208-210` says the framing
  cases, "a `204` that frames a body" included, are refused "as `S3Client::get_object` refuses it". That
  method now refuses such a `204` for its status, as `crates/validate/src/s3/error.rs:185-188` says. It
  is still refused, so the comment is imprecise rather than false, and not worth a rebuild on its own.

Not covered: the `C5-mutants` row is still pending (deferred to the settled round). I ran the one
targeted mutant above, not a sweep, and did not re-run `cargo xtask ci`; for that I rely on
`gate-logs/C4-ci.log`, which ends "all checks passed".

<!-- pdca:leaf-complete -->
