# Result — issue 1163 / validate-follow-hyper-1-13-te-overrides-cl

## 1. Spec (from brief.md)              ← Check verifies against THIS
- Defect: Dependabot #1159 (hyper 1.12.0 → 1.13.0, a `Cargo.lock`-only change) fails the `rust` job. hyper 1.13 drops `Content-Length` from a response that also carries `Transfer-Encoding` (hyperium/hyper#4264), so wyrd's S3 client in `crates/validate` never sees both headers, and its "refuse TE+CL" rule no longer fires. The #1159 CI log shows 12 cases failing at `crates/validate/tests/s3_client_nonconforming_responses.rs:728` (the `Verdicts::finish` assert): `chunked-and-length-{over,under,agreeing}` in `a_get_whose_length_disagrees_with_its_declaration_is_a_body_error` (cases at `:2117-2122`; now accepted as the whole 12293-byte object) and in `an_error_body_whose_length_disagrees_with_its_declaration_is_unreadable` (cases at `:1305-1310`, GET/PUT/DELETE; now read as a clean `Service { 503, SlowDown, "Please reduce your request rate." }` instead of `Unreadable`). The CI run stopped at that test binary, so the other `wyrd-validate` test binaries never ran under 1.13. Plan expects three more TE+CL tests in `crates/validate/tests/s3_client_smoke_verbs.rs` to fail as well: (i) the `"both"` framing in `an_answer_whose_framing_cannot_mark_its_end_is_refused_beside_its_status` (`:3987`, case built at `:4014-4027`). It includes a **listing's 200** (`:3996`), which under 1.13 parses as a successful `Listing`. The test's `error_answer` → `listing_error` path (`:4037`, `:4418-4423`, `:4446-4452`) turns that `Ok(Listing)` into a helper error, so changing the expected `Outcome` alone cannot make it green. (ii) The `"both headers"` case in `a_get_2xx_whose_framing_cannot_mark_the_objects_end_keeps_its_status_and_is_not_streamed` (`:4105`, case at `:4126-4136`). Its body is the raw, NOT chunk-encoded `"the bytes as sent"` (`:4109`, `:4111-4115`), so under 1.13 it is a malformed chunked body and will not read as `BodyError::Framing`. (iii) The `both` headers (`Transfer-Encoding: gzip, chunked` + `Content-Length: 5`, `:3820-3823`) in `a_bodiless_answer_whose_framing_no_server_may_send_stays_refused` (`:3813`; on a `304` at `:3831`, on a HEAD `200` at `:3854`). hyper's client `decoder` gives a HEAD or `304` no body before it looks at framing (hyper 1.12.0 `proto/h1/role.rs:1293-1307`). So if 1.13 strips `Content-Length` there too, these answers read like the `te_only` case: a `Transfer-Encoding` alone on a bodiless answer, which the client does not refuse (`crates/validate/src/s3/answer.rs:519-529`).
- Success criterion: On getwyrd/wyrd `origin/main` = `359fbbe`, with `Cargo.lock` changed only by `cargo update -p hyper --precise 1.13.0`, `cargo test -p wyrd-validate --no-fail-fast` passes and `cargo xtask ci` is green. Every existing TE+CL case in both test files is KEPT under its name, including its original fixture bytes, and asserts the chunked reading of RFC 9112 §6.3:
  - **Well-formed GET.** A GET with a well-formed chunked body is `Accepted` with the whole object (the `chunked-and-length-*` cases).
  - **Error body.** An error body is the parsed `Service` error, with status, code, message and request id asserted.
  - **Error `Answer`.** The 403 `Answer`s in (i) keep their status and request-id assertions, and report the outcome the same response gets with `Transfer-Encoding: chunked` alone.
  - **Listing 200.** The listing 200 in (i) is asserted through a success-capable path: `Ok(Listing)`, with its entries asserted to be exactly the page's keys (`list/a`). ListV1 is served a `listing_v1` page (`:2527`), ListV2 a `listing_v2` page (`:2512`).
  - **Malformed GET body.** The `"both headers"` GET in (ii) keeps its malformed raw body. It asserts the status and request id, that the 2xx is a `Fetched::Object`, and that the body **fails when consumed**, not that it is accepted. A NEW sibling case in the same test, with well-formed chunks (`"both headers, well-formed chunks"`), asserts that the whole object streams.
  - **Bodiless.** The bodiless cases in (iii) assert whatever 1.13 actually delivers, which is expected to be the `te_only`-shaped outcome on the same request. If any of them still passes unchanged under 1.13, it stays as is and build-notes says so.
  - **Docs.** No validator doc or comment still claims that a response carrying both headers is refused or "never gets here", including `body.rs:473-474` and `answer.rs:527-529`.
