# Build notes — #1222 ListBuckets and GetBucketLocation (511.2), iteration 3

## Base

- Base commit: `43cf445` (`pdca-integration/main-r3814915cfd73`, "pdca-integrate: issue_1221").
  It carries #1221's commit `263dbf0` ("Add S3 CreateBucket and HeadBucket") on top of
  `origin/main` `6a34d54`. Every `path:line` below is on the patched tree over that base.
- Planning artifact: ADR-0046 decision 4 (`docs/design/adr/0046-bucket-model-real-namespace.md:88-103`:
  one `scan("bucket:")` plus a deterministic sort, bounded by `SCAN_CAP`; GetBucketLocation
  answers the configured region) and decision 6 (`:120-126`: container vocabulary on the seam,
  the S3 projection in the S3 crate only).

## What this iteration changed, and why

I started from the iteration-2 patch (`iteration-v2/patch.diff`). It applied cleanly to the base.
Its design was not rejected, so I kept it: the seam method, the composition-root scan and sort,
the classifier route, the ListBuckets paging and name checks, and the validator migration. The
round-2 carry-forward named three defects. Each one is fixed below. I did not re-submit the
iteration-2 patch unchanged.

### R1: `location` still outranked a key no list names (`?location&abac` gave a location document)

The finding: `GET /aaa?location&abac`, `?location&session` and `?location&metadataConfiguration`
each answered `200` with a `LocationConstraint`. On the base they were `501`. The iteration-2
classifier only blocked denylisted keys, multipart keys and `list-type`. That broke (F):
"`location` routes to GetBucketLocation only when no other operation-selecting key is present".

Fix, inside the shared classifier as the brief requires (no shortcut ahead of it):

- New `LOCATION_QUERY_KEYS = [LOCATION_KEY, "x-id"]` (`crates/gateway-s3/src/routing.rs:66-72`).
  These are the keys GetBucketLocation may carry. This mirrors #1221's
  `CREATE_BUCKET_QUERY_KEYS` (`crates/gateway-s3/src/bucket.rs:36`), as the reviewer suggested.
