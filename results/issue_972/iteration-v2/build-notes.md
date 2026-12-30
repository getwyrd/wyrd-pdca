# Build notes: issue 972, plain-get-accepts-only-200 (iteration 2)

Base: worktree HEAD `566c0ae` (`main` with #1105 folded in). Line numbers are post-patch unless
marked "base".

## What was wrong

`ResponseGuard` recorded the framing of every `is_success()` GET answer and let it through
(base `crates/validate/src/s3/response.rs:356-364`). `S3Client::get_object` then returned the body as
the object (base `s3.rs:370-395`). So a `206` with 100 of 3,000 bytes was a 100-byte object.

## What changed since iteration 1

Iteration 1's code and test drew no finding in the carry-forward. Its one blocking finding, raised by
the reviewer and three times by T4, was that the living architecture document still stated the old
rule. I re-read that patch, kept its code and test, and added:

- `docs/design/architecture/05-building-block-view.md:344`: the "A successful GET is outside the
  budget" sentence is replaced. It now says that `S3Client::get_object` accepts only a `200`, that any
  other 2xx is unreadable with its status and request id, and that ranged and conditional GETs, and
  `smoke`'s own whole GET, report whichever 2xx they got for the caller to judge.
- `crates/validate/src/s3/error.rs:183-187`: `BodyError::Framing` said a GET's `204` that frames a body
  is reported there. For a plain GET that is no longer true, so the text now says which GETs it holds for.
- `crates/validate/src/s3.rs:485-490`: the comment in `classify` that lists the guard's refusals now
  includes the status one.

I read `iteration-v1/patch.diff` because the carry-forward points at it, and nothing else in that
directory. One finding is held in `deferred-findings.json` for the human. I did not open or address it.

## The change

- `s3/response.rs:373-376`: in the GET-success branch the guard refuses any status but `200`, before it
  records framing. The new `Refusal::NotTheWholeObject { status }` (`:202-203`, text at `:220-224`)
  names the status.
- No change was needed in `classify`: a guard refusal reaches its last arm (`s3.rs:491-496`), which
  already builds `S3Error::Unreadable` with the response's status and request id.
- Doc text: `s3.rs:29-31`, `:371-372`, `:386-387`; `s3/error.rs:28-29`; `s3/response.rs:19-21`, `:322`,
  `:340-341`.
- `tests/s3_client_nonconforming_responses.rs`, `a_204_with_body_framing_is_refused`: the GET cases now
  expect `Unreadable` 204 with the client's own status wording. The PUT and DELETE cases, which had
  accepted any detail, now also pin the framing wording. Nothing was loosened.

## Choices

- **Status before framing.** A `204` with bad framing is reported for its status. Success criterion (a)
  requires `Unreadable` for the `204` with no framing header, which the framing path reports as
  `Body(LengthUndeclared)`.
- **Ruled out: checking in `get_object` after the SDK returns.** `GetObjectOutput` does not carry the
  HTTP status, so this needs a second interceptor (`HeadSeen`), its slot, and a hand-built
  `S3Error::Unreadable` with its own request-id read: roughly 15 lines, against 4 in the guard, and a
  second place that decides what a GET success is. It would also run only after the SDK had
  deserialized the answer.
- **Ruled out: also rejecting `206` in the ranged and conditional verbs.** Out of the brief's scope; the
  capability matrix judges those.

## Evidence

Runner: `engine/xtask.sh ci` for the whole gate; `cargo test -p wyrd-validate --test ...` under
`timeout` for the single-file red and green runs.

- `cargo xtask ci`: exit 0, "all checks passed", 8m36s. It included `typos`, the docs lint and render,
  fmt and clippy.
- The two touched test files contain no secrets by `gitleaks`, run by hand over them; `cargo fmt --check`
  is clean. I did not run the pre-commit hook itself, since nothing was committed.

### Refuting my own test

- **(a) Genuine red? Yes.** With only `crates/validate/src` reverted, the new test fails: `206`, `203`,
  `201`, `201` chunked, `204` with `Content-Length: 0` and `299` are each "reported as a whole N-byte
  object", and the `204` with no framing header is `Body(LengthUndeclared)`. The updated
  `a_204_with_body_framing_is_refused` fails too. With the fix restored: 4/4 and 28/28 pass. The other
  three new tests, criteria (b) and (c), are green both ways, as the brief says they should be.
- **(b) Production path? Yes.** The test drives `S3Client::get_object`, `get_object_range`,
  `delete_object` and `put_object`, built through `resolve_config`, over a real TCP connection.
- **(c) Fixture includes the fault? Yes.** The loopback endpoint sends the exact bad answers, including
  the issue's `206` with `Content-Range: bytes 0-99/3000`. The test also checks that the request sent
  carried no `Range`.

No external dependency was missing.
