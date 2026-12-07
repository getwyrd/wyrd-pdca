# Brief — issue 1163 / validate-follow-hyper-1-13-te-overrides-cl

> The Plan artifact (docs 02 §PLAN). Do reads ONLY this file.

- **Slug:** validate-follow-hyper-1-13-te-overrides-cl
- **Track:** foundations
- **Defect:** Dependabot #1159 (hyper 1.12.0 → 1.13.0, a `Cargo.lock`-only change) fails the `rust` job. hyper 1.13 drops `Content-Length` from a response that also carries `Transfer-Encoding` (hyperium/hyper#4264), so wyrd's S3 client in `crates/validate` never sees both headers, and its "refuse TE+CL" rule no longer fires. The #1159 CI log shows 12 cases failing at `crates/validate/tests/s3_client_nonconforming_responses.rs:728` (the `Verdicts::finish` assert): `chunked-and-length-{over,under,agreeing}` in `a_get_whose_length_disagrees_with_its_declaration_is_a_body_error` (cases at `:2117-2122`; now accepted as the whole 12293-byte object) and in `an_error_body_whose_length_disagrees_with_its_declaration_is_unreadable` (cases at `:1305-1310`, GET/PUT/DELETE; now read as a clean `Service { 503, SlowDown, "Please reduce your request rate." }` instead of `Unreadable`). The CI run stopped at that test binary, so the other `wyrd-validate` test binaries never ran under 1.13. Plan expects three more TE+CL tests in `crates/validate/tests/s3_client_smoke_verbs.rs` to fail as well: (i) the `"both"` framing in `an_answer_whose_framing_cannot_mark_its_end_is_refused_beside_its_status` (`:3987`, case built at `:4014-4027`). It includes a **listing's 200** (`:3996`), which under 1.13 parses as a successful `Listing`. The test's `error_answer` → `listing_error` path (`:4037`, `:4418-4423`, `:4446-4452`) turns that `Ok(Listing)` into a helper error, so changing the expected `Outcome` alone cannot make it green. (ii) The `"both headers"` case in `a_get_2xx_whose_framing_cannot_mark_the_objects_end_keeps_its_status_and_is_not_streamed` (`:4105`, case at `:4126-4136`). Its body is the raw, NOT chunk-encoded `"the bytes as sent"` (`:4109`, `:4111-4115`), so under 1.13 it is a malformed chunked body and will not read as `BodyError::Framing`. (iii) The `both` headers (`Transfer-Encoding: gzip, chunked` + `Content-Length: 5`, `:3820-3823`) in `a_bodiless_answer_whose_framing_no_server_may_send_stays_refused` (`:3813`; on a `304` at `:3831`, on a HEAD `200` at `:3854`). hyper's client `decoder` gives a HEAD or `304` no body before it looks at framing (hyper 1.12.0 `proto/h1/role.rs:1293-1307`). So if 1.13 strips `Content-Length` there too, these answers read like the `te_only` case: a `Transfer-Encoding` alone on a bodiless answer, which the client does not refuse (`crates/validate/src/s3/answer.rs:519-529`).
- **Success criterion:** On getwyrd/wyrd `origin/main` = `359fbbe`, with `Cargo.lock` changed only by `cargo update -p hyper --precise 1.13.0`, `cargo test -p wyrd-validate --no-fail-fast` passes and `cargo xtask ci` is green. Every existing TE+CL case in both test files is KEPT under its name, including its original fixture bytes, and asserts the chunked reading of RFC 9112 §6.3:
  - **Well-formed GET.** A GET with a well-formed chunked body is `Accepted` with the whole object (the `chunked-and-length-*` cases).
  - **Error body.** An error body is the parsed `Service` error, with status, code, message and request id asserted.
  - **Error `Answer`.** The 403 `Answer`s in (i) keep their status and request-id assertions, and report the outcome the same response gets with `Transfer-Encoding: chunked` alone.
  - **Listing 200.** The listing 200 in (i) is asserted through a success-capable path: `Ok(Listing)`, with its entries asserted to be exactly the page's keys (`list/a`). ListV1 is served a `listing_v1` page (`:2527`), ListV2 a `listing_v2` page (`:2512`).
  - **Malformed GET body.** The `"both headers"` GET in (ii) keeps its malformed raw body. It asserts the status and request id, that the 2xx is a `Fetched::Object`, and that the body **fails when consumed**, not that it is accepted. A NEW sibling case in the same test, with well-formed chunks (`"both headers, well-formed chunks"`), asserts that the whole object streams.
  - **Bodiless.** The bodiless cases in (iii) assert whatever 1.13 actually delivers, which is expected to be the `te_only`-shaped outcome on the same request. If any of them still passes unchanged under 1.13, it stays as is and build-notes says so.
  - **Docs.** No validator doc or comment still claims that a response carrying both headers is refused or "never gets here", including `body.rs:473-474` and `answer.rs:527-529`.
