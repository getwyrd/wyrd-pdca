# Build notes — #1221 s3: CreateBucket and HeadBucket (511.1), iteration 2

Base: worktree `pdca-integration/main-r3814915cfd73` @ `66b3c83` (origin/main `6a34d54` +
`d84339d`), the same base as iteration 1. All `path:line` below are on the patched tree of that
base.

This iteration starts from iteration 1's patch (`iteration-v1/patch.diff`, applied unchanged)
and fixes each blocking finding of the carry-forward. Iteration 1's design stands: the record,
the seam, the `require_absent` commit, the S3 projection in `bucket.rs`, the validator
migration. Its notes (`iteration-v1/build-notes.md`) still describe those parts; only the
deltas are below, then the full refute-your-own-test answers for the whole file.

## Carry-forward findings — what changed for each

1. **EU alias (C5).** `location_constraint` now reads S3's legacy `EU` as `eu-west-1`
   (`crates/gateway-s3/src/bucket.rs:45` `EU_ALIAS`, applied at `:127-128`), so a gateway in
   `eu-west-1` creates under `<LocationConstraint>EU</LocationConstraint>`. Unit case in
   `location_constraint_reads_the_configuration` (`bucket.rs:348`); end-to-end leg
   `e_the_eu_alias_names_eu_west_1` (test `:909`) serves a gateway configured for `eu-west-1`
   (requests signed for that region) and also checks that `EU` on a `us-east-1` gateway is still
   `400 IllegalLocationConstraintException`.
2. **PUT with an unknown query creates a bucket.** CreateBucket now refuses every query key but
   `x-id` with `501 NotImplemented`, naming the key, before anything else
   (`bucket.rs:33` `CREATE_BUCKET_QUERY_KEYS`, check at `:198-205`). The decoded query is passed
   in from dispatch (`crates/gateway-s3/src/dispatch.rs:154-169`, comment corrected to say what
   the classifier does and does not refuse). New `DecodedQuery::key_outside`
   (`crates/gateway-s3/src/routing.rs:108`) matches on decoded keys, as SigV4 signs them. Unit
   test `create_bucket_refuses_every_query_key_but_x_id` (`bucket.rs:413`, including `%61bac`);
   leg (F) sends `?metadataJournalTable`, `?metadataInventoryTable`, `?abac` → `501`, no record,
   and `?x-id=CreateBucket` → `200` as the positive control. I put the check in `bucket.rs`
   rather than dispatch so the S3 CreateBucket rules live in one module.
   **Found in my own review of this fix:** the refusal echoes a client-chosen, decoded key, and
   `error_response`'s `xml_escape` escapes markup but not control characters, so `?%01` would
   have produced an error document that is not well-formed XML 1.0. The message names the key
   only when it is printable ASCII (`bucket.rs:145` `unsupported_query_message`); unit-tested in
   the same test, and leg (F) sends `PUT /photos?%01` → `501`, body free of `0x01`, no record
   (test `:1168-1175`). Mutation: echoing the key unconditionally turns (F) red.
3. **`<Tags>` gave `MalformedXML`.** Added to `UNSUPPORTED_CONFIG_FIELDS` (`bucket.rs:89`), so
   it is `501 NotImplemented` naming `Tags`. Unit case in `bucket.rs` tests; leg (F) sends it.
4. **Doc overclaimed round-trip identity** (`crates/core/src/metadata.rs:85-93`). Reworded:
   decoding does not pin the bytes; only `encode`'s own output re-encodes to itself; a
   precondition must name the bytes as read. The unit test
   (`crates/core/src/metadata/tests.rs:100-111`) now shows two other spellings decoding to the
   same record and re-encoding to the canonical bytes, not to themselves.
5. **Barrier published counts out of order** (old test `:136`). `Held::get` now increments and
   publishes inside the same lock (test `:150-156`), so the watch value only grows. I also made
   the hold relative (`release_at = absent_reads + creates`, test `:125`) so an absent read
   before the hold is set (e.g. a future start-up probe that reads a bucket) cannot release it
   early. (C) ran 30/30 green after the change.
6. **Lenient response parser** (old test `:425`, `:433`). Replaced with the strict parser of
   `crates/server/tests/s3_multipart_sessions.rs:700` (copied — a test crate has no shared
   module): status-line version and 3-digit code checked, `content-length` must equal the bytes
   received, chunked must end exactly at its final CRLF with each chunk's CRLF checked, a
   response with neither is refused, and a HEAD must carry no bytes after its head
   (test `:604`, `:681`).
7. **HEAD "no body" asserts could not fail** (old test `:652`, `:659`, `:663`). Leg (G) now
   asserts `(status, content-length)` = `(404, "0")` / `(200, "0")` / `(404, "0")`. On the base
   the 400 error document declares a non-zero length, so these fail by assertion.
