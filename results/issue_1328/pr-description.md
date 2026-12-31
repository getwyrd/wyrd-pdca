## Summary
**User impact:** Listing a bucket gets slower as the bucket grows, even when you ask for only a few keys, and listing a whole bucket page by page costs far more than it should. A very large bucket (over about a million keys) cannot be listed at all.

This PR makes each ListObjects (v1 and v2) request read only what its own page needs. Reported in [#1328](https://github.com/getwyrd/wyrd/issues/1328).

## What to look at
The main new piece is the walk that builds one page, in `crates/server/src/container_listing.rs`. The internal listing interface now takes the page being asked for, and the S3 layer only translates parameters and renders the answer.

To see the old behaviour: put 3,000 keys in a bucket and request `GET /bkt?list-type=2&max-keys=10`. Before this change the metadata store returns all 3,000 entries and is asked for all 3,000 records.

**Behaviour changes to weigh before merging:**

- **Some delimiter listings can now time out.** A page has 60 seconds to be built. Each group of 32 or more keys costs two store calls, one after the other, so 1,000 such groups take about 2,000 calls. In a measurement with a simulated 30 ms per call, `delimiter=/` over 1,000 groups of 32 keys took about 1 s before and returned `500` after 60 s with this change. A smaller `max-keys` gets through.
- **Long runs of unlistable names.** Names with no published object are read and skipped. A run too long to cross in 60 s cannot be crossed by asking for fewer keys; only a `prefix` or `start-after` beyond it gets past.
- **Damaged metadata is seen by fewer requests.** A damaged entry or record now fails only the requests that need it, so a successful listing no longer shows that the rest of the bucket is sound.
- **Names that are not UTF-8.** A published object with such a name now fails the page that would list it, where it used to appear under a made-up name. S3 requests cannot write such a name.
- **Mixed gateway versions.** The v2 token issued after a common prefix has a new form. A gateway without this change answers it with `400`, which matters during a rolling upgrade or after a rollback. Tokens issued before the change still work.
- **Pages are no longer one snapshot.** An object present and unchanged throughout a paged walk is listed exactly once; one written or removed meanwhile may or may not be.

## Root cause
`Gateway::list_container` scanned every directory entry under the bucket in one `scan` and read every object record. The S3 layer applied `prefix`, `delimiter`, the resume point and `max-keys` only afterwards, so none of them limited what was read.

## Fix
- `list_container` now takes a `ListingRequest` (prefix, separator, resume point, limit) and returns one `ListingPage` with an exact `more` flag. This changes the seam of ADR-0046 decision 6; it still uses no S3 vocabulary.
- The gateway reads entries with `scan_page` and their records with `get_many`, a window of at most 1,000 at a time, and stops at the first name that settles the page. It skips the rest of a group once the group is listed.
- `compute_page` is removed from the S3 layer.
- `read_inodes` now returns a result for each id, so a record beyond the end of the page cannot fail it. A store refusal that names keys that were not asked for is still returned as an error.
- The seam's doc comment and architecture docs 05, 06 and 14 are updated.

## Verification
Line numbers are those of this change applied to `main`.

- **Claim:** a page reads its own keys and a small fixed number of others, at any position and bucket size; entries outside `prefix` are not read; groups are not read through.
  **Checked:** `crates/server/src/container_listing.rs:101` (the walk and its window sizes).
  **Test:** `crates/server/tests/listing_page_reads_are_bounded.rs:505`, `:565`, `:598`.
- **Claim:** a bucket larger than the store's scan cap lists completely, each key once and in order.
  **Test:** same file, `:768`.
- **Claim:** unlistable names count for nothing towards `max-keys`, `IsTruncated` or common prefixes.
  **Test:** same file, `:793`, `:829`.
- **Claim:** damage fails only a request that needs the damaged item.
  **Test:** same file, `:865`, `:926`, `:984`.
- **Claim:** listings otherwise answer as they did, apart from the changes listed above.
  **Test:** same file, `:1162` compares answers with a model of the old whole-bucket rule. `crates/server/tests/s3_list_objects.rs` passes unchanged.
- **Claim:** the time limit covers the whole page, including a last read that finishes late.
  **Checked:** `crates/server/src/container_listing.rs:75`.
  **Test:** same test file, `:1028`, `:1077`.
- **Claim:** paged listings stay correct while writers run.
  **Test:** `crates/dst/tests/listing.rs` now walks in pages under seeded concurrency.
- **Red to green:** 17 of the 20 new HTTP tests fail without the fix and all 20 pass with it. The other three guard behaviour that was already right. `cargo xtask ci` passes.
- **Not covered:** no run against a live TiKV or FoundationDB cluster; the `host-tikv` builds pass clippy only.

Fixes #1328
