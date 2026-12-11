## Summary
**User impact:** A client can start and cancel a multipart upload, but it
cannot ask which uploads are in progress. `GET /bucket?uploads` fails with
`501 NotImplemented`, so tools that look for leftover uploads to clean up
(or that resume an interrupted transfer) get an error instead of a list.

This PR makes that request work: it lists the bucket's in-progress uploads,
page by page, with the usual S3 parameters.

This fix has no tracker link here; it was filed as #1193.

## What to look at
Start a gateway with `WYRD_S3_MULTIPART_REAPER_DEPLOYED=true`, create a few
uploads, then `GET /bucket?uploads` (try `max-uploads=1`, `prefix=`, and
`key-marker` / `upload-id-marker` from the previous page). With the variable
unset the request answers `503`, as Create and Abort already do.

The new tests are in `crates/server/tests/s3_multipart_uploads_listing.rs`
and run a real gateway over HTTP. The paging and XML code is in the new
`crates/gateway-s3/src/multipart_listing.rs`; the read of the stored
sessions is `list_uploads` in `crates/server/src/multipart.rs`.

Choices a reviewer may want to weigh:
- An upload on the bucket's empty key, or one stamped by a non-wall clock,
  fails that bucket's listing with `500` until an operator aborts it. The
  error text names the upload and the abort command.
- Uploads on one key are listed by upload id, not start time as AWS does.
  This is documented in `docs/design/architecture/06-runtime-view.md`.
- `<Initiated>` is shown as stored, with no cap at the server's clock.

## Root cause
The listing arm of the multipart front door was classified but never
served: it sat in the unserved branch of `served` and the composition-root
body was a placeholder that answered "not implemented".

## Fix
- `crates/gateway-s3/src/multipart.rs`: ListMultipartUploads moves into
  `Served`, so it passes the same reaper gate as Create and Abort. Its
  parameters are read first, so `delimiter` is `501` and a bad `max-uploads`
  is `400` on any deployment.
- `crates/gateway-s3/src/multipart_listing.rs` (new): strict parameter
  reading (a parameter sent twice is `400`), one sorted view paged the way
  ListObjects pages (`prefix` filters before the page is cut, `IsTruncated`
  says whether an entry remains), and the `ListMultipartUploadsResult` XML.
  Keys XML cannot carry are percent-encoded under `encoding-type=url` and
  otherwise refused `400`, never sent with a key or marker missing.
- `crates/server/src/multipart.rs`: `list_uploads` checks the bucket marker
  (absent bucket gives `NoSuchBucket`), scans the session records, keeps
  those of the named bucket that core's table lists (`Open`, `Completing`),
  and sorts them by key then upload id. A record that does not decode is an
  error, never skipped.
- `crates/server/src/lib.rs`: the placeholder body calls `list_uploads`.
- Capability matrix row, doc paragraph and the existing routing, seam,
  smoke and gate tests are updated for the new answer.

## Verification
- **Claim:** only `Open` and `Completing` sessions of the named bucket are
  listed; an aborted upload drops out; a second bucket's uploads never
  appear.
  **Checked:** `crates/server/src/multipart.rs` `list_uploads` (bucket
  filter on the record's parent and `<bucket>/` name, then core's
  `list_uploads_answer`).
  **Test:** `the_listing_shows_open_and_completing_sessions_of_its_bucket_only`
  in `crates/server/tests/s3_multipart_uploads_listing.rs`.
- **Claim:** pages resume without loss or repetition, including a
  `key-marker` alone and a `prefix` that filters before paging.
  **Checked:** `multipart_listing.rs` `page` and `UploadsQuery::wants`.
  **Test:** `the_listing_is_paged_and_resumes_without_loss`,
  `a_prefix_selects_before_the_page_is_cut`, plus unit tests in
  `multipart_listing.rs`.
- **Claim:** keys XML cannot carry are percent-encoded or refused, never
  dropped from a truncated page.
  **Test:** `a_key_xml_cannot_carry_is_listed_only_percent_encoded`.
- **Claim:** `delimiter` is `501`, an absent bucket is `404 NoSuchBucket`,
  and the verb answers `503` unless the reaper is declared.
  **Test:** `a_delimiter_and_an_absent_bucket_are_refused`,
  `the_listing_serves_only_once_the_reaper_is_declared`, and the migrated
  rows in `s3_multipart_routing.rs`, `multipart_gateway_seam.rs`,
  `s3_multipart_durability_gate.rs` and `gateway-s3/src/tests/routing.rs`.
- **Claim:** an upload on the empty key cannot make a client page forever.
  **Checked:** `crates/server/src/multipart.rs` guard in `list_uploads`
  (`empty_key`).
  **Test:** `an_upload_on_the_empty_key_fails_the_listing_and_never_repeats_a_page`.
- **Claim:** unreadable records and foreign-clock uploads fail the listing
  rather than being skipped or shown with an invented date.
  **Test:** `a_session_record_the_listing_cannot_read_fails_it`,
  `an_upload_stamped_by_another_clock_is_never_listed_with_a_made_up_time`,
  `an_upload_stamped_ahead_of_the_clock_shows_its_stored_time_in_every_listing`.
- **Regression:** the new test file fails before the change (11 of 11 fail
  by assertion, the base answering `501`) and passes after (11 of 11). The
  full `cargo xtask ci` gate passes on the final tree.

This change builds on the open Create/Abort PR (#1187) and needs it merged
first.

Fixes #1193