8. **No test drove the shared body reader's changed arms** (`multipart.rs:578`, `:582-589`).
   New leg `e_the_configuration_is_read_de_framed_in_every_payload_mode` (test `:939`): under
   `UNSIGNED-PAYLOAD` and as signed `aws-chunked` (64-byte chunks, so the config spans several),
   another region → `400 IllegalLocationConstraintException` and no record (still-framed bytes
   would be `MalformedXML`), then the configured region → `200` and the record.
9. **No CreateBucket body-admission abuse coverage.** New leg
   `e_a_body_not_whole_and_as_signed_creates_nothing` (test `:1098`). Every case carries a
   configuration the gateway WOULD create from if the check were skipped, so "no record" binds:
   digest mismatch → `400 XAmzContentSHA256Mismatch`; Content-Length 10 bytes past what was
   sent under `UNSIGNED-PAYLOAD`, write half shut → no 2xx; chunked with a bad size line → no
   2xx; chunked with no last chunk, shut → no 2xx; streaming sentinel over non-`aws-chunked`
   bytes → `400 InvalidRequest`; `aws-chunked` with chunk signatures under a wrong key → `403
   SignatureDoesNotMatch`; signed body of 4,097 bytes → `400 MaxMessageLengthExceeded`. Each
   asserts no `bucket:` record. Positive control: the same config padded to exactly 4,096 bytes
   → `200`. The torn cases use `UNSIGNED-PAYLOAD` so the transport check is the only thing
   standing between them and a create (a signed digest would also catch them, hiding a broken
   torn-read check).
