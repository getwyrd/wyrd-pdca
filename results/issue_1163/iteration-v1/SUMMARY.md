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
- T4 tikv feature compiles (crate + server selection arms): pass —     Finished `dev` profile [unoptimized + debuginfo] target(s) in 12.22s
- T5 Judgment: none — reviewer + human sign-off
- T5 judgment: → see §5.

## 5. Advisory review (artifact-only, decorrelated)
Reviewer ran without build-notes.md. Summary:

Review #1163: restore wyrd-validate compatibility with hyper 1.13 by aligning TE+CL expectations and documentation with the chunked response framing it exposes.

No implementation defect found: both dependency/expectation mismatches independently fail, and the complete patched validator passes all 236 tests. Sign-off still owes acceptance of unmeasured diff coverage and fitness to purpose. The independent full-CI rerun encountered a missing gitlink in the disposable snapshot; the frozen gate evidence demonstrates the corresponding checks passing in the gate worktree.

| Item | Verdict | Basis |
|------|---------|-------|
| C1 Spec | PASS | The pinned base, preserved fixtures, positive/negative outcomes, and dependency-only scope give a falsifiable contract; green-only C4-verify was explicitly accepted (`brief.md:6`, `brief.md:67`). |
| C2 Reproduction (red pre-fix) | PASS | Hyper 1.13 with original expectations reproduces 12 TE+CL case failures and three failing smoke tests; new expectations with hyper 1.12 fail in the same five tests (`pdca-reviewer-1163-red-old-tests.log:305`, `pdca-reviewer-1163-red-old-tests.log:454`, `pdca-reviewer-1163-red-old-hyper.log:219`). |
| C3 Change | PASS | The delta stays within the requested adaptation: only hyper's version/checksum and dependency references change, original cases remain, and ListV1 receives its required page format (`Cargo.lock:1701`, `crates/validate/tests/s3_client_nonconforming_responses.rs:1317`, `crates/validate/tests/s3_client_smoke_verbs.rs:4007`). |
| C4 Verification (red→green) | NEEDS-HUMAN | Accept verification without measured diff coverage — cargo-llvm-cov was absent, so changed-line execution remains unmeasured despite independently reproduced REDs and the 236-test GREEN; full-CI qualification is detailed below (`gate-logs/C4-diff-cov.log:10`, `pdca-reviewer-1163-green.log:208`, `pdca-reviewer-1163-green.log:290`). |
| C5 Causal adequacy | PASS | Both version mismatches isolate the dependency contract; exact listing assertions and a transport-error-on-consumption assertion prevent a blanket acceptance fix, and no capability probe or runtime guard was added (`crates/validate/tests/s3_client_smoke_verbs.rs:4074`, `crates/validate/tests/s3_client_smoke_verbs.rs:4222`, `pdca-reviewer-1163-source-audit.log:9`). |
| T1 Structure | PASS | Existing framing validation and dependency boundaries remain intact, with living architecture documentation updated for the observable behavior (`crates/validate/src/s3/response.rs:93`, `docs/design/architecture/05-building-block-view.md:307`). |
| T2 Shape | PASS | The local expectation enum and existing body/listing helpers keep the change contained; success is asserted directly without weakening the error-only helpers (`crates/validate/tests/s3_client_smoke_verbs.rs:4063`, `crates/validate/tests/s3_client_smoke_verbs.rs:4157`). |
| T3 Runtime | PASS | Real loopback requests distinguish whole chunked objects, parsed service errors, bodiless responses, and malformed streamed bodies; the malformed case must produce a transport error rather than EOF or timeout (`crates/validate/tests/s3_client_nonconforming_responses.rs:744`, `crates/validate/tests/s3_client_smoke_verbs.rs:4220`, `crates/validate/tests/s3_client_smoke_verbs.rs:4331`). |
| T4 Contribution | N/A | Contribution artifacts are absent by design; their substantive audit must rerun at publish, so this deferred row creates no sign-off question (`gate-logs/T4-contribution.log:10`). |
| T5 Judgment | PASS | Path-based merged history and all 25 returned closed/unmerged PRs reveal no competing or rejected TE+CL adaptation; scope and the green-only gate decision are already settled (`pdca-reviewer-1163-prior-art.log:3`, `pdca-reviewer-1163-prior-art.log:41`, `brief.md:67`). |
| Validation — fitness-to-purpose | NEEDS-HUMAN | Confirm the demonstrated upgrade compatibility and retained malformed-body failures satisfy #1163's validator purpose — the client observes normalized headers, and diagnosing the sender's original dual-header violation remains explicitly outside scope (`brief.md:36`, `crates/validate/src/s3.rs:26`). |

