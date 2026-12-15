## Summary
**User impact:** large uploads to the S3 gateway fail at the very last step. A client can send all the pieces of a big file but cannot turn them into an object, so `aws s3 cp` and boto3 (which upload in pieces above about 8 MB by default) fail with "not implemented", and objects over 5 GB cannot be stored at all.

This PR implements that last step, CompleteMultipartUpload. As with the other multipart operations, the gateway serves it only when `WYRD_S3_MULTIPART_REAPER_DEPLOYED=true` says the cleanup process for abandoned uploads is deployed.

**Merge order:** this builds on #668, #1192, #1193 and #1194, which are not yet on `main`. It must not be marked ready or merged before #625 and #633 have landed (proposal 0016).

## What to look at
- **Publishing:** the parts named by the client become the object, byte for byte, in part-number order.
- **Stricter than AWS S3:** a Complete request whose body is not covered by its signature is refused. AWS accepts such requests. In a local run, aws-cli 2.31.35 over plain HTTP sent a signed body. HTTPS was not measured.
- **Part size:** as in S3, every part except the last must be at least 5 MiB.
- **After a metadata restore:** multipart requests are refused while the store says the post-restore pass is unfinished. This cannot catch every case, so operators still have to run the pass before re-enabling gateways.

To try it, start the gateway with the variable above set and copy a file of a few tens of MB with `aws s3 cp`, then download it and compare checksums.

## Root cause
The gateway's Complete operation was still a `501` placeholder, although core could already publish a multipart upload. Nothing connected the HTTP request to it, or cleaned up the upload's records afterwards.

## Fix
- **S3 layer** (`crates/gateway-s3/src/multipart_complete.rs`): reads the body up to 8 MiB, checks it against the request signature, parses the part list, applies the 5 MiB minimum and writes the XML result.
- **Server** (`crates/server/src/multipart.rs`): checks that the upload belongs to the requested bucket and key, then runs core's Complete on its own task so a dropped request cannot cut it off. After publishing, it starts a bounded cleanup of the upload's records and of replaced data.
- **Restore gate:** all six multipart operations read the restore-progress record first. An unfinished pass answers `503`; a record that cannot be read or decoded answers `500`.
- **Capability matrix, tests and architecture docs** are updated to match, including the threat model and the restore order.

No change to core or to the multipart gateway trait.

Two edge cases to know about:
- On an upload that is already completing, a matching part list with a short non-final part gets `400 EntityTooSmall`, not the `409` in proposal 0016's table.
- A part uploaded between the size check and publication can, if the client named its digest in advance, publish a short non-final part. Only a writer of that same upload can do this. It is documented in the runtime view.

## Known limits
- The post-publish cleanup task is bounded in steps but is not cancelled when the gateway shuts down.
- The response ETag is not re-validated in the S3 layer. The real server builds it from an already validated type.
- No test pins the timestamps written by Complete (fence, publication, orphan marks).
- Only the CRC32, CRC32C, CRC64NVME, SHA1 and SHA256 per-part checksum elements are tolerated, and their values are not verified. Other checksum elements get `400 MalformedXML`.
- Conditional headers (`If-Match`, `If-None-Match`) are not evaluated on Complete.
- The automated tests do not include an `aws s3 cp` of a file over 8 GB against a running deployment.

## Verification
Line numbers refer to this branch. Tests are in `crates/server/tests/s3_multipart_complete.rs` unless noted.

| Claim | Where to check |
|---|---|
| Parts publish byte-identical, with the expected ETag | test at `:1342` |
| Per-part checksum elements are accepted | test at `:1441` |
| Unauthenticated or tampered bodies publish nothing | `crates/gateway-s3/src/multipart_complete.rs:197`; test at `:1582` |
| Bad part lists and short parts are refused, nothing published | `multipart_complete.rs:356`; tests at `:1706`, `:1884` |
| Retries and each upload state get the right answer | tests at `:1833`, `:1884`, `:1971` |
| Records are cleaned up; only unused data is marked for deletion | `crates/custodian/src/retirement.rs:779`; test at `:2030` |
| Another bucket or key cannot complete an upload | `crates/server/src/multipart.rs:461`; test at `:2155` |
| The restore gate covers all six operations and fails closed | `crates/gateway-s3/src/multipart.rs:307`; test at `:2283` |
| A dropped request still publishes; an unknown outcome is never reported as success | `crates/server/src/multipart.rs:478`; tests at `:2504`, `:2557`, `:2668` |

- With the production changes reverted, all 16 new tests fail on assertions. With them, all 16 pass.
- `cargo xtask ci` passes on the stacked base.

Fixes #670