- **Falsifiability:** RED in both directions, all three runs on the SAME base `359fbbe`. A local checkout is enough; no services are needed. (a) **hyper bumped, old expectations:** at `359fbbe`, run `cargo update -p hyper --precise 1.13.0` and change no test, then `cargo test -p wyrd-validate --no-fail-fast --test s3_client_nonconforming_responses --test s3_client_smoke_verbs`. This reproduces the #1159 failures (12 cases at `:728`) plus the smoke-verbs cases in (i)–(iii). (b) **new expectations, hyper reverted:** apply the full patch, then `git checkout 359fbbe -- Cargo.lock`, which reverts only the hyper delta. The rewritten `chunked-and-length-*`, `both`, `both headers` and bodiless cases go red, because hyper 1.12 passes both headers and the client refuses them. **GREEN** = the full patch on `359fbbe`. Do records the commands, the base SHA and the output of both REDs and the GREEN in `build-notes.md`. The patch's `Cargo.lock` hunk must contain hyper and nothing else. If cargo genuinely requires another package to move, name it and say why. AWS/time/`windows-sys` churn is not allowed, so that all three runs use one dependency graph apart from hyper.
- **Invariant to restore:** The validator's view of response framing matches what its HTTP layer delivers: when `Transfer-Encoding` is present it overrides `Content-Length` (RFC 9112 §6.3 rule 3, which hyper ≥ 1.13 enforces by dropping the header), and the client's docs and tests describe that reading and no other. Non-structural dependency-adaptation fix (principles.md §1.1). Minimal delta applies.
- **Repo + branch target:** getwyrd/wyrd @ main
- **Ordering note:** Standalone. Supersedes Dependabot #1159, which the human closes once this lands. Do NOT stack onto the Dependabot branch. Re-pinned at plan review to `origin/main` `359fbbe`, which has 7 Dependabot bumps since `6286eb9`. None of them touch hyper or any `crates/` source, so all line citations below hold at `359fbbe`.
- **Surfaces:** data
- **Difficulty:** low
- **Scope:**
  1. **Lockfile.** Bump hyper to 1.13.0 in `Cargo.lock` only, with `cargo update -p hyper --precise 1.13.0`. The root `Cargo.toml:104` requirement `"1.10.1"` already admits it, so leave it alone.
  2. **Test expectations.** Update the TE+CL expectations in `crates/validate/tests/s3_client_nonconforming_responses.rs` and `crates/validate/tests/s3_client_smoke_verbs.rs` to the chunked reading, as the Success criterion spells out per case. Keep each existing case, its name and its fixture bytes. Update the comments above them (`:1305`, `:2117`, `:3828`, `:4003-4004`, `:4110`), the module doc at `s3_client_nonconforming_responses.rs:16`, and the test names or section headers that now misdescribe a case. A rename is allowed only where the name asserts "refused"; record any rename in build-notes. In `an_answer_whose_framing_cannot_mark_its_end_is_refused_beside_its_status`, the listing-200 `both` case needs a success path. Either branch on the expected result or split it out, asserting `Ok(Listing)` the way the plain listing test does (`:551`). Do not widen `error_answer` / `listing_error` to swallow a success. In `a_get_2xx_whose_framing_cannot_mark_the_objects_end_keeps_its_status_and_is_not_streamed`, the malformed `"both headers"` body now streams, so assert that it fails when drained. Mirror how `a_chunked_get_2xx_streams_to_its_terminal_chunk_and_a_cut_one_fails` (`:4160`) drains a body and asserts a failure. Add the well-formed sibling fixture there.
  3. **Docs.** Fix the docs that still list TE+CL as refused or unreachable:
     - `crates/validate/src/s3.rs:23-26`: cite RFC 9112 §6.3, and that hyper drops `Content-Length`.
     - The `Framing::Untrusted` doc at `crates/validate/src/s3/response.rs:73-75`.
     - `crates/validate/src/s3/error.rs:139-140`.
     - `crates/validate/src/s3/answer.rs:181`.
     - `crates/validate/src/s3/answer.rs:527-529`. Keep the no-body qualification accurate for what 1.13 delivers on a HEAD or `304`.
     - `crates/validate/src/s3/body.rs:473-474`: "A response framed both ways … never gets here". A response framed both ways now DOES arrive as chunked.

  Plan's dead-code finding: no refusal code becomes dead. The catch-all `_ => untrusted()` at `response.rs:110` still refuses repeated or non-`chunked` codings and malformed `Content-Length`, and the `content_length` field of `Untrusted` / `BodyError::Framing` is still populated by those cases. So this is a doc change, not a code removal. If Do finds otherwise, remove the code and justify the removal in build-notes.

  **Out of scope:**
  - Restoring a diagnosis of the server's RFC 9112 §6.1 TE+CL violation (e.g. reading the raw head below hyper). File it separately if wanted.
  - Any other dependency bump.
  - Behaviour changes to `Framing::of`.
