# Adversarial review — #1222 (ListBuckets, GetBucketLocation)

**Evidence re-run.** In a scratch copy of `$PDCA_TARGET` I ran the new test with the fix: 17 of 17 pass. I then reverted the five production files to the base and kept the test: 16 fail by assertion, and 1 passes. The one that passes is `e_other_subresources_stay_refused`, the (E) regression guard, which the brief expects to be green on the base. So the red→green proof holds. The test runs the real production path: `serve_s3` over the real `Gateway` on redb. Its only wrapper (`Shared`) returns the `bucket:` scan in reverse order, which the trait allows, so the listing's own sort really is exercised.

## Findings

- NEEDS-HUMAN [impl] — `crates/gateway-s3/src/bucket.rs:509` (token built at `:477`, written into the page at `:639`): **the continuation token has no size limit, so a `200` page can carry a token that the next request cannot send.** I confirmed this end to end, and the result is worse than the open T4 gating finding says (`gate-logs/T4-batch-review.log:13`).
  - **Setup:** store a bucket record named `a` × 50,000 beside `aaa` and `zzz`, then page with `max-buckets=1`.
  - **Result:** page 2 is a `200` with a 66,668-byte token. Sending that token back gets `HTTP/1.1 414 URI Too Long` from hyper (the HTTP server library), which caps the request target at 65,534 bytes.
  - **The SDK crashes instead of erroring.** The stock `aws-sdk-s3` 1.163 paginator does not return an error. It **panics** inside the SDK (`aws-sdk-s3-1.163.0/src/operation/list_buckets.rs:306`, `valid request: http::Error(InvalidUri(TooLong))`), because the `http` crate has the same 65,534-byte cap.
  - **The size threshold is lower than the T4 finding's 50 KB.** The SDK percent-encodes `+` and `/` in the token, so a 24,601-byte name also panics the paginator. That name is `m` followed by 8,200 × U+EFFF, and is legal XML 1.0.
  - **Scope:** a plain `GET /` with no paging still lists all three buckets. Only paging breaks.
  - **Why the patch is answerable for this:** `bucket.rs:520-522` and `docs/design/architecture/06-runtime-view.md:102` both say the listing handles names that "a restore or a hand edit can leave". The brief's invariant (`brief.md:58-61`) says every page "either lets it resume … or is refused". This is also the rubric's *protocol input* class: size limits must allow for the worst-case **encoded** form.
  - **Fix:** if a truncated page's token, at its worst-case percent-encoded size (3 × its length), would exceed a fixed limit well under 65,534 bytes (say 8 KiB), refuse the page `500`. Name the bucket in the log, the way `unlistable_bucket` already does.
  - **Test to add:** a stored name of about 25 KB that ends a page. Assert `500`, and assert the SDK paginator ends in an `Err`, not a panic. Run the paginator in a spawned task so a panic shows up as a test failure, not an abort.
  - **The other option** is a recorded rejection, under the rubric's "do not iterate review rounds chasing silence". This is round 3, and only a restore or hand edit reaches the case. But the SDK panic makes that harder to justify, and the fix is a few lines.

- Gate wording only, not the patch: `gate-logs/C4-verify.log:167` says "17 test(s) ran red", but the RED run itself (`:164`) is 1 passed, 16 failed. The proof holds; only the gate's count is wrong.

## Tried to refute, could not

- **(F) selector order.** I sent these through `serve_s3`:
  - `GET /aaa?location=foo`, `?location&location` and `?location&x-id=a&x-id=b` all return GetBucketLocation, which is harmless.
  - `?location&versionId=1` and `?location&encoding-type=url` return `501` naming the other key.
  - `?Location` (capital L) is ListObjects, the same as on the base, so it is outside this diff.
  - `HEAD`, `PUT`, `POST` and `DELETE /` keep the base's `400`.
  - No location document is ever returned beside another selector.
- **Service path.** `GET /?list-type=2`, `?max-keys=1`, `?x-id=ListBuckets` and `?Location` all list buckets. S3 also ignores unknown keys, and (C) only covers the paging parameters, which are served correctly.
- **Scan prefix.** `bucket_key("")` is `bucket:` (`crates/core/src/metadata.rs:75-77`). ADR-0046's deletion fence key is `bucket-deleting:{name}`, which does not share that prefix, so #1224 will not leak extra records into the listing.
- **Trait default.** `list_containers` defaults to `Ok(vec![])` (`crates/gateway-core/src/lib.rs:516`). Only `wyrd-server`'s `Gateway` overrides `create_container`, so no gateway can create buckets and then list none.
- **Sort and resume.** Because the test store returns the scan reversed, `c_paging_parameters_are_never_silently_ignored` and `c_a_token_alone_gets_a_page_of_ten_thousand` would catch any of these: a dropped sort, `<` instead of `<=` in `partition_point` (`bucket.rs:503`), or a missing 10,000 default for a token-only request.
- **Unbounded await.** `list_containers().await` has no timeout, but no S3 handler bounds its store call (ListObjects and HeadBucket don't either). That is not new debt from this diff.

<!-- pdca:leaf-complete -->
