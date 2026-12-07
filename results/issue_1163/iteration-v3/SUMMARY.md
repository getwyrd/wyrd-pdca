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
- C4 diff coverage: changed lines executed by the patch's tests: unverifiable — no changed line carries an lcov record, so diff coverage was not measured
- C5 surviving mutants on the bundle diff (cargo mutants --in-diff): fail — 2 mutants tested in 6m: 1 caught, 1 timeouts

## 4. Conformance (Check — stack)
- T1 Structure: none — (no gate configured)
- T2 Shape: none — (no gate configured)
- T3 Runtime: none — (no gate configured)
- T4 batched multi-pass rubric review (3x codex, union, triaged): pass — review-branch: 0 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/development/wyrd/wyrd-pdca/results/issue_
- T4 contribution artifacts complete (user-impact opener + tracker id in both): deferred — pr-description.md not drafted yet — the substantive T4 audit of the contribution artifacts runs at publish
- T4 tikv feature compiles (crate + server selection arms): pass —     Finished `dev` profile [unoptimized + debuginfo] target(s) in 11.09s
- T5 Judgment: none — reviewer + human sign-off
- T5 judgment: → see §5.

## 5. Advisory review (artifact-only, decorrelated)
Reviewer ran without build-notes.md. Summary:

Review of #1163’s hyper 1.13 framing adaptation for `wyrd-validate`: no confirmed patch defect; fitness-to-purpose remains for human sign-off.

| Item | Verdict | Basis |
|------|---------|-------|
| C1 Spec | PASS | The accepted scope defines observable outcomes for valid, malformed, error, listing, and bodiless responses; the later sign-off explicitly authorizes the manifest floor and settles diagnosis under #1165 (`brief.md:9`, `brief.md:78`). |
| C2 Reproduction (red pre-fix) | PASS | With original tests and only hyper upgraded, the predicted 12 nonconforming subcases and three smoke tests fail for changed framing behavior (`review-red-a.log:40`, `review-red-a.log:94`, `review-red-a.log:194`). |
| C3 Change | PASS | The dependency graph changes only hyper; its minimum version now enforces the behavior assumed by the tests, with no executable production Rust changes (`target/Cargo.toml:106`, `target/Cargo.lock:1702`, `review-static.log:1`). |
| C4 Verification (red→green) | PASS | Both independent negative configurations fail and all 236 validator tests pass with the patch; frozen full CI passes, while the independent full-CI attempt has a snapshot-metadata caveat detailed below (`review-reproduction.log:6`, `review-red-b.log:109`, `gate-logs/C4-ci.log:5298`). |
| C5 Causal adequacy | PASS | Swapping hyper reverses the outcomes without changing production logic, establishing the dependency mismatch; no capability probe or runtime guard masks another cause, and #1165 remains a settled deferral (`target/crates/validate/src/s3/response.rs:80`, `review-static.log:5`, `review-red-b.log:55`). |
| T1 Structure | PASS | Existing client seams, clocks, framing checks, and state remain intact; all six changed production Rust files differ only in comments (`review-static.log:1`, `target/crates/validate/src/s3/response.rs:98`). |
| T2 Shape | PASS | The patch stays within the approved adaptation and documents the visible header loss and remaining refusal rules in the living architecture (`target/crates/validate/src/s3.rs:26`, `target/crates/validate/src/s3/answer.rs:74`, `target/docs/design/architecture/05-building-block-view.md:307`). |
| T3 Runtime | PASS | Real compilation and loopback HTTP exercise exact object bytes, parsed service errors, listings, bodiless responses, and malformed-body consumption; no service or simulated substitute is needed for this defect (`review-green.log:448`, `review-green.log:530`, `target/crates/validate/tests/s3_client_smoke_verbs.rs:4258`). |
| T4 Contribution | N/A | Publication artifacts are intentionally absent and their substantive audit must rerun at publish; path-based prior art and the frozen batch-review evidence were checked separately below (`gate-logs/T4-contribution.log:10`, `gate-logs/T4-batch-review.log:13`). |
| T5 Judgment | PASS | The tests retain negative cases and assert exact contents, response metadata, and the missing length header; the new listing success path does not weaken the error helper (`target/crates/validate/tests/s3_client_smoke_verbs.rs:4110`, `target/crates/validate/tests/s3_client_smoke_verbs.rs:4133`, `target/crates/validate/tests/s3_client_smoke_verbs.rs:4265`). |
| Validation — fitness-to-purpose | NEEDS-HUMAN | Confirm that the demonstrated behavior meets the intended deployment-validation use before ready-for-review sign-off — automated framing tests establish behavior, not product fitness; the #1165 deferral is already settled (`brief.md:73`, `brief.md:78`). |

