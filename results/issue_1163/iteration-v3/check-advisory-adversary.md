# Adversarial review — issue 1163 (hyper 1.13: Transfer-Encoding overrides Content-Length)

I re-ran all three legs of the proof on a scratch clone of the target's base, with `--offline`, using the toolchain pinned at 1.96.0. I could not refute the fix. It is a lockfile bump plus doc and test-expectation changes, and the tests exercise the production `S3Client` over raw scripted bytes. There are two findings. The first is that the RED (b) recipe in the brief no longer reproduces, because the patch raises the `Cargo.toml` floor. The second is one header-promise doc that was not qualified.

## Findings

- NEEDS-HUMAN [human] — **The brief's RED (b) recipe now goes GREEN.** The patch raises the floor to `hyper = { version = "1.13.0", … }` at `Cargo.toml:106` (an iteration-1 sign-off item). After that, "apply the patch, then `git checkout 359fbbe -- Cargo.lock`" no longer tests hyper 1.12. I ran exactly that, and cargo printed `Locking 1 package to latest compatible version` / `Updating hyper v1.12.0 -> v1.13.0`. It then passed `s3_client_nonconforming_responses` 28/28 and `s3_client_smoke_verbs` 55/55. With `--locked` the command fails on the lockfile instead, so neither variant produces a test RED. The real RED (b) needs `git checkout 359fbbe -- Cargo.lock Cargo.toml`. With that, I got 5 failing tests, each for the right reason:
  - `chunked-and-length-*` expected success and got `Body(Framing{chunked, Some("13293"|"11293"|"12293")})`.
  - 9 error-body cases expected `Service{503,SlowDown,…,request_id}` and got `Unreadable`.
  - The bodiless test fails at `s3_client_smoke_verbs.rs:3876`.
  - `Range 206 … both headers` fails with "refused, where it streams" at `:4277`.
  - The 6 `both` cases fail at `:4150`, including `ListV2/ListV1 200 OK both` (a `Page` error where the listing was expected).

  So the fix holds, but the recorded evidence needs checking. If `build-notes.md` (withheld from me) records RED (b) with the `Cargo.lock`-only revert, that record does not show a RED. Whoever reproduces it by hand at sign-off, per the brief's Verification posture, must revert `Cargo.toml` too.

- NEEDS-HUMAN [impl] — **One header promise was not qualified.** `crates/validate/src/s3/answer.rs:126` documents `Head::header_lines` as "Every field line of header `name` (any case), its value as sent, in order." The iteration-1 sign-off asked to qualify every promise of header lines "as sent". The patch did that for `fields()` (`answer.rs:134`) and the `Head` struct (`:74-87`), but not here. Concrete case: a 403 sent with `Transfer-Encoding: chunked` and `Content-Length: 72`. `header_lines("content-length")` returns nothing, and the patch's own tests assert exactly that (`s3_client_smoke_verbs.rs:4089-4092` `as_chunked_alone`, `:3852-3856` `coding_alone`). This is a public accessor, and #1165 is the obvious caller that would try it to detect TE+CL. The fix is a one-line doc qualification ("…as sent, but a `Content-Length` hyper drops beside a `Transfer-Encoding` ([`Head`])").

## Refutation attempts that failed (no action)

- **RED (a): reproduced.** I applied only the patch's `Cargo.lock` hunk to the base and ran `cargo test -p wyrd-validate --no-fail-fast` with the old tests:
  - The 12 `chunked-and-length-*` cases fail at `s3_client_nonconforming_responses.rs:728`, matching #1159.
  - The three smoke-verbs tests from the brief, (i)–(iii), fail at `:3848`, `:4149` and `:4059`.
  - No other binary moved: `capability_matrix*`, `cli_surface`, `payload_and_sizes`, `s3_client_roundtrip` and `s3_client_upload_peers` all stayed green. So hyper #4270 changes no case, as Plan predicted.
- **GREEN: reproduced.** On the full patch, every `wyrd-validate` binary passes (28 and 55 in the two target suites).
- **The hyper citations are correct.** In `hyper-1.13.0/src/proto/h1/role.rs`, lines 1168-1173 are the removal of `CONTENT_LENGTH` inside `impl Http1Transaction for Client::parse`. Diffing the client parse loop against 1.12.0 shows that block is the only change there. Lines 1311-1316 are the 204/304/HEAD → `DecodedLength::ZERO` path. The `Cargo.lock` hunk touches hyper and nothing else: 10 dependent references plus the package entry and its checksum.
- **The tests are not tautologies.** Every case goes through the production client against an `Endpoint` that sends raw bytes. Each new assertion is specific:
  - `assert_body_cut(…, None, …)` at `:4267` requires `BodyError::Transport{declared: None, received: 0, detail≠""}`, not just any error.
  - `Read::Whole` at `:4271` requires the exact bytes and `content_length() == None`.
  - The listing check at `:4110` requires exactly `[("list/a", 7)]`, `status == 200`, request id `framing`, and a head with no `Content-Length`.

  These head checks also catch a client-side regression. If `Framing::of` were loosened to accept TE+CL while hyper still delivered the `Content-Length`, the outcome assertions would pass, but `as_chunked_alone` and `coding_alone` would go red.
- **The fixture bytes are kept.** `chunked-and-length-*` at `nonconforming_responses.rs:1332` and `:2143`, `both` at `smoke_verbs.rs:4061-4071`, `both headers` at `:4222-4225` with the raw `sent` bytes, and the bodiless `both` at `:3830-3833` are all unchanged. The new well-formed sibling is at `:4249`.
- **Other boundary inputs behave as the docs say.**
  - `Transfer-Encoding: gzip` with `Content-Length: 5` is still refused, now with `content_length: None`.
  - `Transfer-Encoding: chunked` with `Content-Length: five` is now accepted as chunked, and the docs qualify for this (`answer.rs:543-545` "with no `Transfer-Encoding`"; `error.rs:139-144` "Not a `Content-Length` beside…").
  - On HTTP/1.0, TE+CL is still a hyper parse error (`role.rs:1334`), unchanged from 1.12.
  - In `framing_of_no_body` (`answer.rs:547`), the `content_length: None` sub-pattern can no longer fail to match when a TE is present. That is harmless and defensive, not dead refusal code.
- **Settled by the deferral, so not raised.** A GET `200` with `Transfer-Encoding: chunked`, `Content-Length: 5` and body `0\r\n\r\n` is now reported as a clean empty object. That is the "shorter object" the strict-reading invariant forbids. But it is the lost RFC 9112 §6.1/§6.3 diagnosis that the patch marks `deferred: #1165` (`response.rs:73-85`, `s3.rs:20-35`), and per the rubric a deferral is resolved for review.
- **The C5 "fail" is a timeout, not a surviving mutant.** The mutant `ObjectBody::read → Ok(Some(Default::default()))` sits at `body.rs:457`, in the diff only because a comment in it changed. It makes `next_piece` return immediately, forever. `read_all` (`s3_client_smoke_verbs.rs:370`) and `assert_body_cut` (`:4374`) then spin without ever yielding, and the per-piece `bounded` timeout cannot fire on a future that is never pending. A hang means the tests caught the mutant, so there is no coverage hole. The helpers that behave this way predate the patch, and this gate result should not count against this diff.
- **`matrix.rs` is out of reach.** `head_matches_the_object` (`matrix.rs:1227`) would see `content_length: None` for a HEAD sent with TE+CL. But matrix `Response`s are built only by tests today (`capability_matrix_required.rs`), not from the S3 client, so this diff cannot reach it.

<!-- pdca:leaf-complete -->
