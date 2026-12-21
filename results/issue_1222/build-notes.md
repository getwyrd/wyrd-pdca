# Build notes — #1222 ListBuckets and GetBucketLocation (511.2), iteration 5

## Base

- Base commit: `43cf445` (`pdca-integration/main-r3814915cfd73`, "pdca-integrate: issue_1221").
  It carries #1221's commit `263dbf0` ("Add S3 CreateBucket and HeadBucket") on top of
  `origin/main` `6a34d54`. Every `path:line` below is on the patched tree over that base.
- Planning artifact: ADR-0046 decision 4 (`docs/design/adr/0046-bucket-model-real-namespace.md:88-103`:
  one `scan("bucket:")` plus a deterministic sort, bounded by `SCAN_CAP`) and decision 6
  (`:120-126`: container vocabulary on the seam, the S3 projection in the S3 crate only).

## What this iteration changed, and why

I started from the iteration-4 patch (`iteration-v4/patch.diff`). It applied cleanly to the base,
and every gate passed on it (`iteration-v4/check-gates.md`: C4-ci, C4-verify, diff coverage,
T4 batch review with 0 blocking). The reviewer found no implementation defect. So I kept its
design whole and made only the changes the round-4 carry-forward and the round-4 adversary asked
for.

### 1. Auth abuse-case coverage for the two new reads (security review, round 4)

The finding: the suite signs every request, so nothing asserts that an anonymous or badly signed
ListBuckets or GetBucketLocation is refused, or that it is refused before any bucket record is
read. The dispatcher does authenticate first (`crates/gateway-s3/src/dispatch.rs:54`), so this
was a missing regression test, not a bypass.

New test `g_an_unauthenticated_read_is_refused_before_any_bucket_read`
(`crates/server/tests/s3_bucket_list_location.rs:1568`):

- Four requests: `GET /`, `GET /?max-buckets=1`, `GET /aaa?location` (bucket exists) and
  `GET /zzz?location` (bucket absent, so a refusal cannot reveal existence).
- Six ways to fail authentication (`enum Forgery`, `:448`), each with the exact S3 code the
  verifier gives (`crates/gateway-s3/src/sigv4.rs:137-145`):
  - no `Authorization` header at all → `AccessDenied`
  - a malformed header → `AuthorizationHeaderMalformed`
  - an unknown access key → `InvalidAccessKeyId`
  - the right key with a wrong secret → `SignatureDoesNotMatch`
  - a valid signature for another request (a HEAD of the same target, sent as a GET) →
    `SignatureDoesNotMatch`
  - a valid signature dated an hour ago → `RequestTimeTooSkewed`
- For each of the 24 pairs: exactly `403` with that code, no bucket document, and **no read of a
  `bucket:` record or prefix**. The test store now counts every `get`, `scan` and `scan_page`
  on a `bucket:` key or prefix (`Shared::bucket_reads`, `:93`, `:111`, counted at `:169`,
  `:177`, `:195`). The count is checked before and after each request.
- A positive control at the end: signed `GET /` and `GET /aaa?location` must each raise the
  count. Without it, "the count did not move" could pass because the counter counts nothing.
- The raw request is built by `Served::send_forged` (`:382`). It uses `sigv4::sign`, which is
  public on the base, so the red leg still compiles. The stale date comes from `stale_amz_date`
  (`:653`). Its clock read carries the same wall-clock exemption comment as `amz_date`: the
  clock that owns this lifecycle is SigV4's freshness check, which is defined against real wall
  time (`dispatch.rs:62-63`).

### 2. `max-buckets` reuses the shared decimal parser (code review, round 4, optional)

`parse_max_buckets` (`crates/gateway-s3/src/bucket.rs:463`) is now
`parse_part_number(value)` (`crates/gateway-s3/src/routing.rs:179`) plus the `1..=10_000`
range, as `multipart_listing::page_size` does it (`crates/gateway-s3/src/multipart_listing.rs:120`).
The accepted inputs are the same as before. The sign, leading-zero and whitespace rules now live
in one place. The unit test `max_buckets_is_strict` (`bucket.rs:755`) adds `"00"` and a 20-digit
value that overflows `u32`.

### 3. (F) now runs every row before it fails (adversary, round 4, "evidence gap")

The adversary noted that (F) stopped at its first failing row on the base, so the guard rows
after it were never actually observed green on the base. The loop
(`crates/server/tests/s3_bucket_list_location.rs:1528-1549`) now sends all 22 rows, collects
each wrong answer, and fails once with the full list. The checks per row are unchanged: exact
status and code, no bucket document, no echoed control character.

### 4. Two sentences that overstated things (adversary, round 4)

