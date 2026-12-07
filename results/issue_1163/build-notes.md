# Build notes — issue 1163, iteration 2 (hyper 1.13: Transfer-Encoding overrides Content-Length)

Base: getwyrd/wyrd `origin/main` = `359fbbe78ffd1ebb6724c8b4f94818f5e5105e71` (worktree
`$PDCA_WORKTREE`, `git rev-parse HEAD` = 359fbbe). Old-side citations are on `359fbbe`. "(patched
:N)" means the line in the tree with `patch.diff` applied.

## What iteration 2 changes, per the sign-off carry-forward

I re-applied iteration 1's patch unchanged (`git apply iteration-v1/patch.diff` on 359fbbe), as
the sign-off asked ("Keep the fix"), then made the four corrections below. Everything else from
iteration 1 still holds; it is restated briefly further down.

### (1) Grammar: "So are … / So is …" again refers to "refused"
- `crates/validate/src/s3.rs:23-28` (patched :23-33): the list of refused framings is now
  followed directly by "So are bytes after the end the framing marks, …, with the SDK's diagnostic
  kept." The TE+CL sentence comes **after** that, so "So are" points back to "is refused" again.
- `docs/design/architecture/05-building-block-view.md:307`: same fix. The "So is anything the
  endpoint sends after the end …" sentence now follows the refused-framings list again. The new
  TE+CL sentence comes after it ("… if it has reached the client by the time the body's end is
  read. One framing a sender must not send is not reported: …").

### (2) Reported head: "every header field line as sent" qualified, and asserted
hyper 1.13 removes every `Content-Length` from a head that carries a `Transfer-Encoding`
(`hyper-1.13.0/src/proto/h1/role.rs:1169-1173`). `Head::of` reads that `HeaderMap`
(`crates/validate/src/s3/answer.rs:84-93`), so the line never reaches the client. I qualified
each promise:
- `answer.rs:1-4` (patched :1-6), the module invariant: added "One header field line the server
  sent is not reported: a `Content-Length` beside a `Transfer-Encoding`, which hyper drops from the
  head before the client reads it ([`Head`])." I left "nothing is filled in" alone; it is still
  true, because a line is dropped, not invented.
- `answer.rs:13` (patched :15-17): "every header field line as sent but the `Content-Length`
  hyper drops ([`Head`])". I re-wrapped the rest of that bullet, which needed no other change.
- `answer.rs:71` (patched :74-78): the `Head` doc names the exception, cites hyper 1.13.0
  `role.rs:1169-1173` and RFC 9112 §6.3, and adds `deferred: #1165`.
- `answer.rs:76-77` (patched :83-85): the `fields` doc now says "Every header field line hyper
  keeps (all but a `Content-Length` beside a `Transfer-Encoding`)".
- `answer.rs:125` (patched :133-134): the same qualification on `Head::fields()`.
- `s3_client_smoke_verbs.rs:47` (patched :48-49): "(H) … keeps its status, every header line
  hyper keeps, …". I also qualified `s3_client_smoke_verbs.rs:5` (patched :4-6), which makes the
  same promise ("every header field line").
- `05-building-block-view.md:307`: "every header field line as sent (a repeated header is never
  read as one of its lines) but a `Content-Length` beside a `Transfer-Encoding`, which hyper
  drops".