The independent version-swap experiment establishes the cause and preserves the reviewed patch. The disposable target represents base `359fbbe78ffd1ebb6724c8b4f94818f5e5105e71` as local commit `8be6c46b2341c0f3ffde63e4d8c71dcf1f53839a`. Both negative runs used `cargo test --locked --offline -p wyrd-validate --no-fail-fast --test s3_client_nonconforming_responses --test s3_client_smoke_verbs`:

- **Old expectations, hyper 1.13:** stashed the patch and restored only its `Cargo.lock`. Nonconforming responses: 26 tests passed, two failed with all 12 predicted subcases. Smoke verbs: 52 passed, three failed. Exit 101 (`review-red-a.log:94`, `review-red-a.log:194`).
- **New expectations, hyper 1.12:** stashed only `Cargo.toml` and `Cargo.lock`. The approved 1.13 minimum must also be reverted to permit this experiment; a lock-only reversal no longer admits 1.12. The same two plus three tests failed for retained length headers and framing refusals. Exit 101 (`review-red-b.log:55`, `review-red-b.log:109`, `review-red-b.log:209`).
- **Full patch:** `cargo test --locked --offline -p wyrd-validate --no-fail-fast` passed all 236 tests, with none ignored. Both stashes were popped, and the restored diff was compared byte-for-byte with `patch.diff` (`review-green.log:265`, `review-green.log:530`, `review-static.log:3`). Commands and setup are recorded in `review-reproduction.log`.

The acceptance assertions remain discriminating. The existing error-body cases compare status, code, message, and request id through `mismatch` (`target/crates/validate/tests/s3_client_nonconforming_responses.rs:745`); GET acceptance compares the whole object (`:811`). The listing branches use the appropriate V1/V2 page, require exactly `list/a` with size 7, and retain page status, request id, and header assertions (`target/crates/validate/tests/s3_client_smoke_verbs.rs:4033`, `:4110`). The original malformed raw-body fixture remains, its failure must occur during consumption, and the separate well-formed sibling must stream exactly the sent bytes (`:4244`, `:4265`). Bodiless TE+CL cases preserve the coding and assert no reported length (`:3852`). Only the two test names that asserted refusal were renamed.