- `docs/design/architecture/06-runtime-view.md:102` said paging "loses and repeats nothing, even
  across a create or a delete between pages". That is too strong: a bucket created between pages
  before the resume point is not listed, as in S3. It now says paging "repeats no bucket and
  skips none that exists throughout", and names that case. The code comment at
  `bucket.rs:511-516` already said it this way.
- The `list_buckets` doc comment (`bucket.rs:601-603`) said an unpaged request is answered whole
  "as S3 answers an unpaginated ListBuckets". S3 does that only up to 10,000 buckets. The
  comment and the runtime-view paragraph now say so. Behaviour is unchanged: whether to refuse
  unpaged requests above 10,000 is the deferred human item (see below).

## Kept from earlier rounds (unchanged this round, with their reasons)

- **Seam:** `ListedContainer` (`crates/gateway-core/src/lib.rs:238`) and
  `ContainerGateway::list_containers`, in container vocabulary, defaulting to an empty list like
  its neighbours.
- **Composition root:** `Gateway::list_containers` (`crates/server/src/lib.rs:868`) mirrors the
  peer `list_container`: one `SCAN_CAP`-bounded, complete-or-`Err` scan of `bucket_key("")`,
  each record decoded with #1221's record type, a name/key mismatch is `InvalidData` → `500`
  (ADR-0045), then a sort by name.
- **ListBuckets** (`crates/gateway-s3/src/bucket.rs:613`): every name goes through
  `bucket_name_text` (`:551`, the shared `xml10_text`), so an empty or XML-unsafe stored name is
  `500`, never a malformed page or an empty token; `bucket_page` (`:522`) resumes strictly after
  a name; tokens carry names of at most 1,024 bytes (`:479`, `:483`, `:490`, `:501`) and a
  truncated page ending at a longer one is `500`; a token without `max-buckets` gets a page of
  10,000; `prefix` and `bucket-region` are `501`.
- **GetBucketLocation** (`bucket.rs:708`): `200` with the configured region (empty for
  `us-east-1`), `404 NoSuchBucket` when absent, `500` when the store cannot read the record.
- **Routing:** `location` left the denylist for `classify_query`, which returns
  `QueryRoute::Location` (`crates/gateway-s3/src/routing.rs:242`) only when every key is one it
  takes (`location`, `x-id`); the denylist still runs first. `QueryTarget::Service` (`:145`) is
  the path `/`. Bulk delete still refuses `location` by name (`foreign_subresource_on_delete`,
  `:345`). Dispatch: `GET /` → `list_buckets` (`crates/gateway-s3/src/dispatch.rs:107`); the
  `Location` arm at `:462`; other targets refuse it at `:481`.
