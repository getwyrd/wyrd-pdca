## Summary

**User impact:** if the address you point `wyrd-validate` at answers with something that is not proper HTTP (another kind of service on that port, or a broken proxy), the tool tells you it got no response. That is false, and it sends you looking for a network fault when the problem is what the other end is sending.

This PR makes the tool say that the endpoint answered, and why the reply could not be used. "No response" is now kept for cases where no complete response arrived and nothing that did arrive was wrong.

## What to look at

- **Try it:** run a local listener that reads the request and writes back `NOT HTTP` followed by a blank line, then point the client or `wyrd-validate` at it. Before this change the error says "no response from the endpoint". After it, the error says the endpoint answered and gives the reason the reply was rejected.
- **The main thing to review** is how the client decides what the endpoint had sent when a request fails, in `crates/validate/src/s3/wire.rs`. It matters most for uploads: an endpoint can reply and hang up before the upload is finished, and that reply used to go unread.
- **The overall result of a validation run does not change.** It is still INCONCLUSIVE; only the reason is different.
- **Known limit:** if the endpoint sends a readable refusal (for example `403 AccessDenied`) and hangs up while a large upload is still being sent, the client may report the status as an unusable reply and drop the error code. Before this change that case was reported as "no response". `smoke` would call it INCONCLUSIVE rather than FAIL.
- **API change:** `S3Error`, `matrix::Answer`, `RowResult` and `Unproved` each gain a variant. These enums are not `#[non_exhaustive]`.

## Root cause

The connector turned every `send_request` failure that was not the caller's into an I/O error, so a hyper parse error reached `classify` as a dispatch failure with no response, that is `S3Error::NoResponse`. Several wrappers then added their own "no answer" text.

hyper can also give up before it parses a reply that has already arrived: a failed request-body write ends the connection without another read, and bytes that arrive before the request is written cancel it.

## Fix

- New `S3Error::UnusableReply(ReplyFault)`, where `ReplyFault` is `Unparsable`, `BeforeRequest` or `RequestCut`.
- A hyper parse error is reported directly. For other non-caller failures, the connector takes the connection back, reads what has already arrived without waiting (at most 512 KiB), and runs it through hyper's own parser over an in-memory connection. A recovered status is never turned into a success.
- The texts that wrap the error (listing errors, and the `smoke` and matrix reasons) say "an unusable reply" instead of "no answer" in this case. Their wording for other causes is unchanged.
- Docs are updated, including `docs/design/architecture/05-building-block-view.md`.
- `validate` enables tokio's `io-util` feature. No new dependency.

## Verification

Paths and lines are as of this change, on top of `main` at `40298bb`.

| Claim | Where | Evidence |
|---|---|---|
| A rejected reply is an answer, with the parser's reason, on GET, PUT, DELETE, HEAD and a listing page | `crates/validate/src/s3.rs:493`, `crates/validate/src/s3/wire.rs:227` | `crates/validate/tests/s3_client_refused_reply.rs:350` |
| A reply to a PUT that hung up with the upload unread is still reported | `crates/validate/src/s3/wire.rs:253`, `:325` | same file, `:429` (not HTTP) and `:443` (whole HTTP head, reported by status) |
| A refused, closed or reset connection, or part of a response head, is still "no response" | `crates/validate/src/s3/wire.rs:227` | same file, `:473`, `:486`, `:512` |
| Ordinary answers are unaffected | | same file, `:529` |
| Listing errors no longer prefix "no answer" to such a reply | `crates/validate/src/s3/answer.rs:372` | the listing case of `:350` checks the whole printed error |
| `smoke` stays INCONCLUSIVE and says the endpoint answered | `crates/validate/src/smoke/observe.rs:126`, `crates/validate/src/smoke.rs:1311`, `:1601` | `crates/validate/tests/smoke_loopback.rs:2450`, against a real gateway |

- **Red before, green after:** on the base, 4 of the 8 tests in the new file fail and the 4 unchanged-behaviour tests pass; all 8 pass with the change. The new `smoke_loopback.rs` test also fails on the base.
- `cargo xtask ci` passes.
- The tests that hang up on a PUT wait 200 ms for the connection reset to arrive, and rely on the kernel keeping bytes received before a reset, as Linux does.

Fixes #1105