- **Repro instruction:** On `origin/main` = `359fbbe`: `cargo update -p hyper --precise 1.13.0`, then `cargo test -p wyrd-validate --no-fail-fast`. Expect the 12 `chunked-and-length-*` failures at `s3_client_nonconforming_responses.rs:728` (as in #1159's log), plus the smoke-verbs failures in (i)–(iii) of Defect. Also check whether hyper 1.13's other http1 change, #4270 ("error when final body chunk is shorter than content-length"), moves any other case. Plan found no case built on it, but those test binaries never ran under 1.13 in CI. Any further failure must be fixed or reported in build-notes, not masked.
- **External dependencies:** none
- **Test file:** crates/validate/tests/s3_client_nonconforming_responses.rs (with crates/validate/tests/s3_client_smoke_verbs.rs)
- **Verification posture:** The C4-verify gate earns a RED only from an ADDED `*/tests/*.rs` file (`engine/scripts/run-verify.sh:391-392,495`). This slice modifies existing suites in place, as the issue asks ("Keep the cases"). C4-verify therefore runs `-p wyrd-validate` GREEN-only. The two REDs in `Falsifiability` are demonstrated by Do in `build-notes.md` and reproduced by Check by hand, both on `359fbbe`:
  - Apply only the `Cargo.lock` hunk: red.
  - Apply the patch, then `git checkout 359fbbe -- Cargo.lock`: red.

  C4-ci (`cargo xtask ci`, gating) is the binding green. Everything is built and exercised at Check. Nothing is deferred off-Check.
- **Citations expected:** Do must cite `path:line` on `origin/main` (`359fbbe`) for every change. For RFC wording, mirror how `crates/validate/src/s3/response.rs:60-83` already cites RFC 9112 sections. For draining a streamed body and asserting it fails, mirror `s3_client_smoke_verbs.rs:4160`. For asserting a listing's entries, mirror `:551`.
- **Prior-art check (triage cycles):**
  - By path, `crates/validate/src/s3/response.rs` history is `31b9565` (introduced the refusal), `427887c` and `a47826c`. None touches TE+CL since.
  - Earlier hyper bumps #963 (1.10.1→1.11.1) and #989 (→1.12.0) merged lock-only.
  - #1159 is OPEN, `Cargo.lock` only, and blocked on this issue (comment by the maintainer).
  - No other open or closed PR on this framing rule.
  - Other crates: `crates/server/tests/s3_last_modified_agreement.rs:303-306` refuses TE+CL, but on raw socket bytes it parses itself, not through hyper, so it is unaffected.
  - `crates/validate` is the only hyper http1 *client* consumer in the workspace (`Cargo.toml:104`; `crates/validate/Cargo.toml:38`).
- **Disposition hint:** likely-fix

Plan-review response: all four findings are addressed in the brief.
1. The listing 200 now requires a success-capable `Ok(Listing)` assertion with its entries, and the error-response assertions are kept.
2. `body.rs:473-474` and `answer.rs:527-529` are added to the doc edits. Plan also found a TE+CL test the brief had missed, the bodiless (iii) at `:3813`.
3. The malformed `"both headers"` fixture is kept as a fail-on-consume negative case, with a separate well-formed sibling, and "Accepted" is qualified to well-formed bodies.
4. Every run and citation is pinned to `359fbbe`, and the RED (b) revert is limited to `git checkout 359fbbe -- Cargo.lock`, which is hyper-only.

The `Do model: sonnet` pin is also dropped, because the slice grew: there is a new fixture, a success path, and one more test.

## Open decision (human) — DECIDED 2026-12-06

**DECIDED 2026-12-06 (Eduard Ralph): accept a green-only C4-verify. Do records the two REDs in build-notes.md, and Check reproduces them by hand. No standalone discriminator file.**

- **Accept a green-only C4-verify** (Verification posture above), or ask Do to also add a small standalone discriminator file (e.g. `crates/validate/tests/s3_client_te_overrides_cl.rs`) that earns a gate-mechanical RED by reverting `Cargo.lock`. Plan chose no: it would duplicate cases the issue asks to keep in place, and the two-way RED is reproducible by hand in minutes.

## STOP discipline

Draft only until Check sign-off. Pushing to a feature/draft branch and opening a
draft PR MAY happen during the cycle (useful for CI feedback). The PR MUST NOT be
marked ready before sign-off accepts.

## Iteration 1 — carry-forward (from the previous attempt)
- Sign-off rationale: Keep the fix; correct the docs and the version floor. (1) Grammar: the new sentence in crates/validate/src/s3.rs:26-31 and docs/design/architecture/05-building-block-view.md:307 changes what the following "So are …" / "So is …" refers to, so the overrun rule now reads as "not refused". Move the new sentence after it, or repeat "refused" explicitly ("Bytes after the end the framing marks are refused too"). (2) Reported head: hyper 1.13 removes a Content-Length sent beside a Transfer-Encoding from the HeaderMap that Head::of reads (answer.rs:84-93). Qualify every promise of "every header field line as sent" or "nothing is filled in": answer.rs:1-4, :13, :71, :76-77, :125; s3_client_smoke_verbs.rs:47; 05-building-block-view.md:307. In the `both` cases of an_answer_whose_framing_cannot_mark_its_end_is_refused_beside_its_status (s3_client_smoke_verbs.rs:4001), assert answer.head.header_lines("content-length").next().is_none(). (3) Raise the hyper floor in Cargo.toml:104 to 1.13.0, per the convention at Cargo.toml:102 ("Floors: the versions Cargo.lock resolves"). (4) The lost diagnosis of a sender sending TE+CL (RFC 9112 §6.1) is deferred to getwyrd/wyrd#1165: cite it as `deferred: #1165` beside Framing::Untrusted (crates/validate/src/s3/response.rs:73-80) and in the s3.rs module doc, and keep the doc honest that the validator no longer reports that violation. Keep the RFC 9112 §6.3 citation complete: it also says such a message "ought to be handled as an error".
- Failing gate: C5 surviving mutants on the bundle diff (cargo mutants --in-diff) (advisory) — 2 mutants tested in 6m: 1 caught, 1 timeouts
- Full previous attempt preserved in `iteration-v1/` (patch.diff, build-notes.md, SUMMARY.md, check-*).
- Address the above; do NOT re-attempt the rejected approach unchanged. Satisfy the brief's Success criterion (the end result).

## Iteration 2 — carry-forward (from the previous attempt)
- Sign-off rationale: Iteration 3 — close the two remaining implementation findings from the adversarial review; no scope change.
- Failing gate: C5 surviving mutants on the bundle diff (cargo mutants --in-diff) (advisory) — 2 mutants tested in 6m: 1 caught, 1 timeouts
- Full previous attempt preserved in `iteration-v2/` (patch.diff, build-notes.md, SUMMARY.md, check-*).
- Address the above; do NOT re-attempt the rejected approach unchanged. Satisfy the brief's Success criterion (the end result).

## Iteration 3 — carry-forward (from the previous attempt)
- Sign-off rationale: Iteration 4 — one doc line, no other change.
- Failing gate: C5 surviving mutants on the bundle diff (cargo mutants --in-diff) (advisory) — 2 mutants tested in 6m: 1 caught, 1 timeouts
- Full previous attempt preserved in `iteration-v3/` (patch.diff, build-notes.md, SUMMARY.md, check-*).
- Address the above; do NOT re-attempt the rejected approach unchanged. Satisfy the brief's Success criterion (the end result).