- **Validator migration** (as #1221 and `f69e011` did it): `ListBuckets` and
  `GetBucketLocation` → `Row::not_checked(…, 735, …)` in `crates/validate/src/matrix.rs`; the
  exact-row tests (`crates/validate/tests/capability_matrix.rs`) and the probe-answer table
  (`crates/validate/tests/s3_client_smoke_verbs.rs`) updated to the gateway's new answers.
- **Retired tests: none.** Re-pointed, not retired: `smoke_loopback.rs`'s cut-mid-body leg moved
  from GetBucketLocation (smoke no longer probes it) to CopyObject
  (`b_a_document_probe_200_cut_mid_body_is_still_unexpected_support`,
  `crates/validate/tests/smoke_loopback.rs:1989`), with the same assertion strength. No test was
  deleted or weakened.

## Prior art (T4, round 4 NEEDS-HUMAN)

The reviewer could not settle this because its target copy had only a synthetic base. This
worktree has the full history (1,298 commits) and the `getwyrd/wyrd` remote, so I checked:

- `git log --all -S` over `crates/` for `ListAllMyBucketsResult`, `list_buckets`,
  `LocationConstraint` and `list_containers`: the only hits are `a47826c` (#1042, the
  *validator's* client-side probes) and `263dbf0` (#1221, CreateBucket's request body).
  `list_containers` has no hit at all. No commit implements either verb on the gateway.
- `gh pr list -R getwyrd/wyrd --state all`, searching "ListBuckets", "GetBucketLocation" and
  "list buckets": #1149 (module split), #1042 and #1167 (validator), #593 (ADR-0046), #898,
  #612, and #1231 (#1221's open PR). None implements ListBuckets or GetBucketLocation.
- `gh pr list --state closed --search "bucket is:unmerged"`: no results, so there is no rejected
  attempt to learn from.
- `git ls-remote origin`: the only bucket branch is `enhancement/1221-s3-create-head-bucket`.
- Issues: #511 (the parent), #1221, #1222, #1224 are open; nothing closed as a duplicate.

So no merged, open or closed work implements these two verbs. That is evidence for the human,
not something a test can prove.

## Test

`crates/server/tests/s3_bucket_list_location.rs` (new; bundle copy `s3_bucket_list_location.rs`).
19 test functions (iteration 4 had 18; (G) is new). Everything runs through
`wyrd_server::cli::serve_s3` over a real `Gateway` on `RedbMetadataStore::in_memory`, as the brief
asks, with buckets made by #1221's CreateBucket over S3.

### Red/green through the project's verifier

`PDCA_BUNDLE=… PDCA_BRIEF_BASE=origin/pdca-integration/main-r3814915cfd73 ./engine/scripts/run-verify.sh`:

```
run-verify.sh: GREEN — cargo test -p wyrd-server --test s3_bucket_list_location (fix applied)
test result: ok. 19 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.22s
run-verify.sh: RED — cargo test -p wyrd-server --test s3_bucket_list_location (production reverted, test kept)
test result: FAILED. 1 passed; 18 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.11s
run-verify.sh: PASS — red without the fix, green with it (19 test(s) ran red).
```

("19 test(s) ran red" is the harness's wording for the suite size. The real split is 18 red and
1 guard, as below.)

### Red count vs guard count (on the base, fix reverted)

- **Red: 18 test functions, all by assertion, none by a build error.**
  - `GET /` answers `400 InvalidRequest`: `a_no_buckets_lists_empty`,
    `a_buckets_list_sorted_with_their_creation_dates`, `b_only_bucket_records_are_buckets`,
    `b_a_listing_the_store_cannot_finish_is_an_internal_error`,
    `b_a_record_unlike_its_key_is_an_internal_error`,
    `b_a_stored_name_no_page_can_carry_is_an_internal_error`,
    `c_paging_parameters_are_never_silently_ignored`,
    `c_a_token_alone_gets_a_page_of_ten_thousand`,
    `c_the_service_path_refuses_what_it_does_not_take`.
  - The SDK gets that same `400` and its `expect` fails: `a_a_real_sdk_reads_the_listing_page_by_page`,
    `b_a_stored_name_xml_can_carry_reads_back_as_stored`,
    `c_a_page_no_token_can_resume_after_is_refused`.
  - `?location` answers `501`: `d_location_in_us_east_1_is_empty`,
    `d_location_names_the_configured_region`, `d_a_real_sdk_reads_the_location`,
    `d_a_location_the_store_cannot_read_is_an_internal_error`.
  - `f_location_never_outranks_another_selector`: **7 of 22 rows red** — the seven rows that want
    `400 InvalidArgument` (`location` beside `uploads` or `list-type`, in plain and encoded
    spellings). The base answers each `501`, because the denylist caught `location` first.
  - `g_an_unauthenticated_read_is_refused_before_any_bucket_read`: red **only at its signed
    control** (`(G) signed GET /` gets `400 InvalidRequest` on the base). Its refusal rows are
    guards, below.
- **Guards (green on the base by design):**
  - `e_other_subresources_stay_refused` (whole function): `?acl`, `?policy`, `?versioning` →
    `501`.
  - (F): **15 of 22 rows**, now observed green on the base because the loop runs every row: the
    four denylist rows, the eight "key no list names" rows (`abac`, `session`,
    `metadataConfiguration`, `x-id` plus `abac`, `a%01b`), and `PUT`/`DELETE /aaa?location`,
    `GET /aaa/k?location`, `POST /aaa?delete&location`.
  - (G): **all 24 refusal rows** (4 requests × 6 forgeries) pass on the base, count unchanged
    included. The base already authenticated first.

### Mutants for this round's changes

I broke each change by hand, ran the test with `timeout 900 cargo test -p … <filter>`, and restored
the file from a saved copy in `$PDCA_SCRATCH` (checked with `cmp`):

| Mutant | Where | Result |
|---|---|---|
| **M12**: serve ListBuckets before the signature check | `dispatch.rs:54` (inserted above `sigv4::verify`) | (G) red: `left: (200, None) right: (403, Some("AccessDenied"))` |
| **M13**: still `403`, but call `list_containers()` before the signature check | same place | (G) red: `(G) Unsigned GET /?: a bucket record was read before the signature was checked`, `left: 2 right: 1` |
| **M14**: still `403`, but `head_container` the bucket before the signature check on `?location` | same place | (G) red: `(G) Unsigned GET /aaa?location: a bucket record was read before the signature was checked` |
| **M15**: `parse_max_buckets` drops the lower bound (`*n <= MAX_BUCKETS_LIMIT`) | `bucket.rs:466` | `max_buckets_is_strict` red: `left: Some(0) right: None` |

M13 and M14 matter most: they show the count check catches a pre-auth read even when the status
is right, which is the part of the finding a status check alone would miss.

Mutants M1–M11 from iterations 2–4 cover code I did not change this round.

## Self-refutation (forced)

- **(a) Genuine red? Yes.** `run-verify.sh` reverted every production change and kept the test:
  18 of 19 functions failed by assertion; the only pass is (E), the designed guard. (G) is a
  guard on its refusal rows by nature (the base already authenticated first), so I proved it
  binds with M12–M14 instead: each turns it red with everything else in place.
- **(b) Production path? Yes.** Requests go over TCP to `serve_s3`, then the `S3Gateway` router,
  the real `sigv4::verify`, `dispatch`, `list_buckets` / `get_bucket_location`, and the real
  `Gateway` over redb. The forged requests are refused by the production verifier, not by
  anything in the test. The counter sits in the store wrapper below the real `Gateway`, so it
  sees the gateway's real reads.
- **(c) Fixture includes the fault? Yes.** The fault in (G) is an unauthenticated request
  reaching bucket data. The fixture has a real bucket (`aaa`, made by CreateBucket) for the
  requests to leak, sends each forgery for each read, and the signed control proves the counter
  sees reads when they happen.

## Commit-readiness and the whole gate

- `cargo fmt --all -- --check`: clean.
- `cargo clippy -p wyrd-gateway-s3 -p wyrd-server --all-targets -- -D warnings`: clean.
- `git diff --check`: clean.
- `typos` on the three files whose prose changed: clean.
- gateway-s3 `bucket::` unit tests: 11 passed.
- Whole gate, `PDCA_WORKTREE=… ./engine/xtask.sh ci`: **`xtask ci: all checks passed`**, exit 0.
  Every step ran, none skipped (prose, gitlink/unsafe/blackbox guards, fmt, clippy, build,
  workspace tests, machete, fetch, deny, conformance, statics, deploy-guard, DST). Workspace
  tests: 3,211 passed, 0 failed, summed over every `test result` line (round 4 had 3,210; the
  extra one is (G)).
- After that run started I changed only two comments (the reflow of the `list_buckets` doc
  comment at `bucket.rs:601-603` and one comment line in (G)). On the final text I reran
  `cargo fmt --check`, `typos`, clippy on both crates, and `run-verify.sh` on the final
  `patch.diff`: same result as above, 19 green, 18 red plus 1 guard.

## Things I ruled out

- **Testing auth only at the status code.** A pre-auth read that still ends in `403` would pass
  that (M13 and M14 show it). The security finding asked for "no container lookup/scan before
  authentication succeeds", so the store counter is needed.
- **A counting wrapper around the `Gateway` instead of the store.** `serve_s3` takes the concrete
  `Gateway`, so a wrapper there would need a second gateway type. The store wrapper already
  exists in this test (`Shared`), and adding a counter is 15 lines.
- **Splitting (F) into one test per row** to make each row's base result visible. That is 22
  functions for one rule. Collecting the wrong rows in one loop gives the same evidence in about
  20 changed lines.
- **Refusing unpaged ListBuckets above 10,000 buckets, as S3 does.** That is the deferred
  `[human]` scope item, not a defect, so I only corrected the wording that claimed S3 parity.

Earlier rounds' ruled-out designs (bounded exact cursors, refusing every listing with an
over-long name, URL-safe tokens, a `location` shortcut ahead of `classify_query`) still hold;
see `iteration-v4/build-notes.md`.

