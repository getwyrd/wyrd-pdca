## Summary
**User impact:** S3 clients cannot start or cancel a multipart upload: both requests answer "not implemented". Separately, a file whose name contains a carriage return is reported back under a different name.

This PR makes starting and cancelling an upload work, and sends such names back unchanged. Uploading parts, completing and listing are still "not implemented", so a whole multipart upload does not work yet.

Both new operations are **off by default**. An operator turns them on with `WYRD_S3_MULTIPART_REAPER_DEPLOYED=true`, and should do so only where the custodian's cleanup task (the "reaper") runs over the same store. Unfinished uploads take up a limited number of slots, and only the reaper frees them.

**Please do not merge before #625 (the reaper work) has landed.**

ListParts and ListMultipartUploads, with their pagination and unknown-bucket handling, are not in this PR; they are left to #669.

Reported in [#668](https://github.com/getwyrd/wyrd/issues/668).

## What to look at
- **The off switch.** With the variable unset or `false`, both operations answer `503 ServiceUnavailable` naming the variable, and the gateway raises a metric and an audit log event every 10 seconds. All other requests work as before.
- **Cancel only marks the upload.** It answers `204` once the upload is marked as aborting. The gateway deletes nothing itself; the reaper does that later.
- **Bad request bodies change nothing.** These operations need no body, but a truncated, oversized (over 4,096 bytes) or wrongly signed one is refused before anything is written.
- **A client that disconnects** does not interrupt a metadata write already under way.

To try it: start `wyrd s3` with the variable set to `true`, then run `aws s3api create-multipart-upload` and `aws s3api abort-multipart-upload` against it. Restart without the variable to see the `503`.

## Root cause
The gateway recognised both requests, but their implementations were placeholders that were never connected to the existing multipart create and abort logic. The shared XML escaper wrote `\r` raw, which XML 1.0 (§2.11) requires every parser to read as `\n`.

## Fix
- `crates/server/src/multipart.rs` (new) calls core's create and abort. Each runs on its own task, so dropping the request detaches it instead of cancelling it. No timeout wraps the core call; the metadata store's own deadlines bound it. Abort first checks that the upload id belongs to the requested bucket and key. `Gateway` now holds its metadata store in an `Arc` to make this possible.
- `crates/gateway-s3/src/multipart.rs` adds the reaper gate, the body check, the XML response and the error mapping. A bucket or key containing a character XML 1.0 cannot carry is left out of the create response, not altered.
- `crates/server/src/cli/s3_role.rs` parses the variable and runs the repeating alarm.
- A budget profile mismatch with the shared admission record answers `503` and raises its own metric and audit event.
- `xml_escape` writes `\r` as `&#xD;`. This affects every XML response, including listings and bulk delete.
- `MultipartRefusal` gains `SessionTooLarge`, answered `400 MetadataTooLarge`.
- The capability matrix marks both operations "supported, not checked (#750)", and the architecture docs describe the new behaviour.

## Verification
Line numbers are on this PR's branch.

| Claim | Code | Test |
|---|---|---|
| Create returns an upload id and records an open session on the wall clock | `crates/server/src/multipart.rs:83` | `s3_multipart_sessions.rs:932` |
| Size limits and a full admission record are refused and write nothing | `crates/gateway-s3/src/multipart.rs:155` | `s3_multipart_sessions.rs:973`, `:1037` |
| Ten concurrent creates all succeed | `crates/server/src/multipart.rs:83` | `s3_multipart_sessions.rs:1066` |
| Abort answers correctly for each upload state | `crates/server/src/multipart.rs:120` | `s3_multipart_sessions.rs:1227` |
| Abort sends one commit, and the reaper finishes the teardown | `crates/server/src/multipart.rs:156` | `s3_multipart_sessions.rs:1310` |
| An upload id works only on its own bucket and key | `crates/server/src/multipart.rs:148` | `s3_multipart_sessions.rs:1412` |
| A bad body changes nothing | `crates/gateway-s3/src/multipart.rs:187`, `:264` | `s3_multipart_sessions.rs:1599` |
| A dropped request still settles its commit; an unknown outcome answers `500` | `crates/server/src/multipart.rs:98`, `:156` | `s3_multipart_sessions.rs:1670`, `:1725`, `:1800` |
| Refused unless declared; alarm repeats, and stops once declared; profile mismatch alarms | `crates/gateway-s3/src/multipart.rs:183`, `crates/server/src/cli/s3_role.rs:356`, `:383` | `s3_multipart_durability_gate.rs` |
| Carriage returns survive XML | `crates/gateway-s3/src/error.rs:31` | `s3_multipart_sessions.rs:1114`, `crates/gateway-s3/src/tests/responses.rs`, `crates/validate/tests/s3_client_smoke_verbs.rs` |

Test files without a directory are in `crates/server/tests/`.

- Against the base commit (`20d7937`), all 12 tests in `s3_multipart_sessions.rs` and the one in `s3_multipart_durability_gate.rs` fail; with this change they pass.
- With only the body check removed, the truncated, bad-chunk, wrong-digest, bad-framing and oversized cases each fail, for both operations.
- `cargo xtask ci` passes.

## Known limits
- Reading a request body has no time limit. This is true of the whole S3 front door today (object PUT and bulk delete too); the new routes cap the size at 4,096 bytes but not the time.
- The signed `aws-chunked` decoder accepts extra bytes after the final chunk. This is existing behaviour shared with object PUT; these two operations ignore the body.
- The cancellation behaviour is tested with Tokio and redb, not under the deterministic simulator, because `crates/server` is not built for it. Core's create and abort do have simulator tests.
- A comment in `crates/validate/src/s3/document.rs` still says the gateway writes carriage returns raw.
- The reaper is exercised in-process here, not as a deployed custodian.

Fixes #668
