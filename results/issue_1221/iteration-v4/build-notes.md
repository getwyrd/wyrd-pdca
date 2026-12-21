# Build notes — #1221 s3: CreateBucket and HeadBucket (511.1), iteration 4

Base: worktree `pdca-integration/main-r3814915cfd73` @ `66b3c83` (origin/main `6a34d54` +
`d84339d`), the same base as iterations 1–3. Every `path:line` below is on the patched tree
of that base.

This iteration starts from iteration 3's patch (`iteration-v3/patch.diff`, applied unchanged)
and fixes the two blocking findings of the iteration-3 carry-forward. The design of iterations
1–3 stands (the record, the seam, the `require_absent` commit, the S3 projection in
`bucket.rs`, the validator migration); their notes (`iteration-v1/`, `-v2/`, `-v3/`
`build-notes.md`) still describe those parts. Only the deltas are below, then the
refute-your-own-test answers for the whole test file.

## Carry-forward findings — what changed for each

1. **A create that names no region was created on any endpoint** (C5; iteration 3's
   `bucket.rs:264`). `Ok(None)` skipped the region comparison, so on a gateway configured for
   `eu-west-1` an empty body, or a `CreateBucketConfiguration` with no `<LocationConstraint>`,
   wrote a record. S3 reads both as `us-east-1`.
   - The parser now returns the region the create asks for, never "none":
     `requested_region` (`crates/gateway-s3/src/bucket.rs:129`, renamed from
     `location_constraint`, return type `Result<String, ConfigError>`). A body of XML
     whitespace only → `DEFAULT_LOCATION` (`bucket.rs:131-133`); a configuration with no
     constraint → `DEFAULT_LOCATION` (`bucket.rs:169`). The named-constraint reading (empty →
     `us-east-1`, `EU` → `eu-west-1`) is unchanged (`bucket.rs:156-162`).
   - `create_bucket` compares every create's region with the configured one; there is no
     longer a skip arm (`bucket.rs:277-292`). The `IllegalLocationConstraintException` message
     now says "or us-east-1 where none is named" (`bucket.rs:287-288`).
   - `DEFAULT_LOCATION`'s doc now says all three region-less forms ask for `us-east-1`
     (`bucket.rs:39-44`); `create_bucket`'s doc step 4 says the same (`bucket.rs:208-212`).
   - Effect on the shipped default: the CLI's default region is `us-east-1`
     (`crates/server/src/cli.rs:87`), and so is `S3Config`'s (`crates/gateway-s3/src/lib.rs:229`),
     so leg (A)'s empty-body create still answers `200`. Only a deployment configured for
     another region now refuses a region-less create, which is what S3 does. `aws s3 mb` with a
     non-`us-east-1` region sends a `LocationConstraint` for it, so it still works there.
   - No validate test changes. Every validator test that sends a CreateBucket serves the
     gateway on `S3Config::new`'s `us-east-1` default (`crates/validate/tests/s3_client_smoke_verbs.rs:284-287`)
     and signs for `REGION = "us-east-1"` (`:152`). The SDK's `create_bucket` sends no
     configuration (`crates/validate/src/s3/verbs.rs:620`), which reads as `us-east-1` and so
     matches.
   - This also settles deferred finding "C1 Spec — Decide whether an omitted location
     constraint uses the configured region or S3's us-east-1 default". The carry-forward made
     it build work, and S3's rule (us-east-1) is the one implemented.

2. **Unicode whitespace was read as "no configuration"** (T5; iteration 3's `bucket.rs:118`
   and `:129`). Both sites used `str::trim`, which strips Unicode whitespace (U+00A0, U+0085,
   U+2028, U+3000, U+000B, …). A body of one U+00A0 created a bucket, and so did
   `<CreateBucketConfiguration>\u{A0}</CreateBucketConfiguration>`.
   - New `is_xml_whitespace` (`bucket.rs:117-119`): space, tab, CR and LF only (XML 1.0 §2.3
     `S`). Used at both sites: the empty-body check (`bucket.rs:131`) and the text-child check
     inside the configuration (`bucket.rs:142`). Everything else is parsed by roxmltree, so a
     body of U+00A0 is "no root element" and U+000B is "not an XML character": both
     `MalformedXML`.
   - I kept XML whitespace (not only the 0-byte body) as "no configuration". The first
     reviewer's fix named exactly that set; the second asked to keep only "the intended
     empty-body policy". XML whitespace is not content to XML, so a body of it carries no
     configuration either way, and iteration 3's unit test already pinned `"  \n"` as empty.
   - The `LocationConstraint` value is still read as sent (`char_data` does not trim,
     `crates/gateway-s3/src/bulk_delete.rs:422-431`), so `\u{a0}eu-west-1` is that string, not
     `eu-west-1`. A new unit assertion pins it (`bucket.rs:436-444`).
   - Docs: `docs/design/architecture/06-runtime-view.md:100` now says the body must be empty
     (XML whitespace only) or a configuration, that a region-less create asks for `us-east-1`,
     and that Unicode-but-not-XML whitespace is `MalformedXML`.