- In `classify_query` (`crates/gateway-s3/src/routing.rs:233-244`), on `GET /{bucket}` with
  `location` and no multipart key, in this order:
  1. `list-type` anywhere in the query → `IllFormed` → `400 InvalidArgument`. This is unchanged
     from iteration 2. `list-type` selects ListObjectsV2, an operation this gateway serves on the
     same route, so the request names two operations at once.
  2. any other key outside the allowlist (`query.key_outside(LOCATION_QUERY_KEYS)`, the
     `DecodedQuery` method #1221 added) → `Unsupported(key)` → `501 NotImplemented`, naming that
     key. That is what the base answered while `location` was denylisted.
  3. otherwise `QueryRoute::Location`.
- I check `list-type` first so the answer does not depend on key order:
  `location&abac&list-type=2` and `location&list-type=2&abac` both get `400`.
- The denylist (step 1 of the classifier) and the multipart checks still run first, so (F)'s
  `?location&acl` stays `501` and `?location&uploads` stays `400`.
- Doc fixes:
  - The `LIST_TYPE_KEY` doc (`routing.rs:74-78`) no longer claims `list-type` is "the one"
    selecting key outside the lists. The reviewer showed that claim was false.
  - Classifier step 7 (`routing.rs:203-208`) and the `QueryRoute::Unsupported` and
    `QueryRoute::Location` variant docs (`:152-157`, `:168-170`) describe the allowlist.

**A second problem this fix created, and its fix.** Before this change, `QueryRoute::Unsupported`
only ever carried a fixed denylisted key. Now it can carry any key the client sends, decoded. The
dispatch arms rendered it with `format!("the `{sub}` …")`, and `error_response` escapes markup but
not control characters (`crates/gateway-s3/src/bucket.rs:189-195`). So `?location&a%01b` would
have answered a `501` with a raw `0x01` byte in the XML, which is malformed XML 1.0. Fix:

- #1221's `unsupported_query_message` (`crates/gateway-s3/src/bucket.rs:196`) is now
  `pub(crate)`. It names the key only when the key is printable ASCII, and otherwise uses a
  generic message.
- Both `Unsupported` arms in dispatch now use it: `query_route_response`
  (`crates/gateway-s3/src/dispatch.rs:443`) and `service_route_refusal` (`:476`).
- A denylisted key is always printable ASCII, so every existing `501` message is
  byte-for-byte unchanged. The gateway-s3 router table test still matches "`tagging`",
  "`delete`" and the rest.
- Not changed: the bulk-delete site (`dispatch.rs:137`). It only ever names a fixed key from
  the lists, so it cannot echo a client byte.

### R2: the SDK requests in the test had no time limit

The finding: `sdk()` turned off stalled-stream protection and set no operation timeout. So
`send().await` and `pages.next().await` could hang forever on a stalled response. Only the raw
HTTP `exchange` was bounded by `HTTP_TIMEOUT`.

Fix: `sdk()` (`crates/server/tests/s3_bucket_list_location.rs:251-278`) now sets
`TimeoutConfig::builder().operation_timeout(HTTP_TIMEOUT)`. This is the pattern in
`crates/server/tests/s3_multipart_complete.rs:708-710`, which the doc comment now names in place
of the older, unbounded `s3_list_objects.rs` client. Each page a paginator fetches is a separate
operation, so every `pages.next().await` is bounded too. Every network wait in the file is now
bounded: the raw exchanges by `HTTP_TIMEOUT` (as before), and every SDK call by the operation
timeout.

### R3: no test ran GetBucketLocation's `Err` arm

The finding: the test store could fail scans but not `get`. If someone changed the `Err` arm of
`get_bucket_location` (`crates/gateway-s3/src/bucket.rs:677`) to answer `404 NoSuchBucket`, every
test would still pass. A client would then be told an existing bucket is absent whenever the
store fails. That is the rubric's "absent vs. error" class.

Fix:

- `Shared` gains a `fail_bucket_gets` switch (`s3_bucket_list_location.rs:84`, `:148-150`). When
  set, every `get` of a `bucket:` key fails. Nothing else is touched: the start-up probe and
  object reads still work.
- New test `d_a_location_the_store_cannot_read_is_an_internal_error` (`:1161`).
  - With the switch on, `GET /aaa?location` (an existing bucket) and `GET /zzz?location` (an
    absent one) must both answer `500 InternalError`, with no location document. Neither may
    answer `404`.
  - With the switch off again, the same request answers the location. So the `500` came from
    the store failure and not from something else in the request.

### New test cases for R1

- Integration test, (F) table (`s3_bucket_list_location.rs:1248-1269`): `location&abac`,
  `abac&location`, `location&session`, `location&%73ession`,
  `%6Cocation&metadataConfiguration`, `location&x-id=GetBucketLocation&abac` and
  `location&a%01b`. Each must be `501 NotImplemented`, never a location document. Every (F) reply
  is also checked to contain no `0x01` byte (`:1280-1284`).
- Unit test `classify_query_routes_location_only_when_no_other_selector_is_present`
  (`crates/gateway-s3/src/tests/routing.rs:712`):
  - the same keys plus `location&prefix=a`, each `Unsupported(<that key>)` (`:754-771`), and
    `a%01b` decoded to `"a\u{1}b"`;
  - `list-type` beside an unknown key, in either order, still `IllFormed` (`:773-779`).
- Router table, through the real router and SigV4 (`tests/routing.rs:866-867`):
  `GET /b?location&abac` is `501` naming "`abac`"; `GET /b?location&a%01b` is `501` with the
  generic message.

### Docs (rubric: docs currency)

- `docs/design/architecture/05-building-block-view.md:139`: beside any key other than `x-id`
  that no list names, `location` is `501` naming that key, as CreateBucket refuses a key
  outside its allowlist.
- `docs/design/architecture/06-runtime-view.md:102`: GetBucketLocation answers `500
  InternalError`, never `404`, when the store cannot read the record. It takes no query
  parameter except `location` and `x-id`.

## Unchanged from iteration 2 (kept, with their reasons)

- Seam: `ListedContainer` (`crates/gateway-core/src/lib.rs:238`) and
  `ContainerGateway::list_containers`, which defaults to an empty list.
- Composition root: `Gateway::list_containers` (`crates/server/src/lib.rs:868-891`). It mirrors
  the peer `list_container`: one `SCAN_CAP`-bounded scan of `bucket_key("")`, decoded with
  #1221's `BucketRecord`. A name/key mismatch is `InvalidData` → 500 (ADR-0045). Then it sorts
  by name.
- ListBuckets (`crates/gateway-s3/src/bucket.rs:559`):
  - Every name on a page goes through `bucket_name_text` (`:523`, using the shared `xml10_text`).
    The empty name, or a name XML 1.0 cannot carry, gives `500`, never a malformed page or an
    empty token.
  - A token without `max-buckets` gets S3's default page of 10,000 (`:607`).
  - The `prefix` and `bucket-region` filters are `501`.
- Routing:
  - `location` left the denylist for `classify_query`, with `QueryRoute::Location`.
  - `QueryTarget::Service` is the path `/`.
  - Bulk delete still refuses `location` by name (`foreign_subresource_on_delete`,
    `routing.rs:345`).
- Dispatch:
  - `GET /` is classified, then goes to `list_buckets` (`crates/gateway-s3/src/dispatch.rs:105`).
  - The `Location` arm is at `:462`.
- Validator migration (as #1221 and `f69e011` did it):
  - `ListBuckets` and `GetBucketLocation` → `Row::not_checked(…, 735, …)` in
    `crates/validate/src/matrix.rs`.
  - The exact-row tests and the probe-answer table are updated.
  - Re-pointed, not retired: `smoke_loopback.rs`'s cut-mid-body leg moved from
    GetBucketLocation (no longer probed) to CopyObject
    (`b_a_document_probe_200_cut_mid_body_is_still_unexpected_support`), with the same
    assertion strength. No test was deleted or weakened.

## Test

`crates/server/tests/s3_bucket_list_location.rs` (new; bundle copy `s3_bucket_list_location.rs`).
It has 17 test functions.

- Requests go through `wyrd_server::cli::serve_s3` to a real `Gateway` on
  `RedbMetadataStore::in_memory`.
- Legs (A)–(F) create their buckets only through #1221's CreateBucket over S3.
- The boundary legs write records directly, as a restore or a hand edit would.
- It imports only symbols the base already has. `aws-sdk-s3` and `aws-smithy-http-client` are
  existing dev-dependencies of `crates/server`, and `TimeoutConfig` is re-exported by
  `aws-sdk-s3`. No manifest changed, so the red leg compiles.

### Red/green through the project's verifier

`PDCA_BUNDLE=… PDCA_BRIEF_BASE=origin/pdca-integration/main-r3814915cfd73 ./engine/scripts/run-verify.sh`:

```
run-verify.sh: GREEN — cargo test -p wyrd-server --test s3_bucket_list_location (fix applied)
test result: ok. 17 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.21s
run-verify.sh: RED — cargo test -p wyrd-server --test s3_bucket_list_location (production reverted, test kept)
test result: FAILED. 1 passed; 16 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.13s
run-verify.sh: PASS — red without the fix, green with it (17 test(s) ran red).
```

### Red count vs guard count (on the base, fix reverted)

- **Red: 16 test functions.** Every one fails by assertion, none by a build error:
  - `GET /` answers `400 InvalidRequest`: `a_no_buckets_lists_empty`,
    `a_buckets_list_sorted_with_their_creation_dates`, `b_only_bucket_records_are_buckets`,
    `b_a_listing_the_store_cannot_finish_is_an_internal_error`,
    `b_a_record_unlike_its_key_is_an_internal_error`,
    `b_a_stored_name_no_page_can_carry_is_an_internal_error`,
    `c_paging_parameters_are_never_silently_ignored`,
    `c_a_token_alone_gets_a_page_of_ten_thousand`,
    `c_the_service_path_refuses_what_it_does_not_take`.
  - The SDK gets that same `400` as a service error (the `expect` on the SDK call fails):
    `a_a_real_sdk_reads_the_listing_page_by_page`,
    `b_a_stored_name_xml_can_carry_reads_back_as_stored`.
  - `?location` answers `501`: `d_location_in_us_east_1_is_empty`,
    `d_location_names_the_configured_region`, `d_a_real_sdk_reads_the_location`, and the new
    `d_a_location_the_store_cannot_read_is_an_internal_error` (the base answers `501` where the
    test wants `500 InternalError`).
  - `f_location_never_outranks_another_selector`: the base answers `?location&uploads` with
    `501 NotImplemented`; the test wants `400 InvalidArgument`.
- **Guards (green on the base by design): 1 test function plus cases inside (F).**
  - `e_other_subresources_stay_refused`: 3 cases, `?acl`, `?policy`, `?versioning`.
  - Inside `f_…`, the four denylist cases before `uploads` pass on the base before the red case
    stops the function: `location&acl`, `acl&location`, `location&%61cl`, `%6Cocation&acl`.
  - The later `501` cases in (F) are also green on the base, but are only reached after the
    fix. That includes the seven new R1 cases (`location&abac` …): on the base every
    `?location` is `501`. They are not discriminators against the base. They bind the
    allowlist, as mutant M7 below shows: they were red on the iteration-2 patch.

### Mutants: each fix is caught by its own test

I broke each fix by hand in the worktree, ran the file, then restored the file from a saved copy
(checked with `cmp`). M1–M6 are from iteration 2. I did not change that code, so they still
apply. M7–M9 are new, and I ran them this round:

| Mutant | Where | Tests that went red |
|---|---|---|
| M1: no token default (`let max = max;`) | `bucket.rs:607` | `c_a_token_alone_gets_a_page_of_ten_thousand` |
| M2: no name check (fall back to `xml_escape`) | `bucket.rs` `list_buckets` | `b_a_stored_name_no_page_can_carry_is_an_internal_error` |
| M2b: allow the empty name only | `bucket.rs` `list_buckets` | `b_a_stored_name_no_page_can_carry_is_an_internal_error` |
| M3: no `list-type` check | `routing.rs` | `f_location_never_outranks_another_selector` |
| M4: no sort | `server/src/lib.rs` `list_containers` | 7 tests, including `a_buckets_list_sorted_with_their_creation_dates` |
| M5: filters never refused | `bucket.rs` `list_buckets` | `c_the_service_path_refuses_what_it_does_not_take` |
| M6: `GET /` serves `Unsupported` routes as a listing | `dispatch.rs:105` | `c_the_service_path_refuses_what_it_does_not_take` |
| **M7**: allowlist off (`key_outside(…).filter(\|_\| false)`) | `routing.rs:239` | `f_location_never_outranks_another_selector`: `GET /aaa?location&abac` gave `200` `<LocationConstraint …>` (16 passed, 1 failed) |
| **M8**: store error answers `404 NoSuchBucket` | `bucket.rs:677` | `d_a_location_the_store_cannot_read_is_an_internal_error`: `left: (404, Some("NoSuchBucket"))` (16 passed, 1 failed) |
| **M9**: bucket-route `Unsupported` arm echoes the raw key | `dispatch.rs:443` | `f_location_never_outranks_another_selector`: "`location&a%01b`: the client's control character is echoed" (16 passed, 1 failed) |

For M9, I broke only the bucket-route arm. Breaking both arms leaves `unsupported_query_message`
unused, and the workspace builds with `-D warnings`, so that mutant does not compile. It would
prove nothing.

R2 (the SDK timeout) has no mutant. It is test plumbing, not production behaviour. A test that
proves the timeout fires would need a gateway that stalls on purpose, which is a different
fixture from the production path this file tests. The fix is the same config line as
`s3_multipart_complete.rs:708-710`, and every SDK leg passes with it.

## Self-refutation (forced)

- **(a) Genuine red? Yes.** `run-verify.sh` reverted every production change and kept the
  test: 16 of 17 functions failed by assertion. Examples:
  - `(A) first call: … left: (400, Some("InvalidRequest")) right: (200, None)`
  - `(F) GET /aaa?location&uploads: … left: (501, Some("NotImplemented")) right: (400, Some("InvalidArgument"))`

  The one that passed is (E), the designed regression guard. M7–M9 show that each new
  iteration-3 case goes red when only its own fix is removed, including the R1 cases that are
  green on the base by design.
- **(b) Production path? Yes.** Requests go over TCP to `serve_s3`, then the `S3Gateway` router,
  SigV4, `dispatch`, `classify_query`, `list_buckets` / `get_bucket_location`, and finally the
  real `Gateway::list_containers` / `head_container` over redb. The SDK legs use the stock
  `aws-sdk-s3` client, with its own XML parser and paginator. The `Shared` wrapper forwards every
  call to redb. It changes only three things, all allowed by the `MetadataStore` trait:
  `bucket:` scans come back in reverse order; the scan switch fails them as a scan past its cap
  would; and the new `get` switch fails `bucket:` reads as an unreachable store would.
- **(c) Fixture includes the fault? Yes.**
  - The R1 cases send the exact keys the reviewer used (`abac`, `session`,
    `metadataConfiguration`), plain and percent-encoded, against an existing bucket. The test
    checks afterwards that nothing was written or deleted.
  - The R3 case makes the real `head_container` → `MetadataStore::get` call fail, on an existing
    bucket and on an absent one.
  - The control-character case sends a real `%01` byte through SigV4 and the decoder.

## Commit-readiness and the whole gate

- `cargo fmt --all -- --check`: clean.
- `cargo clippy -p wyrd-gateway-s3 -p wyrd-gateway-core -p wyrd-server -p wyrd-validate
  --all-targets -- -D warnings`: clean.
- `git diff --check`: clean.
- gateway-s3 lib tests: 140 passed. The new cases are inside existing test functions, so the
  count did not change.
- Whole gate, `PDCA_WORKTREE=… ./engine/xtask.sh ci`, on the final tree: **`xtask ci: all
  checks passed`**, exit 0, finished 2026-12-14 06:55. No step was skipped:
  - prose: typos, docs lint, docs render
  - guards: gitlink, unsafe, blackbox
  - Rust: fmt, workspace clippy, build, workspace tests (3,207 passed, 0 failed, summed over
    every `test result` line)
  - deps: machete, `cargo fetch --locked`, all three `cargo deny` runs
  - the rest: conformance, statics, deploy-guard, DST clippy and tests

  Among the workspace tests, `s3_bucket_list_location` passed 17/17.

## Things I ruled out

- **A `location` shortcut ahead of `classify_query`.** The brief forbids it.
- **Answering every key outside the allowlist with `400`, `list-type` included.** A key no list
  names may be a real S3 operation this gateway does not implement. `501 NotImplemented`,
  naming it, is the honest answer, and it is what the base answered. It is also what CreateBucket
  answers for a key outside its allowlist (`bucket.rs:267-274`). `list-type` stays `400`,
  because this gateway does serve ListObjectsV2 on that route, so the request asks for two
  operations it knows.
- **Answering every key outside the allowlist with `501`, `list-type` included.** It is one
  rule fewer. But the message would say "the `list-type` S3 subresource/operation is not
  supported", and that is false: the gateway serves it. It would also undo an iteration-1 fix
  that review accepted, and change four (F) rows and five unit-test cases.
- **Allowing ListObjects parameters (`prefix`, `marker`, `max-keys`) beside `location`.**
  Iteration 2 allowed them and argued they select nothing. The reviewer's point is that this
  gateway cannot know every key S3 has or will have, so a list of benign keys has the same hole
  as the denylist did. The allowlist is the closed form. It is no stricter than the base, which
  answered `501` to every `?location`. Cost to a client: a GetBucketLocation with a stray
  `prefix` is refused, not served. The SDK sends none (`d_a_real_sdk_reads_the_location` passes).
- **Cleaning the key inside `classify_query` (storing a printable name in `Unsupported`).** The
  classifier would then pick wire text, and its unit tests could no longer assert the decoded
  key (`unsupported("a\u{1}b")`). Using #1221's existing message function at the two render
  sites costs 2 changed lines plus making it `pub(crate)`. It also keeps one spelling of
  "which keys are safe to name".
- **Moving `unsupported_query_message` to `routing.rs`.** That is a better home in principle,
  but it would move #1221 code (about 12 lines) for no change in behaviour. Making it
  `pub(crate)` where it already is costs 1 line.

## Open notes for the human

- **Deferred `[human]` items, left as they were** (`deferred-findings.json`):
  - the unpaginated page size (a request with neither `max-buckets` nor a token is answered
    whole, up to `SCAN_CAP`);
  - the earlier C4-ci timeout (iteration 2's own full run completed green, and so did this
    one's; see above);
  - the two plan-review items, which the brief's revision already answers.
- **T4 prior art ("Confirm prior art by affected path").** This needs remote history: merged
  and closed getwyrd/wyrd PRs that touch these 14 paths. The bundle has no remote, so Do cannot
  check it. It stays for the human at sign-off.
- **`OWNER_ID` is the literal `"wyrd"`** (as both `ID` and `DisplayName`). If a 64-hex
  canonical-id shape is wanted, it belongs with #513 (ownership).
- **Stale `gw!` cites (already on the base, not touched).** `crates/validate/src/matrix.rs` cites
  `crates/gateway-s3/src/lib.rs:1797-1826`, but `lib.rs` has 585 lines on the base. This patch
  only edits the row labels. It may deserve its own issue.
