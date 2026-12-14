# Build notes — #1222 ListBuckets and GetBucketLocation (511.2)

## Base

- Base commit: `43cf445` (`pdca-integration/main-r3814915cfd73`, "pdca-integrate: issue_1221"),
  which carries #1221's commit `263dbf0` ("Add S3 CreateBucket and HeadBucket") on top of
  `origin/main` `6a34d54`. All `path:line` below are on the patched tree over that base.
- Planning artifact read: ADR-0046 decision 4 (`docs/design/adr/0046-bucket-model-real-namespace.md:88-103`):
  ListBuckets is one `scan("bucket:")` plus a deterministic sort bounded by `SCAN_CAP`;
  GetBucketLocation returns the configured region. Decision 6 (`:120-126`): container vocabulary on
  the seam, S3 projection in the S3 crate only.

## What changed and why

### Seam (gateway-core)
- `ListedContainer { name, created_millis }` — `crates/gateway-core/src/lib.rs:238`.
- `ContainerGateway::list_containers()` — `crates/gateway-core/src/lib.rs:516`, beside #1221's
  create/head. Default `Ok(vec![])`, mirroring `head_container`'s default `false` (a gateway with
  no container concept has none). Container vocabulary only; no paging on the seam (ADR-0046's
  second [OPEN] item is out of scope, as the brief says).

### Composition root (server)
- `Gateway::list_containers` — `crates/server/src/lib.rs:868`. Mirrors the peer `list_container`
  (`crates/server/src/lib.rs:897`): one `self.meta.scan(&metadata::bucket_key(""))` (the
  `SCAN_CAP`-bounded, complete-or-`Err` scan), decode each record with #1221's `BucketRecord`,
  sort by name. The prefix is the record key's own (`bucket:`), so dirents, inodes and multipart
  session records never match.
- A record whose decoded `name` disagrees with its key is an error (`InvalidData` → 500), per
  ADR-0045 (structural invariants surface as errors, never values). Listing it under either name
  or skipping it would tell the client a bucket set that is not the store's — the invariant the
  brief names.

### S3 routing (gateway-s3)
- `location` removed from `UNSUPPORTED_SUBRESOURCES` (`crates/gateway-s3/src/routing.rs`, old
  `:24`) and given its own `LOCATION_KEY` (`:64`).
- `classify_query` (`:208-223`): after the denylist (step 1, unchanged, still first) and the
  multipart-key scan:
  - no multipart key + `location` → `QueryRoute::Location` only for `GET` on a bucket target;
    any other method/target → `Unsupported("location")` (the old 501, same message);
  - multipart key + `location` → `IllFormed` (400 `InvalidArgument`).
  So `location` never outranks a denylisted key (step 1 wins) and never pairs with a multipart
  key. This is inside the shared classifier, as the brief requires — not a bulk-delete-style
  shortcut ahead of it.
- New `QueryRoute::Location` (`:152`) and `QueryTarget::Service` (`:131`, the `/` path).
- `foreign_subresource_on_delete` (`:318`) now also refuses `location`, so
  `POST /b?delete&location` stays 501 (it was 501 via the denylist before; without this line it
  would have become a bulk delete — the hole the bulk-delete route's comment warns about).

### S3 handlers (gateway-s3 `bucket.rs`)
- `list_buckets` (`crates/gateway-s3/src/bucket.rs:518`): `ListAllMyBucketsResult` with a fixed
  `Owner` (`OWNER_ID = "wyrd"`, `:433` — Alpha has one owner and no account id; it names no
  credential), each bucket's `Name`, `CreationDate` (via the listing's `iso8601`, left out past
  year 9999 as ADR-0047 degrades) and `BucketRegion` (the configured region).
