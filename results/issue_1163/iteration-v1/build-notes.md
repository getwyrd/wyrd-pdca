# Build notes — issue 1163 (hyper 1.13: Transfer-Encoding overrides Content-Length)

Base: getwyrd/wyrd `origin/main` = `359fbbe` (worktree `$PDCA_WORKTREE`, `git log -1` = 359fbbe
"Merge pull request #1154 …"). All `path:line` below are on `359fbbe` (old side) unless marked
"patched".

## What changed and why

hyper 1.13.0 strips `Content-Length` from any response head that carries `Transfer-Encoding`
(`hyper-1.13.0/src/proto/h1/role.rs:1169-1173`, in the client head parse, so it applies to every
status and method, including HEAD and 304 — the bodiless short-circuit in `Client::decoder`
comes later, `role.rs:1311-1316`). `Framing::of` (`crates/validate/src/s3/response.rs:94-111`)
therefore sees a `Transfer-Encoding: chunked` alone and returns `Framing::Chunked`. No source
behaviour change is needed or allowed (brief: out of scope `Framing::of`); only the tests and
docs describe a reading that no longer happens.

1. **Cargo.lock** — hyper 1.12.0 → 1.13.0, hyper only (10 `"hyper 1.x"` dependency refs plus
   the package's version and checksum). See "Lockfile" below for why it is hand-applied.
2. **Tests** (cases, names and fixture bytes kept):
   - `s3_client_nonconforming_responses.rs:1305-1328` (`an_error_body_whose_length_disagrees_…`):
     the `chunked-and-length-{agreeing,over,under}` cases now expect `Expect::Service { 503,
     SlowDown, "Please reduce your request rate." }`. `mismatch` compares against the full
     `S3Error::Service` including `request_id` (`:746-753`), so status, code, message and
     request id are all asserted. Comment updated (patched `:1309-1316`).
   - `s3_client_nonconforming_responses.rs:2117-2133` (`a_get_whose_length_disagrees_…`):
     the three `chunked-and-length-*` GET cases now expect `Expect::Accepted { object }` (the
     whole 12293-byte object, byte for byte). Comment updated.
   - Module doc `:13-19` and the GET bullet `:35-37`: TE+CL dropped from the "unreadable"
     list, and a sentence added that a chunked body with a length is read as chunked.
   - `s3_client_smoke_verbs.rs:3813` (bodiless, iii): `both` on the `304` to a GET now expects
     `Outcome::Error { NoBody, None }`, and on the HEAD `200` it expects `Outcome::Success { body:
     empty }`. These are exactly the outcomes a `Transfer-Encoding: gzip, chunked` alone gets
     on the same requests (`:3711-3717` for the 304 to a GET, `:3724` for a HEAD 200). The 1.13
     RED (a) log shows the 304 one: `left: Error { code: NoBody, message: None }`. The HEAD 200
     one was hidden behind that first panic in RED (a), and is proven by GREEN. `not_a_length`
     and the `204` te_only cases are unchanged and still refused. **None** of the bodiless cases
     passed unchanged under 1.13.
   - `s3_client_smoke_verbs.rs:3987` (i): The `gzip` framing is still refused. The 403 `both`
     cases (Range, IfNoneMatch, ListV2, ListV1) keep the status and request-id checks, and now
     expect `Outcome::Error { Code("AccessDenied"), Some("Access Denied") }`. That is what the
     1.13 RED (a) log shows they got, and the same response with `Transfer-Encoding: chunked`
     alone reads the same way, because hyper hands the client an identical head. I assert it
     as a literal value; I did not add a third "chunked-only" control framing.
     The listing `200` `both` case takes a success path (patched `:4063-4089`). It calls
     `list_objects_v1` or `list_objects_v2` directly, the way `:551-563` does, and asserts:
     `Ok(listing)`, `keys_and_sizes == [("list/a", 7)]`, and exactly one page with status 200 and
     request id `framing`. `error_answer` / `listing_error` are not widened.
     **Fixture note:** the brief requires that ListV1 be served a `listing_v1` page (`:2527`).
     The old test served `listing_v2` to both listings (`:3993`), so `page` is now chosen per
     verb (patched `:4007-4010`). This changes the ListV1 200 bytes for both `both` and `gzip`.
     The gzip outcome does not depend on the body. The two brief requirements conflict here
     ("original fixture bytes" vs "ListV1 is served a `listing_v1` page"), and I followed the
     more specific one.
     I also changed the failure message "not refused as they must be" to "not read as they
     must be" (patched `:4110`), since some cases are no longer refusals.
   - `s3_client_smoke_verbs.rs:4105` (ii): the case table now uses a small local enum `Read {
     Refused(BodyError), FailsWhenDrained, Whole }`. `"no framing"` and `"an untrusted coding"`
     are unchanged. `"both headers"` keeps its raw, unchunked `"the bytes as sent"` body. It asserts
     status, request id, `Fetched::Object` with `body: Ok`, `content_length() == None`, and that
     draining fails, via `assert_body_cut(&mut body, None, …)`. That is the same helper
     `a_chunked_get_2xx_streams_to_its_terminal_chunk_and_a_cut_one_fails` (`:4160`, `:4200`)
     uses: a `BodyError::Transport` with `declared: None`, `received == held`, and a non-empty
     detail. The new sibling `"both headers, well-formed chunks"` uses the same two headers with
     a properly chunk-encoded body, and asserts that the whole `sent` streams via `read_all`
     (`:361`).
   - Smoke-verbs module doc `:42-44`, `:54-55` updated likewise.
3. **Docs**: `s3.rs:23-27`, `response.rs:73-77` (`Framing::Untrusted`), `error.rs:138-141`
   (`BodyError::Framing`), `answer.rs:180-186` (`BodyFailure::Framing`), and `answer.rs:524-530`
   (`framing_of_no_body`). The last one now cites hyper 1.13.0 `role.rs:1311-1316` for the
   bodiless short-circuit. Previously it cited 1.12.0 `:1301-1305`, which is the same code
   moved by 10 lines. It now says that a CL beside a TE changes nothing, and that a CL that is
   no length (with no TE) stays refused. Also `body.rs:473-474`: "framed both ways … never
   gets here" is replaced by "one framed both ways does, as chunked", with `declared` `None`.
   - **Docs currency (rubric):** `docs/design/architecture/05-building-block-view.md:307`
     listed "`Transfer-Encoding` together with `Content-Length`" among the refused framings. This
     is the living architecture doc, and the brief's Docs criterion says "No validator doc …
     still claims …", so I fixed it in the same sentence. This one file is outside the brief's
     explicit Scope list.

### Dead-code check
No refusal code goes dead. `response.rs:110 _ => untrusted()` still catches repeated TE lines,
non-`chunked` codings, and (with `[], false`) a malformed `Content-Length`. The `content_length`
field of `Untrusted` / `BodyError::Framing` is still populated by a malformed or non-zero
`Content-Length` on a `204`, and by a malformed `Content-Length` alone. The TE+CL shape of
`_ => untrusted()` (`[coding], false`) is now unreachable through hyper ≥ 1.13, but the arm
itself is shared and stays. I removed no code.

### Renames
None. `an_answer_whose_framing_cannot_mark_its_end_is_refused_beside_its_status` and
`a_bodiless_answer_whose_framing_no_server_may_send_stays_refused` still contain refused cases
(gzip; not_a_length / 204 te_only). `a_get_2xx_whose_framing_cannot_mark_the_objects_end_…`
also still does (no framing, gzip). The brief allows renames but does not require them, so I
kept the names to keep the diff minimal.

### Lockfile — hyper-only, hand-applied
`cargo update -p hyper --precise 1.13.0` is ambiguous here, because the lock also holds hyper
0.14.32. `cargo update -p hyper@1.12.0 --precise 1.13.0` (cargo 1.96.0) bumped hyper **and**
re-resolved `windows-sys 0.61.2 → 0.52.0` in four dependents (errno, rustix, tempfile,
winapi-util). The brief forbids that churn. hyper 1.13.0 adds no new dependency, so I restored the
lock and applied the hyper change alone with sed: 10 `"hyper 1.12.0"` → `"hyper 1.13.0"`
refs, plus the `version` and `checksum` lines of the hyper 1.x package. `cargo metadata --locked`
accepts the result (it exited 0 with "LOCKED_OK" and did not rewrite the lock), and every test
run and `cargo xtask ci` ran on it. The test runs used `--locked` explicitly. The patch's
Cargo.lock hunk is: 10× `- "hyper 1.12.0"`/`+ "hyper 1.13.0"`, 1× version, 1× checksum.
Nothing else moves.

## Repro: #4270 ("error when final body chunk shorter than content-length")
I ran the full `cargo test -p wyrd-validate --no-fail-fast` under hyper 1.13 with the
unchanged tests. Only the 5 TE+CL tests failed: 2 in nonconforming, 3 in smoke_verbs. Every
other binary passed: capability_matrix 30, capability_matrix_required 42, cli_surface 21,
payload_and_sizes 26, s3_client_roundtrip 15, s3_client_upload_peers 12, lib 7. #4270 moves
no case.

## Falsifiability — commands and output (all on 359fbbe)

**RED (a): hyper bumped, old expectations.** Lock as in the patch, tests unchanged:
`timeout 1500 cargo test -p wyrd-validate --no-fail-fast --test s3_client_nonconforming_responses --test s3_client_smoke_verbs`
→ exit 101.
```
test a_get_whose_length_disagrees_with_its_declaration_is_a_body_error ... FAILED
test an_error_body_whose_length_disagrees_with_its_declaration_is_unreadable ... FAILED
  panicked at crates/validate/tests/s3_client_nonconforming_responses.rs:728:9
RED chunked-and-length-{over,under,agreeing} [GET]: accepted as a 12293-byte object of 12293
RED chunked-and-length-{agreeing,over,under} [GET|PUT|DELETE]: expected Unreadable {503…}, got
    Err(Service { 503, Code("SlowDown"), Some("Please reduce your request rate."), … })   (9 lines)
test result: FAILED. 26 passed; 2 failed
test a_bodiless_answer_whose_framing_no_server_may_send_stays_refused ... FAILED   (:3848:
    left: Error { code: NoBody, message: None }, right: BodyFailed(Framing { "gzip, chunked", "5" }))
test a_get_2xx_whose_framing_cannot_mark_the_objects_end_keeps_its_status_and_is_not_streamed ... FAILED
    (:4149 "Range 206 Partial Content both headers: streamed, declaring None …")
test an_answer_whose_framing_cannot_mark_its_end_is_refused_beside_its_status ... FAILED
    (:4059, 6 cases: 4× 403 `both` got Ok(Answer{… Error{AccessDenied}}); ListV2/ListV1 200
    `both` got Err("not an answer on page 1: Ok(Listing { entries: [list/a …] })"))
test result: FAILED. 52 passed; 3 failed
```
That is the #1159 failure: 12 cases at `:728`, plus (i), (ii) and (iii).

**RED (b): new expectations, hyper reverted.** Full patch applied, then
`git checkout 359fbbe -- Cargo.lock` (Cargo.lock shows hyper `1.12.0`), then
`timeout 1500 cargo test --locked -p wyrd-validate --no-fail-fast --test s3_client_nonconforming_responses --test s3_client_smoke_verbs`
→ exit 101.
```
RED chunked-and-length-{over,under,agreeing} [GET]: expected success, got
    Body(Framing { Some("chunked"), Some("13293"|"11293"|"12293") })
RED chunked-and-length-* [GET|PUT|DELETE]: expected Service {503 SlowDown …}, got
    Err(Unreadable { … "the response's framing cannot mark where its body ends: Transfer-Encoding
    Some(\"chunked\"), Content-Length Some(\"165\"|\"205\"|\"125\")" … })   (9 lines)
  panicked at s3_client_nonconforming_responses.rs:731:9 (both tests)
test result: FAILED. 26 passed; 2 failed
a_bodiless_… FAILED (patched :3862); a_get_2xx_… FAILED (patched :4234, "refused, where it
streams"); an_answer_… FAILED (patched :4108)
test result: FAILED. 52 passed; 3 failed
```

**GREEN: full patch.** `git apply --include=Cargo.lock patch.diff` restores the lock, and
`git diff 359fbbe | cmp - patch.diff` matches. Then
`timeout 2400 cargo test --locked -p wyrd-validate --no-fail-fast` → exit 0: nonconforming
28/28, smoke_verbs 55/55 (the same count as before; the new sibling case runs inside an existing
test fn), and all other binaries pass as listed above.
`timeout 3600 cargo xtask ci` → `xtask ci: all checks passed` (it ran both validate test
binaries). `cargo fmt --all -- --check` → clean. The target's pre-commit config is a secret
guard only (forbid-machine-local-files, gitleaks), and the patch touches no such file and
holds no secret.

## Refute-your-own-test

- **(a) Genuine red?** Yes. Both directions are recorded above. With the "fix" (the new
  expectations) and hyper reverted, all five rewritten tests go red, and with the hyper bump
  and the old expectations, the same five go red. The fix in this slice is the
  expectation+lock pair, and each half alone is red.
- **(b) Production path?** Yes. Every case drives the production `S3Client`
  (`get_object`, `put_object`, `delete_object`, `get_object_range`,
  `get_object_if_none_match`, `head_object`, `list_objects_v1`, `list_objects_v2`) over its
  real hyper connector, against a loopback scripted endpoint that writes the exact bytes. No
  mock of the client or of hyper is involved.
- **(c) Fixture includes the fault?** Yes. Every fixture sends both `Transfer-Encoding` and
  `Content-Length` on the wire, and the fixture bytes are unchanged apart from the ListV1 page
  noted above. The malformed `"both headers"` raw body is kept, and it is asserted to fail.
  The RED (b) output shows the client really receives both headers under 1.12, and the
  RED (a) output shows hyper 1.13 drops the length.

## Not done / judgement calls for sign-off
- The architecture-doc sentence (`05-building-block-view.md:307`) is outside the brief's Scope
  list. I changed it because the Success criterion says "no validator doc" and the rubric's
  docs-currency rule covers it.
- The ListV1 fixture changed to `listing_v1` per the brief's Listing bullet; see above.
- The 403 `both` expectation is a literal `AccessDenied` outcome, not an in-test comparison
  against a TE-only control.
