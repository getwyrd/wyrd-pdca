# Build notes — #1222 ListBuckets and GetBucketLocation (511.2), iteration 2

## Base

- Base commit: `43cf445` (`pdca-integration/main-r3814915cfd73`, "pdca-integrate: issue_1221"),
  which carries #1221's commit `263dbf0` ("Add S3 CreateBucket and HeadBucket") on top of
  `origin/main` `6a34d54`. Every `path:line` below is on the patched tree over that base.
- Planning artifact: ADR-0046 decision 4 (`docs/design/adr/0046-bucket-model-real-namespace.md:88-103`,
  one `scan("bucket:")` plus a deterministic sort, bounded by `SCAN_CAP`; GetBucketLocation
  answers the configured region) and decision 6 (`:120-126`, container vocabulary on the seam,
  the S3 projection in the S3 crate only).

## What this iteration changed, and why

I started from the iteration-1 patch (`iteration-v1/patch.diff`, applied cleanly to the base) and
fixed every finding in the carry-forward. I did not re-submit it unchanged. Its design (seam
method, composition-root scan + sort, classifier route, validator migration) was not rejected, so
I kept it. The rejected parts were three ListBuckets defects, one classifier gap and two missing
tests. Each one is listed below with its fix.

### F1: a stored name XML 1.0 cannot carry gave a `200` with a malformed body

- Fix: `bucket_name_text` (`crates/gateway-s3/src/bucket.rs:520`) renders a listed name through
  the shared `xml10_text` (`crates/gateway-s3/src/multipart.rs:653`), as the reviewer asked.
  It returns `None` for a name no page can carry.
- `list_buckets` renders every name on the page before any of the document
  (`crates/gateway-s3/src/bucket.rs:610-616`). A `None` answers `500 InternalError` through
  `gateway_error_response`, which logs the bucket name Rust-escaped (`unlistable_bucket`, `:532`).
  The bucket is never silently left out.
- Why the S3 crate and not the composition root: whether XML can carry a name is a wire concern.
  ADR-0046 decision 6 keeps the S3 projection in the S3 crate, and another protocol could carry
  such a name. This also covers any `ContainerGateway` implementation, not only `Gateway`.
- Why only the page, not the whole set: this follows ListMultipartUploads, where "a page that
  would have to name" such a key is refused (`crates/gateway-s3/src/multipart_listing.rs:24-32`).
  A page that names no bad bucket is still served whole and correct.

### F2: an empty-name record gave an empty continuation token (clients read it as "no more pages")

- Fix: the same `bucket_name_text` refuses the empty name (`crates/gateway-s3/src/bucket.rs:520-525`).
  So no page names it and no token is ever base64 of `""`.
- I chose "refuse the name", not "a token form that round-trips the empty name". A page that
  names `<Name></Name>` is meaningless to a client anyway (no path can address it: `/` is the
  service). The repo already refuses the matching case: ListMultipartUploads fails with `500` on
  an empty key it cannot page past (`crates/server/src/multipart.rs:756-760`, documented in
  `docs/design/architecture/06-runtime-view.md:106`).
