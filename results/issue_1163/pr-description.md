## Summary
**User impact:** wyrd-validate cannot take the current release of its HTTP library. The automatic update from hyper 1.12 to 1.13 (#1159) fails CI, because the new version handles one kind of malformed server response differently: a response that says both "this body is chunked" and "this body is N bytes long". Anyone running the validator stays on the older library until the validator accepts the new behaviour.

This PR takes hyper 1.13 and changes the validator to match it. A response that gives both answers is read as chunked, as the HTTP standard says (the chunked answer wins). The tests, code comments and architecture docs now describe that behaviour. #1159 can be closed once this lands.

**Known trade-off:** the validator no longer flags a server that sends both headers. The standard calls that an error, but hyper 1.13 removes the length header before the validator sees it. Restoring that check is tracked separately in #1165.

## What to look at
- **The behaviour change** is in the validator's S3 client tests. Each existing case that sends both headers keeps its name and wire bytes. It now expects the chunked reading: the whole object for a GET, the parsed S3 error for an error response, the listing for a listing page, and a failure when the body is read if its bytes are not actually chunks. One new case checks that a well-formed chunked body sent with both headers streams whole.
- **No production code changes behaviour.** In the validator's source, only doc comments change. The other changes are the lockfile (hyper only) and the hyper version floor in `Cargo.toml`.
- **To reproduce:** on `main`, bump only hyper (`Cargo.lock` hunk of this PR) and run `cargo test -p wyrd-validate --no-fail-fast`. The two suites below fail as #1159's CI did. With the whole PR applied, they pass.

## Root cause
hyper 1.13 removes every `Content-Length` from a response head that also carries a `Transfer-Encoding` (hyperium/hyper#4264, RFC 9112 §6.3 rule 3). The validator's framing check (`Framing::of`) used to refuse the combination. It now never sees both headers, so the TE+CL cases took the chunked path, and the tests that expected a refusal failed.

## Fix
- **`Cargo.lock`:** hyper 1.12.0 → 1.13.0. Only hyper's version, checksum and dependents' references move.
- **`Cargo.toml`:** the hyper floor goes from 1.10.1 to 1.13.0, following the "floors are the versions Cargo.lock resolves" convention there. The client's reading of framing assumes hyper drops the length, so the floor prevents resolving a version that does not.
- **Tests,** in `s3_client_nonconforming_responses.rs` and `s3_client_smoke_verbs.rs`. Every TE+CL case is kept with its fixture bytes and asserts the chunked reading. Where a test name claimed "refused", it was renamed:
  - `a_bodiless_answer_whose_framing_no_server_may_send_stays_refused` → `…_is_refused_unless_a_coding_overrides_its_length`
  - `an_answer_whose_framing_cannot_mark_its_end_is_refused_beside_its_status` → `an_unknown_coding_is_refused_beside_the_answers_status_and_both_headers_read_as_chunked`

  The listing-200 case now goes through a success path (`list_objects_v1`/`v2`) rather than widening the error helper. The malformed `"both headers"` GET body is kept as a negative case that must fail when drained, and a `"both headers, well-formed chunks"` sibling was added beside it.
- **Docs:** the comments that listed TE+CL as refused or unreachable are corrected in:
  - `s3.rs`, `response.rs`, `error.rs`, `answer.rs`, `body.rs` and `wire.rs`;
  - `docs/design/architecture/05-building-block-view.md`.

  The `answer.rs` doc comments that promised "every header as sent" now name the one header hyper drops. Each of these docs cites RFC 9112 §6.3 in full, including its "ought to be handled as an error", and carries `deferred: #1165`.

Not changed: `Framing::of` still refuses a coding other than exactly `chunked`, a `Content-Length` that is not one decimal length, a `204` that frames a body, and a `Transfer-Encoding` on a `304` to anything but a GET or a HEAD. No refusal code became dead (`crates/validate/src/s3/response.rs`, the catch-all `_ => untrusted()`).

## Verification
All line numbers refer to this branch (base `main` = `359fbbe`).

- **Claim:** only hyper moves in the dependency graph.
  - **Checked:** `Cargo.lock`. The hunk contains exactly ten `"hyper 1.12.0"` → `"hyper 1.13.0"` references, plus hyper's `version` and `checksum` lines. `Cargo.toml:102-106` holds the floor and its rationale.
- **Claim:** a chunked GET that also declares a length is accepted as the whole object.
  - **Checked:** `crates/validate/tests/s3_client_nonconforming_responses.rs:2129-2147`. The `chunked-and-length-{over,under,agreeing}` cases now expect `Expect::Accepted` with the exact object bytes.
- **Claim:** a chunked error body with a length is the parsed S3 error, with its status, code, message and request id.
  - **Checked:** `crates/validate/tests/s3_client_nonconforming_responses.rs:1309-1337`, on GET, PUT and DELETE.
- **Claim:** a listing's 200 with both headers is the listing. A 403 with both headers is `AccessDenied` beside its status. In both, the head has no `Content-Length`.
  - **Checked:** `crates/validate/tests/s3_client_smoke_verbs.rs:4027`, with the listing success path at `:4099-4116`. It asserts that the entries are exactly `[("list/a", 7)]`, plus the page status, request id and head.
- **Claim:** the malformed `"both headers"` GET body still fails, and well-formed chunks stream whole.
  - **Checked:** `crates/validate/tests/s3_client_smoke_verbs.rs:4196-4280`.
    - The malformed body must fail when drained (`assert_body_cut`), with a `Transport` error and no declared length.
    - The sibling must return the exact bytes sent.
- **Claim:** a HEAD 200 or a 304 with both headers reads as with the `Transfer-Encoding` alone. A non-numeric `Content-Length` is still refused.
  - **Checked:** `crates/validate/tests/s3_client_smoke_verbs.rs:3822-3910`.
- **Claim:** no doc still says that both headers are refused or "never gets here".
  - **Checked:**
    - `crates/validate/src/s3/body.rs:473-480`
    - `crates/validate/src/s3/response.rs:75-85`
    - `crates/validate/src/s3/answer.rs:541-550`
    - `crates/validate/src/s3.rs:20-35`
- **Test,** red in both directions, all on the same base:
  - **Old tests, hyper bumped:** apply only the `Cargo.lock` hunk. `cargo test -p wyrd-validate --no-fail-fast --test s3_client_nonconforming_responses --test s3_client_smoke_verbs` fails five tests: 2 in nonconforming (12 cases at `:728`, as in #1159's CI log) and 3 in smoke-verbs.
  - **New tests, hyper reverted:** apply this PR, then `git checkout 359fbbe -- Cargo.lock Cargo.toml`. Both files must be reverted, because the raised floor would otherwise re-resolve 1.13. The same five tests fail in the opposite direction: hyper 1.12 passes both headers through and the client refuses them.
  - **This PR, green:** `cargo test -p wyrd-validate --no-fail-fast` passes all 236 tests. `cargo xtask ci` is green: fmt, clippy, workspace tests, `cargo deny`, `cargo machete`, conformance and DST.
- **Also checked:** hyper 1.13's other HTTP/1 change (hyperium/hyper#4270, a final chunk shorter than `content-length`) moves no other test case.

Fixes #1163
