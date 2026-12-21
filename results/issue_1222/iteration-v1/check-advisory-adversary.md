# Adversarial review — #1222 (ListBuckets and GetBucketLocation)

**Verdict:** I could not refute the fix itself. The red→green proof holds, it runs the production path, and every routing case in (D)–(F) gives the answer the brief asks for, including cases the test does not cover. What I could break is the tests' hold on the fix: three single-line mutants of the new code survive every relevant suite. Two record shapes that only an out-of-band write can create also make ListBuckets give a bad answer.

## Evidence I re-ran

- **Green leg.** I re-ran `cargo test -p wyrd-server --test s3_bucket_list_location` on a scratch copy of the patched tree: 10/10 pass.
- **Red leg.** I took this from `gate-logs/C4-verify.log`: 9 tests fail at the expected assertion and 1 regression guard, (E), passes.
  - `GET /` answers `400 InvalidRequest`.
  - `?location` answers `501`.
  - (F) goes red at `location&uploads`, as the brief predicted.
  - The gate's summary line says "10 test(s) ran red". The log shows 9 failed and 1 passed. This is only a counting slip in the summary.
- **Production path.** The test serves through `wyrd_server::cli::serve_s3` over a real `Gateway` on redb, not through a copy of the logic.

## Findings

- NEEDS-HUMAN [impl] — **No test checks the sort that ListBuckets paging relies on.**
  - The sort is at `crates/server/src/lib.rs:889`. redb's `scan` walks the table in key order (`crates/metadata-redb/src/lib.rs:213`), so the scan already returns `bucket:aaa`, `bucket:bbb`, `bucket:ccc` in order.
  - So leg (A), which creates `ccc, aaa, bbb` and expects `aaa, bbb, ccc` (`crates/server/tests/s3_bucket_list_location.rs:611-617`), passes with the sort deleted. I applied that mutant and all 10 tests still pass.
  - The sort matters. `bucket_page`'s `partition_point` (`crates/gateway-s3/src/bucket.rs:495`) assumes sorted input, and the trait says scan order is unspecified. Take an unordered scan `[ccc, aaa, bbb]` with `max-buckets=1`:
    - page 1 is `ccc` with token `ccc`;
    - page 2 starts at index 3, so it is empty with no token;
    - `aaa` and `bbb` are silently lost. That is exactly the (C) invariant.
  - **Fix:** make the test's `Shared::scan` (`s3_bucket_list_location.rs:115`) reverse its `bucket:` results.

- NEEDS-HUMAN [impl] — **No test checks that `GET /` refuses a subresource or an unsupported filter.**
  - I applied two mutants:
    - `crates/gateway-s3/src/dispatch.rs:105-106`: route `Some(QueryRoute::Unsupported(_))` to `list_buckets`.
    - `crates/gateway-s3/src/bucket.rs:536`: never match `prefix` or `bucket-region`.
  - With both in place, `GET /?acl`, `GET /?location`, `GET /?prefix=` and `GET /?bucket-region=us-east-1` all answered `200` with a `ListAllMyBucketsResult`. I saw this through the real server.
  - Every suite still passed:
    - server: `s3_bucket_list_location` 10, `s3_bucket_create_head` 14, `s3_list_objects` 24;
    - gateway-s3 lib: 139;
    - validate: `capability_matrix` 30, `s3_client_smoke_verbs` 58, `smoke_loopback` 51.
  - The new unit test (`crates/gateway-s3/src/tests/routing.rs:712`) proves that `classify_query(Service, "acl")` refuses. It does not prove that dispatch acts on that answer.
  - Diff coverage lists these lines as never run: `dispatch.rs:106` and `:468-483` (all of `service_route_refusal`), and `bucket.rs:448-450`, `:538-542`, `:550-555` and `:563`.
  - Refusing `prefix` and `bucket-region` is the patch's own "never silently ignored" claim (06-runtime-view). Ignoring them silently is the rubric's *Absent or unsupported entries* class.
  - **Fix:** add server-test legs for:
    - `GET /?acl` → 501
    - `GET /?location` → 501
    - `GET /?uploads` → 400
    - `GET /?prefix=a` and `GET /?bucket-region=x` → 501
    - `GET /?max-buckets=1&max-buckets=2` and `GET /?max-buckets=0` → 400