Source citations are relative to `$PDCA_TARGET`; evidence and brief citations are relative to this review directory. The supplied snapshot identifies base `359fbbe78ffd1ebb6724c8b4f94818f5e5105e71` through local commit `663fa7276cb6e66dd7ea29e1385073caf85105d0`. Its final uncommitted diff equals `patch.diff` byte-for-byte (`pdca-reviewer-1163-source-audit.log:3`, `pdca-reviewer-1163-source-audit.log:8`). No builder notes were consulted.

The independent runs establish the requested causal contrast:

- **RED A, exit 101:** stash the patch, apply only its Cargo.lock hunk, then run `cargo test --offline --locked -p wyrd-validate --no-fail-fast --test s3_client_nonconforming_responses --test s3_client_smoke_verbs`. Results: 26/28 and 52/55 tests pass; the failures are the expected framing cases (`pdca-reviewer-1163-red-old-tests.log:354`, `pdca-reviewer-1163-red-old-tests.log:454`).
- **RED B, exit 101:** restore the lockfile, pop the stash, restore only Cargo.lock from the same base, and run the identical command. Results: again 26/28 and 52/55 pass (`pdca-reviewer-1163-red-old-hyper.log:119`, `pdca-reviewer-1163-red-old-hyper.log:219`).
- **GREEN, exit 0:** reapply the hyper-only lockfile hunk and run `cargo test --offline --locked -p wyrd-validate --no-fail-fast`. All 236 tests pass across the package, including every other test binary. Each run's log records its command, state, base and local cache paths (`pdca-reviewer-1163-green.log:1`).

The full-CI limitation belongs to the supplied snapshot, not this patch. `cargo xtask ci` independently reran formatting, clippy, builds, tests, documentation checks, dependency-use scanning, conformance, statics/dependency-direction guards, and DST. It exited 1 because both the advisory-db index test and dependency-audit setup require a gitlink absent from the snapshot's index **and base commit** (`pdca-reviewer-1163-ci.log:3980`, `pdca-reviewer-1163-ci.log:4656`, `pdca-reviewer-1163-source-audit.log:4`). The DST run completed successfully, including the long-running lifecycle test (`pdca-reviewer-1163-ci.log:4576`). The frozen C4-ci log shows the actual pinned database fetch, successful default/all-feature dependency audits, and final “all checks passed” (`gate-logs/C4-ci.log:4594`, `gate-logs/C4-ci.log:4618`, `gate-logs/C4-ci.log:5298`). This is no C4 patch-defect FAIL.

The remaining frozen evidence was adjudicated within its actual limits:

- **C4-verify — PASS, green-only:** its log explicitly reports package GREEN and no isolated RED; the two independent runs above discharge that agreed verification posture (`gate-logs/C4-verify.log:65`).
- **C4-diff-cov — NEEDS-HUMAN:** exit 77 explicitly says cargo-llvm-cov was not installed. No coverage percentage or changed-line coverage claim is justified (`gate-logs/C4-diff-cov.log:7`).
- **C5-mutants — scanner FAIL, no confirmed patch defect:** the log records a passing baseline, one caught mutant and one 300-second timeout, not a surviving mutant. Independent `cargo mutants --list --in-diff patch.diff` reproduces the two candidates in the unchanged `ObjectBody::read`; the timed-out replacement returns empty chunks forever and bypasses its deadlines. The execution result remains timeout, not a claimed kill (`gate-logs/C5-mutants.log:12`, `pdca-reviewer-1163-mutant-list.log:1`, `crates/validate/src/s3/body.rs:451`).
- **T4-batch-review — PASS from frozen evidence:** all three recorded passes found no findings (`gate-logs/T4-batch-review.log:10`).
- **T4-contribution — N/A:** deferred to the mandatory publish-time audit (`gate-logs/T4-contribution.log:10`).
- **host-tikv — PASS from frozen evidence:** both actual feature-enabled clippy builds finish successfully; this is compilation evidence, not a code-read substitute (`gate-logs/host-tikv.log:111`, `gate-logs/host-tikv.log:210`).

