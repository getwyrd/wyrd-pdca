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
- T4 tikv feature compiles (crate + server selection arms): pass —     Finished `dev` profile [unoptimized + debuginfo] target(s) in 10.95s
- T5 Judgment: none — reviewer + human sign-off
- T5 judgment: → see §5.

## 5. Advisory review (artifact-only, decorrelated)
Reviewer ran without build-notes.md. Summary:

The hyper 1.13 adaptation of wyrd-validate’s TE+CL tests and documentation has no identified patch defect; independent red→green checks pass, and fitness-to-purpose remains for human sign-off.

| Item | Verdict | Basis |
|------|---------|-------|
| C1 Spec | PASS | The dependency adaptation has observable success and failure criteria, and the carry-forward explicitly authorizes the higher version floor and documented limitation; `brief.md:7`, `brief.md:78`, `Cargo.toml:106`. |
| C2 Reproduction (red pre-fix) | PASS | Old expectations with only hyper upgraded fail in the two intended suites: 12 TE+CL cases across two nonconforming-response tests, plus three smoke tests; `review-red-a.log:44`, `review-red-a.log:77`, `review-red-a.log:194`. |
| C3 Change | PASS | The original negative fixtures remain discriminating while successful listings require exact entries, status, request id and the retained header; `crates/validate/tests/s3_client_smoke_verbs.rs:4108`, `crates/validate/tests/s3_client_smoke_verbs.rs:4244`. |
| C4 Verification (red→green) | PASS | Both independent red directions fail at behavioral assertions, then the restored patch passes all 236 validator tests; the frozen full CI also passes; `review-evidence.log:6`, `review-evidence.log:8`, `gate-logs/C4-ci.log:5298`. |
| C5 Causal adequacy | PASS | Reverting hyper restores the former refusal and fails the new expectations, establishing the dependency’s header semantics as the cause; no capability probe or runtime guard is introduced; `review-red-b.log:175`, `review-red-b.log:194`, `review-evidence.log:3`. |
| T1 Structure | PASS | The existing framing and transport boundaries remain intact: all six changed production Rust files differ only in comments, with no new trait, global state, clock or crate root; `review-evidence.log:3`, `crates/validate/src/s3/response.rs:98`. |
| T2 Shape | PASS | The dependency graph changes only hyper, its manifest floor prevents unsupported resolution, and the living architecture describes the observable header loss; `review-evidence.log:2`, `Cargo.toml:106`, `docs/design/architecture/05-building-block-view.md:307`. |
| T3 Runtime | PASS | Actual compiled client tests over loopback distinguish complete chunks from malformed bodies and retain the other framing refusals; no external service or tool shim substitutes for the transport; `crates/validate/tests/s3_client_smoke_verbs.rs:4263`, `review-final-green.log:198`, `review-final-green.log:280`. |
| T4 Contribution | N/A | Commit/PR artifact review is due at publish, when those artifacts exist; the required substantive audit must rerun then, so its intentional absence at Check needs no human waiver; `gate-logs/T4-contribution.log:10`. |
| T5 Judgment | PASS | Affected-path merged history and all 25 closed-unmerged PR file lists reveal no competing framing fix; the explicitly tracked #1165 limitation remains settled and no scope expansion is needed; `review-prior-art.json:1214`, `crates/validate/src/s3/response.rs:85`, `brief.md:78`. |
| Validation — fitness-to-purpose | NEEDS-HUMAN | Confirm that the demonstrated framing outcomes are fit for the intended validator release—automated tests establish transport behavior, while operational fitness remains the human sign-off decision; `brief.md:7`, `review-evidence.log:8`. |

Repository citations resolve against the supplied `$PDCA_TARGET`; evidence and brief citations resolve in the review directory. The disposable target identifies its base as `359fbbe78ffd1ebb6724c8b4f94818f5e5105e71`; no stale-target caveat applies. Its tracked patch was restored byte-for-byte after both experiments (`review-evidence.log:1`, `review-evidence.log:4`).

