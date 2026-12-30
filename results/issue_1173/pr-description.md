## Summary
**User impact:** the validation tool could pass an S3 endpoint that lists objects in the wrong order. If one page of a listing held `c, d` and the next held `a, b`, nothing was reported as long as every key appeared once.

This PR makes the tool compare each page with the ones before it. A page that goes backwards now fails as a protocol error, and the tool asks for no further page.

## What to look at
- The new check is small: the first key of a page must not sort before the last key already listed. It applies to both listing versions, to the client's own listing calls and to `smoke`.
- To reproduce, have a test endpoint answer `ListObjectsV2` with a truncated page `c, d` and then a final page `a, b`. Before this change all four keys came back as a success.
- **One behavior change to agree with.** The order is judged before a page's contents are compared with what the run wrote. So some runs that already failed as `oracle` now fail as `protocol`: a later page that goes backwards and also repeats a key, names a key the run never wrote, or gives a wrong size. Where such a page holds several faults, the failure line names the order problem, not the others. These runs still fail.
- A repeat of just the previous last key (`a, b` then `b, c`) keeps the order and is reported as `oracle`, as before.

This was built and tested on `main` plus the change for #1105 (commit c8999759c50d259f6668e22803539b7a82ef159c). The architecture-doc paragraph edited here includes that change's text, so #1105 should merge first.

## Root cause
Each page was checked only against itself and the request that asked for it (`Page::answering`). The client's page loops and `smoke`'s walk appended pages without comparing keys across the boundary.

## Fix
- `Page::answering` takes `after`, the last key of the earlier pages, and refuses a page whose first key is smaller in UTF-8 byte order. An empty page does not reset that key.
- The client's version 1 and version 2 loops and `smoke`'s page-by-page walk pass it in. Single-page listings that are never followed pass `None`.
- `docs/design/architecture/05-building-block-view.md` now describes the rule.

In version 1, a page with no `<NextMarker>` is continued from its last key, so an out-of-order page there is still caught first by the existing marker check, also as `protocol`.

## Verification
Line numbers are for this change applied on top of the #1105 commit above.

- **Claim:** a page that sorts before an earlier one is a protocol error on that page.
  **Checked:** `crates/validate/src/s3/document.rs:327-338`.
- **Claim:** both ways of following pages apply the check.
  **Checked:** `crates/validate/src/s3/verbs.rs:353`, `:487`, `:763` (client calls); `crates/validate/src/smoke.rs:788`, `:793` and `crates/validate/src/smoke/observe.rs:308` (`smoke`).
- **Test:** `crates/validate/tests/s3_client_listing_order.rs` (new), in both listing versions: out-of-order pages, an empty page between them, byte order, a repeat at the page boundary, and a backwards repeat. It also asserts how many pages were requested. Without the fix 4 of its 5 tests fail; the fifth checks that valid listings still pass. With the fix all 5 pass.
- **Test:** `crates/validate/tests/smoke_loopback.rs:2488-2520` runs the `wyrd-validate` binary through three cases: backwards pages in version 2 and in version 1, and a backwards repeated key. All three fail without the fix and pass with it.
- `cargo xtask ci` passes.

Fixes #1173