- Repo + branch target: getwyrd/wyrd @ main
- Scope: 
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

## 2. Disposition claimed               ← sign-off confirms or overrides
- Outcome: likely-fix
- Confidence: medium
- Recommendation: (set by Do)

## 3. Correctness (Check — chain)
- C1 Spec: none — brief.md
- C2 Reproduction (red pre-fix): none — (no gate configured)
- C3 Change: none — patch.diff
- C4 Wyrd gate: cargo xtask ci (fmt/clippy/build/test/deny/conformance): pass — xtask ci: all checks passed
- C4 per-fix red->green: this patch's test red pre-fix, green post-fix: pass —                as its own file to earn the full red->green.
- C4 diff coverage: changed lines executed by the patch's tests: unverifiable — cargo-llvm-cov is not installed, so diff coverage was not measured
- C5 surviving mutants on the bundle diff (cargo mutants --in-diff): fail — 2 mutants tested in 6m: 1 caught, 1 timeouts

## 4. Conformance (Check — stack)
- T1 Structure: none — (no gate configured)
- T2 Shape: none — (no gate configured)
- T3 Runtime: none — (no gate configured)
- T4 batched multi-pass rubric review (3x codex, union, triaged): pass — review-branch: 0 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/development/wyrd/wyrd-pdca/results/issue_
- T4 contribution artifacts complete (user-impact opener + tracker id in both): deferred — pr-description.md not drafted yet — the substantive T4 audit of the contribution artifacts runs at publish
- T4 tikv feature compiles (crate + server selection arms): pass —     Finished `dev` profile [unoptimized + debuginfo] target(s) in 10.82s
- T5 Judgment: none — reviewer + human sign-off
- T5 judgment: → see §5.

## 5. Advisory review (artifact-only, decorrelated)
Reviewer ran without build-notes.md. Summary:

Review of #1163, adapting validator expectations and documentation to hyper 1.13's Transfer-Encoding precedence: no implementation defect found; coverage sufficiency and fitness-to-purpose remain for human sign-off.

