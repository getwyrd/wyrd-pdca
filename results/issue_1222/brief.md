# s3: ListBuckets and GetBucketLocation (511.2)

> Do reads ONLY this file. Second of four children of #511, split along the S3 verbs on
> 2026-12-13; it builds on #1221 (CreateBucket + HeadBucket). **Read first:** ADR-0046 decision
> 4 (`docs/design/adr/0046-bucket-model-real-namespace.md`). Line numbers are getwyrd/wyrd @
> `origin/main` `6a34d54`; re-locate them on your base.

- **Slug:** s3-list-buckets-location
- **Track:** alpha
- **Kind:** enhancement
- **Defect:** `GET /` (ListBuckets) answers `400 InvalidRequest` (the root path fails the
  object-path guard, `crates/gateway-s3/src/dispatch.rs:162-169`), and `GET /b?location`
  (GetBucketLocation) answers `501 NotImplemented` because `location` is on the subresource
  denylist (`crates/gateway-s3/src/routing.rs:24`). `aws s3 ls` and `aws s3api list-buckets` fail;
  SDKs that look up a bucket's region before use fail.
- **Success criterion:** the NEW file `crates/server/tests/s3_bucket_list_location.rs` passes,
  served as #1221's test is (`wyrd_server::cli::serve_s3`, `crates/server/src/cli/s3_role.rs:437`,
  over `RedbMetadataStore::in_memory`), with buckets created by #1221's CreateBucket over S3.
  Every bucket name is one S3's rules allow (3–63 bytes; #1221 refuses others). Exact status and
  exact S3 code on every answer:
  - **(A) ListBuckets.** With buckets `ccc`, `aaa`, `bbb` created in that order: `GET /` → `200`
    with a `ListAllMyBucketsResult` whose `Buckets` are exactly `aaa`, `bbb`, `ccc` in that order,
    each with a `CreationDate` taken from its record, and an `Owner` element that is the same on
    every call. With no buckets: `200` and an empty `Buckets`.
  - **(B) Only buckets.** Objects and multipart sessions in the store never appear as buckets, and
    two buckets where one name is a prefix of the other (`abc` and `abcd`) list both, once each.
  - **(C) Paging parameters are never silently ignored.** `GET /?max-buckets=1` over three
    buckets either answers one bucket plus a `ContinuationToken` that resumes without loss or
    repetition, or is refused `501 NotImplemented` naming the parameter. Answering all three is a
    failure. The same holds for `continuation-token`.
  - **(D) GetBucketLocation.** `GET /aaa?location` on an existing bucket → `200` with a
    `LocationConstraint` naming the configured region (rendered empty when the region is
    `us-east-1`, as S3 does); on an absent bucket → `404 NoSuchBucket`. A percent-encoded key
    (`?%6Cocation`) is the same request and gets the same answer.
  - **(E) The other subresources stay refused** (regression guard, green on the base too).
    `GET /aaa?acl`, `?policy`, `?versioning` still answer `501 NotImplemented`, never a location
    document or a listing.
  - **(F) `location` never outranks another selector.** `location` routes to GetBucketLocation
    only when no other operation-selecting key is present, decided in the shared classifier
    (`classify_query`, `crates/gateway-s3/src/routing.rs:159-174`), whose order puts every
    denylisted key first. So: `GET /aaa?location&acl` (and `?acl&location`, and either key
    percent-encoded, e.g. `?location&%61cl`) → `501 NotImplemented`, as the denylist answers
    today; `GET /aaa?location&uploads` → `400 InvalidArgument`, the classifier's answer to a
    key set no single operation takes (`crates/gateway-s3/src/dispatch.rs:421-422`) — never a
    location document and never an uploads listing; `PUT`/`DELETE /aaa?location` and
    `GET /aaa/k?location` (an object path) → `501 NotImplemented` as today. No answer in (F) is a
    location document.
- **Falsifiability:** assertion-red, in-process, on a base carrying #1221. **Red on the base:**
  (A), (B), (C) (`GET /` answers `400`) and (D) (`GET /{bucket}?location` answers `501`), and (F)'s
  `?location&uploads` case (the base answers `501`, the denylist catching `location` first; the
  criterion wants `400 InvalidArgument`). **Green on the base by design (regression guards, not
  discriminators):** (E) and (F)'s `501` cases (today every `?location` request is `501`). They are there to fail a fix that lets `location` jump the
  classifier. Record the red count and the guard count separately in `build-notes.md`. The test uses only #1221's
  CreateBucket (on the base) and existing test helpers, never a symbol this child adds, so the RED
  leg is never a build error. The C4 verify gate classifies the new file as an added test in crate
  `crates/server`. Record the base commit, #1221's commit on it and the RED counts in
  `build-notes.md`.