- NEEDS-HUMAN [impl] — **A record with an empty name produces an empty continuation token, which clients read as "no more pages".**
  - `list_containers` (`crates/server/src/lib.rs:868-890`) accepts a record keyed `bucket:` with `"name":""`. The key check at `:873` passes because `bucket_key("") == "bucket:"`.
  - I wrote one beside `aaa` and `bbb`:
    - `GET /?max-buckets=1` → `200` with `<Name></Name>` and `<ContinuationToken></ContinuationToken>`;
    - resuming with that token → `400 InvalidArgument`, because `decode_bucket_token` (`bucket.rs:477`) refuses an empty token.
  - botocore's paginator treats an empty token as no token. So a paginator using `PageSize=1` lists the nameless bucket, stops, and silently drops `aaa` and `bbb`.
  - Only an out-of-band write can create this record (a restore or a hand edit). CreateBucket refuses the name.
  - The repo already has a precedent: ListMultipartUploads fails the listing with `500` for an entry it cannot page past (06-runtime-view, the empty-key paragraph).
  - **Fix:** treat an empty name as a structural fault in `list_containers` (`500`).
  - This confirms T4's `bucket.rs:501` finding. The effect is worse than "pagination cannot finish": the rest of the list is lost silently.

- NEEDS-HUMAN [impl] — **A stored name containing a character XML 1.0 cannot carry gives a `200` with a malformed body.**
  - Record `bucket:a\u0001b` → `GET /` → `200`, with a raw 0x01 byte inside `<Name>` (seen in the probe). A strict XML parser rejects the whole listing.
  - `xml_escape` (`crates/gateway-s3/src/error.rs:23-37`) passes control characters through unchanged. It is used at `bucket.rs:579-580`.
  - Only an out-of-band write can create this record.
  - The rubric forbids output "emitted unvalidated against their grammar".
  - **Fix:** reject the record in the structural check beside `server/src/lib.rs:873` (`500`), as a name/key mismatch is rejected.
  - This confirms T4's `bucket.rs:580` finding.

- NEEDS-HUMAN [human] — **Without `max-buckets`, the page size has no limit below `SCAN_CAP`.**
  - `GET /` and `GET /?continuation-token=T` return every remaining bucket.
  - I saw this: after page 1 of 4 buckets, a request with only the token returned `bbb, ccc, ddd` and no token.
  - The limit is `SCAN_CAP` = 1,048,576 (`crates/traits/src/lib.rs:286`). The whole answer is built as one String (`bucket.rs:571-596`), which would be 100+ MB at the cap.
  - Nothing is lost, so (C) holds as written. But S3 caps a page at 10,000, and refuses unpaginated ListBuckets for accounts with more than 10,000 buckets.
  - Defaulting the page to `MAX_BUCKETS_LIMIT` when a token is present is a one-line change.
  - The harder question is what an unpaginated request should get past 10,000 buckets: the whole list, a truncated page with a token, or a refusal. That is a contract choice. ADR-0046 only says `SCAN_CAP` is "an acceptable Alpha bound".
  - T4 marks this as blocking. A human should accept or reject it and record why.

- NEEDS-HUMAN [human] — **The C4-ci gate is "unverifiable" (it timed out), not red.**
  - It hung in `crates/server/tests/custodian_day_one.rs`: all 15 tests were "running for over 60 seconds". That is a fleet/dserver test this diff does not touch.
  - Before the hang, fmt, workspace clippy (all targets) and the build all passed.
  - The changed crates' tests ran elsewhere:
    - diff-cov ran gateway-s3 lib (139) and validate's `capability_matrix`, `s3_client_smoke_verbs` and `smoke_loopback`, all green;
    - I re-ran server `s3_bucket_create_head` and `s3_list_objects`, both green.
  - The timeout looks like an environment problem. Re-run C4-ci before accepting. My verdict on CI is provisional until then.

## Attacks that did not land (run against the real server)

- **(D)/(F) edge cases** all answered correctly:
  - `?location&location`, `?location=xyz`, `?location&list-type=2` and `?location&prefix=x` → location document. AWS does the same, since those keys select no other operation.
  - `?location&versionId=1` and `?location&delete` → 501.
  - `HEAD /aaa?location` and `POST /aaa?location` → 501.
  - `PUT /aaa/k?partNumber=1&uploadId=x&location` and `GET /aaa/k?partNumber=1&location` → 400. They never reach UploadPart or the part read, and the object was intact afterwards. On the object route this used to be 501; it is still a refusal with no write, so it is not a defect.
  - `GET /AAA?location` and `GET /a%2Fb?location` → 404 `NoSuchBucket`.
- **Other methods on `/`:** `HEAD /`, `POST /` and `DELETE /?location` → 400, unchanged from the base.
- **`max-buckets` grammar:** `0`, `10001` and `%2B1` → 400. An empty `continuation-token` → 400.
- **Timestamps:** `created_millis = u64::MAX` leaves `CreationDate` out rather than making up a date.
- **Validator migration:** moving the rows to `not_checked(735)` and pointing the cut-body leg at CopyObject (`crates/validate/tests/smoke_loopback.rs:1989`) follows the #1221 precedent. Those suites are green in the diff-cov run.

<!-- pdca:leaf-complete -->
