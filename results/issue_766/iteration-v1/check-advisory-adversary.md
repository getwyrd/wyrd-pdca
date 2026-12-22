# Adversarial review: issue 766 / s3-copy-object

Line numbers are the patched tree: `patch.diff` applied to `00f4f49` in a scratch clone.
`$PDCA_TARGET` itself is at `6f1e868`, without the patch. Everything below was run there unless
it says "by reading".

**Result: one refutation holds (the first bullet).** The red→green evidence holds, although its
gate is red.

## Findings

- NEEDS-HUMAN [impl] — `crates/gateway-s3/src/copy.rs:138`: **a date precondition the gateway
  cannot parse is dropped, and the copy overwrites the destination under a `200`.**
  `evaluate_conditionals` (`crates/gateway-s3/src/object.rs:546`, dates at `:561` and `:576`) ignores
  an unparsable date. That is right for a GET, but here it turns a guarded overwrite into an
  unguarded one. It breaks criterion (f), the brief's invariant ("that operation or an error, never
  another one under a 200") and the module's own claim at `copy.rs:17` ("served or refused, never
  ignored"). Two cases, each run over the wire with a destination holding `EARLIER`:
  1. *Signed, malformed.* `x-amz-copy-source-if-unmodified-since: Sun, 06 Nov 1994 08:49:37 GMT`
     answers `412`. The same instant as `1994-11-06T08:49:37Z`, `Sun, 6 Nov 1994 08:49:37 GMT`,
     `… +0000`, `… UTC` or `784111777` answers `200`, and the destination becomes the source's bytes.
     `x-amz-copy-source-if-modified-since: 2100-12-31T23:59:59Z` does the same.
  2. *Tampered on the path, signature still valid.* The client signs `Sun, 06 Nov 1994 08:49:37 GMT`,
     and someone on the path doubles the space after the comma, or makes it a tab. SigV4 folding
     (`sigv4.rs:220`) keeps the signature valid, the date no longer parses, and the `412` becomes a
     `200` with the destination overwritten. Both date headers are affected. This is the attack §4
     exists to stop. The patch closes this same folding hole for the source name
     (`copy.rs:199-201`, `:219`) but not for the conditions.

  Suggested fix: in `copy_object`, refuse with `400 InvalidArgument` when either date header is
  present and `parse_http_date` returns `None`. That closes both cases and leaves GET and HEAD alone.
  By reading only: a source with no stored `modified` skips its date conditions in the same way, so
  decide that case too.

- NEEDS-HUMAN [impl] — `crates/server/tests/s3_copy_object.rs:756`: **the conditions test cannot see
  the defect above.** Every date it sends is a well-formed IMF-fixdate, and the unit test at
  `crates/gateway-s3/src/tests/copy.rs` (`a_failed_condition_is_412_from_the_resolve_and_writes_nothing`)
  does the same. Add a malformed date and a date whose whitespace is changed after signing, each
  asserting a refusal and an unchanged destination.

- NEEDS-HUMAN [impl] — `crates/gateway-s3/src/copy.rs:134`: **a stated rule has no test.** The comment
  says the conditionals judge the time a HEAD of the source would show. Replacing
  `shown_modified(read.modified, now_secs)` with the raw `read.modified` leaves all 8 `copy` unit
  tests and all 13 wire tests green. A unit case with a source stamped in the future and an
  `if-modified-since` between now and that stamp separates the two (`412` as written, a copy if raw).

- NEEDS-HUMAN [human] — `crates/gateway-s3/src/tests/copy.rs:1`: **C4-verify's `fail` is a gate fault,
  so sign-off rests on a hand run.** The gate treats any added `*/tests/*.rs` file as an integration
  target. It ran `-p wyrd-gateway-s3 --test copy` for what is a `src/tests/` unit-test module, and
  cargo found no such target, so neither leg was tested. C4-diff-cov is `unverifiable` for the same
  reason, so the diff's coverage is unmeasured. Rebuilding will not clear either row while the file
  has that path. My run of the binding test: **base 0 of 13 pass, all failing by assertion on the old
  `501`; patched 13 of 13 pass**. Decide whether to accept that or fix the gate first.

- NEEDS-HUMAN [human] — `crates/gateway-s3/src/copy.rs:149`: **does the rubric's "seeded Tier-0 DST
  coverage" rule apply to this verb?** T4 raises it three times as blocking, and the brief does not ask
  for it. The copy adds no commit shape: it joins the existing streaming GET and streaming PUT.
  Neither of those is driven from `crates/dst` today, so the gap is older than this diff. Either
  record it as deferred to an issue or widen the scope; iterating on this patch will not settle it.

## T4 findings I would not send back

- Destination `If-Match` / `If-None-Match` (`copy.rs:160`): the brief rules these out, and an ordinary
  PUT ignores them too (`PUT` with `If-None-Match: *` over an existing key answered `200` in my run).
- Destination encryption headers (`copy.rs:180`): the ordinary PUT ignores these as well (no code
  in `gateway-s3` reads them), and the brief treats headers PUT ignores the same way here, though its
  list does not name encryption.
- ETags holding U+FFFE or U+FFFF (`copy.rs:344`): not reachable in production. The only production
  implementation answers a hex SHA-256 (`crates/server/src/lib.rs:719`).
- Distinct chunks (`s3_copy_object.rs:572`): a copy that shared the source's chunks would add no chunk
  directories, and the test requires three, so it would fail.
- The response parser accepting `0\r\n` without the final CRLF (`s3_copy_object.rs:440`) is real, but
  it is a test-helper nit.

## Attempted and could not refute

- **§3, the stored time.** Answering the proposed time instead makes
  `a_published_object_answers_the_time_its_own_commit_stored` fail, so that test has teeth.
- **Re-chunking.** A multipart source whose parts do not align with the chunk size copies
  byte-identical, and `stream_write_data` re-buffers pieces of any size (by reading).
- **Signature coverage.** By reading, a non-ASCII signed value is refused in `verify`, and a repeated
  or unlisted copy header is refused `403`. Only the whitespace folding above gets through.
- **Real aws-cli 2.31.35** against the in-process gateway. `s3 cp` and `s3 mv` worked within a bucket
  and between two, including keys with a space, `+`, `?` and `é`, and so did a copy onto itself with
  `REPLACE`. A 9 MiB `mv` failed on `GetObjectTagging` with the source still in place, as the docs say.
  I could not check the brief's required record of such runs, because `build-notes.md` is withheld.

<!-- pdca:leaf-complete -->