| Item | Verdict | Basis |
|------|---------|-------|
| C1 Spec | PASS | The brief makes the dependency adaptation falsifiable and explicitly authorizes the revised version floor and settled #1165 deferral (brief.md:8; brief.md:67; brief.md:78). |
| C2 Reproduction (red pre-fix) | PASS | Both independent controls fail in the expected five tests: 12 nonconforming-response cases plus three smoke tests, confirming a version-sensitive symptom (reviewer-red-a.log:45; reviewer-red-a.log:78; reviewer-red-b.log:109; reviewer-red-b.log:209). |
| C3 Change | PASS | The supported dependency floor and reported-header contract agree; only hyper moves in the lockfile, and the living architecture is current (Cargo.toml:106; crates/validate/src/s3/answer.rs:74; docs/design/architecture/05-building-block-view.md:307; reviewer-audit.log:3). |
| C4 Verification (red→green) | NEEDS-HUMAN | Decide whether execution evidence suffices without diff coverage — cargo-llvm-cov is absent, so changed-line coverage was not measured; independent functional green and frozen full-CI success are established (reviewer-green.log:530; gate-logs/C4-ci.log:5298; gate-logs/C4-diff-cov.log:12). |
| C5 Causal adequacy | PASS | The two controls isolate hyper's header normalization; there is no new capability probe or runtime guard, and exact header/body assertions distinguish the behaviors (reviewer-audit.log:4; crates/validate/tests/s3_client_smoke_verbs.rs:4066; crates/validate/tests/s3_client_smoke_verbs.rs:4241). |
| T1 Structure | PASS | Production Rust changes are documentation only; existing framing and dependency seams remain intact, with no new clock, mutable global, crate, or transaction path (reviewer-audit.log:4; crates/validate/src/s3/response.rs:96). |
| T2 Shape | PASS | Existing cases remain, listing success is checked through a success-capable path, and malformed bytes stay a negative case beside a separate valid sibling (crates/validate/tests/s3_client_smoke_verbs.rs:4085; crates/validate/tests/s3_client_smoke_verbs.rs:4219). |
| T3 Runtime | PASS | The real HTTP client passes 236 validator tests; assertions require complete bytes, precise error fields, and transport failure when malformed chunks are consumed (reviewer-audit.log:7; crates/validate/tests/s3_client_nonconforming_responses.rs:750; crates/validate/tests/s3_client_smoke_verbs.rs:4350). |
| T4 Contribution | N/A | Contribution prose is absent by design and its substantive audit must rerun at publish; the supplied batch-review log is clean and both TiKV feature checks independently pass (gate-logs/T4-contribution.log:10; gate-logs/T4-batch-review.log:13; reviewer-tikv.log:201). |
| T5 Judgment | PASS | Path-based merged-history and closed/rejected-PR checks reveal no competing framing fix; the reported-head limitation is explicitly tracked and settled under the rubric (reviewer-prior-art.json:109; reviewer-prior-art.json:148; crates/validate/src/s3/response.rs:83; AGENTS.md:215). |
| Validation — fitness-to-purpose | NEEDS-HUMAN | Confirm the adaptation satisfies the validator's intended purpose — automated response fixtures establish behavior, while acceptance of the resulting user-facing contract belongs to the maintainer (brief.md:8; crates/validate/src/s3.rs:23). |

Source citations are relative to `$PDCA_TARGET`; evidence citations are relative to this review directory. The disposable target identifies its base as `359fbbe78ffd1ebb6724c8b4f94818f5e5105e71`. Its working diff was restored byte-for-byte to `patch.diff` after both controls (`reviewer-audit.log:1`). No implementation changes were made.

The independent red→green evidence isolates the dependency change. Both REDs ran this command, using an absolute build directory and temporary directory inside the review sandbox:

```sh
cargo test --manifest-path target/Cargo.toml --offline --locked \
  -p wyrd-validate --no-fail-fast \
  --test s3_client_nonconforming_responses --test s3_client_smoke_verbs
```

- **RED A:** `git -C target stash push -- . ":!Cargo.lock"` left only the hyper lockfile bump. Exit 101: 26/28 nonconforming tests and 52/55 smoke tests passed; the failures were the expected TE+CL assertions (`reviewer-red-a.log:94`; `reviewer-red-a.log:194`). The original 12 cases reproduced, including the complete 12,293-byte GET and parsed `SlowDown` errors. The stash was popped.
- **RED B:** `git -C target stash push -- Cargo.lock Cargo.toml` retained the revised expectations with hyper 1.12. Exit 101 with the same five failing tests (`reviewer-red-b.log:1`; `reviewer-red-b.log:109`; `reviewer-red-b.log:209`). Reverting the manifest as well as the lockfile is necessary because the authorized new 1.13 floor otherwise prevents this counterfactual from resolving. The stash was popped.
- **GREEN:** `cargo test --manifest-path target/Cargo.toml --offline --locked -p wyrd-validate --no-fail-fast` passed all 236 tests (`reviewer-audit.log:7`). After both stash/pop controls, the CI rerun also passed all 28 nonconforming tests and all 55 smoke tests (`reviewer-ci.log:3972`; `reviewer-ci.log:4054`). This discharges the hand-reproduced REDs required by the accepted green-only C4-verify posture (`brief.md:67`).