- I checked the bug the reviewer described against the real AWS SDK paginator. It stops on an
  empty token (`aws-sdk-s3-1.163.0/src/operation/list_buckets/paginator.rs`: "Pagination is
  exhausted when the next token is an empty string"). With F2 unfixed, the SDK paginator listed
  `[""]` and silently dropped `aaa` and `bbb`. The new test checks that the paginator now ends in
  an error (mutant M2b below).

### F3: a token-only request returned the whole remainder

- Fix: `let max = max.or(after.is_some().then_some(MAX_BUCKETS_LIMIT));`
  (`crates/gateway-s3/src/bucket.rs:604`). A token without `max-buckets` gets S3's default page
  of 10,000, plus a token when more remain. This is AWS's documented rule for ListBuckets: "If
  you specify the bucket-region, prefix, or continuation-token query parameters without using
  max-buckets … Amazon S3 applies a default page size of 10,000".
- The constant's doc says it is now also that default (`:436-438`).
- Not changed: a request with **neither** parameter is still answered whole, within `SCAN_CAP`.
  That is the deferred `[human]` item ("Without `max-buckets`, the page size has no limit below
  `SCAN_CAP`") in `deferred-findings.json`. It is a contract choice: an old client that does not
  read `ContinuationToken` would silently lose buckets if an unpaginated request were cut at
  10,000. I left it for the human and did not decide it here.

### F4: `location` beside `list-type` returned a location document

- Fix: a new `LIST_TYPE_KEY` (`crates/gateway-s3/src/routing.rs:70`), and inside the shared
  classifier, `location` on `GET /{bucket}` with `list-type` beside it is
  `QueryRoute::IllFormed` → `400 InvalidArgument` (`crates/gateway-s3/src/routing.rs:217-229`).
  The keys are matched decoded, so `%6Cist-type` and `list%2Dtype` count.
- The classifier doc's step 7 is updated (`:191-194`).
- Scope of the rule: only where `location` would otherwise be GetBucketLocation. On another
  method or path, `location` keeps its base `501` (the brief's (F) list). So
  `GET /b/k?location&list-type=2` is still `501`.
- Other ListObjects parameters (`prefix`, `marker`, `max-keys`, …) are not operation selectors.
  A bare `GET /bucket` is already ListObjects v1, so they stay benign beside `location`.
  `list-type` is the one non-denylisted, non-multipart key that **selects** an operation on that
  route: ListObjectsV2's request URI is `GET /{Bucket}?list-type=2`.
- `location` beside a denylisted key is still that key's `501`, and beside a multipart key still
  `400`. Both are unchanged from iteration 1.

### Missing tests (adversary findings)

- **The sort was untested**: the test store now returns every `bucket:` scan in reverse key
  order (`crates/server/tests/s3_bucket_list_location.rs:144-154`). The trait allows any order
  (`MetadataStore::scan` leaves it unspecified). So only the composition root's own sort
  (`crates/server/src/lib.rs:889`) can put the buckets in order. Mutant M4 (sort deleted) now
  fails 7 tests.
- **`GET /` refusals were untested**: new `c_the_service_path_refuses_what_it_does_not_take`
  (`:1022`) covers these, each with its exact status, code and the parameter its message names,
  and none a listing:
  - `?acl` and `?%61cl` → 501
  - `?location` and `?%6Cocation` → 501
  - `?uploads` and `?uploadId=u` → 400
  - `?prefix=a`, `?prefix=` and `?bucket-region=…` → 501
  - `max-buckets` of `0`, `10001`, `%2B1` or `01`, or sent twice → 400
  - an empty, undecodable or repeated `continuation-token` → 400

  It also covers `service_route_refusal` (`crates/gateway-s3/src/dispatch.rs:468`), which
  diff coverage reported as never run in iteration 1.

### Docs (rubric: docs currency)

- `docs/design/architecture/06-runtime-view.md:102`: the token-only default page, the whole list
  when neither parameter is sent, and the `500` for a name no page can carry (and why).
- `docs/design/architecture/05-building-block-view.md:139`: `location` beside ListObjectsV2's
  `list-type`, in any spelling, is `400 InvalidArgument`.

## Unchanged from iteration 1 (kept, with their reasons)

- Seam: `ListedContainer` (`crates/gateway-core/src/lib.rs:238`) and
  `ContainerGateway::list_containers` (`:516`), which defaults to an empty list.
- Composition root: `Gateway::list_containers` (`crates/server/src/lib.rs:868-891`). It mirrors
  the peer `list_container`: one `SCAN_CAP`-bounded scan of `bucket_key("")`, decode with
  #1221's `BucketRecord`, a name/key mismatch is `InvalidData` → 500 (ADR-0045), then a sort by
  name.
- Routing:
  - `location` left the denylist for `classify_query` (`crates/gateway-s3/src/routing.rs:195`),
    with `QueryRoute::Location`.
  - `QueryTarget::Service` is the path `/`.
  - Bulk delete still refuses `location` by name (`foreign_subresource_on_delete`, `:329`).
- Dispatch: `GET /` → classify → `list_buckets` (`crates/gateway-s3/src/dispatch.rs:103`); the
  `Location` arm is at `:460`.
- GetBucketLocation: `get_bucket_location` (`crates/gateway-s3/src/bucket.rs:648`).
- Validator migration (per #1221 / `f69e011`):
  - `ListBuckets` and `GetBucketLocation` → `Row::not_checked(…, 735, …)`
    (`crates/validate/src/matrix.rs:328-343`).
  - The exact-row tests and the probe-answer table are updated.
  - Re-pointed, not retired: `smoke_loopback.rs`'s cut-mid-body leg moved from GetBucketLocation
    (no longer probed) to CopyObject
    (`crates/validate/tests/smoke_loopback.rs:1989`, `b_a_document_probe_200_cut_mid_body_is_still_unexpected_support`),
    with the same assertion strength. No test was deleted or weakened.

## Test

`crates/server/tests/s3_bucket_list_location.rs` (new; bundle copy `s3_bucket_list_location.rs`).

- It is served through `wyrd_server::cli::serve_s3` over a real `Gateway` on
  `RedbMetadataStore::in_memory`.
- The legs (A)–(F) create their buckets only through #1221's CreateBucket over S3.
- The new boundary legs write records directly, as a restore or a hand edit would. CreateBucket
  cannot create those names, and 10,002 creates are not needed to cross the 10,000 page size.
- It imports only symbols the base already has: `aws-sdk-s3` and `aws-smithy-http-client` are
  existing dev-dependencies of `crates/server`. No manifest changed, so the red leg compiles.

New in this iteration:

- `a_a_real_sdk_reads_the_listing_page_by_page` (`:720`). A real `aws-sdk-s3` parses the
  listing: names, `CreationDate` against the record to the second, and the owner. Its
  paginator then walks pages of one to the end, `[[aaa],[bbb],[ccc]]`. This is the parser-backed
  check the reviewer asked for, in place of substring extraction alone.
- `b_a_stored_name_xml_can_carry_reads_back_as_stored` (`:854`). The names `a&b`, `c<d>"e'` and
  `cr\rlf\ttab` are stored outside S3. The SDK reads each back exactly, in byte order. It also
  proves the `{name, created_millis}` JSON the direct-write legs use decodes. So
  `b_a_record_unlike_its_key_is_an_internal_error` fails on the mismatch, not on a decode error.
- `b_a_stored_name_no_page_can_carry_is_an_internal_error` (`:882`). Names `"a\u{1}b"` and `""`:
  `GET /` and `?max-buckets=1` give `500 InternalError` with no `0x01` byte in the body, and the
  SDK paginator ends in an error, never a short list.
- `c_a_token_alone_gets_a_page_of_ten_thousand` (`:978`). With 10,002 buckets, `max-buckets=1`
  then a token alone gives exactly 10,000 plus a token, then a token gives the last one and no
  token. Every bucket appears once, in order.
- `c_the_service_path_refuses_what_it_does_not_take` (`:1022`), as above.
- `d_a_real_sdk_reads_the_location` (`:1124`): the SDK reads `eu-west-1` by name, and `""` for
  `us-east-1`.
- `f_location_never_outranks_another_selector` (`:1162`) gained four `list-type` cases:
  `location&list-type=2`, `list-type=2&location`, `location&%6Cist-type=2` and
  `%6Cocation&list-type=2`. Each must be `400 InvalidArgument`.
- Unit tests:
  - `bucket.rs:720`: `bucket_name_text` on legal, escaped and illegal names, and that every
    listable name's token is non-empty and round-trips.
  - `crates/gateway-s3/src/tests/routing.rs:712`: the `list-type` cases in both decoded
    spellings; `list-type` alone stays the listing's; on an object path the combination stays
    `501`.

### Red/green through the project's verifier

`PDCA_BUNDLE=… PDCA_BRIEF_BASE=origin/pdca-integration/main-r3814915cfd73 ./engine/scripts/run-verify.sh`
gave:

```
run-verify.sh: GREEN — … (fix applied)            test result: ok. 16 passed; 0 failed
run-verify.sh: RED — … (production reverted, test kept)  test result: FAILED. 1 passed; 15 failed
run-verify.sh: PASS — red without the fix, green with it (16 test(s) ran red).
```

### Red count vs guard count (on the base, fix reverted)

- **Red: 15 test functions.** Every one fails by assertion, none by a build error:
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
    `d_location_names_the_configured_region`, `d_a_real_sdk_reads_the_location`.
  - `f_location_never_outranks_another_selector`: the base answers `?location&uploads` with
    `501 NotImplemented`; the test wants `400 InvalidArgument`.
- **Guards (green on the base by design): 1 test function plus cases inside (F).**
  - `e_other_subresources_stay_refused`: 3 cases, `?acl`, `?policy`, `?versioning`.
  - Inside `f_…`, the four denylist cases before `uploads` pass on the base before the red case
    stops the function: `location&acl`, `acl&location`, `location&%61cl`, `%6Cocation&acl`.
  - The later `501` cases in (F) are also green on the base, but only reached after the fix:
    `PUT`/`DELETE /aaa?location`, `GET /aaa/k?location`, `POST /aaa?delete&location`.

### Mutants: each new leg binds its own fix

I broke each fix by hand in the worktree, ran the file, then restored the files from a saved
copy. Each mutant was caught by the intended test:

| Mutant | Where | Tests that went red |
|---|---|---|
| M1: no token default (`let max = max;`) | `bucket.rs:604` | `c_a_token_alone_gets_a_page_of_ten_thousand` |
| M2: no name check (fall back to `xml_escape`) | `bucket.rs:612` | `b_a_stored_name_no_page_can_carry_is_an_internal_error` |
| M2b: allow the empty name only (`xml10_text` first) | `bucket.rs:612` | `b_a_stored_name_no_page_can_carry_is_an_internal_error` |
| M3: no `list-type` check (`if false`) | `routing.rs:220` | `f_location_never_outranks_another_selector` |
| M4: no sort | `server/src/lib.rs:889` | 7 tests, including `a_buckets_list_sorted_with_their_creation_dates` |
| M5: filters never refused (`.find(\|_\| false)`) | `bucket.rs:574` | `c_the_service_path_refuses_what_it_does_not_take` |
| M6: `GET /` serves `Unsupported` routes as a listing | `dispatch.rs:105` | `c_the_service_path_refuses_what_it_does_not_take` |

## Self-refutation (forced)

- **(a) Genuine red? Yes.** `run-verify.sh` reverted every production change and kept the
  test: 15 of 16 functions failed by assertion. Examples:
  - `(A) no buckets: … left: (400, Some("InvalidRequest")) right: (200, None)`
  - `(F) GET /aaa?location&uploads: … left: (501, Some("NotImplemented")) right: (400, Some("InvalidArgument"))`

  The one that passed is (E), the designed regression guard. The mutant table shows each new
  leg goes red when only its own fix is removed.
- **(b) Production path? Yes.** Requests go over TCP to `serve_s3`, then the `S3Gateway`
  router, SigV4, `dispatch`, `classify_query`, `list_buckets` / `get_bucket_location`, and
  finally the real `Gateway::list_containers` / `head_container` over redb. The SDK legs use the
  stock `aws-sdk-s3` client and its own XML parser and paginator. The `Shared` wrapper forwards
  every call to redb. It changes only two things, both allowed by the trait: `bucket:` scans
  come back in reverse order, and the fail switch makes them fail as a scan past its cap would.
- **(c) Fixture includes the fault? Yes.**
  - The unsorted scan is injected.
  - The bad names are real records under `bucket:` in redb, beside real buckets created over
    S3: `"a\u{1}b"`, `""`, and the XML-escape names.
  - The 10,002-bucket store really exceeds the 10,000 default.
  - (B) holds real objects and a real multipart session.
  - (F) and the service-path leg send every mixed and encoded selector against existing buckets
    and an existing object, and check afterwards that nothing was written or deleted.

## Commit-readiness and the whole gate

- `cargo fmt --all -- --check`: clean.
- `cargo clippy -p wyrd-gateway-s3 -p wyrd-gateway-core -p wyrd-server -p wyrd-validate
  --all-targets -- -D warnings`: clean.
- `git diff --check`: clean.
- Suites I ran (all green):
  - gateway-s3 lib: 140
  - validate `capability_matrix` 30, `s3_client_smoke_verbs` 58, `smoke_loopback` 51
  - server `s3_bucket_create_head` 14, `s3_list_objects` 24
- Whole gate, `PDCA_WORKTREE=… ./engine/xtask.sh ci`: **`xtask ci: all checks passed`**, exit 0,
  in about 13 minutes on 2026-12-14. No step was skipped:
  - prose: typos, docs lint, docs render
  - guards: gitlink, unsafe, blackbox
  - Rust: fmt, workspace clippy, build, workspace tests
  - deps: machete, all three `cargo deny` runs
  - the rest: conformance, statics, deploy-guard, DST clippy and tests

  Among the workspace tests, `custodian_day_one` passed 15/15 in 0.18 s,
  `s3_bucket_list_location` passed 16/16, and nothing failed.

About last round's C4-ci "unverifiable": the frozen log shows it timed out at 7,200 s with every
`custodian_day_one.rs` test "running for over 60 seconds". That is a fleet/dserver test this
diff does not touch, and fmt, clippy and the build had passed before it. I cannot change the
gate's timeout or the host's load from Do. I re-ran the gate myself (result above): it completed
green, and the same `custodian_day_one` tests passed in under a second. So last round's hang
looks like host contention, not this patch. Check's own C4-ci run is still the record.

## Things I ruled out

- **A location shortcut ahead of `classify_query`.** The brief forbids it (it would have to
  re-check every key by hand, as bulk delete does).
- **Rejecting empty or XML-illegal names at the composition root.** The adversary suggested it.
  XML representability is the S3 wire's concern (ADR-0046 decision 6), and an S3-crate check
  also covers any other `ContainerGateway`. Cost: the same ~10 lines either way, so the choice
  is about layering, not size.
- **Checking the whole set instead of the page.** It would fail even pages that name no bad
  bucket, and it differs from the ListMultipartUploads precedent for XML-illegal keys. The
  page-scoped check costs no extra pass: the names are escaped once, as the page renders.
- **A token form that round-trips `""` (e.g. a version prefix).** It would let a page name
  `<Name></Name>`, a bucket no path can address. It also changes the token format for no client
  benefit.
- **Treating `prefix` / `marker` / `max-keys` beside `location` as conflicts.** They select no
  operation (bare `GET /bucket` is already ListObjects v1). AWS answers GetBucketLocation there,
  and the adversary confirmed our gateway does too.
- **Adding `roxmltree` as a `crates/server` dev-dependency for parser checks.** `run-verify.sh`
  reverts non-test files, so the red leg would be a build error, which the brief forbids. The
  existing `aws-sdk-s3` dev-dependency gives a stricter, real-client parser at no manifest cost.

## Open notes for the human

- **Deferred `[human]` items, left as they were.** Two of them:
  - The unpaginated page size (see F3).
  - The C4-ci timeout (see the gate section; my own full run completed green).
- **T4 prior-art ("Confirm prior art by affected path").** This needs remote history
  (getwyrd/wyrd merged and closed PRs touching these 14 paths). The bundle has no remote, so Do
  cannot do it. It stays NEEDS-HUMAN for sign-off.
- **`OWNER_ID` is the literal `"wyrd"`** (as `ID` and `DisplayName`). If a 64-hex canonical-id
  shape is wanted, it belongs with #513 (ownership).
- **Stale `gw!` cites (pre-existing, not touched).** The base already cites
  `crates/gateway-s3/src/lib.rs:1797-1826` in `crates/validate/src/matrix.rs:320-345`, but
  `lib.rs` has 585 lines on the base. This patch only edits the row labels, so the staleness
  predates it and is out of scope. It may deserve an issue.
