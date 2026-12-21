# Adversarial review — #1221 CreateBucket / HeadBucket (iteration 3)

**Evidence re-run (not a finding).** I re-ran the evidence in a scratch copy of `$PDCA_TARGET` (since deleted). As shipped, `s3_bucket_create_head` passes 12/12. It drives the production path: `serve_s3` over the real `Gateway`, on redb in memory. Then I deleted `.require_absent(key.clone())` at `crates/server/src/lib.rs:839`. Only leg (C) went red, with `left: [(200, None), (200, None)]` against `right: [(200, None), (409, Some("BucketAlreadyOwnedByYou"))]`. The base red in `gate-logs/C4-verify.log` is real too: all 12 legs fail by assertion on `400 InvalidRequest`, not by a build error. The red→green claim holds, and the forced overlap is what proves the race.

## Findings

- NEEDS-HUMAN [impl] — `crates/gateway-s3/src/bucket.rs:118` **and** `:129`: a body that is not XML creates a bucket. Rust's `str::trim()` strips every Unicode whitespace character, but XML whitespace is only space, tab, CR and LF. **Reproduced end to end:** `PUT /photos` whose body is one U+00A0 (no-break space) answers `200` and writes `bucket:…`, while the body `hello` answers `400 MalformedXML`. A unit probe of `location_constraint` gives `Ok(None)` for bodies of U+000B, U+0085, U+00A0 and U+2028. T4 named only `:118`, but the same `trim()` guards text children at `:129`: `<CreateBucketConfiguration>\u{A0}</CreateBucketConfiguration>` also gives `Ok(None)`, and the comment there says non-whitespace text is malformed. Fixing only `:118` leaves this second case open. Fix: test for XML whitespace (`' ' | '\t' | '\r' | '\n'`) at both sites. Add a leg: an NBSP-only body → `400 MalformedXML`, no record.
- NEEDS-HUMAN [human] — `crates/gateway-s3/src/bucket.rs:264` together with `:143-144`: on a non-`us-east-1` deployment, three spellings that S3 reads as `us-east-1` get two different answers. **Reproduced** on a gateway configured for `eu-west-1`:
  - empty body → `200`
  - `<CreateBucketConfiguration/>` → `200`
  - `<CreateBucketConfiguration><LocationConstraint/></CreateBucketConfiguration>` → `400 IllegalLocationConstraintException`

  AWS regional endpoints refuse all three. A lenient single-region gateway would accept all three. The brief's leg (E) only covers bodies that name a region, so which way to go is a compatibility decision, not a build slip. Whichever way is chosen, the new paragraph at `docs/design/architecture/06-runtime-view.md:100` ("must be empty or a `CreateBucketConfiguration` whose `LocationConstraint` names the gateway's configured region") must also say what a configuration with no `LocationConstraint` does. Today it is accepted in any region, and the doc doesn't mention it.
- (Informational, no action needed) `crates/gateway-s3/src/bucket.rs:131-132` and `:135`: no test runs these lines (the `C4-diff-cov` log marks them MISS). They handle whitespace between elements (a pretty-printed configuration) and a comment child. I probed the pretty-printed case and it parses correctly (`Ok(Some("eu-west-1"))`), so this is a coverage gap, not a bug. The same goes for `:245-249`: the `400 InvalidArgument` answer for an Object Lock value other than `true`/`false` has a unit test for the helper only, not for the response.

## Refutations I tried that failed

- **Percent-encoded names.** The name is decoded at `crates/gateway-s3/src/dispatch.rs:108` before the naming check at `bucket.rs:224`. `/pho%2Ftos` decodes to `pho/tos` and is refused. An uppercase name, however it is spelled, is refused too.
- **Query keys that sneak past the allowlist.** `key_outside` (`crates/gateway-s3/src/routing.rs:108`) works on decoded keys, so `%61bac` is refused and `x%2Did` is allowed, as SigV4 signs them. Denylisted keys still get `501` from the classifier first.
- **A race inside the test's own overlap barrier** (the iteration-1 finding). The fix holds: `crates/server/tests/s3_bucket_create_head.rs:186` publishes the count while holding the lock, so the count only grows.
- **A truncated response passing the test's parser** (the iteration-1 finding). The fix holds: `parse_response` (`:652`) requires `Content-Length` to equal the bytes received, and `decode_chunked` (`:729`) checks every chunk delimiter and the final CRLF.
- **A `CommitUnknownResult` reported as `409`.** `crates/server/src/lib.rs:841` passes the error up with `?`. The test at `:898` covers both the applied and not-applied cases (`500`, and then HEAD agrees with the record), plus a failed read.
- **Weakened validator assertions.** I found none. The kind-coverage assertion beside `crates/validate/src/smoke/sim.rs:929` now checks the exact set of request kinds instead of a count of 10, which is stricter. The no-body-row tests moved to the `CHECKED` profile rather than being deleted. The two retired smoke tests are the ones the brief named.
- **A production gateway falling back to the trait defaults** (`crates/gateway-core/src/lib.rs:479-493`). Only test doubles use the defaults. The one production implementation (`crates/server/src/lib.rs:809`) overrides both `create_container` and `head_container`.

<!-- pdca:leaf-complete -->
