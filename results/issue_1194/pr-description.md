## Summary

**User impact:** an S3 client can start a multipart upload (sending a large file in pieces) and cancel it, but it cannot send any piece or see which pieces arrived. Both requests fail with "not implemented".

This PR serves those two requests, UploadPart and ListParts. A multipart upload still cannot be finished: CompleteMultipartUpload is separate work (#670).

## What to look at

**Before merging**

- This builds on #1187 (start and cancel an upload), #1195 (where a chunked body ends) and #1196 (list uploads). Those need to merge first.
- Do not mark this ready or merge it until #625 (the background cleanup of abandoned uploads) has merged. The tests declare that cleanup as deployed but do not run it.

**Behaviour to check**

- A part is stored only if the bytes received are the bytes the client sent and signed. A bad or cut-off body stores nothing and replaces nothing.
- A client that goes silent for 30 seconds is timed out. A slow client that keeps sending is not.
- Both requests answer `503` unless `WYRD_S3_MULTIPART_REAPER_DEPLOYED` is set.
- Copying a part from an existing object (UploadPartCopy) is refused.

**To try it:** with that variable set, create an upload with any S3 client, send a few parts out of order, list them, then abort. Or run `cargo test -p wyrd-server --test s3_multipart_parts`.

**Known limits**

- A part that fails after the gateway has started storing it keeps one of the upload's 16 in-flight slots until the upload is reaped. After 16 such failures the upload answers `503 SlowDown` (#1188).
- ListParts has no time limit on reading its own request body (#1191).
- No test covers ListParts on an unreadable stored part record, or on an upload stamped by a different clock.

## Root cause

The two verbs were never served: the S3 front door answered them `501`, and the server's implementations were placeholders. Core's part upload existed but had no production caller.

## Fix

- **Front door** (`gateway-s3`): both verbs pass the reaper gate. UploadPart streams its body in the payload mode SigV4 verified. ListParts renders a paginated `ListPartsResult`.
- **Quiet-client limit:** measured on the raw transport, not on decoded chunks, so one large `aws-chunked` chunk arriving slowly is not cut off. An answer seen only after the deadline counts as a timeout.
- **Server:** UploadPart checks part number, upload id, target, session state and then clock, all before anything is reserved. Core's upload runs on its own task, so a dropped request cannot abandon a commit already sent.
- **ListParts:** reads the session again after scanning the parts, and lists them only if the upload is still open or completing at that read.
- **Seam:** a new `GatewayError::ForeignClock`, answered `503`.
- The capability matrix, the existing tests that expected `501`, and the architecture docs are updated to match.

## Verification

- **Claim:** target, state and clock are checked before anything is written.
  - **Checked:** `crates/server/src/multipart.rs:347-397`.
  - **Test:** `an_upload_id_acts_only_on_its_own_target`, `a_part_of_an_upload_under_another_clock_is_refused_and_raised_to_the_operator`.
- **Claim:** a body that does not match what was signed, or ends in the wrong place, commits nothing.
  - **Checked:** `crates/server/src/multipart.rs:909-960`, `crates/gateway-s3/src/multipart.rs:395-465`.
  - **Test:** `a_body_that_does_not_match_its_signed_digest_commits_nothing`, `every_payload_form_commits_the_bytes_the_client_sent`, `an_aws_chunked_part_is_taken_only_from_a_body_that_ends_where_its_framing_ends`.
- **Claim:** a silent client is timed out, and a slow but steady one is not.
  - **Checked:** `crates/gateway-s3/src/multipart_body.rs:135-176`.
  - **Test:** `a_part_body_that_sends_nothing_is_a_request_timeout`, `a_slow_part_body_that_keeps_sending_is_not_cut_off`, plus paused-clock unit tests in `multipart_body.rs`.
- **Claim:** a copy request is refused with nothing written.
  - **Checked:** `crates/gateway-s3/src/multipart.rs:277`.
  - **Test:** `a_copy_source_part_is_refused_before_anything_is_staged`.
- **Claim:** ListParts pages correctly and does not list an upload aborted during the scan.
  - **Checked:** `crates/server/src/multipart.rs:431-500`, `crates/gateway-s3/src/multipart_listing.rs:205-260`.
  - **Test:** `list_parts_pages_are_computed_and_resume_without_loss`, `an_upload_aborted_while_its_parts_are_read_lists_no_part_set`.
- **Claim:** a part commit already sent runs to the end, and an unknown outcome answers `500`.
  - **Checked:** `crates/server/src/multipart.rs:397-424`.
  - **Test:** `a_dropped_upload_part_still_settles_its_part_commit`, `a_part_commit_left_in_doubt_answers_500`.

The named wire tests are in `crates/server/tests/s3_multipart_parts.rs` (new, 21 tests). All 21 fail without the fix and pass with it. `cargo xtask ci` passes on top of the three PRs listed above.

Fixes #1194