**Independent verification establishes the requested two-way discriminator.** All runs used the supplied target and `CARGO_TARGET_DIR="$PDCA_TARGET/pdca-reviewer-1163-build"`:

- RED A: stash the full patch, restore only its `Cargo.lock`, then run `cargo test --frozen -p wyrd-validate --no-fail-fast --test s3_client_nonconforming_responses --test s3_client_smoke_verbs`. Exit 101: 26 passed/2 failed and 52 passed/3 failed (`review-red-a.log:94`, `review-red-a.log:194`). The observed outcomes include accepted complete objects, parsed service errors, successful listings, and the bodiless result replacing the old refusal.
- RED B: restore the patch, then stash only `Cargo.lock` and `Cargo.toml` and run the same command. Exit 101 with five failing tests across the same two suites: 26 passed/2 failed and 52 passed/3 failed (`review-red-b.log:109`, `review-red-b.log:209`). Restoring the manifest is necessary because the authorized new `1.13.0` floor would prevent executing hyper 1.12 with a lockfile-only revert; this diagnostic change preserves the new tests and introduces no unrelated dependency change.
- GREEN: restore both files and run `cargo test --frozen -p wyrd-validate --no-fail-fast`. Exit 0: 236 passed, none failed or ignored, including 28 nonconforming-response tests and 55 smoke tests (`review-final-green.log:198`, `review-final-green.log:280`, `review-final-green.log:298`).

Independent `git diff --check`, `cargo fmt --all -- --check`, `typos`, docs lint, and `cargo clippy --frozen -p wyrd-validate --all-targets -- -D warnings` also passed (`review-scanners.log:1`, `review-scanners.log:223`). A parsed lockfile comparison confirms that only hyper’s version, checksum and references change. Removing comment lines from each changed production Rust source yields identical before/after content (`review-evidence.log:2`, `review-evidence.log:3`).

**The frozen gates support the broad green, with explicit advisory limits.** Instance-root wrappers are outside the supplied target; their complete runs are assessed from their captured logs, without claiming an independent full-workspace CI, TiKV, coverage or mutation rerun.

| Gate | Assessment | Evidence |
|------|------------|----------|
| C4-ci | PASS from frozen execution | The log includes typos, docs lint/render, guards, formatting, workspace clippy/build/tests, dependency checks and DST checks, ending with all checks passed; `gate-logs/C4-ci.log:11`, `gate-logs/C4-ci.log:5298`. |
| C4-verify | PASS, green-only as authorized | All validator suites pass; the log explicitly says no isolated red was run. The independent experiments above supply both reds; `gate-logs/C4-verify.log:65`, `brief.md:67`. |
| C4-diff-cov | N/A to changed executable production lines; measurement unavailable | No changed production line has an LCOV region. Independent source comparison establishes that these production changes are comments, so no coverage percentage is claimed; `gate-logs/C4-diff-cov.log:327`, `review-evidence.log:3`. |
| C5-mutants | Advisory run remains non-green; no surviving mutant reported | Baseline passes, one mutant is caught, and replacing `ObjectBody::read` with endless empty pieces times out after 300 seconds. A timeout does not establish a surviving assertion mutant or a defect in this comment/test/dependency patch; `gate-logs/C5-mutants.log:12`, `gate-logs/C5-mutants.log:14`. |
| T4-batch-review | PASS from frozen execution | Three passes report no findings and the union reports zero blocking findings; `gate-logs/T4-batch-review.log:10`. |
| T4-contribution | N/A | Artifacts are intentionally drafted later; substantive contribution review reruns at publish; `gate-logs/T4-contribution.log:10`. |
| host-tikv | PASS from frozen execution | Both requested feature-enabled clippy builds finish successfully; `gate-logs/host-tikv.log:111`, `gate-logs/host-tikv.log:210`. |

