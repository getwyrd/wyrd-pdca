# Adversarial review — #1222 ListBuckets and GetBucketLocation (iteration 4)

Bottom line: I tried to refute the fix and could not. I re-ran the red→green myself, read every routing path that `location` can reach, ran three mutations, and sent edge-case requests through `serve_s3`. One finding needs a human decision: unpaged listings above 10,000 buckets. One doc phrase is loose. Nothing here blocks.

## The evidence

- **Red→green reproduced independently.** I ran this on a scratch copy of `$PDCA_TARGET` with a fresh build dir. With the fix, `cargo test -p wyrd-server --test s3_bucket_list_location` gives 18/18. With the six production files put back to the base and the test kept, 17 tests fail on assertions. The answers in those failures come from the real gateway: `GET /` gives `400 InvalidRequest`, `?location` gives `501`, and `location&uploads` gives `501` where the test wants `400`. Only the (E) guard `e_other_subresources_stay_refused` passes on the base. So the test runs the production path through `serve_s3`, not a copy of it. The gate's summary "18 test(s) ran red" (`check-gates.json`, C4-verify `path_line`) is a miscount: the real split is 17 red and 1 guard, as the brief wants recorded. The cause is the harness wording, not the patch.
- **Evidence gap, not a fix defect.** (F) puts red rows and guard rows in one function, `crates/server/tests/s3_bucket_list_location.rs:1317`. On the base it panics at row 5 (`location&uploads`, `:1328`). So the guard rows after it never ran on the base: `location&abac`, `PUT`/`DELETE /aaa?location`, `GET /aaa/k?location` and `POST ?delete&location`. Their "green on the base" status is inferred from the old denylist, not observed. They do run and pass after the fix, which is what a regression guard is for.
- **Mutations are caught.** I made three changes and each one failed the new test:
  - `<=` changed to `<` in `bucket_page`'s `partition_point` (`crates/gateway-s3/src/bucket.rs:532`): 4 tests fail.
  - The default page of 10,000 for a request carrying only a token removed (`bucket.rs:665`): 1 test fails.
  - The sort removed from `list_containers` (`crates/server/src/lib.rs:889`): 8 tests fail.

  No test passes by accident. The test store returns scans in reverse order, so the sort is really what gets tested.

## The fix

- NEEDS-HUMAN [human] — **ListBuckets with no paging parameters returns every bucket in one response, up to `SCAN_CAP` (1,048,576, `crates/traits/src/lib.rs:286`).** When neither `max-buckets` nor `continuation-token` is sent, `crates/gateway-s3/src/bucket.rs:665` leaves `max` as `None`, so `bucket_page` (`:526`) returns the whole set. I probed this through `serve_s3` with 100,000 bucket records. A bare `GET /` gave one `200` of 14.1 MB with 100,000 `<Bucket>` entries and no token, in 0.44 s, and the AWS SDK's unpaged `list_buckets()` read all 100,000. At `SCAN_CAP` that is roughly 150 MB in one response. CreateBucket here has no bucket quota, so any signed caller can push the count that high. The comment at `bucket.rs:605-606` says this is "as S3 answers an unpaginated ListBuckets". That holds only up to 10,000: S3 never returns more than 10,000 buckets in one response, and it refuses unpaginated ListBuckets for accounts allowed more than 10,000 buckets. This doesn't break the brief's invariant, since a whole answer is complete and needs no token, and `docs/design/architecture/06-runtime-view.md:102` documents it ("one with neither gets the whole list"). So it is a scope decision: keep it, refuse unpaged requests above 10,000 as S3 does, or track it as follow-up. If you keep it, correct the S3-parity claim in the comment.
- **Doc wording, optional.** `docs/design/architecture/06-runtime-view.md:102` says paging "loses and repeats nothing, even across a create or a delete between pages". My probe: create `bbb` and `ccc`, read page 1 with `max-buckets=1` (gives `bbb` plus a token), create `aaa`, then resume. The paged result is `[bbb, ccc]` while the store holds `[aaa, bbb, ccc]`. S3 behaves the same way, and the code comment at `crates/gateway-s3/src/bucket.rs:518-520` states it correctly ("none that existed throughout is skipped"). Only the architecture doc overstates it. I don't think this is worth a rebuild round on its own.

## Attempted, could not refute

- **`location` jumping the classifier** (`crates/gateway-s3/src/routing.rs:214-253`). The denylist still runs first. A multipart key or `list-type` beside `location` gives `400`. Any key outside `location`/`x-id` gives `501` naming that key, and a key that isn't printable ASCII is refused without being echoed. Every other method, the object path and the service path give `501`. All of this works in decoded spellings too. The only route that skips `classify_query` is bulk delete, and the patch adds `location` to its refusal list (`routing.rs:348`). Nothing else reads `UNSUPPORTED_SUBRESOURCES`, so dropping `location` from the denylist opens no other path.
- **Odd requests I probed end to end:**
  - `GET /aaa?location&x-id=ListObjectsV2` → `200` location document. `x-id` is treated as selecting nothing, as #1221's CreateBucket allowlist treats it, and S3 does not route on `x-id`. It is read-only either way, so I didn't raise it.
  - `GET /aaa?location=acl` → `200`. The value is ignored, as S3 ignores it.
  - `GET /?list-type=2` and `GET /?max-keys=1` → plain ListBuckets. Those are ListObjects parameters, which ListBuckets does not take.
  - `HEAD /` and `PUT /` → `400`, unchanged.
- **Only buckets.** The `bucket:` scan prefix is shared by no other key family (`crates/core/src/metadata.rs:56-120`). A record whose key disagrees with its name, or that doesn't decode, fails the listing with `500` instead of being skipped (`crates/server/src/lib.rs:868-890`).
- **Can't-carry names and tokens.** An empty name, a name XML 1.0 can't carry, and a page ending on a name over 1,024 bytes each give a `500`, never a `200` that is malformed or can't be resumed. A token-only request is capped at 10,000. A forged or over-long token gives `400`. All of these are exercised end to end by the new test.
- **`GET /` taking over something else.** No deploy manifest or validator path uses `GET /` as a health or reachability probe, so routing it to ListBuckets breaks no probe (rubric: probes and readiness).
- **Trait default.** `list_containers` answers empty by default (`crates/gateway-core/src/lib.rs:516`). That matches the existing `head_container` and `list_container` defaults, and the only production impl overrides it. The test double `StoredMetaGateway` would list no buckets despite having one, but it is not production. Not raised.
- **Pre-existing, not filed against this diff.**
  - The new `head_container` and `list_containers` awaits have no deadline. Neither do the existing `head_bucket` and `list_objects` awaits; `gateway-s3` has no request deadline anywhere.
  - The matrix `gw!` citations point at `crates/gateway-s3/src/lib.rs:1797-1826`, but that file has 585 lines. Every row's citation is stale, not just the two this patch relabels.

<!-- pdca:leaf-complete -->
