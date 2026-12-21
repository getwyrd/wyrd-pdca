## Summary
**User impact:** you cannot create a bucket over S3, or ask whether one exists. `aws s3 mb` fails, and because no bucket can be made, listing a bucket and uploading large files in parts cannot work on a live deployment either.

This PR adds CreateBucket and HeadBucket. Deleting and listing buckets are not part of it (#1224, #1222), and neither is checking that a bucket exists on object requests (#1223).

Reported in [#1221](https://github.com/getwyrd/wyrd/issues/1221).

## What to look at
- `crates/gateway-s3/src/bucket.rs` (new): which requests are accepted and what each refusal answers.
- `create_container` in `crates/server/src/lib.rs`: the single write that makes sure a bucket is created once.
- To try it, run `aws s3 mb s3://photos` against the gateway, then `aws s3api head-bucket --bucket photos` and `aws s3 ls s3://photos`. The automated tests use signed raw HTTP requests, not the AWS CLI.

Behaviour that may surprise an S3 user:
- Creating a bucket you already own answers `409 BucketAlreadyOwnedByYou` in every region. AWS answers `200` in `us-east-1`.
- On a `us-east-1` gateway, an explicit `us-east-1` location constraint is accepted. AWS refuses it.
- A gateway in any other region refuses a create that names no region, because S3 reads that as `us-east-1`.
- ACL, grant and object-ownership headers are ignored, as other requests here ignore them (#513). Object Lock and the account-regional namespace are refused.

## Root cause
The bucket route served `GET` and bulk delete, so `PUT` and `HEAD` on a bucket fell through to `400 InvalidRequest`. Listing and multipart Create already required the `bucket:{name}` record, but no production code wrote it.

## Fix
- Adds `BucketRecord` (name and creation time) and two methods on `ContainerGateway`, with defaults that refuse create and report no bucket.
- CreateBucket commits the record under `require_absent`. A commit whose outcome is unknown answers `500`, never `200` or `409`.
- Naming rules, the location constraint, unsupported options and query keys, and a body that did not arrive whole and as signed are all checked before the write. The body is capped at 4,096 bytes.
- The multipart body reader is now shared with CreateBucket and returns the decoded bytes.
- The validator's two rows move to `supported, not checked (#735)`. Tests that expected the old refusal are updated. Two smoke tests that depended on sending the CreateBucket probe are removed.
- Updates architecture sections 5 and 6.

## Verification
- **Claim:** create and head are routed. **Checked:** `crates/gateway-s3/src/dispatch.rs:158-170`.
- **Claim:** concurrent creates of one name admit exactly one. **Checked:** `crates/server/src/lib.rs:825-846`. **Test:** `crates/server/tests/s3_bucket_create_head.rs:851` holds both commits until both requests have seen no record. Removing `require_absent` makes both answer `200` and the test fail.
- **Claim:** an unsettled commit or failed read is never reported as success or conflict. **Test:** same file, `:901`.
- **Claim:** refused requests write no record. **Checked:** `crates/gateway-s3/src/bucket.rs:264-371`. **Test:** same file, `:968` (names), `:1013-1159` (region and body), `:1318` (damaged, mis-signed or oversized body), `:1370` (unsupported options).
- **Claim:** head and listing read the record that create writes. **Test:** same file, `:1454` and `:1484`.
- **Before and after:** the 14 tests in `s3_bucket_create_head.rs` all fail without the production change and pass with it. `cargo xtask ci` passes.
- **Not covered:**
  - No test checks the `Location` header on a successful create, or the two trait defaults.
  - The concurrent-create race has no seeded simulation test yet (#1226).
  - Reading the request body has no deadline (#1191).
  - The smoke tool's listing check after a refused CreateBucket probe can no longer run under the shipped profile.

Fixes #1221
