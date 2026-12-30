# Build notes: issue 972 / plain-get-accepts-only-200

Line numbers are those of the patched tree; the base is `566c0ae` (the worktree's HEAD).

## The change

- `crates/validate/src/s3/response.rs:369-376`: the response guard of `get_object` streamed every
  2xx. It now refuses any 2xx but `200` with a new `Refusal::NotTheWholeObject { status }`
  (`:202-203`, text at `:220-224`). `S3Client::classify` already turns a guard refusal into
  `S3Error::Unreadable` with the status, the `x-amz-request-id` and the refusal's text.
- The status is judged before the framing, so a `204` with no framing header is `Unreadable`,
  where it was `Body(LengthUndeclared)`. The brief's (a) asks for that.
- Doc text: `s3.rs:29-38` (module) and `:371-373` (`get_object`), `s3/error.rs:26-31`
  (`Unreadable`), `response.rs:19-21` (module). `s3.rs:33-38` is otherwise only rewrapped.
- `crates/validate/tests/s3_client_nonconforming_responses.rs:1557` on: the GET cases of
  `a_204_with_body_framing_is_refused` now expect `Unreadable` with status 204 and the client's
  status wording. The PUT and DELETE cases had no detail check; they now pin the framing wording.
- New: `crates/validate/tests/s3_client_get_status.rs`.

The guard has one caller, `get_object`. Ranged, conditional and `smoke`'s whole GETs use `Capture`
(`s3/verbs.rs`) and are untouched, as the brief scopes it. No port, RPC, flag or persisted field
changes, so no architecture doc update is due.

## Ruled out

- Checking the status in `get_object` after `send()`. The SDK's output does not carry the HTTP
  status, so the guard would have to record it in a second slot and `get_object` build the error by
  hand, a second path beside `classify`. The guard already holds the response.

## Refuting the test

- **(a) Genuine red? Yes.** With the `src` changes reverted, `s3_client_get_status` ran 4 tests,
  3 passed, 1 failed:
  - `206`, `203`, `201` and `299` were each "reported as a whole 100-byte object", the chunked
    `201` as a 5-byte one, and the `204` with `Content-Length: 0` as a 0-byte one;
  - the `204` with no framing header was `Body(LengthUndeclared)`.

  (b) and (c) are the 3 that passed, as the brief predicts. The updated `a_204_...` test was red
  too, on its 6 GET cases. With the fix, all 4 and all 28 pass.
- **(b) Production path? Yes.** The real `S3Client`, built through `resolve_config`, over loopback
  TCP. Only the server is scripted.
- **(c) Fixture includes the fault? Yes.** The endpoint sends the faulty answers byte for byte, the
  issue's `206` with 100 of 3,000 bytes included. The test also checks that the request carried no
  `Range`. The detail is matched on the client's own sentence, because the SDK's report quotes the
  status whatever the reason.

## How it was run

- The red and green runs used `cargo test -p wyrd-validate --test ...` under `timeout`: the
  project's per-fix wrapper, `run-verify.sh`, writes to a checkout outside my roots.
- The first `cargo xtask ci` failed on one clippy lint in the new test (`type_complexity`), fixed
  with a type alias. That changed no assertion.
- The second `cargo xtask ci`, through `engine/xtask.sh` on the final tree (the one `patch.diff`
  describes), exited 0: "all checks passed", the new test's 4 included.
- `cargo fmt --check` and `typos` pass, and gitleaks (the commit hook's scanner) finds nothing in
  the five files.