The documentation states the accepted limitation without weakening the overrun rule. It matches hyper’s [1.13 header removal](https://github.com/hyperium/hyper/blob/v1.13.0/src/proto/h1/role.rs#L1168-L1173) and includes both precedence and error-handling guidance from [RFC 9112 §6.3](https://www.rfc-editor.org/rfc/rfc9112.html#section-6.3). The lost sender-violation diagnosis is explicitly tracked as `deferred: #1165`; it is not reopened here (`target/crates/validate/src/s3.rs:28`, `target/crates/validate/src/s3/response.rs:80`). No new clock lifecycle, trait seam, parser, transaction, global state, or workflow change requires an additional rubric finding. The target root rubric was applied; no `INTEGRATION.md` was supplied or present in the target.

The frozen gates support the following conclusions, with their limitations kept explicit:

| Gate | Assessment | Evidence |
|------|------------|----------|
| C4-ci | PASS from frozen evidence | The log includes real compilation, tests, docs lint/render, dependency audits at the recorded RustSec pin, conformance, static guards, and DST; it ends with all checks passed (`gate-logs/C4-ci.log:11`, `:4592`, `:4641`, `:5298`). |
| C4-verify | PASS, green-only | The validator suite passed; the wrapper explicitly did not perform a red run. Independent red runs above discharge that part (`gate-logs/C4-verify.log:65`; accepted posture at `brief.md:67`). |
| C4-diff-cov | N/A for a changed-production-line percentage | Instrumented tests ran, but none of the 81 changed production lines had a coverage record. Independent comparison confirms those production edits are comments; no percentage was measured or claimed (`gate-logs/C4-diff-cov.log:564`, `review-static.log:1`). |
| C5-mutants | FAIL (timeout; advisory) | Unmutated baseline passed; one mutant was caught and one timed out after 300 seconds. The timeout replaces `ObjectBody::read` with endless empty pieces; it is not a reported surviving mutant or evidence of a defect introduced by these comment-only production edits (`gate-logs/C5-mutants.log:12`). |
| T4-batch-review | PASS from frozen evidence | Three review passes report no findings. This report independently checks the patch rather than inferring correctness from those passes (`gate-logs/T4-batch-review.log:10`). |
| T4-contribution | N/A | `pr-description.md` is absent by design; the contribution audit must run at publish (`gate-logs/T4-contribution.log:10`). |
| host-tikv | PASS from frozen evidence | Both requested feature-enabled clippy commands finish successfully; this establishes compilation, not a live TiKV service run (`gate-logs/host-tikv.log:111`, `:210`). |

The independent full-CI rerun has a target-state limitation, not a patch defect. The disposable snapshot omits the `.github/advisory-db` gitlink: `git ls-tree HEAD .github/advisory-db` returned no entry. The existing index test fails on that exact absence (`review-ci.log:3972`, `target/xtask/tests/advisory_db.rs:67`), and the pinned dependency audit cannot run against the missing metadata. The frozen real-worktree log records pin `40f5be6fb12ed93fc591bf4ab23b7d793b3f2239` and successful dependency audits (`gate-logs/C4-ci.log:4594`, `:4618`, `:4637`). No shim, substituted advisory database, or code-only claim is used to call the local full run green. The command finished with exit 1 and exactly those two metadata-related check failures (`review-ci.log:4656`). Formatting, clippy, compilation, docs lint/render, dependency-usage scanning, conformance, static guards, and the DST tier completed successfully; the 53-test custodian simulation suite passed (`review-ci.log:4576`). The workspace test command stopped at the failing advisory-db test binary, so later xtask binaries are covered by the frozen full-CI log, not this local run.

The prior-art audit ran by affected path and inspected closed/unmerged file lists. GitHub history was queried at the specified base for all 11 changed paths, including both pages of `Cargo.lock` history. The framing file’s history matches `31b9565`, `427887c`, and `a47826c`; the merged work is [#934](https://github.com/getwyrd/wyrd/pull/934), [#1034](https://github.com/getwyrd/wyrd/pull/1034), and [#1042](https://github.com/getwyrd/wyrd/pull/1042). Closed/unmerged search candidates were checked through their actual changed filenames: none touches the validator sources or either test file; overlaps in manifests concern other dependencies. [#963](https://github.com/getwyrd/wyrd/pull/963), [#989](https://github.com/getwyrd/wyrd/pull/989), and the still-open [#1159](https://github.com/getwyrd/wyrd/pull/1159) each change only `Cargo.lock`. No competing framing adaptation was found. Query results and path lists are retained in `review-prior-art.json`.

<!-- pdca:leaf-complete -->

### Advisory — adversary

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

### Advisory — code-review

No findings on either lens: no introduced correctness bugs or actionable reuse, simplification, or efficiency issues found.

- The hyper floor matches the lockfile (`Cargo.toml:106`); the lockfile changes only hyper and references to its version.
- Revised expectations verify parsed error fields and exact object bytes (`crates/validate/tests/s3_client_nonconforming_responses.rs:1314`, `crates/validate/tests/s3_client_nonconforming_responses.rs:2145`). Listing success checks entries and response headers; malformed chunks must fail during consumption, while well-formed chunks must stream completely (`crates/validate/tests/s3_client_smoke_verbs.rs:4108`, `crates/validate/tests/s3_client_smoke_verbs.rs:4263`). Existing assertion helpers are reused.

Validation: all 45 diff hunks match the read-only target. Frozen C4-ci and C4-verify logs pass; tests were not rerun. Diff coverage is unavailable for comment-only production edits. C5 reports one caught mutant and one timeout replacing the unchanged `ObjectBody::read` implementation (`crates/validate/src/s3/body.rs:451`), not an introduced defect.

<!-- pdca:leaf-complete -->

### Advisory — security-review

Assets/boundaries touched: object-response integrity at the external S3 peer → validator boundary (§14.1 bulk data; §14.2 Internet/relying applications), and the shared HTTP dependency supply chain (§14.3; §14.5 Supply-chain compromise).

No new security findings. Beyond the explicitly settled TE+CL diagnostic deferral (#1165), no weakening of the modeled defences was identified.

- `crates/validate/src/s3/response.rs:80` documents the lost TE+CL diagnosis and its deferral; it is not reopened here. At the external-input boundary (§14.2), the malformed dual-header fixture still must fail when consumed (`crates/validate/tests/s3_client_smoke_verbs.rs:4265`, with the transport-error assertion at `:4374`). Connections still carry only one request (`crates/validate/src/s3/wire.rs:138`), and buffered-body limits remain enforced on received bytes (`crates/validate/src/s3/response.rs:357`). No additional missing abuse-case test was identified under §14.6–§14.7.
- `Cargo.toml:106` and `Cargo.lock:1702` update the existing hyper dependency and its checksum without adding dependencies or enabling features. The §14.5/§14.7 supply-chain controls remain intact: frozen `gate-logs/C4-ci.log` records passing advisory, license, source and dependency checks, plus all 28 nonconforming-response and 55 smoke-verb tests.

Reading review only; no build or tests were run, and the target was not modified.
<!-- pdca:leaf-complete -->

## 6. NEEDS-HUMAN — items the human must clear before sign-off
- [ ] Validation — fitness-to-purpose — Confirm that the demonstrated behavior meets the intended deployment-validation use before ready-for-review sign-off — automated framing tests establish behavior, not product fitness; the #1165 deferral is already settled (`brief.md:73`, `brief.md:78`).
- [ ] **The brief's RED (b) recipe now goes GREEN.** The patch raises the floor to `hyper = { version = "1.13.0", … }` at `Cargo.toml:106` (an iteration-1 sign-off item). After that, "apply the patch, then `git checkout 359fbbe -- Cargo.lock`" no longer tests hyper 1.12. I ran exactly that, and cargo printed `Locking 1 package to latest compatible version` / `Updating hyper v1.12.0 -> v1.13.0`. It then passed `s3_client_nonconforming_responses` 28/28 and `s3_client_smoke_verbs` 55/55. With `--locked` the command fails on the lockfile instead, so neither variant produces a test RED. The real RED (b) needs `git checkout 359fbbe -- Cargo.lock Cargo.toml`. With that, I got 5 failing tests, each for the right reason:
- [ ] **One header promise was not qualified.** `crates/validate/src/s3/answer.rs:126` documents `Head::header_lines` as "Every field line of header `name` (any case), its value as sent, in order." The iteration-1 sign-off asked to qualify every promise of header lines "as sent". The patch did that for `fields()` (`answer.rs:134`) and the `Head` struct (`:74-87`), but not here. Concrete case: a 403 sent with `Transfer-Encoding: chunked` and `Content-Length: 72`. `header_lines("content-length")` returns nothing, and the patch's own tests assert exactly that (`s3_client_smoke_verbs.rs:4089-4092` `as_chunked_alone`, `:3852-3856` `coding_alone`). This is a public accessor, and #1165 is the obvious caller that would try it to detect TE+CL. The fix is a one-line doc qualification ("…as sent, but a `Content-Length` hyper drops beside a `Transfer-Encoding` ([`Head`])").
- [ ] C4 diff coverage: changed lines executed by the patch's tests unverifiable — no changed line carries an lcov record, so diff coverage was not measured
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
- Iteration delta (if iterating): Iteration 4 — one doc line, no other change.
crates/validate/src/s3/answer.rs:126: the doc of Head::header_lines still promises "Every field line of header `name` (any case), its value as sent, in order." Qualify it the same way fields() (answer.rs:134) and the Head struct (:74-87) were qualified in iteration 3: a Content-Length sent beside a Transfer-Encoding is dropped by hyper and is not returned (deferred: #1165). Sweep answer.rs once more for any other unqualified "as sent" promise and qualify it likewise; touch nothing else.
- By / date: Eduard Ralph / 2026-12-07

## 10. Act candidates (hints for the next Act review)
- Plan advisory: 4 finding(s); brief revised: yes (plan-advisory-*.md)
- (empty is the common case)