**The applicable rubric surfaces are covered.** Error expectations compare status, code, message and request id (`crates/validate/tests/s3_client_nonconforming_responses.rs:742`). Listing assertions require the exact key/size and one correctly reported page, not merely a count (`crates/validate/tests/s3_client_smoke_verbs.rs:4108`). The original malformed raw-body fixture must produce a transport failure when drained, and its well-formed sibling must reproduce every byte (`crates/validate/tests/s3_client_smoke_verbs.rs:4265`, `crates/validate/tests/s3_client_smoke_verbs.rs:4374`). Header documentation and the architecture now acknowledge hyper’s removal of `Content-Length`; the #1165 deferral is not reopened (`crates/validate/src/s3/answer.rs:74`, `docs/design/architecture/05-building-block-view.md:307`).

The prior-art investigation queried merged history by the affected source, test, manifest, lockfile and architecture paths at the pinned base, then inspected changed filenames for all 25 closed-unmerged PRs. None touches the changed validator source/tests or architecture page; overlapping manifest/lock changes concern other dependencies. The recorded paths, commits, query and PR file lists are in `review-prior-art.json:1`. No undischarged external dependency remains: the real compiler, hyper versions, client and socket fixtures were exercised, and those fixtures demonstrably produce the forbidden outcomes in the red legs. No `INTEGRATION.md` is present in the supplied target (`review-evidence.log:10`).

<!-- pdca:leaf-complete -->

### Advisory — adversary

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

### Advisory — code-review

- No findings on either advisory lens: no introduced correctness bugs or actionable reuse, simplification, or efficiency issues identified. The revised tests check exact object bytes (`crates/validate/tests/s3_client_nonconforming_responses.rs:2145`), parsed service errors including request IDs through the existing helper (`crates/validate/tests/s3_client_nonconforming_responses.rs:1314`), successful listings and retained headers (`crates/validate/tests/s3_client_smoke_verbs.rs:4108`), and malformed versus complete chunked streams (`crates/validate/tests/s3_client_smoke_verbs.rs:4263`).

Validation used the frozen gate evidence: C4-ci and C4-verify passed; diff coverage was unmeasured for comment-only production changes; C5 recorded one caught mutant and one timeout in the otherwise unchanged `ObjectBody::read`. All 48 diff hunks match the read-only target. Tests were not rerun.

<!-- pdca:leaf-complete -->

### Advisory — security-review

Assets/boundaries touched: object-data integrity at the external S3 endpoint → validator boundary (§14.1–§14.2), and the shared HTTP dependency supply chain (§14.5).

No new security findings; no additional weakening of the threat-model defences identified beyond the diagnostic loss already deferred to #1165.

- `crates/validate/src/s3/response.rs:80` explicitly records that hyper removes `Content-Length` beside `Transfer-Encoding` and that reporting the sender's violation is deferred to #1165. This settled deferral is not re-raised. The connector still uses one connection per request (`crates/validate/src/s3/wire.rs:138`) and fails when checking trailing bytes fails (`crates/validate/src/s3/wire.rs:338`), preserving the relevant untrusted-response boundary (§14.2 Internet).
- `crates/validate/tests/s3_client_smoke_verbs.rs:4265` requires the original malformed TE+CL body to fail during consumption; the well-formed sibling must return the exact bytes. Existing truncation tests still reject missing terminal chunks and final CRLFs (`crates/validate/tests/s3_client_nonconforming_responses.rs:2030`). No missing abuse-case test attributable to this diff was identified (§14.6–§14.7).
- `Cargo.lock:1702` pins the hyper update with its registry checksum; `Cargo.toml:106` raises the version floor without adding features. The diff adds no packages, build scripts, or CI actions. Frozen C4-ci evidence records passing advisory, license, source, and unused-dependency checks (§14.5 Supply-chain compromise; §14.7 Supply-chain; ADR-0030).

Reading-only review using target source and frozen gate evidence; no builds or tests run. C4-verify is green-only; C5 records one caught mutant and one timeout, not a demonstrated security regression.
<!-- pdca:leaf-complete -->