## Open notes for the human

- **Deferred `[human]` items, left as they were** (`deferred-findings.json`):
  - the unpaginated page size (a request with neither `max-buckets` nor a token is answered
    whole, up to `SCAN_CAP`; S3 caps that at 10,000). The wording now says so plainly;
  - the earlier C4-ci timeout (iterations 2–4 each completed a full `cargo xtask ci` green);
  - the two plan-review items, which the brief's revision already answers.
- **Follow-up issue to consider: ListObjectsV2 has the same unbounded token, on the base.**
  `encode_continuation_token` (`crates/gateway-s3/src/listing.rs:377-380`) encodes the whole last
  key. A key past about 49,000 bytes (writable only outside S3) ending a truncated page would give
  a token too long to send back. Outside this brief.
- **Over-long bucket names are an operator concern.** A paginator over a store holding a bucket
  name over 1,024 bytes gets `500` on the page that would end at it; unpaged requests still list
  it. Such a name can only come from the container seam, a restore, or a hand edit.
- **`OWNER_ID` is the literal `"wyrd"`.** A 64-hex canonical id, if wanted, belongs with #513.
- **Stale `gw!` cites (on the base, not touched).** `crates/validate/src/matrix.rs` cites
  `crates/gateway-s3/src/lib.rs:1797-1826`, but `lib.rs` has 585 lines on the base.
