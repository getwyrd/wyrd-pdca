## Summary
**User impact:** people using the shipped server see no change. Code that calls
the core upload library directly could ask to store a part with a limit of zero
chunks and get back an empty "stored" part instead of an error. Such callers
were also told that cancelling an upload while a part is being stored always
makes that call fail, which is not true.

This PR rejects the zero limit up front and corrects the documentation about
cancelling. It hardens the library's input checks; how cancelled uploads are
handled does not change.

## What to look at
- **The new check:** one added rule in the request check shared by
  `stage_part` and `reserve_slot` (`crates/core/src/multipart/stage.rs`). The
  server always passes a fixed non-zero limit.
- **The corrected promise:** the documentation of `stage_part`. A cancel that
  the call notices is answered "no such upload". A cancel it does not notice
  before finishing can still report the part as stored. The data left behind is
  recorded, so it can be cleaned up later.
- **To try it:** `cargo test -p wyrd-core --test multipart_stage_zero_chunk_bound`
  and `cargo test -p wyrd-core --test multipart_upload_part_stage e_prime_`.

## Root cause
`StageRequest::check` had no lower limit for `max_part_chunks`, so a request
that no staging could honour went on to reserve a slot. Separately, a chunk
intent whose commit outcome was unknown can later be found to have landed by
three routes (the store answering `Committed`, the entry read, the slot read)
that adopt it without reading the session again. Only the route that first saw
the session move refuses it, but the comment and public doc described that
refusal as general.

## Fix
- `StageRequest::check` returns `Stop::InvalidRequest`, naming the field, when
  `max_part_chunks` is 0. The field doc and `stage_part`'s list of refused
  requests say so.
- The `stage_part` doc and the comment in `intent` now separate a session move
  that staging finds from an Abort it does not find. They do not add a session
  read before adopting: that would only narrow the window, since an Abort right
  after an ordinary `Committed` goes unseen in the same way. The fragments are
  safe because the owned entry is durable before they are written.

## Verification
Paths are under `crates/core`.

- **Claim:** a zero limit is refused by both entry points, with no store read,
  commit, fragment write or body read.
  **Checked:** `src/multipart/stage.rs:329` (the rule), `:1531` (`stage_part`
  runs the check before it reads the session).
  **Test:** `tests/multipart_stage_zero_chunk_bound.rs:279` and `:290` fail
  without the fix and pass with it.
- **Claim:** a limit of 1 still works.
  **Test:** `tests/multipart_stage_zero_chunk_bound.rs:300`, passes before and
  after.
- **Claim:** an Abort after a held intent lands, right after the first entry
  read, is not seen: the call ends `Staged` and every fragment is written and
  covered by a durable entry.
  **Test:** `tests/multipart_upload_part_stage.rs:4182`.
- **Claim:** the same one read later, after the slot read, ends `NoSuchUpload`
  with no fragment written and the entry still durable.
  **Checked:** `src/multipart/stage.rs:2431-2438`.
  **Test:** `tests/multipart_upload_part_stage.rs:4206`.
- The two Abort tests pass before and after, because they pin behaviour that
  this PR documents and does not change.
- `cargo xtask ci` passes. `cargo deny` ran offline against a local advisory
  database.

Fixes #974