The independent full-CI rerun has a target-state caveat, not a patch defect. `cargo xtask ci` completed with two reported check failures caused by the same absent `.github/advisory-db` gitlink: the index assertion and advisory-pin preparation (`reviewer-ci.log:4153`; `reviewer-ci.log:4171`; `reviewer-audit.log:6`). The failing assertion requires Git metadata that this synthetic target does not contain (`xtask/tests/advisory_db.rs:65`); the patch does not touch it. Formatting, clippy, build, docs lint/render, conformance, statics, deployment guard, and DST completed successfully. Full CI is adjudicated from the frozen log, which actually pins the advisory database, passes all three dependency-wall invocations, and ends with all checks passed (`gate-logs/C4-ci.log:4595`; `gate-logs/C4-ci.log:4618`; `gate-logs/C4-ci.log:4637`; `gate-logs/C4-ci.log:4640`; `gate-logs/C4-ci.log:5298`). Both TiKV feature-clippy commands also passed independently (`reviewer-tikv.log:102`; `reviewer-tikv.log:201`).

The advisory mutation result remains a timeout, not a clean mutation pass or an identified surviving defect. An independent `cargo mutants --dir target --in-diff patch.diff` run, with `--cap-lints true`, one job, and a 60-second test timeout, caught `ObjectBody::read → Ok(None)` and timed out on `Ok(Some(Default::default()))` (`reviewer-mutants-capped.log:3`). This matches the frozen gate's one-caught/one-timeout outcome at 300 seconds (`gate-logs/C5-mutants.log:12`). The selected function's executable code is unchanged; its changed lines are comments (`crates/validate/src/s3/body.rs:473`; `reviewer-audit.log:4`). Separately, `cargo llvm-cov --version` confirmed that coverage tooling is absent (`reviewer-coverage-tool.log:1`); no coverage claim is made.

The prior-art investigation used exact paths, not just issue titles. The seven affected S3 source/test histories at the pinned base identify the existing framing work; changed-file lists for all 25 closed/unmerged search candidates contain no competing change to those paths or this architecture document. Earlier hyper PRs #963 and #989 changed only `Cargo.lock` (`reviewer-prior-art.json:109`; `reviewer-prior-art.json:148`; `reviewer-prior-art.json:423`). The frozen batch-review log records three clean passes (`gate-logs/T4-batch-review.log:10`). Contribution-artifact validation is **N/A at Check**, with its substantive rerun owed at publish (`gate-logs/T4-contribution.log:10`).

