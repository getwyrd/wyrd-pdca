# Build notes — #1222 ListBuckets and GetBucketLocation (511.2), iteration 4

## Base

- Base commit: `43cf445` (`pdca-integration/main-r3814915cfd73`, "pdca-integrate: issue_1221").
  It carries #1221's commit `263dbf0` ("Add S3 CreateBucket and HeadBucket") on top of
  `origin/main` `6a34d54`. Every `path:line` below is on the patched tree over that base.
- Planning artifact: ADR-0046 decision 4 (`docs/design/adr/0046-bucket-model-real-namespace.md:88-103`:
  one `scan("bucket:")` plus a deterministic sort, bounded by `SCAN_CAP`) and decision 6
  (`:120-126`: container vocabulary on the seam, the S3 projection in the S3 crate only).

## What this iteration changed, and why

I started from the iteration-3 patch (`iteration-v3/patch.diff`), which applied cleanly to the
base. Its design was not rejected, so I kept all of it. The round-3 carry-forward named one
defect, reported twice:

> A successful page can issue an unusable continuation token. The token encodes the entire
> stored name … A 50,000-byte XML-safe name produces a 66,668-byte token … If that name ends a
> truncated page, the client cannot follow its token to the remaining buckets. Use a bounded
> cursor or explicitly fail the page before returning `200` when its continuation cannot fit;
> account for percent-encoding and cover the stored-name boundary.

The reviewer's probe confirmed it end to end: the real AWS SDK panicked with
`InvalidUri(TooLong)` when it tried to send the next page's request.

### The fix: a bounded token, and a refused page when the token cannot be issued

All in `crates/gateway-s3/src/bucket.rs`:

- **The bound.** `MAX_BUCKET_TOKEN_NAME_BYTES = 1024` (`:483`) is the longest bucket name a
  continuation token carries. `MAX_BUCKET_TOKEN_CHARS` (`:487`) is the longest token that
  follows from it: 1,368 base64 characters.
  - Why 1,024: it is the longest name S3 itself takes in a query string (an object key, as
    `start-after` or `marker`), and the repo already has that number as `MAX_KEY_BYTES`
    (`crates/gateway-s3/src/dispatch.rs:41`).
  - Percent-encoding is accounted for. Standard base64 uses `+`, `/` and `=`, which a client
    sends as three bytes each. So the worst case is 3 × 1,368 = 4,104 bytes on the wire. The
    whole replay request line (`GET /?continuation-token=…&max-buckets=10000&x-id=ListBuckets
    HTTP/1.1`) then stays under 8 KiB. 8 KiB is the default request-line limit of common HTTP
    front ends. The `http` crate's URI limit, which hyper and the AWS SDK use, is 65,534 bytes,
    and the reviewer's 66,668-byte token hit it.
  - The unit test `the_longest_token_fits_a_replay_request_line` (`:823`) checks that arithmetic
    with every token character encoded as `%2B`.