- Also `crates/validate/src/s3.rs:49-50` (patched :51-53), which the sign-off did not list but
  makes the same promise ("Each reports the head as the server sent it, every header field line
  included"). It is now qualified the same way. Lines I left as they are: `answer.rs:138` (patched :147) "One
  answer, whole: its head as sent", whose `Head` type carries the exception, and the
  per-value "as sent" phrases (`answer.rs:103,117`), which describe each value's bytes, and those
  are unchanged.
- **Assertion** (sign-off item 2) in `an_answer_whose_framing_cannot_mark_its_end_is_refused_beside_its_status`
  (old `s3_client_smoke_verbs.rs:3987`; patched closure at :4066-4069). For every `both` case
  it now asserts `head.header_lines("content-length").next().is_none()`, together with
  `head.header("transfer-encoding") == Some("chunked")`. That covers the four 403 `Answer`s
  (patched :4112 guard) and the two listing-200 pages (patched :4092, on `listing.pages[0]`,
  which is a `Head`, `crates/validate/src/s3/document.rs:33`). `Head` is added to the test's
  import (patched :143-145; it is re-exported at `crates/validate/src/s3.rs:91`). The failure
  message for a `both` case now says what the head should look like (patched :4070,
  :4097-4100, :4117-4121). Before this, a header mismatch printed "expected Error{…} got …
  Error{…}", which was confusing.
  - **Probe that the assertion binds** (on GREEN, hyper 1.13): I temporarily inverted it
    to `.is_some()`, and the test went red with `6 case(s) not read as they must be`, one per
    `both` case. Each failure shows `fields: [("x-amz-request-id", …), ("transfer-encoding",
    "chunked")]`, so all six are evaluated and the head really has no `content-length`. I
    reverted the probe and restored the file byte-for-byte from the saved patch.

### (3) hyper floor raised to 1.13.0
- `Cargo.toml:104` (patched :106): `hyper = { version = "1.13.0", … }`, per the convention at
  `Cargo.toml:102` ("Floors: the versions Cargo.lock resolves").
- `Cargo.toml:102` (patched :102-104): one added sentence says why this floor matters now:
  "hyper's, 1.13.0, is also the first that drops a `Content-Length` sent beside a
  `Transfer-Encoding` (hyperium/hyper#4264), as the client's reading of response framing assumes
  (`crates/validate/src/s3/response.rs`, #1163)." I checked that 1.12.0 is not the first:
  `hyper-1.12.0/src/proto/h1/role.rs` has no client-side `CONTENT_LENGTH` removal. Its only
  `headers.remove(header::CONTENT_LENGTH)` calls are on the server side, at :286 and :1462.
- `cargo metadata --locked` accepts the lock unchanged with the new requirement (`LOCKED_OK`).
  Cargo.lock does not record requirements, so the lock hunk is still hyper-only.
- **Consequence for RED (b):** see "Falsifiability" below. With the floor at 1.13.0, the
  brief's literal RED (b) step, `git checkout 359fbbe -- Cargo.lock` alone, cannot resolve hyper
  1.12. So the hyper revert must be `git checkout 359fbbe -- Cargo.lock Cargo.toml`.

### (4) Lost TE+CL diagnosis: `deferred: #1165`, and a complete RFC 9112 §6.3 citation
- `Framing::Untrusted` (`crates/validate/src/s3/response.rs:73-78`, patched :73-83): this
  restores the wording "a `Transfer-Encoding` other than exactly `chunked`", which iteration 1
  had needlessly changed to "exactly one `chunked`". It then adds a paragraph: "Not a
  `Content-Length` beside a `Transfer-Encoding`, though RFC 9112 §6.2 forbids sending both: §6.3
  has the `Transfer-Encoding` override the `Content-Length`, and says such a message 'ought to be
  handled as an error', but hyper drops the `Content-Length` … The response is framed by its
  `Transfer-Encoding` alone, and the client does not report that the server sent both
  (deferred: #1165)."
- `s3.rs` module doc (patched :28-33): "One framing a sender must not send is not reported: a
  `Content-Length` beside a `Transfer-Encoding` (RFC 9112 §6.2). RFC 9112 §6.3 has the
  `Transfer-Encoding` override the `Content-Length`, and says such a message 'ought to be handled
  as an error'; hyper (from 1.13) drops the `Content-Length` … (deferred: #1165)". The same
  sentence is in `05-building-block-view.md:307`. So both docs now say plainly that the validator
  no longer reports this violation. That qualifies the strictness promise just above it
  (`s3.rs:18-20`, and the doc's "never reported as a clean S3 error, a success, or a shorter
  object (#853)").
- Every other place iteration 1 cited §6.3 only for the override now also says that §6.3 says to
  handle such a message as an error, and carries `deferred: #1165`:
  - `error.rs:139-142` (patched :139-144, `BodyError::Framing`);
  - `answer.rs:181-186` (patched :189-198, `BodyFailure::Framing`);
  - `answer.rs:527-529` (patched :539-545, `framing_of_no_body`);
  - `body.rs:473-474` (patched :473-478);
  - the two test module docs (`s3_client_nonconforming_responses.rs`, patched :19-22;
    `s3_client_smoke_verbs.rs`, patched :58-63);
  - the case comment of (i) (patched :4024-4028).
- **Section number.** The sign-off text says "RFC 9112 §6.1" for the sender's violation. I cite
  §6.2 for the prohibition ("A sender MUST NOT send a Content-Length header field in any message
  that contains a Transfer-Encoding header field" is in §6.2 Content-Length), as the base already
  did (`response.rs:74`, `answer.rs:528`, `error.rs:140`). §6.1 discusses the same case (why TE
  overrides CL, and the smuggling risk), so either citation is defensible. Flagging it in case
  the human wants §6.1 instead.
- I chose the in-doc form `(deferred: #1165)` rather than a separate `// deferred: #1165` line,
  so the deferral shows in rustdoc. Each marker sits on one line, so a grep for
  `deferred: #1165` finds all of them: 11 added lines in the patch.

### Body.rs wording fix (found while redoing (4))
Iteration 1's `body.rs` comment said "One framed both ways does, as chunked". Only a *chunked*
TE beside a CL gets there. A `gzip` TE beside a CL arrives as `gzip` alone and is refused before
streaming. So the comment now reads "One chunked that also declares a length does, as chunked"
(patched :474-475).

## Carried over from iteration 1 (unchanged in substance)

- **Cargo.lock:** hyper 1.12.0 → 1.13.0 only: 10 `"hyper 1.x"` dependency refs, plus the
  package's `version` and `checksum` (`Cargo.lock:1702,1704`). This is hand-applied because
  `cargo update -p hyper --precise 1.13.0` is ambiguous (hyper 0.14.32 is also in the lock). Re-run
  this cycle on base: `cargo update -p hyper@1.12.0 --precise 1.13.0` moves hyper **and** switches
  `windows-sys 0.61.2 → 0.52.0` in four dependents (16 +/- lines instead of 12), which the brief
  forbids. hyper 1.13.0 adds no dependency.
- **Tests:** iteration 1's case rewrites stand. Cases, names and fixture bytes are kept.
  - `chunked-and-length-*` → `Expect::Service{503, SlowDown, …}` (error bodies; `mismatch`
    compares the whole `S3Error::Service`, request id included) and `Expect::Accepted{object}`
    (GET).
  - (i) The 403 `both` → `AccessDenied` `Answer`, with status and request id. The listing 200
    `both` → `Ok(Listing)` through `list_objects_v1`/`v2`, entries `[("list/a", 7)]`, one page,
    status 200, request id `framing`. ListV1 is served `listing_v1`; this is the one fixture
    change, which the brief's Listing bullet requires.
  - (ii) `"both headers"` keeps its raw body and must **fail when drained**
    (`assert_body_cut(&mut body, None, …)`, the helper the test at `:4160` uses). The new sibling
    `"both headers, well-formed chunks"` streams the whole object.
  - (iii) The bodiless `both` → the `te_only` outcome on the same request: `Error{NoBody}` on
    the 304 to a GET, `Success{empty}` on the HEAD 200. None of the (iii) cases passed unchanged
    under 1.13.
- **Dead code:** none. `response.rs:110` `_ => untrusted()` still catches repeated or
  non-`chunked` codings, and (`[]`, false) a malformed `Content-Length`. The `content_length`
  field is still filled by a 204's or a malformed `Content-Length`. Nothing was removed, and
  `Framing::of` is unchanged (out of scope).
- **Renames:** none. Every test whose name says "refused" still holds refused cases (gzip;
  not_a_length / 204 te_only; no framing / gzip). The brief allows these renames but does not
  require them.

## Repro: hyper #4270 ("final body chunk shorter than content-length")
Under hyper 1.13 with the **base** tests (RED (a) state), I ran the whole
`cargo test --locked -p wyrd-validate --no-fail-fast`. Only the five TE+CL tests fail. The rest
pass: lib 7, capability_matrix 30, capability_matrix_required 42, cli_surface 21,
payload_and_sizes 26, nonconforming 26/28, roundtrip 15, smoke_verbs 52/55, upload_peers 12.
#4270 moves no case.

## Falsifiability — commands and output (all on 359fbbe, one dependency graph apart from hyper)

Scratch logs are under `$PDCA_SCRATCH/pdca-builder-1163-logs/`. The full patch was saved there
as `full.patch` (`git diff 359fbbe`, byte-identical to `patch.diff`).

**RED (a): hyper bumped, old expectations.** `git checkout -- .` then
`git apply --include=Cargo.lock full.patch` (only `Cargo.lock` modified), then
`timeout 1500 cargo test --locked -p wyrd-validate --no-fail-fast --test s3_client_nonconforming_responses --test s3_client_smoke_verbs`
→ **exit 101**.
```
test a_get_whose_length_disagrees_with_its_declaration_is_a_body_error ... FAILED
test an_error_body_whose_length_disagrees_with_its_declaration_is_unreadable ... FAILED
RED   chunked-and-length-{over,under,agreeing} [GET]: accepted as a 12293-byte object of 12293
RED   chunked-and-length-{agreeing,over,under} [GET|PUT|DELETE]: expected Unreadable { status: 503, … },
      got Err(Service { status: 503, code: Code("SlowDown"), message: Some("Please reduce your request rate."), … })
  panicked at crates/validate/tests/s3_client_nonconforming_responses.rs:728:9   (both tests)
test result: FAILED. 26 passed; 2 failed
test a_bodiless_answer_whose_framing_no_server_may_send_stays_refused ... FAILED
  (:3848  left: Error { code: NoBody, message: None }
         right: BodyFailed(Framing { transfer_encoding: Some("gzip, chunked"), content_length: Some("5") }))
test a_get_2xx_whose_framing_cannot_mark_the_objects_end_keeps_its_status_and_is_not_streamed ... FAILED
  (:4149 "Range 206 Partial Content both headers: streamed, declaring None, where a cut could read as the end")
test an_answer_whose_framing_cannot_mark_its_end_is_refused_beside_its_status ... FAILED   (:4059)
test result: FAILED. 52 passed; 3 failed
```
`grep -c '^RED '` = 12: the #1159 failure at `:728`, plus (i), (ii) and (iii).

**RED (b): new expectations, hyper reverted.** `git checkout -- .`, `git apply full.patch`
(`git diff 359fbbe | cmp - full.patch` → identical).
- *Literal brief step* `git checkout 359fbbe -- Cargo.lock` (hyper `1.12.0`, `Cargo.toml` still
  says `1.13.0`), same test command → **exit 101**, but not from a test: `error: cannot update
  the lock file … because --locked was passed to prevent this`. Without `--locked`, cargo
  would re-resolve hyper to ≥ 1.13.0 and the run would no longer be on hyper 1.12. This is the
  direct effect of sign-off item (3).
- *Hyper delta fully reverted* `git checkout 359fbbe -- Cargo.toml` as well (so `hyper =
  "1.10.1"`, lock at 1.12.0; the only other `Cargo.toml` change is the comment). Same test
  command → **exit 101**:
```
RED   chunked-and-length-over [GET]: expected success, got Body(Framing { transfer_encoding: Some("chunked"), content_length: Some("13293") })
RED   chunked-and-length-under [GET]: … Some("11293") }) ; agreeing [GET]: … Some("12293") })
RED   chunked-and-length-* [GET|PUT|DELETE]: expected Service { status: 503, code: Code("SlowDown"), … },
      got Err(Unreadable { status: 503, … detail: "response error: wyrd-validate response guard …" })   (9 lines)
  panicked at s3_client_nonconforming_responses.rs:732:9 (both tests)
test result: FAILED. 26 passed; 2 failed
a_bodiless_… FAILED (patched :3866  left: BodyFailed(Framing { "gzip, chunked", "5" })  right: Error { NoBody })
a_get_2xx_… FAILED (patched :4253 "Range 206 Partial Content both headers: refused, where it streams:
    Framing { transfer_encoding: Some("chunked"), content_length: Some("17") }")
an_answer_… FAILED (patched :4127) "6 case(s) not read as they must be", e.g.
    Range 403 Forbidden both: expected Error { AccessDenied … } under a head with `Transfer-Encoding: chunked`
    and no length, got Ok(Answer { head: Head { status: 403, fields: [("x-amz-request-id", …),
    ("transfer-encoding", "chunked"), ("content-length", "72")] }, outcome: BodyFailed(Framing { … }) })
test result: FAILED. 52 passed; 3 failed
```
Under 1.12 the heads carry `("content-length", "72")` (and `"440"`/`"435"` on the listing pages).
That is what the new item-(2) assertion rejects.
**Check should reproduce RED (b) with `git checkout 359fbbe -- Cargo.lock Cargo.toml`.**

**GREEN: full patch.** `git apply full.patch` restored (cmp identical), then
`timeout 2400 cargo test --locked -p wyrd-validate --no-fail-fast` → **exit 0**: lib 7,
capability_matrix 30, capability_matrix_required 42, cli_surface 21, payload_and_sizes 26,
nonconforming **28/28**, roundtrip 15, smoke_verbs **55/55**, upload_peers 12 (236 tests).
`./engine/xtask.sh ci` (the project's gate runner, `cargo xtask ci` in `$PDCA_WORKTREE`) →
see "Gate" below.

## Commit-readiness
- `cargo fmt --all -- --check` → clean (`FMT_OK`), after `cargo fmt --all`.
- The target's pre-commit (`.pre-commit-config.yaml`) is a secret guard only:
  `forbid-machine-local-files`, plus gitleaks on the diff and on the staged blobs. The patch
  touches none of the forbidden paths. `gitleaks stdin --redact < full.patch` → "no leaks found".
- `typos` over every touched file → exit 0.
- `Cargo.lock` hunk: exactly 10× `- "hyper 1.12.0"` / `+ "hyper 1.13.0"`, plus the version and
  checksum lines.

## Gate
`./engine/xtask.sh ci` (the project's runner, which `exec`s `cargo xtask ci` in
`$PDCA_WORKTREE`) → **exit 0, `xtask ci: all checks passed`**, run twice. The second run is on
the final tree: a doc-comment-only reflow in `answer.rs` (keeping the `deferred: #1165` marker on
one line) landed while the first run was in progress. The second run's steps:
- prose gates: `typos`, `lint_docs.py` OK, `render_site.py --check` link audit OK (so the
  edited `05-building-block-view.md` renders);
- gitlink, unsafe and blackbox guards;
- `cargo fmt --check`;
- `cargo clippy --workspace --all-targets`;
- build;
- `cargo test --workspace`: nonconforming 28/28, smoke_verbs 55/55;
- `cargo-machete`;
- `cargo fetch --locked`;
- `cargo deny` (default and all-features advisories, plus licenses/bans/sources) all ok;
- conformance 5 valid + 6 invalid;
- statics and deploy guards;
- DST clippy and test under `--cfg madsim`.

Logs: `$PDCA_SCRATCH/pdca-builder-1163-logs/xtask-ci{,-2}.log`, and alongside them
`green.log`, `red-a.log`, `red-a-full.log`, `red-b-lockonly.log`, `red-b.log`, `probe.log`,
`smoke-green.log`. I removed none of these; per the harness's filesystem rule, it reclaims
`$PDCA_SCRATCH`. The same goes for the docs render dir xtask created there
(`wyrd-docs-build-*`).

## C5-mutants (advisory) — the iteration-1 TIMEOUT will recur; why it is not a survivor
The brief requires the `body.rs:473-474` comment edit. That comment is inside
`ObjectBody::read`, so `cargo mutants --in-diff` again generates
`replace ObjectBody::read -> … with Ok(Some(Default::default()))` (`body.rs:457`). That mutant
returns an empty chunk forever, so every test that drains a GET body loops until cargo-mutants'
300 s timeout. That is a TIMEOUT (the mutant is detected, the suite cannot pass), not a missed
mutant. To turn it into "caught", every body-draining loop in all the `wyrd-validate` test
binaries would need a deadline: a test-helper change in at least `read_all` /
`assert_body_cut` in smoke_verbs, plus the nonconforming and roundtrip binaries' own drains. That
is outside this slice. Iteration 1's Check adversary and reviewer read it the same way.

## Refute-your-own-test

- **(a) Genuine red?** Yes, in both directions, both shown above. With the hyper bump and the old
  expectations, the five TE+CL tests go red (12 lines at `:728` plus (i)–(iii)). With the new
  expectations and hyper reverted (`Cargo.lock` + `Cargo.toml`), the same five go red. With only
  `Cargo.lock` reverted, the run is red but only because `--locked` refuses the resolution, which is
  why I name the two-file revert. Besides those, the new head assertion was inverted on GREEN and
  went red in all six `both` cases, so it is evaluated and binding.
- **(b) Production path?** Yes. Every case drives the production `S3Client` (`get_object`,
  `put_object`, `delete_object`, `get_object_range`, `get_object_if_none_match`, `head_object`,
  `list_objects_v1`, `list_objects_v2`) over its real hyper connector (`s3/wire.rs`), against a
  loopback scripted endpoint that writes the exact bytes. The head assertion reads the production
  `Head` (`answer.rs` `Head::of`). Neither the client nor hyper is mocked.
- **(c) Fixture includes the fault?** Yes. Every `both` fixture puts both `Transfer-Encoding` and
  `Content-Length` on the wire; the bytes are unchanged apart from the ListV1 page (see above).
  RED (b) shows the client receives both under 1.12 (`("content-length", "72")` in the head).
  GREEN and the probe show hyper 1.13 drops it.

## Judgement calls for sign-off
1. **RED (b) command:** `git checkout 359fbbe -- Cargo.lock Cargo.toml`, not `-- Cargo.lock`
   alone. This follows from raising the floor (item 3). Both runs are recorded above.
2. **§6.2 vs §6.1** for the sender's TE+CL prohibition: I cite §6.2, as the base did (see (4)).
3. **Extra doc sites beyond the sign-off list:** `s3.rs:49-50` and `s3_client_smoke_verbs.rs:5`
   make the same "every header field line" promise, so I qualified them too.
4. **`Cargo.toml` comment:** one sentence on why hyper's floor is 1.13.0. The sign-off asked
   only for the version. Drop the sentence if you don't want it.
5. Carried from iteration 1: the architecture-doc edit (docs currency), the ListV1 `listing_v1`
   fixture, and the 403 `both` expectation as a literal `AccessDenied`. In iteration 2 that
   expectation is also pinned by the head assertion: `Transfer-Encoding: chunked` alone, which is
   what the same response sent with `chunked` alone yields.