Prior-art inspection covered all nine affected paths at the pinned base, including the preceding hyper bumps, and intersected each closed/unmerged PR's complete changed-file list with those paths. None touched the affected source/test/doc files; the Cargo.lock intersections were other dependency changes (`pdca-reviewer-1163-prior-art.log:4`, `pdca-reviewer-1163-prior-art.log:41`). The existing validator history includes [the original refusal change](https://github.com/getwyrd/wyrd/commit/31b95655593593c94c68336afaa63ec134de10aa) and [the additional read verbs](https://github.com/getwyrd/wyrd/commit/427887c00d2f12427d83cb655a2e5e05364f449d).

The framing interpretation is supported by [RFC 9112 §6.3](https://www.rfc-editor.org/rfc/rfc9112.html#section-6.3): transfer encoding takes precedence when both fields occur, while the specification also identifies dual-header messages as problematic. The report's fitness decision preserves the brief's distinction between interpreting the delivered body and diagnosing the original wire violation.

<!-- pdca:leaf-complete -->

### Advisory — adversary

# Adversarial review — issue 1163 (hyper 1.13: `Transfer-Encoding` overrides `Content-Length`)

**Bottom line:** I could not break the behaviour change. The red→green proof holds both ways and runs through the production path. I am filing two doc defects the builder can fix (`[impl]`) and two scope questions for the human (`[human]`).

**Red→green, re-run by hand.** I used a scratch clone of `$PDCA_TARGET` (base `368682f` = `359fbbe`), with `cargo --offline` and one target dir; the clone has since been removed.
- **RED (b):** full patch, then `Cargo.lock` reset to hyper 1.12.0. Five tests fail, and only the rewritten ones:
  - In nonconforming: `chunked-and-length-*` gets `Body(Framing{chunked, Some(..)})` or `Unreadable` instead of `Accepted`/`Service`.
  - In smoke-verbs: the bodiless test, the GET-2xx test and the listing/403 test.
- **GREEN:** full patch on hyper 1.13.0. `cargo test -p wyrd-validate --no-fail-fast` passes every binary: 28 nonconforming, 55 smoke-verbs, 15 roundtrip, 12 upload-peers and the rest.
- **RED (a):** only the hyper 1.13.0 lock change, original tests. Exactly 12 `RED` lines at `s3_client_nonconforming_responses.rs:728`, plus the three smoke-verbs tests. No other test moves, so hyper #4270 and the new bare-LF trailer error in hyper 1.13 do not touch any existing case.

The tests drive the real client against a scripted socket (`Endpoint`), not a copy of the client. `assert_body_cut` checks the exact `Transport { declared: None, received == held }` error, and `Expect::Service` checks the request id (`s3_client_nonconforming_responses.rs:740-756`). So no assertion is a tautology.

## Findings

- NEEDS-HUMAN [impl] — **The inserted sentences break what "So are …" refers to, and the living architecture doc now says the opposite of what it means.**
  - `crates/validate/src/s3.rs:26-31` now reads "…so the response is framed by its `Transfer-Encoding` alone. So are bytes after the end the framing marks, a success of the PUT or DELETE of one object that carries a body, and a success the SDK cannot read…". "So are" used to point back to "is refused"; it now points to "framed by its `Transfer-Encoding` alone", which makes no sense.
  - `docs/design/architecture/05-building-block-view.md:307` is worse: "A `Content-Length` beside a `Transfer-Encoding` is **not refused**: … **So is** anything the endpoint sends after the end the framing marks (a body longer than its `Content-Length`, a second document …)". Read literally, the overrun rule is now "not refused".
  - Fix: move the new sentence after the "So is/So are …" sentence, or repeat "refused" in it ("Bytes after the end the framing marks are refused too").

- NEEDS-HUMAN [impl] — **The documented reported-head contract is now false, and the patch's doc sweep missed it.** I probed it: in `an_answer_whose_framing_cannot_mark_its_end_is_refused_beside_its_status` (`s3_client_smoke_verbs.rs:4001`), every `both` 403 (Range, IfNoneMatch, ListV2, ListV1) is sent `Content-Length: 72`. Under the patch it reports `fields=["x-amz-request-id", "transfer-encoding"]`, with `header_lines("content-length").count() == 0`.
  - The cause: `Head::of` (`crates/validate/src/s3/answer.rs:84-93`) reads hyper's `HeaderMap`, from which hyper 1.13 removes the length (`hyper-1.13.0 proto/h1/role.rs:1171-1173`).
  - These docs still promise more:
    - the module invariant "what the client reports is what the server sent … nothing is filled in" (`answer.rs:1-4`);
    - "every header field line as sent" (`answer.rs:13`, `:71`, `:76-77`, `:125`);
    - "(H) … keeps its status, every header line" (`s3_client_smoke_verbs.rs:47`);
    - "Each reports its answer whole: the status, every header field line as sent" (`05-building-block-view.md:307`).
  - Fix: qualify each of these: a `Content-Length` sent beside a `Transfer-Encoding` is not in the head, because hyper drops it. Ideally also pin it in the `both` case with `assert!(answer.head.header_lines("content-length").next().is_none())`, so a future hyper change shows up as a test change rather than a silent one.

- NEEDS-HUMAN [human] — **The validator has quietly lost a server-conformance check, and no tracking issue records it.**
  - Before this patch, a gateway that sends both headers (RFC 9112 §6.2: a sender MUST NOT) was flagged as untrusted framing. Now it is reported as a clean `Service`/`AccessDenied`, a successful `Listing` (`s3_client_smoke_verbs.rs:4059-4087`) or an `Accepted` object. Yet `s3.rs:18-20` and `05-building-block-view.md:307` still say a response that is not "correctly framed" is never reported as a clean S3 error or a success.
  - The patch also deletes the old doc's "§6.3 says to treat it as an error" (old `response.rs:216-217`). It now cites §6.3 only for "`Transfer-Encoding` overrides it", although §6.3 rule 3 goes on to say such a message "ought to be handled as an error" (a sign of request smuggling or response splitting).
  - The brief puts restoring this check out of scope ("File it separately if wanted"), but nothing in the diff references an issue. The rubric's out-of-scope rule asks for a decline with an issue reference. Decide whether to file it (raw-head inspection below hyper) and cite it as `deferred: #N` next to `Framing::Untrusted` (`crates/validate/src/s3/response.rs:73-80`).

- NEEDS-HUMAN [human] — **The validator's documented framing now depends on hyper ≥ 1.13, but the version requirement still admits 1.10.1** (`Cargo.toml:104`). The workspace's own convention, at `Cargo.toml:102`, is "Floors: the versions Cargo.lock resolves".
  - With hyper 1.10–1.12 (for example a `cargo update --precise 1.12.0`), the docs edited here (`answer.rs:527-533`, `body.rs:473-478`, `response.rs:77-80`) become false. My RED (b) run shows the tests catch that, so the risk is low.
  - The brief told Do to leave `Cargo.toml` alone. Low priority: decide whether to raise the floor to `1.13.0` now that it carries meaning.

## Attempted to refute, could not

- **The claim that hyper strips the length:** read in the `hyper-1.13.0` source. `role.rs:1169-1173` removes every `Content-Length` whenever any `Transfer-Encoding` is present, whatever its coding or order. `:1311-1316` gives a HEAD, `204` or `304` no body before framing is looked at. The cited lines are accurate.
- **Edge inputs I reasoned through** (none breaks the fix):
  - `gzip`+CL → still refused, now with `content_length: None`.
  - `chunked`+`chunked`+CL → still refused.
  - `chunked`+CL `five` → chunked, as §6.3 says.
  - TE+CL on a `304` to a PUT, or on a `204` → still refused.
  - HTTP/1.0 with TE → hyper errors, unchanged.
- **The no-body guard:** `framing_of_no_body`'s `content_length: None` (`answer.rs:543`) can no longer fail, because hyper never leaves a length beside a TE. It is now pure defence, harmless, and the tests would catch the hyper behaviour changing back. Not dead refusal code.
- **Fixture discipline:**
  - ListV1 is now served a `listing_v1` page (`s3_client_smoke_verbs.rs:4007-4010`), as the brief requires.
  - The `both` 200 goes through `list_objects_v1`/`v2` and asserts the keys, size, status and request id. `error_answer` was not widened.
  - The `Cargo.lock` hunk touches hyper only.
- **Gate rows:**
  - C5-mutants "fail" is one TIMEOUT: `ObjectBody::read` mutated to `Ok(Some(Default::default()))` loops forever. That is a caught mutant, not a survivor, and the diff only touched comments in that function.
  - C4-diff-cov is a missing tool, not evidence against the fix.
  - C4-verify green-only was decided by the human. Both REDs reproduce by hand, as above.

## Notes (not for routing)

- Three test names now host cases that contradict them:
  - `a_get_2xx_whose_framing_cannot_mark_the_objects_end_keeps_its_status_and_is_not_streamed` (`s3_client_smoke_verbs.rs:4154`) holds two streamed cases;
  - `a_get_whose_length_disagrees_with_its_declaration_is_a_body_error` holds `Accepted` cases;
  - `an_error_body_whose_length_disagrees_with_its_declaration_is_unreadable` holds `Service` cases.

  The brief required the cases kept under their names and only allowed renaming names that say "refused", so this is settled by the brief, not a finding.
- Under 1.12, each rewritten test stops at its first failing case, so the HEAD-`200` `both` expectation and the well-formed-chunks sibling are never shown red on their own. From the code, both would be red (refused under 1.12), so the proof still holds.

<!-- pdca:leaf-complete -->

### Advisory — code-review

No findings. This diff is clean on both advisory lenses: introduced correctness bugs and actionable reuse, simplification, or efficiency issues.

The revised assertions verify parsed service-error fields and request IDs (`crates/validate/tests/s3_client_nonconforming_responses.rs:1312`), complete object bytes (`crates/validate/tests/s3_client_nonconforming_responses.rs:2141`), exact listing entries and page metadata (`crates/validate/tests/s3_client_smoke_verbs.rs:4073`), and malformed-versus-complete streamed bodies (`crates/validate/tests/s3_client_smoke_verbs.rs:4220`). Existing helpers provide bounded reads and transport-error checks.

Validation used the frozen evidence: C4-ci passed, including all 28 nonconforming-response and 55 smoke-verb tests; C4-verify passed green-only. Diff coverage was unavailable; C5 recorded one caught mutant and one timeout. No builds or tests were rerun, and the target was left unchanged.

<!-- pdca:leaf-complete -->

### Advisory — security-review

Assets/boundaries touched: object-response integrity across the external S3 client ↔ L1 gateway boundary (§14.1–14.2), and the shared HTTP dependency supply chain (§14.5).

- No security findings or adverse effect on the modelled defences identified. TE+CL responses now use chunked framing, but connections remain single-request (`crates/validate/src/s3/wire.rs:137`) and completion still rejects trailing bytes or a failed connection check (`crates/validate/src/s3/wire.rs:337`). The retained malformed TE+CL fixture must fail when consumed (`crates/validate/tests/s3_client_smoke_verbs.rs:4222`, with clean EOF explicitly rejected at `:4336`). Body budgets remain enforced on received bytes (`crates/validate/src/s3/response.rs:352`; `crates/validate/src/s3/answer.rs:621`). No new unchecked crossing of the §14.2 external-client boundary was found.
- Abuse-case assertions remain intact: missing terminal CRLF and trailing bytes still require failure (`crates/validate/tests/s3_client_nonconforming_responses.rs:2042`, `:2168`). The frozen C4-ci log records all 28 nonconforming-response and 55 smoke-verb tests passing. No diff-specific missing abuse-case test or invalidated §14.6–14.7 assertion was identified.
- Supply-chain controls remain intact (§14.5 Supply-chain compromise; §14.7 Supply-chain): `Cargo.lock:1701` updates only hyper's version, checksum, and references, with no added packages or manifest/workflow changes. Frozen C4-ci evidence records the pinned-database advisory, license, source, ban, and unused-dependency checks passing. The living architecture describes the changed response handling (`docs/design/architecture/05-building-block-view.md:307`); no threat-model update is needed.

Read-only review of the patch, target source, security policy, threat model, relevant ADRs, and frozen gate evidence. No builds or tests were run.
<!-- pdca:leaf-complete -->

## 6. NEEDS-HUMAN — items the human must clear before sign-off
- [ ] C4 Verification (red→green) — Accept verification without measured diff coverage — cargo-llvm-cov was absent, so changed-line execution remains unmeasured despite independently reproduced REDs and the 236-test GREEN; full-CI qualification is detailed below (`gate-logs/C4-diff-cov.log:10`, `pdca-reviewer-1163-green.log:208`, `pdca-reviewer-1163-green.log:290`).
- [ ] Validation — fitness-to-purpose — Confirm the demonstrated upgrade compatibility and retained malformed-body failures satisfy #1163's validator purpose — the client observes normalized headers, and diagnosing the sender's original dual-header violation remains explicitly outside scope (`brief.md:36`, `crates/validate/src/s3.rs:26`).
- [ ] **The inserted sentences break what "So are …" refers to, and the living architecture doc now says the opposite of what it means.**
- [ ] **The documented reported-head contract is now false, and the patch's doc sweep missed it.** I probed it: in `an_answer_whose_framing_cannot_mark_its_end_is_refused_beside_its_status` (`s3_client_smoke_verbs.rs:4001`), every `both` 403 (Range, IfNoneMatch, ListV2, ListV1) is sent `Content-Length: 72`. Under the patch it reports `fields=["x-amz-request-id", "transfer-encoding"]`, with `header_lines("content-length").count() == 0`.
- [ ] **The validator has quietly lost a server-conformance check, and no tracking issue records it.**
- [ ] **The validator's documented framing now depends on hyper ≥ 1.13, but the version requirement still admits 1.10.1** (`Cargo.toml:104`). The workspace's own convention, at `Cargo.toml:102`, is "Floors: the versions Cargo.lock resolves".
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
- Iteration delta (if iterating): Keep the fix; correct the docs and the version floor. (1) Grammar: the new sentence in crates/validate/src/s3.rs:26-31 and docs/design/architecture/05-building-block-view.md:307 changes what the following "So are …" / "So is …" refers to, so the overrun rule now reads as "not refused". Move the new sentence after it, or repeat "refused" explicitly ("Bytes after the end the framing marks are refused too"). (2) Reported head: hyper 1.13 removes a Content-Length sent beside a Transfer-Encoding from the HeaderMap that Head::of reads (answer.rs:84-93). Qualify every promise of "every header field line as sent" or "nothing is filled in": answer.rs:1-4, :13, :71, :76-77, :125; s3_client_smoke_verbs.rs:47; 05-building-block-view.md:307. In the `both` cases of an_answer_whose_framing_cannot_mark_its_end_is_refused_beside_its_status (s3_client_smoke_verbs.rs:4001), assert answer.head.header_lines("content-length").next().is_none(). (3) Raise the hyper floor in Cargo.toml:104 to 1.13.0, per the convention at Cargo.toml:102 ("Floors: the versions Cargo.lock resolves"). (4) The lost diagnosis of a sender sending TE+CL (RFC 9112 §6.1) is deferred to getwyrd/wyrd#1165: cite it as `deferred: #1165` beside Framing::Untrusted (crates/validate/src/s3/response.rs:73-80) and in the s3.rs module doc, and keep the doc honest that the validator no longer reports that violation. Keep the RFC 9112 §6.3 citation complete: it also says such a message "ought to be handled as an error".
- By / date: Eduard Ralph / 2026-12-06

## 10. Act candidates (hints for the next Act review)
- Plan advisory: 4 finding(s); brief revised: yes (plan-advisory-*.md)
- (empty is the common case)
