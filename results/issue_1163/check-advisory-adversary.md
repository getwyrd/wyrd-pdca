# Adversarial review — issue 1163 (iteration 4)

**Result: I could not refute the fix.** I reproduced RED (a), RED (b) and GREEN myself, in a scratch clone of the base with `--offline --locked`. One finding is about the verification recipe, not the fix.

- NEEDS-HUMAN [human] — **RED (b), as the brief words it, no longer goes red. The patch's floor bump at `Cargo.toml:106` (`hyper = "1.13.0"`) is the cause.** brief.md:16 and :43-44 say to apply the patch and then run `git checkout 359fbbe -- Cargo.lock`. I did exactly that.
  - With `cargo test --offline --locked`, cargo stops with "cannot update the lock file … because --locked was passed". Nothing compiles, so nothing goes red.
  - Without `--locked`, cargo prints "Updating hyper v1.12.0 -> v1.13.0" and relocks. The run is then GREEN. Online, it would pick the newest 1.x at or above 1.13.0.

  RED (b) does reproduce once `Cargo.toml:106` is also set back to `"1.10.1"`. Five tests then fail: `s3_client_nonconforming_responses.rs:732` twice, and `s3_client_smoke_verbs.rs:3876`, `:4277` and `:4150`. Only the `both` / `both headers` / `chunked-and-length-*` cases fail; every `gzip` case stays green. So the two-way test really does tell the hyper versions apart. But any claim that RED (b) was shown by reverting `Cargo.lock` alone is unwarranted. The human-decided posture (Check reproduces the REDs by hand) needs the corrected recipe: revert `Cargo.lock` **and** `Cargo.toml:106`. Note that the C4-verify row's "pass" in check-gates.json is green-only by design, so it does not cover this.
- **RED (a) and GREEN reproduce, and the tests run the production code.**
  - **RED (a):** base plus the `Cargo.lock` hunk alone. Two tests fail at `s3_client_nonconforming_responses.rs:728`, and three in smoke-verbs (base `:3848`, `:4149`, `:4059`). This matches the brief.
  - **GREEN:** the full patch with `cargo test -p wyrd-validate --no-fail-fast`. All 10 test binaries pass on hyper 1.13.0. C4-ci also ran both binaries under `hyper v1.13.0` (`gate-logs/C4-ci.log:3949`, `:4004`).
  - **Production path:** every case drives the real `S3Client` against raw scripted socket bytes, not a copy of the client's logic.
  - **Lockfile:** the `Cargo.lock` hunk contains only hyper.
- **I tried to show the rewritten tests could pass for the wrong reason. Could not.**
  - **Listing 200:** the `both` case uses a path that can succeed: `list_objects_v1` / `list_objects_v2` directly (`s3_client_smoke_verbs.rs:4098-4116`). `error_answer` was not widened. The case asserts the entries are `[("list/a", 7)]`, the status, the request id, and that the head has no `Content-Length`.
  - **Malformed GET body:** `FailsWhenDrained` goes through `assert_body_cut` (`:4374-4392`). It requires `Transport { declared: None, received == held }`, not just any error.
  - **Well-formed sibling:** the new case (`:4249`) requires the exact bytes as sent.
  - **Error body:** `Expect::Service` also compares the request id (`s3_client_nonconforming_responses.rs:741-757`).
  - Every one of these cases goes red under hyper 1.12 (see above).
- **I tried edge inputs against hyper 1.13's header drop and `Framing::of`. No failing case.** I checked them by reading hyper 1.13.0 `proto/h1/role.rs:1171-1173` and its decoder (`:1329-1351`), and `Framing::of` (`crates/validate/src/s3/response.rs:102-133`).
  - `Transfer-Encoding: gzip` beside a `Content-Length` is still refused, as `Untrusted { gzip, None }`. That matches the doc at `answer.rs:194-201`.
  - `chunked` beside several, or invalid, `Content-Length` lines reads as chunked. hyper removes every `Content-Length` line, as the `Head` doc at `answer.rs:75-76` says.
  - Still refused: a `204` with `Transfer-Encoding` plus `Content-Length: 0`, and a `304` to a PUT or DELETE with both headers.
  - An HTTP/1.0 response with both headers is a hyper parse error under both versions.
  - Response smuggling: each request gets a fresh connection, and the connector checks for bytes after the end (`wire.rs`). So accepting both headers cannot corrupt a later response.
- **Note, not a defect (deferred: #1165):** `crates/validate/src/s3/verbs.rs:201` still says "A `200` carries the object's size in its `Content-Length` … ([`Head::header`])".
  - A HEAD `200` that sends both headers is now an `Outcome::Success` (`s3_client_smoke_verbs.rs:3888`). Its `head.header("content-length")` is `None`, though the server sent the size. Before the patch, that answer was refused as `BodyFailure::Framing`.
  - The lost diagnosis is the tracked deferral, so by the rubric it is settled. I note the line only because it belongs to the same class of unqualified promise that the iteration-1 sign-off had qualified elsewhere. It does not justify another round by itself.
- **The C5 "fail" is not a refutation.**
  - **The timeout:** the TIMEOUT is on the mutant `ObjectBody::read → Ok(Some(Default::default()))` (`crates/validate/src/s3/body.rs:457`). Inside that function the diff changes only comments (`body.rs:473-481`). The mutant never ends a body, so the tests loop until the 300 s cap. The tests detect it by hanging; it does not survive.
  - **A now-vacuous check:** the `content_length: None` sub-pattern in `framing_of_no_body` (`answer.rs:558-559`) can no longer fail under hyper ≥ 1.13: when a `Transfer-Encoding` is present, the length is always gone. A mutant that drops it would survive as an equivalent mutant. It is harmless extra safety, and it fits the brief's "no code removal".

I tried to refute the evidence, the fix's edge cases and the reviewer's verdict. The only weak point is the RED (b) recipe above; the fix itself held.

<!-- pdca:leaf-complete -->
