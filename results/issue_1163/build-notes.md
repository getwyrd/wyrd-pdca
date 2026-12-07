# Build notes — issue 1163, iteration 4 (hyper 1.13: Transfer-Encoding overrides Content-Length)

Base: getwyrd/wyrd `origin/main` = `359fbbe78ffd1ebb6724c8b4f94818f5e5105e71`. I worked in the
worktree `$PDCA_WORKTREE`, where `git rev-parse HEAD` = 359fbbe. Old-side citations are on
`359fbbe`. "(patched :N)" is the line in the tree with `patch.diff` applied.
`patch.diff` sha256: `17feb9dc969ebf165165a55abd508f3c844a560e9d00d2d4a8e3b395127d56d0`.

## Starting point

I applied `iteration-v3/patch.diff` to 359fbbe unchanged (`git apply --check`, then `git apply`).
Sign-off §9 for iteration 4 says "one doc line, no other change". It names
`crates/validate/src/s3/answer.rs:126` (the iteration-3 tree's line; it is `:117` on 359fbbe),
asks for one more sweep of `answer.rs` for unqualified "as sent" promises, and says to touch
nothing else.

`git diff --no-index iteration-v3/patch.diff patch.diff` shows the whole delta: four doc comments
in `answer.rs`, plus the hunk-offset and blob-index lines that move with them. No code, test,
lockfile, manifest or other doc changes.

## The delta: four doc comments in `crates/validate/src/s3/answer.rs`

1. **The line sign-off named: `Head::header_lines`.** 359fbbe `:117`, iteration-3 tree `:126`,
   patched `:126-128`.
   - Before: "Every field line of header `name` (any case), its value as sent, in order."
   - After: "Every field line of header `name` (any case) the head keeps, its value as sent, in
     order: never a `Content-Length` sent beside a `Transfer-Encoding`, which hyper drops
     ([`Head`]); that the server sent both is not reported (deferred: #1165)."
   - This follows sign-off's instruction: the qualification `fields()` and the `Head` struct got
     in iteration 3 (patched `:136-137`, `:74-87`), plus the `deferred: #1165` marker that
     sign-off spelled out. The marker matters most here: `header_lines` is the accessor a #1165
     TE+CL detector would reach for first.
   - It is accurate. The patch's own tests already assert that `header_lines("content-length")`
     is empty on a TE+CL head: `as_chunked_alone` in `s3_client_smoke_verbs.rs` and
     `coding_alone` in the bodiless test (both unchanged since iteration 3).
2. **The sweep: `Head::header`.** 359fbbe `:103`, patched `:112`. "[`Head::header_lines`] gives
   every line as sent." becomes "… gives every line the head keeps, as sent." It is the same
   promise as item 1, made about `header_lines` from its sibling.
3. **The sweep: `Answer`.** 359fbbe `:138`, patched `:150-151`. "One answer, whole: its head as
   sent, and what …" becomes "… its head as sent, but a `Content-Length` hyper drops ([`Head`]),
   and what …". This uses the same form as the module-doc bullet the iteration-3 patch already
   carries (patched `:15-16`, "every header field line as sent but the `Content-Length` hyper
   drops ([`Head`])").
4. **The sweep: `BodyFailure::Framing`.** 359fbbe `:185-186`, patched `:201-202`. "The header
   values as sent, joined when repeated." becomes "The header values as sent, joined when
   repeated, but a `Content-Length` hyper drops ([`Head`]) is `None`."
   - This promise was false in a real case. A `Transfer-Encoding: gzip` sent with
     `Content-Length: 5` is still refused. Under 1.13 its `content_length` is `None`, though a
     length was sent. The iteration-3 adversary observed exactly that.
   - Why `None`: the `Framing` here is built by `Framing::of(response, self.get)` (patched
     `answer.rs:513`), from the same `HttpResponse` header map that `Head::of` reads (`:93-102`).
     So whatever hyper drops from the head is also missing from the refusal.

**Sweep result.** I grepped `answer.rs` for "as sent", "as it arrived", "every header",
"Every field", "filled in" and "as the server sent". Every other hit is either already qualified
or not a header promise:
- Module doc `:1-6`: lines 1-3 promise "its head as it arrived" and "nothing is filled in". The
  sentence the iteration-3 patch added at `:4-6` qualifies them ("One header field line the
  server sent is not reported …"). Dropping a line is also not "filling in".
- Module doc `:15-16`, `Head` `:74-87` and `fields()` `:136-137` were qualified in iteration 3.
- `Outcome::Success` "The body as sent" (`:162`) and `Outcome::Unreadable` "The body as sent"
  (`:182-183`) are about the body. A TE+CL body is read as chunked, which is what it is, so
  nothing is dropped from it.
- `Outcome::Error` "The status stays in the head as sent" (`:173`) is about the status, which is
  as sent.
- `:42-45` and `:463` ("nothing was sent") are about the request.

**Found outside `answer.rs`, deliberately not touched (sign-off: "touch nothing else").** Two
siblings of item 4 make the same "header values as sent" promise for the other two framing
refusals:
- `crates/validate/src/s3/response.rs` `Framing::Untrusted` (patched `:78`): "The header values
  as sent, joined when repeated."
- `crates/validate/src/s3/error.rs` `BodyError::Framing` (patched `:140`): "The two header
  values as sent, joined when repeated."

Under 1.13, a gzip+CL GET gets `content_length: None` in each. Both doc comments already say, a
sentence later, that hyper drops a `Content-Length` beside a `Transfer-Encoding`. So the reader is
told, but the "as sent" sentence itself is not qualified. If you want them to match item 4, it is
the same half-line in each: ", but a `Content-Length` hyper drops is `None`". I left them alone
because sign-off scoped this iteration to `answer.rs`.

## Falsifiability: commands and output (re-run on the final patch)

All runs are on 359fbbe, with one dependency graph apart from hyper. Logs are in
`$PDCA_SCRATCH/pdca-builder-1163-v4/`: `green.log`, `red-a.log`, `red-b.log`, `xtask-ci.log`,
`legs.out`. The driver script is `legs.sh` in the same directory. The final patch is saved there
as `full.patch`, and it is byte-identical to `patch.diff` (`cmp`). Every leg starts with
`git reset -q && git checkout -q -- .`. Each full-patch leg then runs `git apply full.patch` and
checks `git diff 359fbbe | cmp - full.patch`, which printed "cmp identical" each time.

There is no narrower runner. `cargo xtask` has no per-package test subcommand, so each cargo test
run is bounded with `timeout 2400`. The test command for both REDs is:
`timeout 2400 cargo test --locked -p wyrd-validate --no-fail-fast --test s3_client_nonconforming_responses --test s3_client_smoke_verbs`.

**GREEN: the full patch.** Command: `timeout 2400 cargo test --locked -p wyrd-validate --no-fail-fast`.
Result: **exit 0**, 236 tests:

| Binary | Passed |
|---|---|
| lib | 7 |
| capability_matrix | 30 |
| capability_matrix_required | 42 |
| cli_surface | 21 |
| payload_and_sizes | 26 |
| nonconforming | **28/28** |
| roundtrip | 15 |
| smoke_verbs | **55/55** |
| upload_peers | 12 |

**RED (a): hyper bumped, old expectations.** Steps: `git apply --include=Cargo.lock full.patch`.
`git status --short` then showed only ` M Cargo.lock`. Then the test command. Result:
**exit 101** (`red-a.log`).
```
test a_get_whose_length_disagrees_with_its_declaration_is_a_body_error ... FAILED
test an_error_body_whose_length_disagrees_with_its_declaration_is_unreadable ... FAILED
  panicked at crates/validate/tests/s3_client_nonconforming_responses.rs:728:9   (both)
RED   chunked-and-length-{over,under,agreeing} [GET]: accepted as a 12293-byte object of 12293
RED   chunked-and-length-{agreeing,over,under} [GET|PUT|DELETE]: expected Unreadable { status: 503, … },
      got Err(Service { status: 503, code: Code("SlowDown"), message: Some("Please reduce your request rate."), … })
test result: FAILED. 26 passed; 2 failed
test a_bodiless_answer_whose_framing_no_server_may_send_stays_refused ... FAILED
  (:3848  left: Error { code: NoBody, message: None }
         right: BodyFailed(Framing { transfer_encoding: Some("gzip, chunked"), content_length: Some("5") }))
test a_get_2xx_whose_framing_cannot_mark_the_objects_end_keeps_its_status_and_is_not_streamed ... FAILED
  (:4149 "Range 206 Partial Content both headers: streamed, declaring None, where a cut could read as the end")
test an_answer_whose_framing_cannot_mark_its_end_is_refused_beside_its_status ... FAILED
  (:4059 "6 case(s) not refused as they must be", e.g. "Range 403 Forbidden both: expected
   BodyFailed(Framing { … Some("72") }), got Ok(Answer { … })")
test result: FAILED. 52 passed; 3 failed
```
`grep -c '^RED '` = 12. That is the #1159 failure at `:728`, plus (i), (ii) and (iii).

**RED (b): new expectations, hyper reverted. Revert BOTH `Cargo.lock` and `Cargo.toml`.** The
iteration-1 sign-off raised the hyper floor to `1.13.0` (patched `Cargo.toml:106`). So the brief's
literal step, `git checkout 359fbbe -- Cargo.lock` alone, cannot give hyper 1.12:
- with `--locked`, cargo refuses to update the lock;
- without it, cargo re-resolves hyper to 1.13.0 and the tests go green. The iteration-3
  adversary confirmed both.

**For Check: reproduce RED (b) with `git checkout 359fbbe -- Cargo.lock Cargo.toml`.** That
reverts exactly the hyper delta, since the patch's `Cargo.toml` change is only the hyper floor
and its comment.

Steps: `git apply full.patch` (cmp identical), then `git checkout 359fbbe -- Cargo.lock
Cargo.toml`. After that, `Cargo.toml:104` read `hyper = { version = "1.10.1", … }` and
`Cargo.lock:1702` read `version = "1.12.0"`. Then the test command. Result: **exit 101**
(`red-b.log`).
```
RED   chunked-and-length-over [GET]: expected success, got Body(Framing { transfer_encoding: Some("chunked"), content_length: Some("13293") })
RED   chunked-and-length-under [GET]: … Some("11293") ; agreeing [GET]: … Some("12293")
RED   chunked-and-length-* [GET|PUT|DELETE]: expected Service { status: 503, code: Code("SlowDown"),
      message: Some("Please reduce your request rate."), request_id: Some("853-…") }, got Err(Unreadable { … })   (9 lines)
  panicked at s3_client_nonconforming_responses.rs:732:9 (both tests)
test result: FAILED. 26 passed; 2 failed
a_bodiless_answer_whose_framing_no_server_may_send_is_refused_unless_a_coding_overrides_its_length FAILED
  (patched :3876  left: BodyFailed(Framing { "gzip, chunked", "5" })  right: Error { NoBody })
a_get_2xx_whose_framing_cannot_mark_the_objects_end_keeps_its_status_and_is_not_streamed FAILED
  (patched :4277 "Range 206 Partial Content both headers: refused, where it streams:
   Framing { transfer_encoding: Some("chunked"), content_length: Some("17") }")
an_unknown_coding_is_refused_beside_the_answers_status_and_both_headers_read_as_chunked FAILED
  (patched :4150 "6 case(s) not read as they must be": Range/IfNoneMatch 403 both → got a head
   with ("content-length", …); ListV2/ListV1 200 OK both → got Err(Page { … }) where the listing was expected)
test result: FAILED. 52 passed; 3 failed
```
`grep -c '^RED '` = 12. The same five tests fail, in the expected direction.

These results match iteration 3 line for line. The four comments changed in this iteration are
not compiled into any behaviour, so the same outcome is expected. I re-ran the legs anyway so the
record is against this exact patch.

**hyper #4270** ("final body chunk shorter than content-length") moves no case. RED (a) on hyper
1.13 with the base tests fails only the five TE+CL tests. Every other case in those two binaries
passes, and GREEN passes all nine binaries.

## Gate

`./engine/xtask.sh ci` is the project's gate runner. It `exec`s `cargo xtask ci` in
`$PDCA_WORKTREE`. I ran it on the final tree under `timeout 5400` (log: `xtask-ci.log`).

Result: **exit 0, `xtask ci: all checks passed`**. Afterwards, `git diff 359fbbe | cmp - full.patch`
was identical. The log records these steps, in order:
- prose gates: `lint_docs: OK` and `render_site: link audit OK`;
- gitlink, unsafe and blackbox guards;
- `cargo fmt --all -- --check`;
- `cargo clippy --workspace --exclude wyrd-dst --all-targets`;
- the workspace tests, including nonconforming **28/28** and smoke_verbs **55/55**: 239
  `test result: ok`, and none not ok;
- `cargo-machete`: no unused dependencies;
- `cargo deny --offline check`: advisories, bans, licenses and sources all ok. The all-features
  advisories run is ok, and so is the all-features licenses/bans/sources run;
- `xtask conformance`, then the statics and deploy guards;
- `cargo clippy -p wyrd-dst (--cfg madsim)`, then the DST tests.

xtask creates a docs render directory under `$PDCA_SCRATCH`. I left it, together with my logs and
`legs.sh` in `$PDCA_SCRATCH/pdca-builder-1163-v4/`, for the harness to reclaim, per its
filesystem rule.

## Commit-readiness

- `cargo fmt --all -- --check`: clean (`FMT_OK`). The edits are doc comments only, and every added
  line is ≤ 100 columns, the width the file already uses.
- `typos crates/validate/src/s3/answer.rs`: exit 0.
- The target's pre-commit (`.pre-commit-config.yaml`) has only secret guards:
  `forbid-machine-local-files`, plus gitleaks on the diff and on the staged blobs.
  - The patch touches no forbidden path.
  - `gitleaks stdin --redact < full.patch`: "no leaks found".
- `Cargo.lock` hunk (unchanged since iteration 3): exactly 10× `- "hyper 1.12.0"` /
  `+ "hyper 1.13.0"`, plus one `version` line and one `checksum` line. Nothing else moves.
- The intra-doc links `[`Head`]` added in items 3 and 4 resolve in-module (`Head` is at
  patched `:81`).

## Carried over from iterations 1–3 (unchanged)

The rest of the patch is byte-identical to `iteration-v3/patch.diff`:
- `Cargo.lock`: hyper 1.12.0 → 1.13.0 only. I applied it by hand, because
  `cargo update -p hyper --precise 1.13.0` is ambiguous with hyper 0.14.32 also in the lock. The
  `@1.12.0` form also moves `windows-sys`, which the brief forbids.
- `Cargo.toml`: hyper floor 1.13.0 (patched `:106`), per the `:102` floors convention.
- Docs:
  - `s3.rs`, `response.rs`, `error.rs`, `body.rs`, `wire.rs`, `answer.rs` (the `Head` struct,
    `fields()` and `framing_of_no_body`) and `05-building-block-view.md:307` cite RFC 9112 §6.3
    completely, including "ought to be handled as an error".
  - Each says hyper drops the `Content-Length`, and each carries `deferred: #1165`.
- Tests: every TE+CL case is kept with its fixture bytes. Two tests and one section header are
  renamed, as recorded in iteration 3. Expectations follow the brief's Success criterion:
  - chunked-and-length GETs → `Accepted`;
  - error bodies → the `Service` error;
  - the 403 `both` → `AccessDenied`, with a head assertion;
  - the listing 200 `both` → `Ok(Listing)` `[("list/a", 7)]`;
  - the malformed `both headers` body fails when drained, and the well-formed sibling streams;
  - the bodiless `both` → the `te_only`-shaped outcome, with a head assertion.
- Dead code: none. `response.rs:110` `_ => untrusted()` still catches the other refusals.
- C5 mutants: the timeout comes from `ObjectBody::read → Ok(Some(Default::default()))`. That
  mutant spins every drain loop forever, so it is a timeout and not a survivor (see iteration-3
  notes). This iteration does not touch `body.rs`, so the mutant is not in this delta.

## Refute-your-own-test

- **(a) Genuine red?** Yes, in both directions, re-run on this exact patch.
  - Hyper bumped with the old expectations: the five TE+CL tests fail (the 12 `:728` cases, plus
    (i)–(iii)).
  - New expectations with hyper reverted (`Cargo.lock` and `Cargo.toml`): the same five fail.
  - This iteration's own change is doc-only. No test can go red or green on a comment, and none
    is claimed to.
- **(b) Production path?** Yes.
  - Every case drives the production `S3Client` over the real hyper connector (`s3/wire.rs`),
    against a loopback endpoint that writes the scripted bytes.
  - The head assertions read the production `Head` (`Head::of`, `answer.rs:93-102`).
  - The `header_lines` behaviour that item 1 now documents is the one those assertions pin
    (`header_lines("content-length").next().is_none()`).
- **(c) Fixture includes the fault?** Yes. Every `both` fixture puts both `Transfer-Encoding` and
  `Content-Length` on the wire.
  - RED (b) shows that under 1.12 the client receives both: `("content-length", …)` is in the
    head, and the refusals carry `content_length: Some("5")` / `Some("17")` / `Some("72")`.
  - GREEN shows hyper 1.13 drops it.

## Judgement calls for sign-off

1. **Wording of item 1.** "… the head keeps, its value as sent, in order: never a
   `Content-Length` sent beside a `Transfer-Encoding`, which hyper drops ([`Head`]); that the
   server sent both is not reported (deferred: #1165)." That is three lines rather than one.
   Sign-off asked for the `fields()`/`Head` qualification plus the `deferred: #1165` marker, and
   that would not fit on one line.
2. **Sweep scope.** I qualified three more "as sent" header promises in `answer.rs` (items 2–4),
   as sign-off asked. I left the two identical siblings in `response.rs:78` and `error.rs:140`
   unqualified because of "touch nothing else". They are listed above if you want them in this PR.
