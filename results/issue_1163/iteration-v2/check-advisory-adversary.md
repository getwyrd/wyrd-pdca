# Adversarial review — issue 1163 (hyper 1.13: Transfer-Encoding overrides Content-Length)

I re-ran all three legs myself on a scratch copy of `$PDCA_TARGET` (base `359fbbe` plus the patch; I checked that `patch.diff` matches the target's diff byte for byte), `--offline --locked`:

- **RED (a)**: base tests, patched `Cargo.lock` only (hyper 1.13.0). 5 tests fail, and nothing else in `wyrd-validate` moves (so hyper#4270 changes nothing here).
  - In `s3_client_nonconforming_responses`: 3 + 9 = 12 cases at the `Verdicts::finish` assert.
  - In `s3_client_smoke_verbs`: the 3 tests in (i)–(iii).
- **RED (b)**: patched tests, with `Cargo.lock` **and** `Cargo.toml` reverted (hyper 1.12.0). The same 5 tests fail, in the expected direction. For example, `chunked-and-length-over [GET]: expected success, got Body(Framing{chunked, 13293})`, and the `both` rows come back `BodyFailed(Framing{…, Some(..)})`.
- **GREEN**: the full patch. All 11 `wyrd-validate` test binaries pass.

The tests use the production path: the real `S3Client` and real hyper, against a scripted loopback endpoint, with nothing mocked. Each `both` fixture sends a `Content-Length` that differs from the bytes on the wire, so reading the body by length instead of by chunks would truncate it or overrun. The tests therefore tell the two readings apart.

## Findings

- NEEDS-HUMAN [impl] — **Four docs still state the client's invariant without the exception this patch introduces.** The invariant says a response that is not "correctly framed" is "never reported as … a clean S3 error, a success". It is unqualified at:
  - `crates/validate/src/s3/response.rs:1-2`
  - `crates/validate/src/s3/wire.rs:3-4`
  - `crates/validate/src/s3.rs:18-20`
  - `docs/design/architecture/05-building-block-view.md:307` ("Every response is read strictly, so one that is not a whole, well-formed, correctly framed S3 response is never reported as a clean S3 error, a success, or a shorter object")

  **Concrete failing case:** the patch's own fixture `chunked-and-length-over` (`crates/validate/tests/s3_client_nonconforming_responses.rs:1309-1338`) is a 503 sent with both `Transfer-Encoding: chunked` and `Content-Length: 205`. RFC 9112 §6.2 forbids sending both, and §6.3 says such a message "ought to be handled as an error". Under hyper 1.13 the test now asserts it is a clean `S3Error::Service { 503, SlowDown }`. The ListV1/ListV2 `both` 200 (`s3_client_smoke_verbs.rs:4075-4103`) is asserted to be a clean `Ok(Listing)`.

  The patch's own new sentence (`s3.rs:28-33`, "One framing a sender must not send is not reported") contradicts the bullet it sits in (`s3.rs:18-20`). The same applies at `05-building-block-view.md:307`. This is the class the iteration-1 sign-off item (2) asked to fix ("Qualify every promise"), applied to the framing invariant rather than the header-line one.

  **Fix:** qualify the invariant at each of the four sites, e.g. "(but a `Content-Length` beside a `Transfer-Encoding`, which hyper drops; deferred: #1165)".

  In the same pass: `crates/validate/src/s3/body.rs:474-478` cites §6.3 only for the override. It drops the "ought to be handled as an error" clause that sign-off item (4) asked to keep.

  This does not re-raise the lost diagnosis deferred to #1165. It only asks that the docs say the diagnosis is lost.

- NEEDS-HUMAN [impl] — **In test (iii), the `both` rows check only that the answer is not refused. They do not check what the head looks like.** See `crates/validate/tests/s3_client_smoke_verbs.rs:3849` (304) and `:3872` (HEAD 200), checked only by `assert_eq!(&answer.outcome, …)` at `:3866` / `:3886`.

  **Probe:** I replaced `both` with `Content-Length: 5` alone, i.e. the head a stack that dropped the coding and kept the length would deliver. The test still passes (`1 passed`). That works because a 304 to a GET, or a HEAD's 200, with a plain length gives the same `Error{NoBody}` / empty `Success`, as `:3890-3929` shows.

  So the comment's claim at `:3836-3841` is never asserted: that hyper drops the length and the answer "reads as it does with the `Transfer-Encoding` alone". Test (i) does check the head (`as_chunked_alone`, `:4066-4069`), and the te_only tests in (G) use `carries_codings` (`:3680-3683`). The Bodiless criterion asks to "assert whatever 1.13 actually delivers", and hyper 1.13 delivers a head as well as an outcome.

  **Fix:** for the `both` rows, also assert `carries_codings(&answer, &["gzip, chunked"])` and `answer.head.header_lines("content-length").next().is_none()`. Both REDs stay red either way; this only pins the property the comment claims.

- NEEDS-HUMAN [human] — **The brief's RED (b) recipe no longer reaches hyper 1.12.** This is informational and needs no rebuild. The brief says "apply the full patch, then `git checkout 359fbbe -- Cargo.lock`". The iteration-1 sign-off then raised the floor at `Cargo.toml:106` to `1.13.0`. With that floor, cargo quietly re-locks (`Updating hyper v1.12.0 -> v1.13.0`), so the leg runs **green**. With `--locked`, cargo refuses to resolve instead. I only got RED (b) after also reverting `Cargo.toml`. If `build-notes.md`, which I was not given, records RED (b) under the literal recipe, its red output cannot have come from that recipe. Please check that it says `Cargo.toml` was reverted too.

## Notes (not refutations)

- **Test names that no longer fit.**
  - `a_bodiless_answer_whose_framing_no_server_may_send_stays_refused` (`s3_client_smoke_verbs.rs:3822`), `an_answer_whose_framing_cannot_mark_its_end_is_refused_beside_its_status` (`:4005`) and the section header at `:4002` now contain `both` cases that are not refused. The brief allowed renaming names that assert "refused", and these were not renamed.
  - `…_keeps_its_status_and_is_not_streamed` (`:4173`) now contains cases that do stream (`:4222`, `:4227`). The brief forbade that rename and required the sibling case in the same test, so this is Plan's choice, not a builder slip.
- **C5 mutant timeout.** The mutant at `body.rs:457` sits in a hunk where the patch only edited a comment. Replacing `ObjectBody::read` with `Ok(Some(Default::default()))` produces empty pieces forever. The drain helpers (`read_all` at `s3_client_smoke_verbs.rs:370`, `assert_body_cut` at `:4350`) put a time limit on each piece but not on the loop, so the test hangs. That is how the existing harness already behaves, not something this diff introduced.
- **T4 batch review.** It reports "0 blocking", but its three passes used about 440–500 reasoning tokens each on a 74 KB diff, and it missed the first finding above. Don't lean on it as the "one deep, multi-pass review".

## What I tried to refute and could not

- **hyper citations.** I checked them against the registry source: the `Content-Length` drop at `role.rs:1168-1173` and the bodiless early returns at `:1311` and `:1315-1316`. A 1.12→1.13 diff of `role.rs` shows the drop is the only client-side parse change.
- **Lockfile.** The `Cargo.lock` hunk touches hyper only.
- **Other readers of `Content-Length`.** No other production code reads it. `declared` comes only from `Framing::of`, via `object_length` (`s3.rs:442-457`) and `answer.rs:581-593`.
- **A non-chunked coding beside a length.** It stays refused (`Untrusted { gzip, None }`).
- **An empty `Transfer-Encoding` value beside a length.** It stays refused.
- **Dead code.** `Untrusted { transfer_encoding: Some(_), content_length: Some(_) }` can no longer be built under hyper ≥ 1.13. That is harmless: the brief says no refusal code becomes dead, and that holds.
- **Draining the malformed `both headers` body** asserts a typed `Transport` error with `declared: None`. It is not an over-broad assertion.
- **#1165.** Not re-raised (the rubric treats deferrals as settled).
<!-- pdca:leaf-complete -->