- **Invariant to restore:** the set of buckets a client is told about is exactly the set of
  `bucket:` records (ADR-0046 decision 4: one `scan("bucket:")` plus a deterministic sort, bounded
  by `SCAN_CAP`), and every page a client receives either lets it resume without loss or
  repetition or is refused.
- **Repo + branch target:** getwyrd/wyrd @ main
- **Depends on:** 1221
- **Conflicts with:** 1223, 1224
- **Ordering note:** builds on #1221's trait methods, record type and CreateBucket; shares
  `crates/gateway-s3/src/dispatch.rs` and the server `Gateway` impl with #1223, and the bucket
  route, `crates/validate/src/matrix.rs`, `crates/validate/tests/capability_matrix.rs` and
  `crates/validate/tests/s3_client_smoke_verbs.rs` with #1224, so it shares a wave with neither. Plan-cap override recorded on the parent's split proposal.
- **Surfaces:** data
- **Difficulty:** medium
- **Scope:** a list method on `ContainerGateway` in container vocabulary (beside #1221's create
  and head, `crates/gateway-core/src/lib.rs:444-486`) and its composition-root implementation
  (`crates/server/src/lib.rs:805-868`): one scan of the `bucket:` prefix, decoded with #1221's
  record type, sorted by name, complete-or-`Err` under `SCAN_CAP` as `list_container` is
  (`:818-868`). In the S3 crate: route `GET /` to ListBuckets, and `GET /b?location` to
  GetBucketLocation by a route the shared classifier returns, so the denylist keeps priority as
  (F) states — **not** a `location` shortcut ahead of `classify_query` like bulk delete's
  (`crates/gateway-s3/src/dispatch.rs:107-127`), which has to re-check every other key by hand to
  stay safe. `location` must still refuse on object paths and on other methods. The two XML
  documents. **Capability matrix and validator tests, as #1221 does them:** move the `ListBuckets`
  and `GetBucketLocation` rows (`crates/validate/src/matrix.rs:326-330`, `:333`) to
  `Row::not_checked(Op::…, 735, …)` — `supported, not checked (#735)`, never `Row::required` (smoke
  only probes `Unsupported` rows, `crates/validate/src/smoke.rs:965-976`, so nothing would prove
  a required row, and `crates/validate/src/smoke/sim.rs:1113-1130` would fail); update the
  exact-row assertions (`crates/validate/tests/capability_matrix.rs:282-333`) and the
  `ListBuckets` and `GetBucketLocation` cases of the probe-answer table in
  `crates/validate/tests/s3_client_smoke_verbs.rs` (`:1160-1167`, `:1188`, and the row listings
  near `:1216-1220`, `:5204-5221`) to the gateway's new answer; retire, never weaken, any test
  that needs smoke to send a probe it no longer sends, and list them in `build-notes.md`. No new
  smoke check (that is #735's). / out of scope: CreateBucket / HeadBucket
  (#1221), existence on object verbs (#1223), DeleteBucket (#1224), a paging contract on the
  seam (ADR-0046's second [OPEN] item, #507/#262), the `bucket-region` and `prefix` ListBuckets
  filters unless they fall out at no cost.
- **Repro instruction:** on a base with #1221, `GET /` → `400 InvalidRequest`;
  `GET /aaa?location` → `501 NotImplemented`.
- **External dependencies:** none
- **Test file:** `crates/server/tests/s3_bucket_list_location.rs` (new)
- **Citations expected:** Do must cite path:line on the target branch for every change. Peer
  callsite: `list_container` (`crates/server/src/lib.rs:818-868`) for the scan, decode and sort at
  the composition root; the listing handler's `NoSuchBucket` answer
  (`crates/gateway-s3/src/listing.rs:310-319`) for the absent-bucket shape; `classify_query`
  (`crates/gateway-s3/src/routing.rs:159-174`) and its `QueryRoute` (`:124`) for where the
  location route belongs; the multipart rows' move in commit `f69e011` (#668) for the matrix and
  validator-test migration.
- **Prior-art check (triage cycles):** see the parent brief: no PR implements a bucket verb.
- **Disposition hint:** likely-fix

Plan-review response: all three findings accepted and the brief revised (2026-12-13). (1)
Falsifiability now separates the legs that are red on the base ((A)–(D)) from the regression
guards that are green on it ((E), most of (F)), with separate counts. (2) The rows go to
`supported, not checked (#735)` by the #508 precedent, with the validator-test migration named in
Scope; #735 is the open wyrd-validate umbrella. (3) New leg (F) pins that `location` never
outranks a denylisted or multipart key, including percent-encoded and mixed forms, and Scope puts
the location route inside the shared classifier rather than in a shortcut ahead of it. Also fixed:
bucket names are now ones S3 allows, and a missing `Conflicts with: 1224` (shared route, matrix and
validate test files) is added.

## Iteration 1 — carry-forward (from the previous attempt)
- Sign-off rationale: Auto-iterate (round 1): rebuilding for the implementation-level findings — C4 Verification (red→green) — Obtain a completed required CI verdict — the independent fix test turns green, but the frozen 7,200-second CI timeout and bounded reviewer retry do not establish full-suite success or a patch-caused failure; `review-green.log:19`, `gate-logs/C4-ci.log:7`, `review-reruns.log:11`.; C5 Causal adequacy — Fix F1–F3 and cover their boundary cases — accepted stored names can yield unreadable XML or unusable continuation tokens, and token-only requests violate the default page limit; `crates/gateway-s3/src/bucket.rs:580`, `crates/gateway-s3/src/bucket.rs:501`, `crates/gateway-s3/src/bucket.rs:546`.; T4 Contribution — Confirm prior art by affected path across merged history and closed/rejected work — this bundle has only a synthetic base commit and no remote, while the brief supplies only a parent-level claim; `review-prior-art.log:20`, `brief.md:105`.; **No test checks the sort that ListBuckets paging relies on.**; **No test checks that `GET /` refuses a subresource or an unsupported filter.**; **A record with an empty name produces an empty continuation token, which clients read as "no more pages".**; **A stored name containing a character XML 1.0 cannot carry gives a `200` with a malformed body.**; `crates/gateway-s3/src/bucket.rs:580`: ListBuckets escapes stored names without checking whether XML 1.0 can represent them. The new scan accepts names containing forbidden control characters when the record and key agree, so a legacy or native-created container can make the response malformed XML despite status 200. Reuse `xml10_text` (`crates/gateway-s3/src/multipart.rs:653`) and return an explicit error for an unrepresentable name; do not silently omit the bucket. Add coverage with a stored non-S3 name.; `crates/gateway-s3/src/bucket.rs:501`: An empty-name record passes the new scan's validation (`crates/server/src/lib.rs:873`). If it ends a truncated page, its base64 continuation token is empty, but `decode_bucket_token` rejects that token (`crates/gateway-s3/src/bucket.rs:481`), so the remaining buckets cannot be reached by following the response. Reject empty stored names before pagination, or use a token representation that round-trips every accepted name, and cover this boundary.; `crates/gateway-s3/src/bucket.rs:546`: A request supplying only `continuation-token` leaves `max` as `None`; `bucket_page` consequently returns every remaining bucket without another token (`crates/gateway-s3/src/bucket.rs:504`). With more than 10,000 remaining records, this exceeds the continuation-request default identified in the frozen gate evidence. Apply the 10,000 default when a token is supplied without `max-buckets`, and test a remainder exceeding that size; the current three-bucket test cannot distinguish these behaviors.; `crates/gateway-s3/src/routing.rs:212`: The new location arm excludes multipart and denylisted selectors but ignores `list-type`, which selects ListObjectsV2 (`crates/gateway-s3/src/listing.rs:243`). A bucket request carrying both location and ListObjectsV2 selectors therefore succeeds with a location document, contrary to brief (F)'s requirement that location never outrank another operation selector. Reject that combination in the shared classifier and extend the new routing tests to cover both decoded spellings.; T4 batched multi-pass rubric review (3x codex, union, triaged) FAILED (gating) — review-branch: 8 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_1222/review-. Deferred, not addressed here: 5 finding(s) that need human judgment, held in deferred-findings.json for the human at handover — not build work
- Failing gate: T4 batched multi-pass rubric review (3x codex, union, triaged) — review-branch: 8 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_1222/review-
- Full previous attempt preserved in `iteration-v1/` (patch.diff, build-notes.md, SUMMARY.md, check-*).
- Address the above; do NOT re-attempt the rejected approach unchanged. Satisfy the brief's Success criterion (the end result).

## Iteration 2 — carry-forward (from the previous attempt)
- Sign-off rationale: Auto-iterate (round 2): rebuilding for the implementation-level findings — T5 Judgment — Bound every SDK request and paginator wait — a stalled response can otherwise hang the new tests despite their raw-HTTP timeout; `crates/server/tests/s3_bucket_list_location.rs:258`, `crates/server/tests/s3_bucket_list_location.rs:275`, `AGENTS.md:196`.; `crates/gateway-s3/src/routing.rs:215-226`: `location` still outranks operation keys that are on no list. I confirmed this end to end through `serve_s3`. `GET /aaa?location&abac`, `?location&session` and `?location&metadataConfiguration` each return **`200` with a `LocationConstraint` document**. On the base all three returned `501 NotImplemented`, because `location` was on the denylist. So this is a regression the patch introduces, and it breaks the brief's (F) rule: "`location` routes to GetBucketLocation only when no other operation-selecting key is present". The classifier only blocks denylisted keys, multipart keys and `list-type`. The doc comment at `routing.rs:66-67` says `list-type` is "the one operation-selecting key on that route that is neither denylisted nor a multipart key". The same crate says otherwise at `crates/gateway-s3/src/bucket.rs:30-36`: S3 adds bucket configurations over time (`?metadataJournalTable`, `?abac`) that no list names, which is why #1221 gave CreateBucket an allowlist (`CREATE_BUCKET_QUERY_KEYS = ["x-id"]`, checked with `DecodedQuery::key_outside`). Suggested fix: route to `QueryRoute::Location` only when `query.key_outside(&["location", "x-id"])` is `None`, and refuse any other key (`501`, naming it). Then add `?location&abac` and `?location&session` to the (F) table at `crates/server/tests/s3_bucket_list_location.rs:1168` and to the unit test in `crates/gateway-s3/src/tests/routing.rs`. Severity is low: the request is made up and the answer only reads. But it is a concrete counterexample to the rule the reviewer accepted as met.; `crates/server/tests/s3_bucket_list_location.rs:258`: the gating T4 finding is valid, not noise. The SDK client turns off stalled-stream protection and sets no operation timeout, so the `send().await` and `pages.next().await` calls (e.g. `:267-275`, `:1134`) have no time limit. Only the raw-HTTP `exchange` is bounded by `HTTP_TIMEOUT`. The doc comment at `:245` says it "mirrors `s3_list_objects.rs::sdk_client`", which is the older unbounded pattern. Newer tests in the repo already set the limit: `crates/server/tests/s3_multipart_parts.rs:825-827` and `crates/server/tests/s3_multipart_complete.rs:708-710` use `TimeoutConfig::builder().operation_timeout(HTTP_TIMEOUT)`. Copying that pattern fixes it.; `crates/gateway-s3/src/bucket.rs:674`: no test runs GetBucketLocation's `Err` arm (the diff-coverage log lists it as `MISS`). The test store can fail scans but not `get`. If someone changed that arm to answer `404 NoSuchBucket`, the tests would still pass, and a client would be told an existing bucket is absent whenever the store fails. That is the rubric's "absent vs. error" class. Add a failing-`get` switch to `Shared` and assert `500 InternalError` for `GET /aaa?location`, as `b_a_listing_the_store_cannot_finish_is_an_internal_error` does for the scan.; `crates/server/tests/s3_bucket_list_location.rs:258`: **Bound the new SDK requests.** `sdk()` disables stalled-stream protection without configuring an operation timeout. The paginator's `pages.next().await` at `crates/server/tests/s3_bucket_list_location.rs:275` and the direct SDK sends can therefore wait indefinitely if a response stalls; `HTTP_TIMEOUT` only bounds the separate raw-HTTP helper. Configure the SDK operation timeout using the existing pattern at `crates/server/tests/s3_multipart_complete.rs:708`, or wrap every SDK exchange in a timeout. This confirms the frozen batch-review finding, counted once despite its three duplicate reports.; T4 batched multi-pass rubric review (3x codex, union, triaged) FAILED (gating) — review-branch: 3 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_1222/review-. Deferred, not addressed here: 3 finding(s) that need human judgment, held in deferred-findings.json for the human at handover — not build work
- Failing gate: T4 batched multi-pass rubric review (3x codex, union, triaged) — review-branch: 3 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_1222/review-
- Full previous attempt preserved in `iteration-v2/` (patch.diff, build-notes.md, SUMMARY.md, check-*).
- Address the above; do NOT re-attempt the rejected approach unchanged. Satisfy the brief's Success criterion (the end result).

## Iteration 3 — carry-forward (from the previous attempt)
- Sign-off rationale: Auto-iterate (round 3): rebuilding for the implementation-level findings — C5 Causal adequacy — Fix F1 so every successful truncated page can be resumed — an accepted long stored name produces a cursor the SDK cannot send, stranding later buckets; `crates/gateway-s3/src/bucket.rs:509`, `review-probe.log:3`.; `crates/gateway-s3/src/bucket.rs:509` (token built at `:477`, written into the page at `:639`): **the continuation token has no size limit, so a `200` page can carry a token that the next request cannot send.** I confirmed this end to end, and the result is worse than the open T4 gating finding says (`gate-logs/T4-batch-review.log:13`).; `crates/gateway-s3/src/bucket.rs:509`: **A successful page can issue an unusable continuation token.** The token encodes the entire stored name, while `bucket_name_text` only rejects empty or XML-invalid names (`crates/gateway-s3/src/bucket.rs:523`) and the new scan accepts longer names when the record matches its key (`crates/server/src/lib.rs:873`). A 50,000-byte XML-safe name produces a 66,668-byte token, already beyond the HTTP URI ceiling before query encoding and overhead. If that name ends a truncated page, the client cannot follow its token to the remaining buckets. Use a bounded cursor or explicitly fail the page before returning `200` when its continuation cannot fit; account for percent-encoding and cover the stored-name boundary. This confirms one distinct defect reported twice in the frozen batch-review evidence.; T4 batched multi-pass rubric review (3x codex, union, triaged) FAILED (gating) — review-branch: 2 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_1222/review-. Deferred, not addressed here: 3 finding(s) that need human judgment, held in deferred-findings.json for the human at handover — not build work
- Failing gate: T4 batched multi-pass rubric review (3x codex, union, triaged) — review-branch: 2 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_1222/review-
- Full previous attempt preserved in `iteration-v3/` (patch.diff, build-notes.md, SUMMARY.md, check-*).
- Address the above; do NOT re-attempt the rejected approach unchanged. Satisfy the brief's Success criterion (the end result).

## Iteration 4 — carry-forward (from the previous attempt)
- Sign-off rationale: Auto-iterate (round 4): rebuilding for the implementation-level findings — T4 Contribution — Confirm prior art by every affected path across merged history and closed/rejected work — the supplied target has only a synthetic base and no remote/archive, so the parent-level assertion cannot establish this; `review-prior-art.log:3`, `review-prior-art.log:8`, `review-prior-art.log:35`, `brief.md:105`.; `crates/gateway-s3/src/bucket.rs:462`: Low-priority reuse opportunity: `parse_max_buckets` duplicates the canonical decimal grammar in `routing::parse_part_number` (`crates/gateway-s3/src/routing.rs:179`). Reuse that parser and apply the `1..=10_000` bound, following `multipart_listing::page_size` (`crates/gateway-s3/src/multipart_listing.rs:124`). This preserves the accepted inputs while keeping sign, whitespace, and leading-zero handling in one place. This is an optional simplification, not a correctness defect.; Missing authentication abuse-case coverage for the new namespace reads. The new suite signs every request through its helper (`crates/server/tests/s3_bucket_list_location.rs:329`) or credentialed SDK (`crates/server/tests/s3_bucket_list_location.rs:269`); it never asserts that anonymous or invalidly signed ListBuckets/GetBucketLocation requests are refused. Existing unsigned-request tests exercise object paths (`crates/server/tests/s3_http_wire.rs:241`, `crates/gateway-s3/src/tests.rs:650`), leaving a route-specific bypass unguarded. Add cases for both new reads asserting `403`, no bucket document, and no container lookup/scan before authentication succeeds. This pins **§14.5 External-principal impersonation** at the **§14.2 L1 boundary**, as required by **§14.6 Abuse-case tests**. The current dispatcher authenticates first (`crates/gateway-s3/src/dispatch.rs:54`); this is a missing regression test, not an observed authentication bypass.. Deferred, not addressed here: 4 finding(s) that need human judgment, held in deferred-findings.json for the human at handover — not build work
- Full previous attempt preserved in `iteration-v4/` (patch.diff, build-notes.md, SUMMARY.md, check-*).
- Address the above; do NOT re-attempt the rejected approach unchanged. Satisfy the brief's Success criterion (the end result).