- Paging (leg C): I chose to **serve** `max-buckets` / `continuation-token` rather than refuse
  them. Cost: `bucket_page` (`:489`, ~20 lines) plus a strict `parse_max_buckets` (`:457`) and
  base64 token helpers reusing `crate::checksum` (as ListObjectsV2's tokens do). Reason: recent
  AWS CLI/SDK ListBuckets paginators may send these, and a 501 there would break `aws s3 ls`
  outright; serving costs little because the seam already returns the complete sorted set. The
  token resumes strictly *after a name* (`partition_point`), so a bucket created/deleted between
  pages causes no loss or repetition. Bad `max-buckets` (sign, leading zero, 0, >10000),
  undecodable/empty token, or either param sent twice → 400 `InvalidArgument`.
- `prefix` and `bucket-region` filters: refused 501 naming the parameter
  (`UNSUPPORTED_LIST_BUCKETS_KEYS`, `:440`), never ignored. Implementing `prefix` was trivial but
  outside the brief's scope unless free; refusing is the honest minimum.
- `get_bucket_location` (`:604`): `head_container` read; 200 with `LocationConstraint` = region
  (empty for `us-east-1`), else 404 `NoSuchBucket` with the listing handler's exact shape
  (`crates/gateway-s3/src/listing.rs:310-319`).

### Dispatch
- `GET /` → classify with `QueryTarget::Service`, then `list_buckets`
  (`crates/gateway-s3/src/dispatch.rs:103`); a denylisted/multipart/location key on `/` is refused
  by `service_route_refusal` (`:468`), every arm named explicitly (no `_`). Other methods on `/`
  keep the old 400.
- `query_route_response` gains the `Location` arm (`:460`) and a `ContainerGateway` bound (its
  only caller, `dispatch`, already has it).

### Validator (rows and tests), per #1221 / f69e011 precedent
- `crates/validate/src/matrix.rs:328-332` and `:339-343`: `GetBucketLocation` and `ListBuckets`
  → `Row::not_checked(…, 735, …)` ("supported, not checked (#735)"), never `Row::required`.
- `crates/validate/tests/capability_matrix.rs`: exact-row table updated; the two rows dropped
  from the "cites a refusal line" list and from the unsupported-row 2xx sweep
  (`DeleteBucket` now stands in for the `fails(..., UnexpectedSupport)` line).
- `crates/validate/tests/s3_client_smoke_verbs.rs`: probe-answer table — the two cases now expect
  `200` with a document; `ProbeCase` gained an optional `document` fragment the success body must
  contain (`"></LocationConstraint>` for the empty us-east-1 constraint;
  `<Buckets><Bucket><Name>validate</Name>` for the seeded bucket). The scripted-success and
  document-budget listings (`:5246-5251`, `:5465-5466`) needed no change: they script the answer
  themselves.
- `crates/validate/src/smoke/sim.rs:1136`: comment only.

### Tests retired / re-pointed (brief: retire, never weaken)
- **Re-pointed, not retired:** `smoke_loopback.rs`
  `b_a_get_bucket_location_200_cut_mid_body_is_still_unexpected_support` became
  `b_a_document_probe_200_cut_mid_body_is_still_unexpected_support`
  (`crates/validate/tests/smoke_loopback.rs:1989`). Smoke no longer sends the GetBucketLocation
  probe (not-checked rows are not probed), so the old leg could not run. The property it pins —
  "a 200 head whose document body is cut is unexpected-support, never INCONCLUSIVE" — is kept on
  `CopyObject`, the remaining unsupported row whose S3 success is a document. Same assertion
  strength; nothing weakened. No test was deleted.

### Docs currency (rubric MUST)
- `docs/design/architecture/05-building-block-view.md:137` (seam: `list_containers`) and `:139`
  (routing: `location` in the classifier, `/` classified).
- `docs/design/architecture/06-runtime-view.md:102` (ListBuckets / GetBucketLocation runtime).

## Test

`crates/server/tests/s3_bucket_list_location.rs` (new), served through
`wyrd_server::cli::serve_s3` over `RedbMetadataStore::in_memory` (wrapped by a forwarding
`Shared` store the test can read and fail scans on), buckets created only by #1221's CreateBucket
over S3. Imports nothing this patch adds.

Ran via the project's verifier: `PDCA_BUNDLE=… PDCA_BRIEF_BASE=origin/pdca-integration/main-r3814915cfd73 ./engine/scripts/run-verify.sh`
→ `run-verify.sh: PASS — red without the fix, green with it (10 test(s) ran red)` (it ran all 10;
9 failed on the base).

### Red count vs guard count (on the base, fix reverted)
- **Red: 9 test functions** — `a_no_buckets_lists_empty`, `a_buckets_list_sorted_with_their_creation_dates`,
  `b_only_bucket_records_are_buckets`, `b_a_listing_the_store_cannot_finish_is_an_internal_error`,
  `b_a_record_unlike_its_key_is_an_internal_error`, `c_paging_parameters_are_never_silently_ignored`
  (all: `GET /` → `400 InvalidRequest`), `d_location_in_us_east_1_is_empty`,
  `d_location_names_the_configured_region` (`?location` → `501`), and
  `f_location_never_outranks_another_selector`, red on its `?location&uploads` case
  (base `501 NotImplemented`, want `400 InvalidArgument` — the verifier output shows exactly this).
- **Guards (green on the base by design): 1 test function + 4 cases** — `e_other_subresources_stay_refused`
  (3 cases: `?acl`, `?policy`, `?versioning`), and inside `f_…` the four 501 cases that precede
  the `uploads` case (`location&acl`, `acl&location`, `location&%61cl`, `%6Cocation&acl`), which
  passed on the base before the red case stopped the function. The remaining (F) 501 cases
  (`PUT`/`DELETE /aaa?location`, `GET /aaa/k?location`, `POST /aaa?delete&location`) are also
  green on the base (all were 501 via the denylist); they are reached only post-fix since the
  function stops at its first failure. With the fix, all 10 functions are green.

Also added unit tests (green; not the C4 discriminator): `bucket.rs` tests for strict
`max-buckets`, token resume and token refusal; `tests/routing.rs:712`
`classify_query_routes_location_only_when_no_other_selector_is_present`.

## Self-refutation (forced)

- **(a) Genuine red? Yes.** `run-verify.sh` reverted the production change, kept the test, and
  9/10 functions failed by assertion (e.g. `(A) first call: … <Code>InvalidRequest</Code> …
  left: (400, Some("InvalidRequest")) right: (200, None)`; `(F) GET /aaa?location&uploads: …
  left: (501, Some("NotImplemented")) right: (400, Some("InvalidArgument"))`). No build error:
  the test uses only base symbols.
- **(b) Production path? Yes.** Requests go over TCP to `serve_s3` → `S3Gateway` router → SigV4 →
  `dispatch` → `classify_query` → `list_buckets`/`get_bucket_location` → the real
  `Gateway::list_containers`/`head_container` over redb. The only wrapper (`Shared`) forwards every
  call to redb; its one fault switch (fail `bucket:` scans) models a scan past its cap.
- **(c) Fixture includes the fault? Yes.** (B) puts real objects (`/abc/object`, `/abc/nested/key`,
  `/abcd/x`) and a real multipart session (via `MultipartGateway::create_multipart_upload` on the
  served `Gateway`) in the store, and asserts the store grew and holds non-`bucket:` records before
  asserting the listing names only `abc`, `abcd`. Prefix-sharing names `abc`/`abcd` are both
  present. (F) sends every mixed/encoded selector form against an existing bucket and an existing
  object, and checks afterwards that nothing was written or deleted.

## Commit-readiness

- `cargo fmt --all` run; `cargo clippy -D warnings` clean on the touched crates.
- Whole gate: `PDCA_WORKTREE=… ./engine/xtask.sh ci` → `xtask ci: all checks passed` (typos ran;
  not skipped).

## Things I ruled out

- A `location` shortcut ahead of `classify_query` (like bulk delete's): the brief forbids it, and
  it would have to re-check every other key by hand.
- Refusing `max-buckets`/`continuation-token` with 501: allowed by the brief, but it would break
  paginating clients for a saving of ~40 lines (`bucket_page` + parsers + token helpers).
- Skipping a malformed or mismatched `bucket:` record: a silent skip would make the listed set
  differ from the record set — the invariant to restore.
- A `Date` header on ListBuckets: not needed by S3 clients here, and it would add a clock read.

## Open notes for the human

- `OWNER_ID` is the literal `"wyrd"` (also as `DisplayName`). AWS IDs are 64-hex canonical user
  ids; SDKs read it as an opaque string. If a canonical-id shape is wanted later, it belongs with
  #513 (ownership).
- `ListBuckets` always emits `<BucketRegion>` with the configured region; every bucket here is in
  that region by #1221's CreateBucket rule.
