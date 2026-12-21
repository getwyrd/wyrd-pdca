## Summary

**User impact:** you can create a bucket, but you cannot list your buckets or
ask which region one is in. `aws s3 ls` and `aws s3api list-buckets` fail, and
client libraries that look up a bucket's region before using it fail too.

This PR adds both operations: ListBuckets and GetBucketLocation.

It builds on CreateBucket and HeadBucket (#1221, open as #1231), so #1231 needs
to merge first.

## What to look at

Against a running gateway that has this change:

```
aws s3api create-bucket --bucket demo
aws s3 ls
aws s3api get-bucket-location --bucket demo
```

Behaviour worth a decision or a second look:

- A list request with no paging parameters returns every bucket in one answer.
  AWS S3 stops at 10,000 per answer. A follow-up should match that.
- The owner shown in the listing is a fixed value, `wyrd`.
- Filtering by name prefix or by region is refused, not silently ignored.
- A stored bucket name that cannot be sent back as a page marker (over 1,024
  bytes) makes the page that would end on it fail with an error. Such a name
  cannot be created through S3.
- A location request that also asks for something else is refused.

## Root cause

The gateway had no handler for the service path `/`, so it failed the object
path check with `400 InvalidRequest`. `location` was on the list of
unsupported query keys, so it answered `501 NotImplemented`.

## Fix

- The container interface gets `list_containers`. The server implements it as
  one bounded scan of the bucket records, sorted by name. The scan returns the
  complete set or an error, and a record that does not match its key is an
  error.
- `GET /` renders the listing, with `max-buckets` (1 to 10,000) and
  `continuation-token` paging. A token sent alone gets a page of 10,000. An
  empty name, or one XML cannot carry, gives `500` instead of a broken
  document.
- `location` moves from the unsupported list into the shared query classifier.
  Other unsupported keys are still checked first, and it is served only when no
  other key but `x-id` is present.
- The validator's two rows become "supported, not checked (#735)", with its
  tests updated to match. One cut-off-response test moves from
  GetBucketLocation to CopyObject, because the validator no longer probes the
  former. Its assertion is unchanged.
- The architecture docs describe both operations.

## Verification

Line numbers are on this branch.

- **Claim:** `GET /` lists exactly the bucket records, sorted, with creation
  dates.
  **Checked:** `crates/server/src/lib.rs:868` (scan, decode, sort) and
  `crates/gateway-s3/src/bucket.rs:613` (response).
  **Test:** `crates/server/tests/s3_bucket_list_location.rs:828-1006`.
- **Claim:** paging parameters are never silently ignored, and a truncated page
  can be resumed or the request fails.
  **Checked:** `crates/gateway-s3/src/bucket.rs:463-551` (limit, token, page
  and name checks).
  **Test:** `s3_bucket_list_location.rs:1060-1288`.
- **Claim:** location returns the configured region, `404` for a missing
  bucket, and `500` when the store cannot read.
  **Checked:** `crates/gateway-s3/src/bucket.rs:708`.
  **Test:** `s3_bucket_list_location.rs:1353-1412`.
- **Claim:** `location` never overrides another selector.
  **Checked:** `crates/gateway-s3/src/routing.rs:229-250`.
  **Test:** `s3_bucket_list_location.rs:1433-1451`.
- **Claim:** unsigned or badly signed requests are refused before any bucket
  record is read.
  **Checked:** `crates/gateway-s3/src/dispatch.rs:54` (signature check) comes
  before both routes (`:106-107`, `:462`).
  **Test:** `s3_bucket_list_location.rs:1568`.

The new test file has 19 tests, all passing with the change. With the
production code reverted, 18 fail on assertions. The other one checks that
other unsupported keys stay refused, which was already true. The full
`cargo xtask ci` run passed.

Fixes #1222