## Tests added this iteration

- Unit test `requested_region_reads_the_configuration` (`bucket.rs:400`, renamed from
  `location_constraint_reads_the_configuration`): region-less forms → `us-east-1`
  (`bucket.rs:403-417`); a value with U+00A0 in it is kept as sent; U+00A0, U+0085, U+2028,
  U+000B, U+3000 and U+FEFF are each `Malformed` both as the whole body and as text inside the
  configuration (`bucket.rs:463-479`).
- Leg `e_naming_no_region_asks_for_us_east_1` (`crates/server/tests/s3_bucket_create_head.rs:1080`).
  On a gateway configured for `eu-west-1`, four region-less creates, each
  `400 IllegalLocationConstraintException`, no `bucket:` record, `HEAD /photos` → `404`:
  an empty body; `<CreateBucketConfiguration xmlns=…/>`; a configuration holding only XML
  whitespace; `<LocationConstraint/>`. Positive controls: naming `eu-west-1` there → `200` and
  the record (`:1113`); `<CreateBucketConfiguration/>` on a `us-east-1` gateway → `200` and the
  record (`:1120`).
- Leg `e_a_body_of_unicode_whitespace_is_malformed` (test `:1130`). On a `us-east-1` gateway,
  for each of U+00A0, U+0085, U+2028, U+3000 and U+000B (`:1132`): the character as the whole
  body → `400 MalformedXML`; the character as the configuration's text →
  `400 MalformedXML`; no record after either. Positive control: a body of `" \t\r\n"` →
  `200` and the record (`:1149`), so the shortcut still works for XML whitespace and only for it.
- The file's header list (test `:18-25`) names the new cases.

## Validate tests migrated or retired

Unchanged from iteration 1 (see `iteration-v1/build-notes.md`). Retired
`d_create_bucket_answered_2xx_is_unexpected_support_on_a_forbidden_name` and
`d_a_probe_bucket_not_proved_absent_after_its_refused_create_fails_and_is_left_in_place`
(`crates/validate/tests/smoke_loopback.rs`). Migrated `capability_matrix.rs`
(`pre_0_1_declares_exactly_todays_rows` and nine no-body-row tests now judged against the
test-local `CHECKED` profile), `s3_client_smoke_verbs.rs` (probe table → `InvalidBucketName` /
`200`; the two S3-allowed names in `MORE_FORBIDDEN_BUCKETS` expected `200` then `409`),
`crates/validate/src/smoke/sim.rs` (exact faulted-kind set), and iteration 3's `-an` entry in
`smoke_loopback.rs`'s `s3_allows_bucket_name`. Rows at `crates/validate/src/matrix.rs:333`,
`:340` → `Row::not_checked(…, 735, …)`. This iteration changes no validate file.

## Test — `crates/server/tests/s3_bucket_create_head.rs` (14 tests)

Legs (A)–(H) from the brief, the (E)/(F) tests of iterations 2–3, the (C) error leg of
iteration 3, and the two (E) legs above. It imports only base symbols, so the red leg fails by
assertion, never by a build error.

**RED → GREEN** through the project's runner (`engine/scripts/run-verify.sh`,
`PDCA_BUNDLE=results/issue_1221`, `PDCA_VERIFY_BASE=origin/pdca-integration/main-r3814915cfd73`
→ `66b3c83`, on this patch.diff):

- GREEN: 14 passed, 0 failed.
- RED (production reverted, test kept): 14 ran, 14 failed, 0 passed, every one by assertion.
  The base answers every `PUT /{bucket}` and `HEAD /{bucket}` with its catch-all
  `400 InvalidRequest` (12 tests: `left: (400, Some("InvalidRequest"))`; the HEAD leg:
  `left: (400, Some("206"))`, status and `content-length`, against `right: (404, Some("0"))`;
  (C): `left: [(400, …InvalidRequest), (400, …InvalidRequest)]`). The two new legs fail there
  too: the base's `InvalidRequest` is not `IllegalLocationConstraintException` /
  `MalformedXML`, and the positive controls get `400`, not `200`.
- Verdict: `run-verify.sh: PASS — red without the fix, green with it (14 test(s) ran red).`

- Base commit for the red leg: `66b3c83`.

## Mutation checks (each piece broken alone, the file re-run, then restored)

Run with `timeout 1200 cargo test -p wyrd-server --test s3_bucket_create_head` in the worktree.
Each file was restored from a copy and checked byte-identical (`cmp`) afterwards.

