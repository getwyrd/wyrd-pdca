## Summary
**User impact:** Code that downloads a whole object with the validation client could be handed only part of it, or nothing at all, and be told the download succeeded. This happened when the server answered with a success status other than the usual `200`. For example, 100 bytes of a 3,000-byte object looked like a complete 100-byte object.

With this change the client accepts only a `200` as the whole object. It reports every other success status as an unreadable response.

This corrects the client library's contract for scenarios that will use this call. The `smoke` scenario shipped today does not use it, so its results do not change.

## What to look at
The rule is a single status check on the plain download. Downloads of a byte range, conditional downloads, uploads and deletes behave as before.

To reproduce, point the client at a test server that answers a plain GET with `206 Partial Content`, `Content-Range: bytes 0-99/3000` and 100 bytes. Before this change `get_object` returns those bytes as the object. After it, the call returns an error naming status 206. The new test file does exactly this over loopback.

## Root cause
The response guard in `crates/validate/src/s3/response.rs` let every `is_success()` answer to a GET stream as the object. `get_object` never sends a `Range`, so only `200` answers it (a `206` answers a range request, RFC 9110 §15.3.7).

## Fix
- The guard refuses a plain GET success whose status is not `200`, before the body is read. The result is `S3Error::Unreadable` with the status, the request id and a message naming the status.
- The status is checked before the framing (the headers that mark where the body ends). A `204` with no framing header is therefore `Unreadable`, not `LengthUndeclared`, and a `204` that declares a body is no longer a framing error on this call.
- The doc comments and `docs/design/architecture/05-building-block-view.md` now state the rule.
- A `200` that carries a `Content-Range` is still accepted. The rule looks at the status only.

## Verification
- **Claim:** `get_object` returns an object only for `200`. Any other 2xx is `Unreadable` with its status and request id.
- **Checked:** `crates/validate/src/s3/response.rs:375-381` is the status check. `crates/validate/src/s3.rs:377` is the only guarded GET.
- **Test:** `crates/validate/tests/s3_client_get_status.rs:351` sends 12 non-`200` answers, including a `206`, `203`, `204`, `201` and a `206` whose body never arrives. All 12 fail without the fix and pass with it.
- **Claim:** A `200` is still the whole object, and the other requests' success statuses still succeed.
- **Test:** `crates/validate/tests/s3_client_get_status.rs:499` (`200` with a length and chunked, empty object included) and `:536` (ranged GET `206`, DELETE `204`, PUT `200`). Both pass before and after.
- **Claim:** Ranged and conditional GETs still refuse a `204` that declares a body.
- **Test:** `crates/validate/tests/s3_client_nonconforming_responses.rs:1595` now sends those cases to both. Its plain GET expectations are stricter: `Unreadable` with status 204 instead of a body error.
- **Gate:** `cargo xtask ci` passes.

Fixes #972
