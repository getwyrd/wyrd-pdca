# Build notes: issue 1105, a refused reply is not "no response"

Line numbers are on the base, `main` @ 40298bb, unless marked "new".

## Cause

`crates/validate/src/s3/wire.rs:131-137` turns every `send_request` failure that is not the
caller's into `ConnectorError::io`, so hyper's own distinction is lost there. `classify`
(`s3.rs:479-491`) then sees a failure with no response and calls it `NoResponse`. The wrappers add
their own "no answer" on top of that.

## What changed

- **`s3/wire.rs:121-137`**: the connector marks a reply hyper could not read as a response with a
  typed error, `Unparsed`, in the way it already marks `Overrun`.
  - `Refused(hyper::Error)`: `is_parse()`, bytes the parser refused.
  - `Unasked { held }`: see "Speaks first" below.
  - Every other failure stays `ConnectorError::io`, including `is_incomplete_message` (closed
    part-way through a head).
  - The part of `exchange` after the connect is now `send(stream, request)`, so a unit test can put
    bytes on the socket before the request.
- **`s3/error.rs:40-45`, `:185`**: new `S3Error::Unparsed { detail }`. It has no status, because
  none was parsed. Text: "the endpoint answered, but what it sent could not be read as an HTTP
  response: <hyper's reason>".
- **`s3.rs:490`**: `classify` finds the marker in the source chain, else `NoResponse` as before.
- **`s3/answer.rs:36-49`, `:355`, `:367`**: docs, and `NoResult` prints "an unreadable answer: ..."
  for this one cause. `ListingError` passes that on (`s3/document.rs:51`, doc only).
- **`matrix.rs:541`, `:806`, `:905`, `:1415`, `:1500`, `:1552`**: `Unparsed` beside `NoAnswer` on
  `Answer`, `RowResult` and `Unproved`. It is never judged; the verdict is unproved.
- **`smoke/observe.rs:120`**: maps `S3Error::Unparsed` to `matrix::Answer::Unparsed`.
- **`smoke.rs:604`, `:1208`, `:1224`, `:1305`, `:1347`, `:1590`**: the texts, and the two places that
  decide whether the run goes on, where `Unparsed` acts exactly as `NoAnswer` does.
- **`docs/design/architecture/05-building-block-view.md:344`, `:346`**: the living doc (the repo's
  docs-currency rule).

The verdict of `smoke` is unchanged: INCONCLUSIVE, exit 3, the run stops there. Text for every other
cause is unchanged; the test that pins one (`smoke_loopback.rs:2417`) still passes.

## Beyond the brief's list

- **`read_absence`** (`smoke.rs:1347`), the GET that claims a key, had the same "got no answer" text
  and was not in the brief's list of wrappers. It is fixed and tested with the others.
- **Speaks first.** If bytes arrive before the request is written (an SSH port, say), hyper cancels
  the request instead of reporting a parse error, so the same endpoint could give either result
  depending on timing. The brief's invariant is that "no response" is said only when none arrived,
  so the cancelled case asks the connection what it holds (the count `WholeResponse` already uses)
  and reports `Unparsed` when that is not zero. About 35 lines with its docs, plus a unit test in
  `wire.rs`. The text still says "the endpoint answered", though strictly those bytes answer
  nothing; the detail says they came before the request was sent.
- **Test relay** (`smoke_loopback.rs:906`): it parsed every reply it wrote, and panicked on one that
  is not HTTP. Such a reply is now recorded as `None`.

## Ruled out

- **Matching on message text** (`why.starts_with(...)`) in the wrappers: `s3/error.rs:3-4` says
  callers match on the variant and never read a message.
- **Using `RowResult::Unsettled`** instead of a new result. It would save the `RowResult` and
  `Unproved` variants, about 8 lines, but `ends_the_run` (`smoke.rs:1205-1210`) does not stop on
  `Unsettled`, so a DELETE answered `NOT HTTP` would get follow-up HEADs. That is a behaviour change.
- **A flag field on `Answer::NoAnswer`**: `tests/capability_matrix.rs:55` and
  `tests/capability_matrix_required.rs:51` build it by its fields and would stop compiling.
- **A new `NoResult` variant**: not needed for the criterion, and the brief asks for
  `NoResult::NoAnswer`'s docs to state the distinction. The name is a little wide for it now.

## Refute your own test

All runs used `engine/xtask.sh ci`, the project's runner.

- **(a) Genuine red? Yes.** With `crates/validate/src` reverted and the tests kept:
  - `s3_client_refused_reply.rs`: 1 failed, 2 passed. All 15 cases of (a), 3 replies on 5 verbs,
    are `NoResponse`, and the listing page reads "listing page 1: no answer: no response from the
    endpoint: ...". (b) and (c) pass, as the brief expects.
  - `smoke_loopback.rs`: 2 failed, 45 passed, both new legs. This needed a second run with the new
    file set aside, because cargo stops at the first failing test binary. In the leg that loops over
    six requests, the red run stopped at the first (the guard listing), so the other five were not
    each shown red.
  - The unit test in `wire.rs` names the new type, so it has no red run: without the fix it does not
    compile.
- **(b) Production path? Yes.** The new file calls the public `S3Client`; the smoke legs run the real
  binary.
- **(c) Fixture includes the fault? Yes.** The loopback endpoint writes the bytes hyper refuses, and
  in (b) it really closes, resets or refuses the connection.

## Gate

`cargo xtask ci` on the full patch: "all checks passed", exit 0. That includes `fmt`, clippy, the
docs checks and the DST tier. It needed network access to `github.com` (advisory database) and
`cdn.jsdelivr.net` (mermaid, for the docs render); without them those two steps fail on any tree.

## Notes for sign-off

- The tests match hyper's reasons on one word each ("version", "status", "header"). hyper does not
  promise its wording, so an upgrade could need those three words changed.
- `C4-verify` was not run here. An attempt to stage a scratch copy of the bundle and repo for it was
  refused by the session's permission check and was not retried another way. The red and green runs
  above cover the same ground.