10. **Body read has no deadline (T4, `bucket.rs:194`).** Not fixed here: the existing body reads
    of multipart Create/Abort/Complete have the same gap and carry `// deferred: #1191`
    (`multipart.rs:325-329`, `multipart_complete.rs:235-238`; the streaming decoder's module doc
    says the deadline belongs to the front door, #1191). CreateBucket's read now carries the
    same comment and marker (`bucket.rs:235-239`); the runtime view says so too. A per-route
    timeout here would be a second, different answer to a problem #1191 owns for every route.

## Not addressed — held for the human (deferred-findings.json)

- ACL / ownership headers (`x-amz-acl`, `x-amz-object-ownership`) are still accepted and
  ignored. The brief puts them out of scope ("ACL / policy / ownership headers beyond refusing
  object lock"), and the deferred finding asks a human to choose between refusing them `501`
  and a decline with an issue number. I did not pick for the human.
- An omitted `LocationConstraint` still creates on any configured region (C1 Spec). The brief's
  (A) creates with an empty body; whether a non-`us-east-1` gateway should refuse that is a
  product call.
- The smoke tool's post-refused-CreateBucket listing check is now unreachable on the shipped
  profile (deferred finding 3). Unchanged.

## Validate tests migrated or retired

Unchanged from iteration 1 (see `iteration-v1/build-notes.md`, "Validate tests migrated or
retired"): retired `d_create_bucket_answered_2xx_is_unexpected_support_on_a_forbidden_name` and
`d_a_probe_bucket_not_proved_absent_after_its_refused_create_fails_and_is_left_in_place`
(`crates/validate/tests/smoke_loopback.rs`); migrated `capability_matrix.rs`
(`pre_0_1_declares_exactly_todays_rows` and nine no-body-row tests now judged against the
test-local `CHECKED` profile), `s3_client_smoke_verbs.rs` (probe table → `InvalidBucketName` /
`200`; the two S3-allowed names in `MORE_FORBIDDEN_BUCKETS` expected `200` then `409`), and
`crates/validate/src/smoke/sim.rs` (exact faulted-kind set). Rows at
`crates/validate/src/matrix.rs:333`, `:340` → `Row::not_checked(…, 735, …)`.

## Test — `crates/server/tests/s3_bucket_create_head.rs` (11 tests)

Legs (A)–(H) from the brief, plus four (E)/(F) tests for the findings above:
`e_the_eu_alias_names_eu_west_1`, `e_the_configuration_is_read_de_framed_in_every_payload_mode`,
`e_a_body_not_whole_and_as_signed_creates_nothing`, and (F) widened to
`f_unsupported_options_are_refused_not_ignored`. Imports only base symbols
(`wyrd_gateway_s3::crypto::{hex, hmac_sha256, sha256}`, `sigv4::{sign,
sign_with_payload_hash_and_headers, signing_key_for, SignedHeaders, …}` — all public on the
base), so the red leg fails by assertion, never by a build error.

**RED → GREEN** (`engine/scripts/run-verify.sh`, `PDCA_BUNDLE=results/issue_1221`,
`PDCA_VERIFY_BASE=origin/pdca-integration/main-r3814915cfd73`, on the final patch): GREEN 11/11;
RED with production reverted and the test kept: 11 ran, 11 failed, 0 passed, every one by
assertion (`(400, Some("InvalidRequest"))` against the expected answer; leg (G) shows the base's
HEAD as `(400, Some("206"))` against `(404, Some("0"))`, so the `content-length` check binds).
Verdict: `run-verify.sh: PASS — red without the fix, green with it (11 test(s) ran red).`
Base commit for the red leg: `66b3c83`.

## Mutation checks (each production piece broken alone, test re-run, then restored)

Run with `cargo test -p wyrd-server --test s3_bucket_create_head` under a 900 s `timeout`, the
file copied back after each:

| Mutation | Leg that went red |
|---|---|
| `require_absent` dropped from the create batch (`crates/server/src/lib.rs:838-840`) | (C): `left: [(200, None), (200, None)]` vs `[(200, None), (409, Some("BucketAlreadyOwnedByYou"))]` |
| `EU` alias not applied | `e_the_eu_alias_names_eu_west_1` |
| query allowlist check disabled | `f_unsupported_options_are_refused_not_ignored` |
| `Tags` removed from `UNSUPPORTED_CONFIG_FIELDS` | `f_unsupported_options_are_refused_not_ignored` |
| `aws-chunked` arm returns the still-framed bytes | `e_the_configuration_is_read_de_framed_in_every_payload_mode` |
| `UNSIGNED-PAYLOAD` arm returns no bytes | `e_the_configuration_is_read_de_framed_in_every_payload_mode` |
| signed-digest comparison skipped | `e_a_body_not_whole_and_as_signed_creates_nothing` |
| body cap doubled to 8,192 | `e_a_body_not_whole_and_as_signed_creates_nothing` |
| `buffer_capped` treats a transport error as the end of the body | `e_a_body_not_whole_and_as_signed_creates_nothing` |
| refused query key echoed even when it holds a control character | `f_unsupported_options_are_refused_not_ignored` |

In each case the other 10 tests stayed green. The patch ships with every piece restored.

## Refute-your-own-test

- **(a) Genuine red?** Yes. `run-verify.sh` reverts the production change and keeps the test:
  see the counts above. Beyond the base, each mutation in the table turns its leg red, including
  the brief's required one (drop `require_absent` → (C) red).
- **(b) Production path?** Yes. Every request goes over TCP into the real `serve_s3` →
  `S3Gateway` dispatch → `bucket::create_bucket` / `head_bucket` → the real
  `Gateway::create_container` / `head_container` → redb. The body legs go through the real
  `read_intact_body` and the real `aws-chunked` decoder; the chunk signatures are computed by the
  test from public crypto primitives, as `s3_aws_chunked_body_end.rs` does. `Held` only forwards
  and delays commits; it answers nothing itself.
- **(c) Fixture includes the fault?** Yes. (C)'s wrapper forces both creates to read the record
  absent before either commits and the leg asserts the overlap was forced. Each broken-body case
  carries a configuration that would create the bucket if its check were skipped, and the torn
  cases run under `UNSIGNED-PAYLOAD` so the torn-read check is the only guard. The EU leg runs a
  gateway actually configured for `eu-west-1`.

## Gates run

- `./engine/xtask.sh ci` (= `cargo xtask ci` in the worktree) on the final tree: **all checks
  passed** — typos, lint_docs, render_site link audit, gitlink/unsafe/blackbox guards,
  `cargo fmt --check`, clippy (`-D warnings`), build, `cargo test --workspace`, cargo-machete,
  cargo deny (incl. all-features advisories), statics gate, deploy-guard, DST clippy + tests
  under `--cfg madsim`.
- `cargo fmt --all` run over every touched file; `--check` clean.
- The repo's pre-commit hook is gitleaks plus a machine-local-file guard
  (`.pre-commit-config.yaml`): `git diff | gitleaks stdin` → no leaks; no machine-local file in
  the patch.

## Ruled out

- **Putting the query allowlist in dispatch** (a `match` arm guard): same behaviour, but splits
  CreateBucket's refusals across two files. `bucket.rs` already owns the others.
- **Refusing unknown query keys on HEAD too**: HEAD writes nothing, so it cannot create a
  bucket the client did not ask for; the finding is about the write. Left as is.
- **A per-route body deadline**: see finding 10.
- **Requiring `x-id`'s value to be `CreateBucket`**: S3 routes by subresource keys, not by
  `x-id`; the repo treats `x-id` as benign on every route (`routing.rs:9-11`).