## 6. NEEDS-HUMAN — items the human must clear before sign-off
- [x] Validation — fitness-to-purpose — Confirm that the demonstrated framing outcomes are fit for the intended validator release—automated tests establish transport behavior, while operational fitness remains the human sign-off decision; `brief.md:7`, `review-evidence.log:8`.
- [x] **RED (b), as the brief words it, no longer goes red. The patch's floor bump at `Cargo.toml:106` (`hyper = "1.13.0"`) is the cause.** brief.md:16 and :43-44 say to apply the patch and then run `git checkout 359fbbe -- Cargo.lock`. I did exactly that.
- [x] C4 diff coverage: changed lines executed by the patch's tests unverifiable — no changed line carries an lcov record, so diff coverage was not measured
- [x] **The success criterion omits successful listings.** `brief.md:8,16` describes updating the smoke cases to an `Answer` outcome. But `s3_client_smoke_verbs.rs:3992-3997` includes a valid listing's 200 response; its call at `:4037` routes through `error_answer` (`:4418-4423`) and `listing_error` (`:4446-4452`), which turns an `Ok(Listing)` into a test-helper error. These paths are in `crates/validate/tests/`. Changing only the expected `Outcome` cannot make that case green. Specify the successful `Listing` result and require assertions on its entries through a success-capable test path; retain the status/code/message assertions for error responses.
- [x] **The enumerated documentation edits cannot meet the stated criterion.** `brief.md:8` requires no validator comment to claim TE+CL is refused, but its edit list (`:16`) misses `crates/validate/src/s3/body.rs:473-474` (“A response framed both ways … never gets here”) and `crates/validate/src/s3/answer.rs:527-529` (“one beside a `Transfer-Encoding` … stays refused”). Add these to the documented behavior audit, including the no-body qualification in the latter, so completing the listed edits does not leave contradictory contracts.
- [x] **Keeping a case name while repairing its malformed input loses coverage.** `brief.md:8,16` requires keeping every TE+CL case but permits converting the `"both headers"` body into valid chunks. The existing fixture sends raw `"the bytes as sent"` (`crates/validate/tests/s3_client_smoke_verbs.rs:4109-4114,4127-4131`); it is a malformed chunked response, not an acceptable object. Replacing those bytes removes that negative case. Require the original fixture to remain and assert failure when the streamed body is consumed under the chunked interpretation; add a separate well-formed fixture for acceptance. Qualify “a GET is Accepted” accordingly.
- [x] **The reproduction names two different bases.** `brief.md:17` identifies `origin/main` as `6286eb9`, while read-only `git rev-parse HEAD origin/main` in the supplied target resolves both to `359fbbe78ffd1ebb6724c8b4f94818f5e5105e71`. This is material to the dependency experiment: `git diff 6286eb9 HEAD -- Cargo.lock` includes AWS SDK/runtime upgrades, and target `Cargo.lock:208-209` now resolves `aws-sdk-s3` to 1.161.0 rather than 1.157.0. Pin both RED demonstrations and GREEN to the same resolved base, and specify reverting only the hyper delta, so the recorded evidence does not mix different dependency graphs.

## 7. Proven / not proven
- Proven by which oracle: gates overall = pass (stub oracles).
- Unproven / needs manual run: anything flagged in §6.

## 8. Ready-to-ship attachments
- patch.diff
- tracker-comment.md     (ALWAYS, every tracker item)
- build-notes.md         (builder rationale — for the human, not the reviewer)

## 9. Check sign-off                     ← human completes Check here
- Disposition confirmed / overridden: accepted 2026-12-07 after iteration 4. Fitness: TE+CL handling follows RFC 9112 §6.3 via hyper 1.13; the lost sender-side diagnosis is deferred to #1165 and documented at every promise site. RED (b) wording item is stale: build-notes.md:124-169 reverts Cargo.toml and Cargo.lock to 359fbbe and C4-verify passes. Diff coverage unmeasured (no lcov records); C4-ci passes. C5-mutants 'fail' is a timeout on body.rs:457 (read -> Ok(Some(empty)) loops forever), i.e. detected. The four plan-review items were resolved in the brief revision before Do.
- Outcome: merged-wider
- Iteration delta (if iterating):
- By / date: Eduard Ralph / 2026-12-07

## 10. Act candidates (hints for the next Act review)
- Plan advisory: 4 finding(s); brief revised: yes (plan-advisory-*.md)
- (empty is the common case)
