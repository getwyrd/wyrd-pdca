# Build notes — issue 1163, iteration 3 (hyper 1.13: Transfer-Encoding overrides Content-Length)

Base: getwyrd/wyrd `origin/main` = `359fbbe78ffd1ebb6724c8b4f94818f5e5105e71`. I worked in the
worktree `$PDCA_WORKTREE`, where `git rev-parse HEAD` = 359fbbe. Old-side citations are on
`359fbbe`. "(patched :N)" is the line in the tree with `patch.diff` applied.
`patch.diff` sha256: `d393f59bcd44b22f0b214cfa18744a9a851cb74e04781fb9407117ac1166786e`.

## Starting point

I applied `iteration-v2/patch.diff` to 359fbbe unchanged (`git apply`; `git diff 359fbbe | cmp -`
showed it identical). Sign-off §9 says "close the two remaining implementation findings from the
adversarial review; no scope change", so the v2 fix stays as it was. Below are only the five
deltas sign-off listed (items 1–4 and the evidence note). Everything else from iterations 1 and 2
holds, and is summarized under "Carried over".

## Item 1: the framing invariant is now qualified wherever it is stated

The invariant says a response that is not "correctly framed" is never reported as a clean S3
error or a success. The patch now reports a TE+CL 503 as a clean `Service` error and a TE+CL
listing 200 as `Ok(Listing)`, so each site now names the exception. Each points at the full
statement, which already carries `deferred: #1165`.
- `crates/validate/src/s3.rs:18-20` (patched :18-22): "… not as a shorter object — save one that
  carries a `Content-Length` beside a `Transfer-Encoding`, which is read by its `Transfer-Encoding`
  alone as hyper drops the length (below; deferred: #1165)."
  - "below" is the sentence at patched :30-35 ("One framing a sender must not send is not
    reported …"), so the bullet no longer contradicts itself.
  - I rewrapped only the three lines up to "not the". The next line (`SDK: empty is …`, :21) is
    unchanged, so no other line of the bullet moves.
- `crates/validate/src/s3/response.rs:1-2` (patched :1-4): "…never reported as one, save one that
  carries a `Content-Length` beside a `Transfer-Encoding`, which hyper drops, so the response is
  read by its `Transfer-Encoding` alone: [`Framing::Untrusted`]; deferred: #1165)."
  - The intra-doc link resolves in-module (`Framing` is at :64).
  - No rustdoc gate runs in `cargo xtask ci`; `xtask/src/main.rs:119-151` has no doc step.
- `crates/validate/src/s3/wire.rs:3-4` (patched :3-5): "…never reported as one, save one that
  carries a `Content-Length` beside a `Transfer-Encoding`, which hyper drops, framing the body by
  the `Transfer-Encoding` alone; deferred: #1165)."
- `docs/design/architecture/05-building-block-view.md:307`: "…or a shorter object (#853), save one
  that carries a `Content-Length` beside a `Transfer-Encoding`, which is read by its
  `Transfer-Encoding` alone (below; deferred: #1165)." Here "below" is the existing "One framing a
  sender must not send is not reported" sentence, later on the same line.
- I grepped the crate and `docs/` for other statements of this invariant ("never reported as",
  "correctly framed", "read strictly"). These four are the only ones. Another hit,
  `docs/design/proposals/draft/0017-blackbox-validation-tool.md:850`, is about oracle failures and
  is unrelated.

## Item 2: the §6.3 citation is complete in `body.rs`, and everywhere else that was short

- `crates/validate/src/s3/body.rs:473-474` (patched :473-480): the comment now says "RFC 9112 §6.3
  has the `Transfer-Encoding` override the `Content-Length`, and says such a message 'ought to be
  handled as an error'; hyper drops the `Content-Length` … so `declared` is `None`, the terminal
  chunk alone marks the end, and the client does not report that the server sent both (deferred:
  #1165)."
- I checked every added §6.3 citation in the v2 patch. Six more cited it for the override only.
  Sign-off has asked twice for the citation to be complete (iteration 1 item 4, iteration 2 item 2),
  so I completed these as well rather than leave them for another round:
  - `crates/validate/src/s3/answer.rs:71`, the `Head` doc (patched :74-79): "§6.3 also says such a
    message 'ought to be handled as an error'; the client does not report it (deferred: #1165)."
  - Five test case comments each gained one sentence, "That the server sent both, which §6.3 says
    to handle as an error, is not reported (deferred: #1165)":
    - `s3_client_nonconforming_responses.rs:1305` (patched :1309-1313);
    - `s3_client_nonconforming_responses.rs:2117` (patched :2129-2134);
    - `s3_client_smoke_verbs.rs:3828` (patched :3836-3843);
    - `s3_client_smoke_verbs.rs:4003` (patched :4045-4051);
    - `s3_client_smoke_verbs.rs:4110` (patched :4216-4221).
- The rest already carried the full quote and are unchanged: `error.rs` (patched :139-144),
  `answer.rs` `BodyFailure::Framing` (patched :191-199), `framing_of_no_body` (patched :538-546),
  `response.rs` `Framing::Untrusted` (patched :80-85), the `s3.rs` bullet, the architecture doc,
  and both test module docs.
- The patch now has 18 added lines with `deferred: #1165`, each marker on one line.

## Item 3: test (iii) pins the head as well as the outcome

The test is `s3_client_smoke_verbs.rs:3813`, renamed (item 4).
- A closure `coding_alone` (patched :3850-3856) holds when
  `carries_codings(answer, &["gzip, chunked"])` (the existing helper, :3680) and
  `answer.head.header_lines("content-length").next().is_none()`.
- The test asserts it after the outcome for the `both` row in each loop: the 304 to a GET
  (patched :3877-3882) and the HEAD 200 (patched :3903-3908). I select the row with
  `headers == both.as_slice()`, so the `not_a_length` and `te_only` rows stay exactly as they were.
- **This holds under 1.13 for a HEAD and a 304 too.** hyper 1.13.0 removes the `Content-Length`
  in `Client::parse` (`hyper-1.13.0/src/proto/h1/role.rs:1168-1173`). That happens before
  `Client::decoder` gives a 204/304 or a HEAD no body (`:1311`, `:1315-1316`), so the head is the
  same whatever the status or method.
- **The adversary's probe now goes red.** On GREEN (hyper 1.13), I replaced the `both` row's
  `Transfer-Encoding` line with `X-Probe: gzip, chunked`, which leaves `Content-Length: 5` alone.
  That is the head a stack would deliver if it dropped the coding and kept the length.
  - Before this item, the adversary reported this probe as `1 passed`. Now the run exits 101 at
    patched :3878: `expected the `Transfer-Encoding` as sent and no `Content-Length`, got … fields:
    [("x-amz-request-id", …), ("x-probe", …), ("content-length", [53])] }, outcome: Error { code:
    NoBody … }`. The outcome still matches; only the new assertion catches it.
  - A second probe turned off the 304 check (`if false && …`) so the HEAD loop runs. It went red at
    patched :3904 (`200 OK [("X-Probe", …), ("Content-Length", "5")]: expected …`).
  - So both new assertions are evaluated and bind. I restored the file after each probe and
    checked it byte-for-byte with `cmp` against a saved copy.
  - Logs: `probe-iii.log`, `probe-iii-head.log`.

## Item 4: renames

The brief allows a rename only where a name asserts "refused". Sign-off asked for these two
names and the section header:

| Base `359fbbe` | Patched |
|---|---|
| `a_bodiless_answer_whose_framing_no_server_may_send_stays_refused` (`s3_client_smoke_verbs.rs:3813`) | `a_bodiless_answer_whose_framing_no_server_may_send_is_refused_unless_a_coding_overrides_its_length` (patched :3822) |
| `an_answer_whose_framing_cannot_mark_its_end_is_refused_beside_its_status` (`:3987`) | `an_unknown_coding_is_refused_beside_the_answers_status_and_both_headers_read_as_chunked` (patched :4027) |
| section header `// --- framing that cannot mark where a body ends: refused, the status kept ---…` (`:3984`) | `// --- framing that cannot mark where a body ends: refused, the status kept; both headers: chunked ---` (patched :4024) |

- First name: the bodiless test still refuses `Content-Length: five` and a 204 with a coding. The
  `both` row is not refused, because its coding overrides its length. The new name says exactly
  that.
- Second name: the gzip rows are refused beside the status, and the `both` rows are read as
  chunked.
- rustfmt puts the first name's `(` `)` on two lines (`name(\n) {`). That form already appears five
  times in this file (e.g. `:698`, `:1591`, `:2306`, `:2452`, `:3446`), and `cargo fmt --check`
  is clean.
- Nothing in the repo referred to either old name. `grep -rn` for both found only the definitions.
- **Not renamed, as sign-off said:** `a_get_2xx_whose_framing_cannot_mark_the_objects_end_keeps_its_status_and_is_not_streamed`
  (`:4105`), and the two nonconforming tests that hold the `chunked-and-length-*` cases:
  `an_error_body_whose_length_disagrees_with_its_declaration_is_unreadable`
  (`s3_client_nonconforming_responses.rs:1234`) and
  `a_get_whose_length_disagrees_with_its_declaration_is_a_body_error` (`:2102`). Neither of
  those two names says "refused", so the brief does not allow renaming them.

## Evidence note: RED (b) needs both `Cargo.lock` and `Cargo.toml` reverted

The hyper floor is `Cargo.toml:104` → `1.13.0` (iteration-1 sign-off item 3). Because of it, the
brief's literal step `git checkout 359fbbe -- Cargo.lock` cannot resolve hyper 1.12. I recorded
both runs below. **Check should reproduce RED (b) with `git checkout 359fbbe -- Cargo.lock Cargo.toml`.**

## Falsifiability: commands and output

All runs are on 359fbbe with one dependency graph apart from hyper. Logs are under
`$PDCA_SCRATCH/pdca-builder-1163-logs/`. The final patch is saved there as `full.patch`, and
`git diff 359fbbe | cmp - full.patch` is identical; it is the same bytes as `patch.diff`.
Test command for both REDs:
`timeout 2400 cargo test --locked -p wyrd-validate --no-fail-fast --test s3_client_nonconforming_responses --test s3_client_smoke_verbs`.
`timeout` bounds every cargo run. There is no narrower runner: `cargo xtask` has no
per-package test subcommand (`xtask/src/main.rs:119-151`).

**RED (a): hyper bumped, old expectations.** Steps: `git checkout -- .` (clean 359fbbe), then
`git apply --include=Cargo.lock full.patch` (`git status`: only ` M Cargo.lock`), then the test
command. Result: **exit 101** (`red-a.log`).
```
test a_get_whose_length_disagrees_with_its_declaration_is_a_body_error ... FAILED
test an_error_body_whose_length_disagrees_with_its_declaration_is_unreadable ... FAILED
  panicked at crates/validate/tests/s3_client_nonconforming_responses.rs:728:9   (both)
RED   chunked-and-length-{over,under,agreeing} [GET]: accepted as a 12293-byte object of 12293
RED   chunked-and-length-{agreeing,over,under} [GET|PUT|DELETE]: expected Unreadable { status: 503, … },
      got Err(Service { status: 503, code: Code("SlowDown"), message: Some("Please reduce …") … })
test result: FAILED. 26 passed; 2 failed
test a_bodiless_answer_whose_framing_no_server_may_send_stays_refused ... FAILED
  (:3848  left: Error { code: NoBody, message: None }
         right: BodyFailed(Framing { transfer_encoding: Some("gzip, chunked"), content_length: Some("5") }))
test a_get_2xx_whose_framing_cannot_mark_the_objects_end_keeps_its_status_and_is_not_streamed ... FAILED
  (:4149 "Range 206 Partial Content both headers: streamed, declaring None, where a cut could read as the end")
test an_answer_whose_framing_cannot_mark_its_end_is_refused_beside_its_status ... FAILED
  (:4059 "6 case(s) not refused as they must be")
test result: FAILED. 52 passed; 3 failed
```
`grep -c '^RED '` = 12. That is the #1159 failure at `:728`, plus (i), (ii) and (iii).

**RED (b): new expectations, hyper reverted.** Steps: `git checkout -- .`, then
`git apply full.patch` (cmp identical).
- *Literal brief step* `git checkout 359fbbe -- Cargo.lock`, then the test command. Result:
  **exit 101**, but not from a test:
  `error: cannot update the lock file … because --locked was passed to prevent this`
  (`red-b-lockonly.log`). Without `--locked`, cargo would re-resolve hyper to ≥ 1.13.0, and the
  leg would not run on hyper 1.12.
- *Hyper delta fully reverted:* `git checkout 359fbbe -- Cargo.toml` as well. Now `Cargo.toml:104`
  is `hyper = { version = "1.10.1", … }` and `Cargo.lock:1702` is `version = "1.12.0"`. The test
  command gives **exit 101** (`red-b.log`):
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
  (patched :4150 "6 case(s) not read as they must be", e.g. "Range 403 Forbidden both: expected
   Error { AccessDenied … } under a head with `Transfer-Encoding: chunked` and no length, got
   Ok(Answer { head: Head { status: 403, fields: [… ("transfer-encoding", …), ("content-length", …)] } …")
test result: FAILED. 52 passed; 3 failed
```
`grep -c '^RED '` = 12. The same five tests fail, in the expected direction.

**GREEN: the full patch.** Steps: `git reset -q && git checkout -q -- .`, then `git apply full.patch`
(cmp identical), then `timeout 2400 cargo test --locked -p wyrd-validate --no-fail-fast`. Result:
**exit 0** (`green.log`), 236 tests:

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

**hyper #4270** ("final body chunk shorter than content-length") moves no case:
- RED (a) on hyper 1.13 with the base tests fails only the five TE+CL tests, and every other case
  in those two binaries passes.
- Iteration 2 ran the whole `wyrd-validate` suite in the same state with the same result.

## Gate

`./engine/xtask.sh ci` is the project's gate runner. It `exec`s `cargo xtask ci` in
`$PDCA_WORKTREE`. Log: `xtask-ci.log`.

Result: **exit 0, `xtask ci: all checks passed`**, on the final tree. Afterwards
`git diff 359fbbe | cmp - patch.diff` was identical. Steps, in order:
- prose gates: `typos`, `lint_docs.py` OK, and `render_site.py --check` with link audit OK (so the
  edited `05-building-block-view.md` renders and its links resolve);
- gitlink, unsafe and blackbox guards;
- `cargo fmt --check`;
- `cargo clippy --workspace --all-targets`;
- build;
- `cargo test --workspace`, with nonconforming **28/28** and smoke_verbs **55/55**;
- `cargo-machete`;
- `cargo deny` advisory-db pin and fetch, `cargo fetch --locked`, then `cargo deny check`
  (default, all-features advisories, and licenses/bans/sources), all ok;
- statics and deploy guards;
- DST clippy and test under `--cfg madsim`.

xtask created a docs render dir under `$PDCA_SCRATCH` (`wyrd-docs-build-503573`). I left it, with
my logs, for the harness to reclaim, per its filesystem rule.

## Commit-readiness

- `cargo fmt --all -- --check`: clean (`FMT_OK`), after `cargo fmt --all`. It rewrapped the two new
  `assert!` calls and the long `fn` name.
- `typos` over every touched file: exit 0.
- The target's pre-commit (`.pre-commit-config.yaml`) is a secret guard only:
  `forbid-machine-local-files`, plus gitleaks on the diff and on the staged blobs.
  - The patch touches no forbidden path.
  - `gitleaks stdin --redact < full.patch`: "no leaks found".
- `Cargo.lock` hunk: exactly 10× `- "hyper 1.12.0"` / `+ "hyper 1.13.0"`, plus one `version` line
  and one `checksum` line. Nothing else moves.

## Carried over from iterations 1–2 (unchanged in substance)

- **Cargo.lock:** hyper 1.12.0 → 1.13.0 only.
  - I applied it by hand, because `cargo update -p hyper --precise 1.13.0` is ambiguous: hyper
    0.14.32 is also in the lock.
  - `cargo update -p hyper@1.12.0 --precise 1.13.0` also switches `windows-sys 0.61.2 → 0.52.0` in
    four dependents, which the brief forbids.
  - hyper 1.13.0 adds no dependency.
- **Cargo.toml:** the hyper floor is `1.13.0` (`Cargo.toml:104`, patched :106), per the convention
  at `:102` ("Floors: the versions Cargo.lock resolves"). One sentence at patched :102-104 says why.
- **Test expectations** (cases, names and fixture bytes kept, apart from the two renames above):
  - `chunked-and-length-*` error bodies → `Expect::Service{503, SlowDown, …}`, compared as the
    whole `S3Error::Service`, request id included.
  - `chunked-and-length-*` GETs → `Expect::Accepted{object}`.
  - (i) The 403 `both` → `AccessDenied` with status, request id and the head assertion
    (`Transfer-Encoding: chunked`, no `content-length`).
  - (i) The listing 200 `both` → `Ok(Listing)` through `list_objects_v1`/`v2`, entries
    `[("list/a", 7)]`, one page, status 200, request id `framing`, and the same head assertion.
    ListV1 is served `listing_v1`.
  - (ii) `"both headers"` keeps its raw body and must fail when drained
    (`assert_body_cut(&mut body, None, …)`). The new sibling `"both headers, well-formed chunks"`
    streams the whole object.
  - (iii) see item 3. None of the (iii) cases passed unchanged under 1.13 (RED (a)).
- **Dead code:** none. `response.rs:110` `_ => untrusted()` still catches repeated or non-`chunked`
  codings and a malformed `Content-Length`. `Framing::of` is unchanged (out of scope).
  `Untrusted { transfer_encoding: Some(_), content_length: Some(_) }` can no longer be built under
  hyper ≥ 1.13, but the variant and its fields are still populated by the other cases.

## C5-mutants (advisory): the timeout will recur, and it is not a survivor

The brief requires the `body.rs:473-474` comment edit, and that comment sits inside
`ObjectBody::read`. So `cargo mutants --in-diff` again generates
`replace ObjectBody::read -> … with Ok(Some(Default::default()))` (`body.rs:457`).
- That mutant returns an empty piece forever. Every test that drains a GET body loops until the
  300 s timeout.
- So it is a TIMEOUT: the suite cannot pass under the mutant. It is not a missed mutant. Both
  iteration-2 Check reviewers read it the same way.
- To turn it into "caught", every drain loop would need an overall deadline:
  - `read_all` (`s3_client_smoke_verbs.rs:361`) and `assert_body_cut` (`:4249`) in smoke_verbs;
  - the nonconforming and roundtrip binaries' own drains.
- That is a test-harness change outside this slice, and sign-off said "no scope change". I left it.

## Refute-your-own-test

- **(a) Genuine red?** Yes, in both directions, shown above.
  - Hyper bumped with the old expectations: the five TE+CL tests go red (12 cases at `:728`, plus
    (i)–(iii)).
  - New expectations with hyper reverted (`Cargo.lock` and `Cargo.toml`): the same five go red.
  - The new item-3 assertions go red under the adversary's length-only probe in both the 304 and
    the HEAD loop, so they are evaluated and bind.
- **(b) Production path?** Yes.
  - Every case drives the production `S3Client` (`get_object`, `put_object`, `delete_object`,
    `get_object_range`, `get_object_if_none_match`, `head_object`, `list_objects_v1`/`v2`).
  - It runs over the real hyper connector (`s3/wire.rs`), against a loopback scripted endpoint
    that writes the exact bytes.
  - The head assertions read the production `Head` (`answer.rs` `Head::of`). Nothing is mocked.
- **(c) Fixture includes the fault?** Yes.
  - Every `both` fixture puts both `Transfer-Encoding` and `Content-Length` on the wire.
  - RED (b) shows the client receives both under 1.12 (`("content-length", …)` in the head, and
    `content_length: Some("5")` / `Some("17")` in the refusals).
  - GREEN and the probes show that hyper 1.13 drops it.

## Judgement calls for sign-off

1. **Renamed tests** (item 4): `…is_refused_unless_a_coding_overrides_its_length` and
   `an_unknown_coding_is_refused_beside_the_answers_status_and_both_headers_read_as_chunked`.
   They are long but precise. Swap in your own wording if you prefer; nothing else refers to them.
2. **§6.3 completed beyond `body.rs`** (item 2): the `Head` doc plus five test comments. They are
   one sentence each. I added them to avoid a third round on this class.
3. **Wording of the invariant qualifier:** "save one that carries a `Content-Length` beside a
   `Transfer-Encoding` …", rather than sign-off's suggested parenthesis "(except …; deferred:
   #1165)". It means the same, but reads as part of the sentence. Each site still names hyper and
   carries the `deferred: #1165` marker.
4. Still standing from iteration 2: §6.2, not §6.1, for the sender's TE+CL prohibition (as the base
   cited it); the one-sentence `Cargo.toml` comment on the floor; the architecture-doc edit (docs
   currency).