The revised documentation preserves both parts of [RFC 9112 §6.3](https://www.rfc-editor.org/rfc/rfc9112.html#section-6.3): transfer-coding precedence and the recommendation to handle a message carrying both headers as an error. It explicitly records that the latter diagnosis is unavailable after hyper normalizes the head (`crates/validate/src/s3/response.rs:78`). The tracked #1165 deferral is settled under `AGENTS.md:215` and is not re-raised.

<!-- pdca:leaf-complete -->

### Advisory — adversary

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

### Advisory — code-review

No findings on either lens: no patch-introduced correctness defects or actionable reuse, simplification, or efficiency issues found.

Reviewed the dependency floor (`Cargo.toml:106`), service-error and whole-object assertions (`crates/validate/tests/s3_client_nonconforming_responses.rs:1313`, `crates/validate/tests/s3_client_nonconforming_responses.rs:2142`), listing/header assertions and malformed-versus-complete body consumption (`crates/validate/tests/s3_client_smoke_verbs.rs:4066`, `crates/validate/tests/s3_client_smoke_verbs.rs:4085`, `crates/validate/tests/s3_client_smoke_verbs.rs:4239`), and updated documentation. Citations were checked against the read-only target source.

Validation evidence: frozen C4-ci and C4-verify logs pass, including the affected tests. No tests were rerun. Diff coverage was unavailable; C5 reports one caught mutant and one timeout, with no surviving mutant reported. The timeout replaces an unchanged body-reading implementation selected through a comment-only hunk; it does not establish a defect introduced by this patch.

<!-- pdca:leaf-complete -->

### Advisory — security-review

Assets/boundaries touched: object-data and namespace-response integrity at the external S3 endpoint → validator boundary (§14.1–§14.2); shared HTTP dependency supply chain (§14.5).

No new security findings. No additional weakening identified beyond the TE+CL diagnosis explicitly deferred to #1165.

- `crates/validate/src/s3/response.rs:78` documents the lost diagnosis and its deferral. The malformed TE+CL fixture still requires a transport failure when consumed (`crates/validate/tests/s3_client_smoke_verbs.rs:4241`, helper at `:4350`); the well-formed sibling requires exact bytes. Connections remain single-request (`crates/validate/src/s3/wire.rs:137`), and buffered-body caps remain enforced (`crates/validate/src/s3/response.rs:355`, `crates/validate/src/s3/answer.rs:633`). Against §14.2 and §14.6–§14.7, no additional unchecked crossing or missing abuse-case regression was identified. Frozen C4-ci evidence records passing truncation, overrun, budget, and framing tests.
- `Cargo.lock:1701` updates only hyper and its version references, retaining a registry checksum; `Cargo.toml:106` raises its floor without adding features. No dependency, build-script, or CI-permission surface is added by the patch. Frozen C4-ci evidence records passing advisory, license, source, and dependency checks, preserving §14.5 Supply-chain compromise and §14.7 Supply-chain mitigations (ADR-0008 catalog reference; ADR-0003 and ADR-0030).

Read-only review of the target and frozen gate evidence; no build or tests run.
<!-- pdca:leaf-complete -->

## 6. NEEDS-HUMAN — items the human must clear before sign-off
- [ ] C4 Verification (red→green) — Decide whether execution evidence suffices without diff coverage — cargo-llvm-cov is absent, so changed-line coverage was not measured; independent functional green and frozen full-CI success are established (reviewer-green.log:530; gate-logs/C4-ci.log:5298; gate-logs/C4-diff-cov.log:12).
- [ ] Validation — fitness-to-purpose — Confirm the adaptation satisfies the validator's intended purpose — automated response fixtures establish behavior, while acceptance of the resulting user-facing contract belongs to the maintainer (brief.md:8; crates/validate/src/s3.rs:23).
- [ ] **Four docs still state the client's invariant without the exception this patch introduces.** The invariant says a response that is not "correctly framed" is "never reported as … a clean S3 error, a success". It is unqualified at:
- [ ] **In test (iii), the `both` rows check only that the answer is not refused. They do not check what the head looks like.** See `crates/validate/tests/s3_client_smoke_verbs.rs:3849` (304) and `:3872` (HEAD 200), checked only by `assert_eq!(&answer.outcome, …)` at `:3866` / `:3886`.
- [ ] **The brief's RED (b) recipe no longer reaches hyper 1.12.** This is informational and needs no rebuild. The brief says "apply the full patch, then `git checkout 359fbbe -- Cargo.lock`". The iteration-1 sign-off then raised the floor at `Cargo.toml:106` to `1.13.0`. With that floor, cargo quietly re-locks (`Updating hyper v1.12.0 -> v1.13.0`), so the leg runs **green**. With `--locked`, cargo refuses to resolve instead. I only got RED (b) after also reverting `Cargo.toml`. If `build-notes.md`, which I was not given, records RED (b) under the literal recipe, its red output cannot have come from that recipe. Please check that it says `Cargo.toml` was reverted too.
- [ ] C4 diff coverage: changed lines executed by the patch's tests unverifiable — cargo-llvm-cov is not installed, so diff coverage was not measured
- [ ] **The success criterion omits successful listings.** `brief.md:8,16` describes updating the smoke cases to an `Answer` outcome. But `s3_client_smoke_verbs.rs:3992-3997` includes a valid listing's 200 response; its call at `:4037` routes through `error_answer` (`:4418-4423`) and `listing_error` (`:4446-4452`), which turns an `Ok(Listing)` into a test-helper error. These paths are in `crates/validate/tests/`. Changing only the expected `Outcome` cannot make that case green. Specify the successful `Listing` result and require assertions on its entries through a success-capable test path; retain the status/code/message assertions for error responses.
- [ ] **The enumerated documentation edits cannot meet the stated criterion.** `brief.md:8` requires no validator comment to claim TE+CL is refused, but its edit list (`:16`) misses `crates/validate/src/s3/body.rs:473-474` (“A response framed both ways … never gets here”) and `crates/validate/src/s3/answer.rs:527-529` (“one beside a `Transfer-Encoding` … stays refused”). Add these to the documented behavior audit, including the no-body qualification in the latter, so completing the listed edits does not leave contradictory contracts.
- [ ] **Keeping a case name while repairing its malformed input loses coverage.** `brief.md:8,16` requires keeping every TE+CL case but permits converting the `"both headers"` body into valid chunks. The existing fixture sends raw `"the bytes as sent"` (`crates/validate/tests/s3_client_smoke_verbs.rs:4109-4114,4127-4131`); it is a malformed chunked response, not an acceptable object. Replacing those bytes removes that negative case. Require the original fixture to remain and assert failure when the streamed body is consumed under the chunked interpretation; add a separate well-formed fixture for acceptance. Qualify “a GET is Accepted” accordingly.
- [ ] **The reproduction names two different bases.** `brief.md:17` identifies `origin/main` as `6286eb9`, while read-only `git rev-parse HEAD origin/main` in the supplied target resolves both to `359fbbe78ffd1ebb6724c8b4f94818f5e5105e71`. This is material to the dependency experiment: `git diff 6286eb9 HEAD -- Cargo.lock` includes AWS SDK/runtime upgrades, and target `Cargo.lock:208-209` now resolves `aws-sdk-s3` to 1.161.0 rather than 1.157.0. Pin both RED demonstrations and GREEN to the same resolved base, and specify reverting only the hyper delta, so the recorded evidence does not mix different dependency graphs.

## 7. Proven / not proven
- Proven by which oracle: gates overall = pass (stub oracles).
- Unproven / needs manual run: anything flagged in §6.

## 8. Ready-to-ship attachments
- patch.diff
- tracker-comment.md     (ALWAYS, every tracker item)
- build-notes.md         (builder rationale — for the human, not the reviewer)

## 9. Check sign-off                     ← human completes Check here
- Disposition confirmed / overridden:
- Outcome: iterated-to-Do
- Iteration delta (if iterating): Iteration 3 — close the two remaining implementation findings from the adversarial review; no scope change.
1. Qualify the framing invariant everywhere it is stated unqualified, since the patch now reports a TE+CL response (e.g. chunked-and-length-over, a 503) as a clean S3 error: crates/validate/src/s3/response.rs:1-2, crates/validate/src/s3/wire.rs:3-4, crates/validate/src/s3.rs:18-20 (so it no longer contradicts the new sentence at s3.rs:28-33), docs/design/architecture/05-building-block-view.md:307. Wording along the lines of "(except a Content-Length beside a Transfer-Encoding, which hyper drops; deferred: #1165)".
2. crates/validate/src/s3/body.rs:474-478: keep the full RFC 9112 §6.3 quote including "ought to be handled as an error", not only the override clause.
3. crates/validate/tests/s3_client_smoke_verbs.rs test (iii), the `both` rows (304 at ~:3849, HEAD 200 at ~:3872): in addition to the outcome, assert carries_codings(&answer, &["gzip, chunked"]) and answer.head.header_lines("content-length").next().is_none(), so the comment at ~:3836-3841 is actually pinned.
4. Rename the tests/section headers whose names say "refused" but now hold non-refused `both` cases: a_bodiless_answer_whose_framing_no_server_may_send_stays_refused (~:3822), an_answer_whose_framing_cannot_mark_its_end_is_refused_beside_its_status (~:4005) and the section header at ~:4002. Leave …_keeps_its_status_and_is_not_streamed (~:4173) as the brief requires.
Note for evidence: with the hyper floor at 1.13.0 (Cargo.toml), RED (b) on hyper 1.12 requires reverting both Cargo.toml and Cargo.lock to 359fbbe; record it that way.
- By / date: Eduard Ralph / 2026-12-07

## 10. Act candidates (hints for the next Act review)
- Plan advisory: 4 finding(s); brief revised: yes (plan-advisory-*.md)
- (empty is the common case)