| Mutation | Leg that went red | What it showed |
|---|---|---|
| iteration 3's whole `bucket.rs` swapped back in (both defects) | both new legs, nothing else (12 passed, 2 failed) | region leg: `left: (200, None)`, `right: (400, Some("IllegalLocationConstraintException"))`; whitespace leg: `left: (200, None)`, `right: (400, Some("MalformedXML"))` |
| body check back to `text.trim().is_empty()` (`bucket.rs:131`) | `e_a_body_of_unicode_whitespace_is_malformed` (13/1) | `left: (200, None)`, `right: (400, Some("MalformedXML"))` |
| text-child check back to `!t.trim().is_empty()` (`bucket.rs:142`) | `e_a_body_of_unicode_whitespace_is_malformed` (13/1) | on the body `"<CreateBucketConfiguration>\u{a0}</CreateBucketConfiguration>"`: `left: (200, None)`, `right: (400, Some("MalformedXML"))` |
| a `us-east-1` request read as the configured region (`bucket.rs:279`, `.map(\|r\| if r == DEFAULT_LOCATION { config.region } else { r })`) | `e_naming_no_region_asks_for_us_east_1` (13/1) | `left: (200, None)`, `right: (400, Some("IllegalLocationConstraintException"))` |
| `require_absent` dropped from the create batch (`crates/server/src/lib.rs:839`) — the brief's required negation, re-run on this tree | (C) forced overlap (13/1) | `left: [(200, None), (200, None)]`, `right: [(200, None), (409, Some("BucketAlreadyOwnedByYou"))]` |

The text-child mutation shows the second site is covered by its own case: with only `:142`
reverted, the whole-body case still passes (roxmltree refuses it), and the leg fails on the
in-configuration case. The patch ships with every piece restored (the `require_absent`
negation is not in it).

## Refute-your-own-test

- **(a) Genuine red?** Yes. `run-verify.sh` reverted the production change and kept the test
  (counts above). Beyond the base, each mutation in the table turns its leg red: both fixes of
  this iteration, each fix site alone, and the brief's required one (drop `require_absent` →
  (C) red).
- **(b) Production path?** Yes. Every request goes over TCP into the real `serve_s3` →
  `S3Gateway` dispatch → `bucket::create_bucket` → `requested_region` and the real
  `Gateway::create_container` → redb. The region a gateway is configured with goes in through
  `serve_s3`'s `region` argument (test `start_in`, `:281`), the same path the CLI uses
  (`crates/server/src/cli/s3_role.rs:460`).
- **(c) Fixture includes the fault?** Yes. The region leg runs on a gateway configured for
  `eu-west-1`, the only kind of deployment where the defect shows, and sends each of the four
  region-less forms. The whitespace leg sends the Unicode whitespace characters themselves
  (U+00A0 is the reviewer's reproduced case), both as the body and inside the configuration,
  the two sites the finding named.

## Gates run

- `./engine/xtask.sh ci` (= `cargo xtask ci` in the worktree) on the final tree, exit 0:
  `xtask ci: all checks passed`. Every step ran, none skipped: typos, `lint_docs`,
  `render_site` link audit, gitlink/unsafe/blackbox guards, `cargo fmt --check`, clippy, build,
  `cargo test --workspace --exclude wyrd-dst` (no failed test result), cargo-machete, cargo
  fetch `--locked`, cargo deny (incl. all-features advisories), statics gate, deploy-guard,
  DST clippy + tests under `--cfg madsim`.

- `cargo fmt --all` over every touched file; `cargo fmt --all --check` clean.
- The repo's pre-commit hook is gitleaks plus a machine-local-file guard
  (`.pre-commit-config.yaml`): `gitleaks stdin < patch.diff` → `no leaks
  found`; no machine-local file in the patch.

## Not addressed — held for the human (deferred-findings.json)

These stay in `deferred-findings.json`, which the carry-forward marks "not build work":

- ACL / grant / ownership headers (`x-amz-acl`, `x-amz-grant-*`, `x-amz-object-ownership`) are
  still accepted and ignored. The brief puts them out of scope ("ACL / policy / ownership
  headers beyond refusing object lock") and names no tracking issue. Refusing them is not free:
  some clients send `x-amz-acl: private` or `x-amz-object-ownership: BucketOwnerEnforced`
  (S3's default) on every create, so a blanket `501` would break `mb` for them. A human picks.
- The smoke tool's post-refused-CreateBucket listing check is unreachable on the shipped
  profile. Unchanged.
- The omitted-region decision (C1 Spec) is now settled by item 1 above.

## Ruled out

- **Reading a region-less create as the configured region** (the other answer to the C1
  question). That was iteration 3's behaviour and is the defect the C5 finding names: S3
  defaults to `us-east-1`, and a client that sent no constraint to a `eu-west-1` endpoint
  would get a bucket it did not place there, with no error.
- **Treating only the 0-byte body as empty.** Stricter, but it would refuse a body of `"\n"`,
  which is no content to XML, and the first reviewer's fix named XML whitespace explicitly.
  The change at both sites is one function (`bucket.rs:117-119`), so switching to 0-byte only
  later is a one-line change at `:131`.
- **Keeping `Option<String>` and normalizing `None` in `create_bucket`.** Same behaviour, but
  it leaves two places that decide what "no constraint" means. Returning the region from the
  parser puts the S3 reading in one function, next to the other two S3 readings (empty
  `<LocationConstraint/>`, `EU`).