- **Issuing a token.** `encode_bucket_token` (`:494`) now returns `None` for a name no token can
  carry: the empty name (as before, via the page's name check) and a name over 1,024 bytes.
- **Refusing the page.** `bucket_page` (`:526`) returns `Err(last name)` when the page is
  truncated and no token can be issued for its last bucket. `list_buckets` answers that `500
  InternalError` (`:672`), the same answer as for a record that does not decode or a name XML
  cannot carry. The log line comes from `unresumable_page` (`:584`). It gives the name's byte
  length and only its first 64 characters (`LOGGED_NAME_CHARS`, `:577`), so a 50,000-byte name
  does not make a 50,000-byte log line.
- **Only the page that cannot be resumed is refused.** A page the long name does not end is
  served. So is a page that ends the listing (it needs no token), and so is a request that does
  not page at all (no `max-buckets`, no token). So the bucket is never hidden and never lost:
  the unpaged ListBuckets still lists it. This follows the repo's rule for over-long object
  keys, which stay readable and are only bounded by the limits that already apply
  (`crates/gateway-s3/src/dispatch.rs:28-40`).
- **Incoming tokens.** `decode_bucket_token` (`:505`) refuses a token longer than 1,368
  characters before decoding it (`:506`), and a token that decodes to a name over 1,024 bytes
  (`:512`). This gateway never issues either, so both are `400 InvalidArgument`, "a token this
  gateway cannot have issued", as before. 1,368 characters can decode to 1,024, 1,025 or 1,026
  bytes, so the length check on the decoded name is what refuses 1,025 and 1,026.

The brief's invariant: "every page a client receives either lets it resume without loss or
repetition or is refused". Before this fix, a `200` page could carry a token the client could
not send back. Now every `200` page with a token has one of at most 1,368 characters.

### Docs (rubric: docs currency)

`docs/design/architecture/06-runtime-view.md:102`: the ListBuckets paragraph now says a token
carries a name of at most 1,024 bytes, that a truncated page ending at a longer name is `500
InternalError`, that a page it does not end and an unpaged request still list it, and that a
token naming a name over 1,024 bytes is `400 InvalidArgument`.

## Test

`crates/server/tests/s3_bucket_list_location.rs` (new; bundle copy `s3_bucket_list_location.rs`).
It has 18 test functions, one more than iteration 3.

### The new test: `c_a_page_no_token_can_resume_after_is_refused` (`:1045`)

It runs through `serve_s3` over a real `Gateway` on redb, as the rest of the file does. The long
names are written straight into the store (`put_buckets`), as a restore or a hand edit would.
`zzz` is created with #1221's CreateBucket over S3.

1. **At the bound: the real SDK follows the token.** Store: a 1,024-byte name and `zzz`.
   - The stock `aws-sdk-s3` paginator with pages of one reads `[[1,024-byte name], ["zzz"]]`
     (`:1057`). That is the transport-level check the reviewer asked for: it follows the
     emitted token, where the reviewer's probe panicked.
   - The raw HTTP request does the same: `max-buckets=1`, then the token, percent-encoded,
     gives `zzz` and no further token.
2. **Past the bound: those pages are refused.** Store: 1,024-, 1,025- and 50,000-byte names,
   and `zzz`.
   - Four requests whose page would end at the 1,025-byte or the 50,000-byte name are each
     `500 InternalError`, with no listing document. Two start from the top (`max-buckets=2`,
     `max-buckets=3`, `:1094`), and two resume from the 1,024-byte name's token. The
     50,000-byte name is the reviewer's own case.
   - The SDK paginator with pages of one ends in that `InternalError`, never in a short list
     that looks complete (`:1111`).
   - Every page that does not end at a long name is served: `max-buckets=1` (with its token),
     `max-buckets=4` and the unpaged `GET /` all list every bucket. So does the SDK's unpaged
     ListBuckets.
   - A forged token (standard base64 of the 1,025-byte name, `:1136`) is `400
     InvalidArgument`.

It uses `wyrd_gateway_s3::checksum::base64_encode`, which is public on the base (ListObjectsV2
uses it), so the red leg still compiles.

### New and changed unit tests (`crates/gateway-s3/src/bucket.rs`)

- `a_page_ending_at_a_name_no_token_can_carry_is_refused` (`:787`): the 1,024-byte name gives
  a 1,368-character token that decodes back to it. A page ending at the 1,025-byte name is
  `Err`, from the top or resumed. A page it does not end, a whole page, and an unpaged request
  all serve it. A truncated page ending at the empty name is `Err` too.
- `the_longest_token_fits_a_replay_request_line` (`:823`): see above.
- `a_page_names_only_a_bucket_xml_can_carry_and_a_token_can_resume_after` (`:836`): now also
  round-trips a 1,024-byte multibyte name (`ü` × 512), and checks there is no token for the
  empty name or a 1,025-byte one.
- `a_token_this_gateway_cannot_have_issued_is_refused` (`:865`): names 1, 2 and 3 bytes past
  the bound give tokens of 1,368, 1,368 and 1,372 characters, and all three are refused. A
  1 MiB token is refused.
- `a_token_resumes_strictly_after_its_bucket`: only adapted to `bucket_page`'s new `Result`.

### Red/green through the project's verifier

`PDCA_BUNDLE=… PDCA_BRIEF_BASE=origin/pdca-integration/main-r3814915cfd73 ./engine/scripts/run-verify.sh`:

```
run-verify.sh: GREEN — cargo test -p wyrd-server --test s3_bucket_list_location (fix applied)
test result: ok. 18 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.19s
run-verify.sh: RED — cargo test -p wyrd-server --test s3_bucket_list_location (production reverted, test kept)
test result: FAILED. 1 passed; 17 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.12s
run-verify.sh: PASS — red without the fix, green with it (18 test(s) ran red).
```

### Red count vs guard count (on the base, fix reverted)

- **Red: 17 test functions.** All fail by assertion, none by a build error:
  - `GET /` answers `400 InvalidRequest`: `a_no_buckets_lists_empty`,
    `a_buckets_list_sorted_with_their_creation_dates`, `b_only_bucket_records_are_buckets`,
    `b_a_listing_the_store_cannot_finish_is_an_internal_error`,
    `b_a_record_unlike_its_key_is_an_internal_error`,
    `b_a_stored_name_no_page_can_carry_is_an_internal_error`,
    `c_paging_parameters_are_never_silently_ignored`,
    `c_a_token_alone_gets_a_page_of_ten_thousand`,
    `c_the_service_path_refuses_what_it_does_not_take`.
  - The SDK gets that same `400` as a service error, and the `expect` on the SDK call fails:
    `a_a_real_sdk_reads_the_listing_page_by_page`,
    `b_a_stored_name_xml_can_carry_reads_back_as_stored`, and the new
    `c_a_page_no_token_can_resume_after_is_refused` (base answer:
    `InvalidRequest … expected a bucket-scoped object path /{bucket}/{key}`, at `:1057`).
  - `?location` answers `501`: `d_location_in_us_east_1_is_empty`,
    `d_location_names_the_configured_region`, `d_a_real_sdk_reads_the_location`,
    `d_a_location_the_store_cannot_read_is_an_internal_error`.
  - `f_location_never_outranks_another_selector`: the base answers `?location&uploads` with
    `501 NotImplemented`; the test wants `400 InvalidArgument`.
- **Guards (green on the base by design): 1 test function plus cases inside (F).**
  - `e_other_subresources_stay_refused`: `?acl`, `?policy`, `?versioning`.
  - Inside `f_…`, the denylist cases before `uploads` pass on the base before the red case
    stops the function. The later `501` cases in (F) are green on the base too, but only
    reached after the fix. Iteration 3's mutant M7 showed they bind the allowlist.

### Mutants for this round's fix

I broke each part of the fix by hand in the worktree, ran the file, and restored `bucket.rs`
from a saved copy (checked with `cmp`):

| Mutant | Where | Result |
|---|---|---|
| **M10**: no name-length bound when issuing a token (`if last.is_empty()` only) | `bucket.rs:495` | `c_a_page_no_token_can_resume_after_is_refused` red: the page ending at the 1,025-byte name answered `200` with a 1,368-character token (`left: (200, None) right: (500, Some("InternalError"))`); 17 passed, 1 failed |
| **M11**: no name-length check when reading a token | `bucket.rs:512` | the same test red at the forged-token step: `left: (200, None) right: (400, Some("InvalidArgument"))`; 17 passed, 1 failed |

The check of the token's length before decoding (`:506`) has no observable mutant: without it,
the decoded-name check refuses the same tokens. It only saves decoding work for an oversized
token. The unit test still covers it (a 1 MiB token is refused).

Mutants M1–M9 from iterations 2 and 3 cover code I did not change this round.

## Self-refutation (forced)

- **(a) Genuine red? Yes.** `run-verify.sh` reverted every production change and kept the test:
  17 of 18 functions failed by assertion. The only one that passed is (E), the designed guard.
  This round's own fix was also checked on its own: M10 and M11 each turn the new test red with
  everything else in place. So the new test catches the iteration-3 defect itself, not only the
  base.
- **(b) Production path? Yes.** Requests go over TCP to `serve_s3`, then the `S3Gateway` router,
  SigV4, `dispatch`, `list_buckets` and `bucket_page`, then the real
  `Gateway::list_containers` over redb. The at-bound leg uses the stock `aws-sdk-s3` paginator,
  which is the client that failed in the reviewer's probe.
- **(c) Fixture includes the fault? Yes.** The store holds the 50,000-byte name from the
  reviewer's report and a 1,025-byte name just past the bound, written through the real redb
  store. The test requests exactly the pages that end at them, and a forged token naming one.

## Commit-readiness and the whole gate

- `cargo fmt --all -- --check`: clean.
- `cargo clippy -p wyrd-gateway-s3 -p wyrd-gateway-core -p wyrd-server -p wyrd-validate
  --all-targets -- -D warnings`: clean. It first flagged `&[longest.clone()]` in the new test
  (`clippy::cloned_ref_to_slice_refs`); that is now `std::slice::from_ref(&longest)`.
- `git diff --check`: clean.
- gateway-s3 `bucket::` unit tests: 11 passed.
- Whole gate, `PDCA_WORKTREE=… ./engine/xtask.sh ci`: **`xtask ci: all checks passed`**, exit 0.
  All 19 steps ran, none skipped:
  - prose: typos, docs lint, docs render
  - guards: gitlink, unsafe, blackbox
  - Rust: fmt, workspace clippy, build, workspace tests (3,210 passed, 0 failed, summed over
    every `test result` line; `s3_bucket_list_location` 18/18, and the new `bucket::` unit
    tests among them)
  - deps: machete, `cargo fetch --locked`, all three `cargo deny` runs
  - statics, deploy-guard, DST clippy and DST tests
- After that run I changed only wording: the 1,024 rationale in the runtime-view sentence and
  in the new test's doc comment, to match the code comment. I reran the three prose steps on
  the final text (typos clean, `lint_docs: OK`, `render_site: … link audit OK`), `cargo fmt
  --check`, and `run-verify.sh` on the final `patch.diff` (same result as above: 18 green, 17
  red plus 1 guard).

## Things I ruled out

- **A bounded cursor that is still exact.** No such cursor exists without server state. A token
  of at most K bytes can name only a fixed, finite number of positions. Stored names have no
  length limit, so there are more positions than tokens. Two concrete attempts:
  - *The shortest name that separates the last listed bucket from the next one* (the next
    name's first `i + 1` bytes, where `i` is the length of their common prefix). It is short in
    the usual case. But two 50,000-byte names that differ only in their last byte need a
    50,000-byte cursor, so it is not bounded. It would also skip a bucket created between the
    two names between pages.
  - *A name prefix plus a hash of the full name.* It works while the bucket still exists. If
    the bucket is deleted between pages, there is no way to place the cursor among other names
    with the same prefix, so the next page could lose or repeat buckets. That breaks the
    brief's invariant.
  - A server-side cursor table would be shared mutable state with its own expiry clock
    (rubric: ADR-0035 and the one-clock rule). That is far outside this slice.
- **Refusing every listing that contains an over-long name** (treating it like a name XML cannot
  carry). It is about the same amount of code, but it would remove the bucket's only S3 exit:
  the unpaged ListBuckets, which can carry it fine. The repo's rule for over-long object keys
  is the opposite (`dispatch.rs:28-40`: such an object "stays exactly as readable"). Refusing
  only the page that cannot be resumed is the smallest refusal that keeps the invariant.
- **Ending the page early so it does not end at the long name.** With `max-buckets=1` and the
  long name next, the only possible page is that one name, and it still needs a token. A page
  with more buckets than `max-buckets` would break S3's page limit.
- **URL-safe base64, so percent-encoding does not grow the token.** The bound would still be
  needed. The token would also differ from the ListObjectsV2 token alphabet in the same crate
  (`listing.rs:378`). The worst case with standard base64 already fits 8 KiB.
- **Bounding the token's encoded length instead of the name's length.** Then whether a name can
  end a page would depend on its bytes, not only on its length. That is harder to state and to
  document. A byte limit on the name is a rule an operator can check.

## Open notes for the human

- **Follow-up issue to consider: ListObjectsV2 has the same unbounded token, on the base.**
  `encode_continuation_token` (`crates/gateway-s3/src/listing.rs:377-380`) encodes the whole
  last key. A key over 1,024 bytes can only be written outside S3 (`MAX_KEY_BYTES` is enforced
  only on create). If one past about 49,000 bytes ends a truncated page, the page's token is
  too long for the `http` crate's URI limit, which is the same failure as this round's finding.
  It is outside this brief (object listing, not bucket listing), so I did not touch it.
- **Deferred `[human]` items, left as they were** (`deferred-findings.json`):
  - the unpaginated page size (a request with neither `max-buckets` nor a token is answered
    whole, up to `SCAN_CAP`);
  - the earlier C4-ci timeout (iterations 2 and 3 each completed a full `cargo xtask ci`
    green);
  - the two plan-review items, which the brief's revision already answers.
- **Over-long bucket names are an operator concern.** With this fix, an SDK paginator over a
  store holding a bucket name over 1,024 bytes gets `500` on the page that would end at it.
  `aws s3 ls` style unpaged requests still list it. Such a name can only come from the
  container seam, a restore, or a hand edit. A limit on the container seam itself would remove
  the case, but that belongs with the native API, not this S3 slice.
- **`OWNER_ID` is the literal `"wyrd"`** (as both `ID` and `DisplayName`). A 64-hex
  canonical-id shape, if wanted, belongs with #513 (ownership).
- **Stale `gw!` cites (on the base, not touched).** `crates/validate/src/matrix.rs` cites
  `crates/gateway-s3/src/lib.rs:1797-1826`, but `lib.rs` has 585 lines on the base. This patch
  only edits the row labels.
