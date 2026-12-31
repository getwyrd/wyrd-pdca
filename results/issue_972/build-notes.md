# Build notes: issue 972, plain-get-accepts-only-200

`S3Client::get_object` now returns an object only for a `200`. Any other 2xx is
`S3Error::Unreadable` with that status, the response's request id, and a detail that says
"the endpoint answered HTTP <status> to a GET of a whole object, which S3 answers with 200".

The base is `566c0ae` (main with #1105 stacked in). Line numbers are from the patched tree
unless marked "base".

## The change

- `crates/validate/src/s3/response.rs:377` (base `:360`): the response guard refuses a GET
  success whose status is not `200`, before the SDK touches the body. The refusal is a new
  variant, `Refusal::NotTheObject` (`:218`, text at `:242`).
- `classify` needed no logic change. A guard refusal already reaches its "a response arrived"
  arm, which fills in the status and request id. Only its comment changed.
- Doc text that states the rule: the `s3.rs` module doc (`:30`), the `get_object` doc (`:374`),
  the docs of `Unreadable` (`s3/error.rs:26`), `UnusableReply` (`:53`) and `BodyError::Framing`
  (`:186`), and the `response.rs` module doc.
- `docs/design/architecture/05-building-block-view.md:344`: see iteration 1 below.

The status is judged before the framing, so a `204` with no framing header is `Unreadable`, not
`LengthUndeclared`, as criterion (a) asks.

## Carry-forward findings

I read the brief and its carry-forward blocks, not the `iteration-v1/` and `-v2/` directories,
since the role limits input to the brief. This patch was written from scratch.

- **Iteration 1, stale architecture doc.** Line 344 now says the plain GET accepts a `200` alone,
  that any other 2xx is `Unreadable`, and that ranged and conditional GETs report the status
  beside the body for the caller to judge.
- **Iteration 2, lost coverage of the `204` arm of `Framing::of`.**
  `a_204_with_body_framing_is_refused`
  (`crates/validate/tests/s3_client_nonconforming_responses.rs:1595`) now also sends each framed
  `204` to a ranged and to a conditional GET. It checks the exact status, request id and
  `BodyError::Framing` header values. The two guard cases (`Content-Length: 0`, no framing
  header) are checked on those GETs too.
  Proof that it binds: with that arm replaced by `204 => false`, the test fails
  (`Overrun` reported where `Framing` is expected).

The plain-GET expectations in that test became stricter, not looser: from "some body error" to
`Unreadable` with status 204, the request id, and the client's own words.

## Alternatives ruled out

- **Check the status in `get_object`, after the SDK returns.** The SDK's output has no status, and
  the raw response is gone by then. The guard's slot would have to carry the status and request id
  too, and `get_object` would build the `Unreadable` by hand: about 12 lines over two files,
  against 4 lines of logic plus the refusal's text. It would also split the acceptance rule
  between two places.
- **Drop the `204` arm of `Framing::of`.** Ranged and conditional GETs, PUT, DELETE and the smoke
  verbs still depend on it.

## Verification

All runs used the project's own runners.

- **Red to green:** `engine/scripts/run-verify.sh`, pointed at a scratch clone through its
  `WYRD_REPO` / `WYRD_VERIFY` / `PDCA_BASE` overrides. Result: PASS, 3 tests ran, 1 red without
  the fix.
- **Whole gate:** `engine/xtask.sh ci` (`cargo xtask ci`) on the final tree: "all checks passed", with typos,
  the docs lint and render, and cargo-deny all run rather than skipped. cargo-deny ran offline
  against the cached advisory database.
- **Commit hooks:** `cargo fmt` is clean, and gitleaks finds nothing in the touched Rust files.

## Refuting my own test

- **(a) Genuine red? Yes.** With production reverted, all 12 answers in the table fail. The issue's
  three come back as objects: the `206` as 100 bytes, the `203` as 100 bytes, the `204` with
  `Content-Length: 0` as an empty one. Tests (b) and (c) are controls and pass on both sides, as
  the brief says they should.
- **(b) Production path? Yes.** It drives the real `S3Client`, built through `resolve_config`, over
  loopback TCP. Only the server is scripted.
- **(c) Fixture includes the fault? Yes.** The endpoint sends the faulty answers byte for byte.
  Each case also checks that the request was a GET with no `Range`, and that the client closed the
  connection.

Cases beyond the brief's list: a `206` carrying the whole object, a chunked, a close-delimited and
a `gzip`-coded `206`, a `299`, a `206` with no request id, and a `206` whose body never arrives
(refused from its head; on the base it waits out the body-idle deadline).

## For sign-off

- `smoke` does not call `get_object`. It uses `get_object_fetched`, whose status the capability
  matrix judges, so its behaviour is unchanged.
- A `200` that carries a `Content-Range` is still accepted. The brief's rule is by status only.
- No external dependency was missing.
