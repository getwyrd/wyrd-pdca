# Result — issue 282 / verify-published-mermaid

## 1. Spec (from brief.md)              ← Check verifies against THIS
- Defect: the docs build publishes whatever bytes it gets for the Mermaid library (the diagram
  script every reader's browser runs). `ensure_mermaid`
  (`docs/publishing/tools/render_site.py:574-588`) downloads it from jsDelivr, stores it in `.cache/`
  and copies it into the site without comparing it to anything. The version is pinned (`:77-78`) but
  the content is not. A bad copy in the cache, or behind the `MERMAID_JS` override, is reused and
  published on every later build.
  **The issue's other half is done already:** every `uses:` line in every workflow is pinned to a full
  commit hash, and AGENTS.md § *Workflows* requires it.
- Success criterion: `render_site.py` publishes `assets/mermaid.min.js` only when its bytes match a
  SHA-256 committed next to the pinned version. With other bytes from any of the three sources (the
  download, the `.cache/` file, the `MERMAID_JS` file), the render exits non-zero, or, for a bad cache
  file only, may download again and check that copy. In every case the wrong bytes are not in the
  output directory, and wrong bytes from a download are not left in the cache. RED on `origin/main`
  for each source, GREEN with the fix.
- Repo + branch target: getwyrd/wyrd @ main
- Scope: check the Mermaid bytes against a committed digest before they are published, for all three
  sources. Included:
  - The digest sits beside `MERMAID_VERSION` as `MERMAID_SHA256`, with a comment that the two change
    together. For 11.4.1 it is
    `a43bc1afd446f9c4cc66ac5dd45d02e8d65e26fc5344ec0ef787f88d6ddb6f9e`. At Plan the jsDelivr file and
    `dist/mermaid.min.js` from the npm package `mermaid-11.4.1.tgz` both gave this value. Do computes
    it again.
  - The error names the source, the expected digest and the digest found. A file named by `MERMAID_JS`
    belongs to the user: it is never deleted or overwritten when it does not match.
  - `docs/publishing/tools/README.md:32`, which describes the download, says the bytes are checked and
    how to update the digest when the version changes. /
  **out of scope:** pinning actions (done); committing `mermaid.min.js` to the repository; upgrading
  Mermaid; hash-pinning the renderer's pip packages (`docs.yml:45` and three other workflows pin
  versions only; the issue does not ask for it); raw HTML in docs (#284); a timeout on the download.

## 2. Disposition claimed               ← sign-off confirms or overrides
- Outcome: likely-fix
- Confidence: medium
- Recommendation: (set by Do)

## 3. Correctness (Check — chain)
- C1 Spec: none — brief.md
- C2 Reproduction (red pre-fix): none — (no gate configured)
- C3 Change: none — patch.diff
- C4 Wyrd gate: cargo xtask ci (fmt/clippy/build/test/deny/conformance): pass — xtask ci: all checks passed
- C4 per-fix red->green: this patch's test red pre-fix, green post-fix: pass — run-verify.sh: PASS — red without the fix, green with it (7 test(s) ran, 5 red without the fix).
- C4 diff coverage: changed lines executed by the patch's tests: pass — diff coverage n/a — no production Rust lines changed
- C5 surviving mutants on the bundle diff (cargo mutants --in-diff): pending — deferred to the settled round (rounds = "settled")

## 4. Conformance (Check — stack)
- T1 Structure: none — (no gate configured)
- T2 Shape: none — (no gate configured)
- T3 Runtime: none — (no gate configured)
- T4 batched multi-pass rubric review (3x codex, union, triaged): pass — review-branch: 0 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_282/review-b
- T4 contribution artifacts complete (user-impact opener + tracker id in both): deferred — pr-description.md not drafted yet — the substantive T4 audit of the contribution artifacts runs at publish
- T4 tikv feature compiles (crate + server selection arms): pass —     Finished `dev` profile [unoptimized + debuginfo] target(s) in 15.40s
- T5 Judgment: none — reviewer + human sign-off
- T5 judgment: → see §5.

## 5. Advisory review (artifact-only, decorrelated)
Reviewer ran without build-notes.md. Summary:

Implementation checks pass for issue #282’s fix to publish Mermaid only when download, cache, or `MERMAID_JS` bytes match the committed digest; prior-art corroboration and fitness-to-purpose remain human decisions.

| Item | Verdict | Basis |
|------|---------|-------|
| C1 Spec | PASS | The acceptance boundary is falsifiable for all three sources, including preservation of user files and rejection before publication; exclusions keep the task bounded (`brief.md:15`, `brief.md:39`, `brief.md:46`). |
| C2 Reproduction (red pre-fix) | PASS | Stashing the production change reproduced acceptance of wrong bytes through all three sources: five tests failed and two passed for the expected reasons (`pdca-reviewer-282-artifacts/red-green.log:17`, `pdca-reviewer-282-artifacts/red-green.log:94`). |
| C3 Change | PASS | The three-file patch matches the supplied target and stays within the renderer, its operating instructions, and regression coverage (`pdca-reviewer-282-artifacts/checks.log:10`, `target/docs/publishing/tools/README.md:32`, `target/xtask/tests/docs_render_mermaid_digest.rs:1`). |
| C4 Verification (red→green) | PASS | Restoring the patch made all seven tests pass with dependencies present and `CI=1`; authentic-library renders also passed through override, download, and cache (`pdca-reviewer-282-artifacts/red-green.log:123`, `pdca-reviewer-282-artifacts/full-render.log:17`). |
| C5 Causal adequacy | PASS | The unchecked-publication cause is removed: rejection precedes either write, and the published bytes are the same bytes checked; this is an integrity boundary, not a probe masking a load-time capability problem (`target/docs/publishing/tools/render_site.py:608`, `target/docs/publishing/tools/render_site.py:618`, `target/docs/publishing/tools/render_site.py:629`). |
| T1 Structure | PASS | The change preserves the existing renderer boundary, adds only standard-library dependencies, and gives the new test root the required unsafe-code prohibition (`target/docs/publishing/tools/render_site.py:52`, `target/docs/publishing/tools/render_site.py:108`, `target/xtask/tests/docs_render_mermaid_digest.rs:12`). |
| T2 Shape | PASS | The upgrade procedure identifies the independent package source for the digest; docs lint, changed-file spelling, workspace formatting, and whitespace checks all passed independently (`target/docs/publishing/tools/README.md:34`, `pdca-reviewer-282-artifacts/checks.log:1`). |
| T3 Runtime | PASS | Valid production bytes remain usable through every source, and twelve synchronized renders recovered from the same bad cache entry without failure or incomplete output (`pdca-reviewer-282-artifacts/full-render.log:17`, `pdca-reviewer-282-artifacts/concurrent-cache.log:27`). |
| T4 Contribution | NEEDS-HUMAN | Corroborate the carried-forward affected-path merged and closed/rejected prior-art search — the brief asserts it, but this bundle has one synthetic commit, no remote, and no search transcript, so duplication or a previously rejected approach cannot be independently ruled out (`brief.md:70`, `brief.md:82`, `pdca-reviewer-282-artifacts/checks.log:12`). |
| T5 Judgment | PASS | The prior implementation concerns are resolved: the tests now exercise a valid override and both cache-disappearance windows, and independent execution confirms recovery (`target/xtask/tests/docs_render_mermaid_digest.rs:238`, `target/xtask/tests/docs_render_mermaid_digest.rs:313`, `pdca-reviewer-282-artifacts/red-green.log:116`). |
| Validation — fitness-to-purpose | NEEDS-HUMAN | Accept the committed pin and documented upgrade procedure as sufficient for this repository’s publishing workflow — execution proves byte integrity and successful rendering, while suitability of that maintenance policy remains a maintainer decision (`target/docs/publishing/tools/README.md:34`, `pdca-reviewer-282-artifacts/full-render.log:17`). |

Independent execution supports the implementation verdict. I compiled the unchanged, standard-library-only regression file with the repository’s Rust 1.96.0 toolchain and edition 2021 using `rustc --test`, with `CARGO_MANIFEST_DIR` pointing at `target/xtask`. Both runs used `CI=1`, so missing Python dependencies could not silently skip tests. I stashed only the production/doc changes, retained the new test, ran the red leg, popped the stash, and ran the green leg. The five red failures included the three invalid-byte sources and cache recovery; the restored patch passed all seven tests (`pdca-reviewer-282-artifacts/red-green.log:4`, `pdca-reviewer-282-artifacts/red-green.log:94`, `pdca-reviewer-282-artifacts/red-green.log:123`). This independently reran the actual test bodies; Cargo integration is evidenced separately by the frozen gate (`gate-logs/C4-ci.log:5565`).

The `docs-renderer` external dependency was exercised, not replaced by a fixture-only claim. The installed renderer packages were markdown-it-py 3.0.0 and PyYAML 6.0.3. Independently fetched jsDelivr and npm-package assets were byte-identical: 2,571,900 bytes with SHA-256 `a43bc1afd446f9c4cc66ac5dd45d02e8d65e26fc5344ec0ef787f88d6ddb6f9e`, matching the committed pin (`pdca-reviewer-282-artifacts/real-asset.log:1`). Three full CLI runs each rendered 102 pages, passed the link audit, and published those exact bytes through the override, fresh-download, and cache paths (`pdca-reviewer-282-artifacts/full-render.log:1`). A barrier additionally synchronized twelve calls after reading the same invalid cache entry; all completed with the authentic asset and left one complete cache file with no temporary entries (`pdca-reviewer-282-artifacts/concurrent-cache.log:1`).

Frozen gates support the remaining checks within the limits of their captured output. The instance-scoped orchestration wrappers are not part of this target; their absence is not a patch defect. Full workspace CI, TiKV feature compilation, and the batched review were assessed from the supplied logs rather than claimed as independently rerun. Independent reruns covered the regression suite, real renders, docs lint, spelling, formatting, and patch checks.

| Gate | Assessment | Evidence |
|------|------------|----------|
| C4-ci | PASS | The log shows a real Mermaid download/render and link audit, seven passing digest tests, completed dependency/conformance checks, and final CI success (`gate-logs/C4-ci.log:16`, `gate-logs/C4-ci.log:5576`, `gate-logs/C4-ci.log:5892`, `gate-logs/C4-ci.log:6617`). |
| C4-verify | PASS | The captured Cargo run reports seven green tests and five red tests; the independent stash/pop run agrees (`gate-logs/C4-verify.log:14`, `gate-logs/C4-verify.log:107`, `pdca-reviewer-282-artifacts/red-green.log:131`). |
| C4-diff-cov | N/A | No production Rust line changed; this log explicitly supplies no coverage measurement for the Python change (`gate-logs/C4-diff-cov.log:10`). |
| C5-mutants | N/A | The configured Cargo mutation row remains pending for the settled round and supplies no mutation evidence; this patch changes production Python and adds only Rust tests (`check-gates.json`, `patch.diff:21`, `target/xtask/tests/docs_render_mermaid_digest.rs:1`). |
| T4-batch-review | PASS | All three captured passes reported no findings, and the union reported zero blocking findings (`gate-logs/T4-batch-review.log:10`). |
| T4-contribution | N/A | Contribution artifacts are absent by design; their substantive audit must rerun at publish, so this deferred result is neither a green audit nor a human blocker (`gate-logs/T4-contribution.log:10`). |
| host-tikv | PASS | The log shows both requested feature builds finishing successfully; it establishes compilation, not a live TiKV integration run (`gate-logs/host-tikv.log:114`, `gate-logs/host-tikv.log:213`). |

The supplied target is current for this patch: reverse-application checks succeed, and the original source changes were restored after testing (`pdca-reviewer-282-artifacts/checks.log:10`, `pdca-reviewer-282-artifacts/red-green.log:126`). Source citations above refer only to this target. The standing review rubric was applied; no implementation finding remains. The T4 prior-art question is carried forward for human resolution, not routed back as builder work. No `INTEGRATION.md` was supplied or found in the target, so no additional project-specific human-only checklist was available.

<!-- pdca:leaf-complete -->

### Advisory — adversary

# Adversarial review: issue 282, verify-published-mermaid

**Result:** I could not refute the fix. No input I tried got wrong bytes published. Two findings concern the
test: one is a gap in when CI runs it, the other a hidden skip warning.

## Findings

- NEEDS-HUMAN [human] — `.github/workflows/ci.yml:75`: CI does not run the new test on a PR that changes only
  the file it protects. The `changes` job skips `docs/*`, and the `rust` job (`ci.yml:87`) runs only when some
  other file changed. I ran that filter's `case` logic on `docs/publishing/tools/render_site.py` alone and got
  `code=false`. The push to `main` uses the same filter.
  - **Failing case:** a PR changes `if found == MERMAID_SHA256:` (`docs/publishing/tools/render_site.py:114`)
    to `if True:`. The `rust` job is skipped. `docs-check.yml:45` still runs `render_site.py --check`, but that
    only covers the genuine library. With that edit, the same command on a `tampered` file exited 0 and
    published `tampered`.
  - **Limits:** the filter is older than this patch, and this PR does run the test because it adds a file under
    `xtask/`. The gap affects later PRs.
  - **Decision:** either count `docs/publishing/tools/*.py` as code in `ci.yml`, add a wrong-bytes check to
    `docs-check.yml`, or accept the gap with a tracking issue. The brief's scope covers no workflow edit.
- NEEDS-HUMAN [impl] — `xtask/tests/docs_render_mermaid_digest.rs:101`: without the Python packages, a local run
  looks like a full pass. The brief says "Missing packages must not read as a pass" and asks for a warning. The
  warning uses `eprintln!`, which `cargo test` hides for passing tests.
  - **Failing case:** with `CI` unset and `markdown_it` not importable, the brief's own command
    `cargo test -p xtask --test docs_render_mermaid_digest` printed seven `ok` lines, `7 passed`, and no
    warning. The warning appeared only with `--nocapture`.
  - `docs_check` does not have this problem, because it is not run under the test harness.
  - **Fix:** write to `std::io::stderr()` directly. I tried this, and the warning then showed in a normal run.
    With `CI=true` the test correctly fails 7 of 7, so this affects local runs only.

## Minor, no action requested

- `docs/publishing/tools/render_site.py:626` and `:629`: two properties of the code are correct but untested.
  All seven tests still pass if `part.replace(cache)` becomes `cache.write_bytes(data)`, or if
  `dest.write_bytes(data)` becomes `dest.write_bytes(cache.read_bytes())`. The second would publish bytes read
  again after the check.

## Attempted and could not refute

- **Red to green:** reproduced. The base fails 5 of 7 and the fix passes 7 of 7. The two that pass on the base
  are the genuine-file cases, as expected. The gate log shows only the `before-read` half of the race test
  failing, because the loop stops there. I ran `after-read` alone on the base and it fails too, by publishing
  `tampered`.
- **Production path:** the tests call the real `ensure_mermaid`, and the `MERMAID_JS` case runs the real script.
- **Previous round's findings:** both are fixed. Rejecting every `MERMAID_JS` file now fails a test, and so does
  removing the `FileNotFoundError` handling (`render_site.py:606`).
- **Concurrent renders:** I ran 25 rounds of 12 processes sharing one bad cache file. Of 300 renders, none
  failed or published wrong bytes, and no round left a wrong or stray cache file.
- **The digest (`render_site.py:82`):** I downloaded the jsDelivr file and the npm package separately. Both give
  `a43bc1af…db6f9e`, and the README's `tar … | sha256sum` step works.
- **Other CI jobs:** I found no workflow that runs this test without installing the packages first. The mutation
  jobs do not include `xtask`.

I did not run `cargo xtask ci` or a mutation sweep myself. For the first I relied on `gate-logs/C4-ci.log`. The
`C5-mutants` row is still pending, and the patch changes no production Rust.

<!-- pdca:leaf-complete -->

### Advisory — code-review

- No introduced correctness bugs found. `docs/publishing/tools/render_site.py:604` handles a disappearing cache entry, validates the bytes before use, and atomically replaces the cache with checked bytes. `xtask/tests/docs_render_mermaid_digest.rs:238` covers valid overrides; `xtask/tests/docs_render_mermaid_digest.rs:313` covers both cache-disappearance windows.
- No actionable reuse, simplification, or efficiency findings. The shared digest helper at `docs/publishing/tools/render_site.py:108` serves all three sources, and the renderer publishes the same bytes it validated without rereading the file (`docs/publishing/tools/render_site.py:629`).

Validation evidence: frozen C4-verify records seven passing tests with the fix and five failures without it. C4-ci records a successful 102-page render and link audit. Gates were not rerun for this advisory review.

<!-- pdca:leaf-complete -->

### Advisory — security-review

Assets: published documentation JavaScript integrity; boundaries: CDN / local cache / `MERMAID_JS` → docs build → readers' browsers (supply chain, §14.5).

- Threat-model currency — `docs/publishing/tools/render_site.py:608` and `docs/publishing/tools/render_site.py:618` add digest verification for all three Mermaid sources, but §14.5 **Supply-chain compromise** (`docs/design/architecture/14-threat-model.md:116`) and §14.7 **Supply-chain** (`docs/design/architecture/14-threat-model.md:160`) omit this new mitigation and its regression coverage. Record the committed-digest requirement before publication and link `xtask/tests/docs_render_mermaid_digest.rs:212`, `xtask/tests/docs_render_mermaid_digest.rs:251`, and `xtask/tests/docs_render_mermaid_digest.rs:283` for the override, download, and cache cases. This is a documentation update, not a weakened defence.

No defence-weakening implementation findings or missing abuse-case tests identified. The patch strengthens supply-chain integrity: it publishes the same bytes it verified, rejects mismatches before publication, and replaces cached content atomically only after verification. It adds no third-party dependency or workflow permission.

Reading-only review of the diff and target source against SECURITY.md, threat-model §§14.1–14.9, and the relevant ADRs. Frozen `gate-logs/C4-verify.log` records seven passing tests with the fix and five failures without it; `gate-logs/C4-ci.log` records a successful real-library render. No builds or tests were run for this review.
<!-- pdca:leaf-complete -->

### Finding triage — shadow mode, does not route (docs/finding-triage.md)

**Would:** rebuild — 1 IMPL P0-P2 finding\(s\); 2 HUMAN finding\(s\) held for the handover.  
**Today's rule (auto-iterate, as `pdca flow` applies it) decides:** rebuild.  
**Success criterion met (model's view):** yes.

| Type | Prio | Finding | Where | Source |
|---|---|---|---|---|
| IMPL | P2 | The missing-packages warning in the new test is written with \`eprintln\!\`, which \`cargo test\` hides for passing tests, so a local run without the Python packages looks like a full pass. | xtask/tests/docs\_render\_mermaid\_digest.rs:101 | check-advisory-adversary |
| HUMAN | P2 | The prior-art search the brief asserts \(merged history and closed or rejected PRs on the affected paths\) cannot be corroborated from this bundle. | brief.md:70 | check-review \(T4 Contribution\) |
| HUMAN | P2 | The C4 \`cargo xtask ci\` gate was flaky: the first run failed and the re-run passed; both runs are in \`gate-logs/C4-ci.log\`. | gate-logs/C4-ci.log | C4 Wyrd gate \(deferred HUMAN item\) |
| IMPL | P3 | CI's \`changes\` filter treats a PR that touches only \`docs/publishing/tools/render\_site.py\` as docs-only and skips the \`rust\` job, so the new digest test does not run on changes to the file it guards. | .github/workflows/ci.yml:75 | check-advisory-adversary \(also a deferred HUMAN item from an earlier round\) |
| IMPL | P3 | Two correct properties have no test: the atomic cache replace \(\`part.replace\(cache\)\`\) and publishing the same bytes that were checked rather than re-reading them; both mutations survive all seven tests. | docs/publishing/tools/render\_site.py:626 | check-advisory-adversary \(minor\) |
| IMPL | P3 | Threat model §14.5 and §14.7 do not record the new committed-digest mitigation for Mermaid or link its regression tests. | docs/design/architecture/14-threat-model.md:116 | check-advisory-security-review |

Proposed follow-up issues (IMPL P3):

* CI: run the Rust gate when docs/publishing/tools/\*.py changes so docs\_render\_mermaid\_digest guards render\_site.py
* Add tests pinning atomic cache replace and publish-checked-bytes in ensure\_mermaid
* Threat model §14.5/§14.7: record Mermaid committed-digest check and link its tests

Notes: All gating gates pass. Independent red→green \(5 red without the fix, 7/7 green with it\), real-library renders through all three sources, and concurrent-cache stress runs back the success criterion, and both round-1 findings are fixed. The one IMPL P2 \(the hidden local warning\) is a one-line fix with a known approach. The CI-filter gap was deferred as HUMAN in an earlier round and is already in §6. It is classed here as an out-of-scope follow-up because the brief excludes workflow edits. The human may still prefer to widen scope \(count \`docs/publishing/tools/\*.py\` as code\) rather than track it separately.

## 6. NEEDS-HUMAN — items the human must clear before sign-off
- [ ] T4 Contribution — Corroborate the carried-forward affected-path merged and closed/rejected prior-art search — the brief asserts it, but this bundle has one synthetic commit, no remote, and no search transcript, so duplication or a previously rejected approach cannot be independently ruled out (`brief.md:70`, `brief.md:82`, `pdca-reviewer-282-artifacts/checks.log:12`).
- [ ] Validation — fitness-to-purpose — Accept the committed pin and documented upgrade procedure as sufficient for this repository’s publishing workflow — execution proves byte integrity and successful rendering, while suitability of that maintenance policy remains a maintainer decision (`target/docs/publishing/tools/README.md:34`, `pdca-reviewer-282-artifacts/full-render.log:17`).
- [ ] `.github/workflows/ci.yml:75`: CI does not run the new test on a PR that changes only the file it protects. The `changes` job skips `docs/*`, and the `rust` job (`ci.yml:87`) runs only when some other file changed. I ran that filter's `case` logic on `docs/publishing/tools/render_site.py` alone and got `code=false`. The push to `main` uses the same filter.
- [ ] `xtask/tests/docs_render_mermaid_digest.rs:101`: without the Python packages, a local run looks like a full pass. The brief says "Missing packages must not read as a pass" and asks for a warning. The warning uses `eprintln!`, which `cargo test` hides for passing tests.
- [ ] C5 surviving mutants on the bundle diff (cargo mutants --in-diff) NEVER RAN — deferred to the settled round, which did not run on this patch; `pdca run <id>` runs it
- [ ] `.github/workflows/ci.yml:75`: the new test does not run on a PR that touches only `docs/**`, and that includes `render_site.py`, the file it guards. The filter classes such a PR as docs-only and skips the Rust gate.
- [ ] C4 Wyrd gate: cargo xtask ci (fmt/clippy/build/test/deny/conformance) FLAKY — first run fail, confirm re-run pass (attempts: fail → pass); recorded pass (both runs in gate-logs/C4-ci.log). Confirm the red sample was environmental, not the patch — xtask ci: all checks passed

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
- Iteration delta (if iterating): Auto-iterate (round 2): rebuilding for the implementation-level findings — T4 Contribution — Corroborate the carried-forward affected-path merged and closed/rejected prior-art search — the brief asserts it, but this bundle has one synthetic commit, no remote, and no search transcript, so duplication or a previously rejected approach cannot be independently ruled out (`brief.md:70`, `brief.md:82`, `pdca-reviewer-282-artifacts/checks.log:12`).; `xtask/tests/docs_render_mermaid_digest.rs:101`: without the Python packages, a local run looks like a full pass. The brief says "Missing packages must not read as a pass" and asks for a warning. The warning uses `eprintln!`, which `cargo test` hides for passing tests.. Deferred, not addressed here: 1 finding(s) that need human judgment, held in deferred-findings.json for the human at handover — not build work
- By / date: auto-iterate / 2026-12-27

## 10. Act candidates (hints for the next Act review)
- Plan advisory: 0 finding(s); brief revised: no (plan-advisory-*.md)
- (empty is the common case)
