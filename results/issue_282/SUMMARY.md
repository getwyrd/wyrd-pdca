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
- C4 per-fix red->green: this patch's test red pre-fix, green post-fix: pass — run-verify.sh: PASS — red without the fix, green with it (10 test(s) ran, 6 red without the fix).
- C4 diff coverage: changed lines executed by the patch's tests: pass — diff coverage n/a — no production Rust lines changed
- C5 surviving mutants on the bundle diff (cargo mutants --in-diff): pass —  INFO No mutants to filter

## 4. Conformance (Check — stack)
- T1 Structure: none — (no gate configured)
- T2 Shape: none — (no gate configured)
- T3 Runtime: none — (no gate configured)
- T4 batched multi-pass rubric review (3x codex, union, triaged): pass — review-branch: 0 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_282/review-b
- T4 contribution artifacts complete (user-impact opener + tracker id in both): deferred — pr-description.md not drafted yet — the substantive T4 audit of the contribution artifacts runs at publish
- T4 tikv feature compiles (crate + server selection arms): pass —     Finished `dev` profile [unoptimized + debuginfo] target(s) in 15.02s
- T5 Judgment: none — reviewer + human sign-off
- T5 judgment: → see §5.

## 5. Advisory review (artifact-only, decorrelated)
Reviewer ran without build-notes.md. Summary:

Issue #282: require verified Mermaid bytes before publishing documentation; no implementation defect found, with fitness-to-purpose reserved for human sign-off.

| Item | Verdict | Basis |
|------|---------|-------|
| C1 Spec | PASS | The publishing guarantee is falsifiable for download, cache and user override, including preservation of user files and exclusion of rejected downloads from the cache (`brief.md:15`, `brief.md:46`). |
| C2 Reproduction (red pre-fix) | PASS | The unfixed renderer admits wrong bytes from all three sources; independently stashing production changes yields six failing regressions, including those sources (`pdca-reviewer-282-artifacts/red.log:101`). |
| C3 Change | PASS | The change remains within the agreed integrity, recovery, documentation and regression-test scope; the committed pin matches both actual upstream distributions (`target/docs/publishing/tools/render_site.py:82`, `target/docs/publishing/tools/README.md:32`, `pdca-reviewer-282-artifacts/real-render.log:1`). |
| C4 Verification (red→green) | PASS | Restoring the fix turns six failures into ten passes; the genuine-library render, link audit, lint, formatting and spelling checks also pass, with broader workspace coverage supplied by the frozen CI log (`pdca-reviewer-282-artifacts/green.log:15`, `pdca-reviewer-282-artifacts/real-render.log:3`, `gate-logs/C4-ci.log:6619`). |
| C5 Causal adequacy | PASS | Unverified input was the cause: every admitted source now reaches output through digest validation of the same in-memory bytes, without a second file read or a capability fallback masking a load-time defect (`target/docs/publishing/tools/render_site.py:600`, `target/docs/publishing/tools/render_site.py:613`, `target/docs/publishing/tools/render_site.py:620`). |
| T1 Structure | PASS | Integrity enforcement stays at the renderer's asset boundary, retains standalone Python publishing, and introduces no production Rust dependency or DST-reachable global state (`target/docs/publishing/tools/render_site.py:110`, `target/docs/publishing/tools/render_site.py:588`, `target/xtask/tests/docs_render_mermaid_digest.rs:9`). |
| T2 Shape | PASS | Operators receive actionable source/expected/found diagnostics and an explicit version-and-digest update procedure; the shared comparison avoids inconsistent acceptance rules (`target/docs/publishing/tools/render_site.py:115`, `target/docs/publishing/tools/README.md:34`). |
| T3 Runtime | PASS | Cache recovery supports concurrent documentation builds: all eight independent processes recovered a shared corrupt cache and published the genuine pinned bytes; deterministic disappearance tests also pass (`target/docs/publishing/tools/render_site.py:616`, `target/xtask/tests/docs_render_mermaid_digest.rs:382`, `pdca-reviewer-282-artifacts/concurrent-cache.log:1`). |
| T4 Contribution | PASS | Independent affected-path history and all 28 closed/unmerged PR candidates reveal no duplicate or rejected approach; the frozen three-pass review is clean, while the contribution-artifact audit is N/A until publish (`pdca-reviewer-282-artifacts/prior-art.log:1`, `pdca-reviewer-282-artifacts/prior-art.log:7`, `gate-logs/T4-batch-review.log:10`, `gate-logs/T4-contribution.log:10`). |
| T5 Judgment | PASS | The carried-forward implementation concerns are discharged: valid overrides are accepted, both cache-disappearance windows are covered, local dependency skips are visibly labelled, and missing dependencies fail CI (`target/xtask/tests/docs_render_mermaid_digest.rs:277`, `target/xtask/tests/docs_render_mermaid_digest.rs:382`, `pdca-reviewer-282-artifacts/missing-deps-local.log:5`, `pdca-reviewer-282-artifacts/missing-deps-ci.log:81`). |
| Validation — fitness-to-purpose | NEEDS-HUMAN | Accept the demonstrated fail-closed behavior as satisfying #282's intended publishing guarantee — the technical invariant is exercised, but fitness-to-purpose remains the maintainer's sign-off decision (`brief.md:15`, `target/.github/workflows/docs.yml:51`). |

The independent evidence supports the patch's intended behavior:

- **Red→green is reproduced.** The added, standard-library-only Rust test was compiled with the pinned `rustc +1.96.0 --test --edition=2024`, setting `CARGO_MANIFEST_DIR` to the supplied target's `xtask`. With `CI=1` and real renderer dependencies present, stashing the two tracked production/documentation changes produced 4 passes and 6 failures; restoring them produced 10 passes. This was a direct execution of the same test source, not a local rerun of the Cargo workspace gate (`pdca-reviewer-282-artifacts/compile.log:1`, `pdca-reviewer-282-artifacts/red.log:109`, `pdca-reviewer-282-artifacts/green.log:15`).
- **The real dependency was exercised.** Independently fetched jsDelivr and npm-package Mermaid 11.4.1 assets both hash to the committed `a43bc1afd446f9c4cc66ac5dd45d02e8d65e26fc5344ec0ef787f88d6ddb6f9e`. A full render using that actual asset as `MERMAID_JS` wrote 102 pages, passed the link audit, and published the same digest. Local dependencies were markdown-it-py 3.0.0, PyYAML 6.0.3 and linkify-it-py 2.0.3. Only the separate missing-dependency experiment used a launcher invoking real Python with `-S`; it supplies no positive-path verification (`pdca-reviewer-282-artifacts/real-render.log:1`, `pdca-reviewer-282-artifacts/missing-deps-local.log:1`).
- **Prior-art uncertainty is resolved.** GitHub history was queried by each changed path plus `.github/workflows/docs.yml` at the brief's base. All seven renderer-history diffs were inspected. The complete closed/unmerged search returned 28 candidates, and their complete changed-file lists had no overlap with those four paths. Raw history, diff and PR-file evidence is retained beside `pdca-reviewer-282-artifacts/prior-art.log:1`.

Frozen gates are credited only for what their captured output establishes:

- **PASS — C4-ci:** the log shows the docs render, workspace build/test/clippy, dependency checks and DST stages completing, including all ten new tests (`gate-logs/C4-ci.log:16`, `gate-logs/C4-ci.log:5562`, `gate-logs/C4-ci.log:6619`). The whole workspace gate was not rerun here.
- **PASS — C4-verify:** the frozen 10-green/6-red result agrees with the independent run (`gate-logs/C4-verify.log:10`, `gate-logs/C4-verify.log:100`).
- **N/A — C4-diff-cov:** its scanner reports no changed production Rust lines; this is not Python coverage evidence (`gate-logs/C4-diff-cov.log:10`).
- **PASS — T4-batch-review and host-tikv:** the logs respectively record three clean passes and completion of both TiKV feature compilations; neither was independently repeated (`gate-logs/T4-batch-review.log:10`, `gate-logs/host-tikv.log:2`, `gate-logs/host-tikv.log:213`).
- **N/A — T4-contribution:** `pr-description.md` is absent by design; the substantive artifact audit remains mandatory at publish, with no present human-clearance item (`gate-logs/T4-contribution.log:10`).
- **C5-mutants remains pending:** the input schedules it for the settled round and provides no execution log. No mutation-testing result is credited; the changed production code is Python, and C5 above rests on source inspection and independently exercised behavior.

All source citations ground on the supplied disposable target. The patch passes reverse-application and whitespace checks, its original changes are restored, and no reviewer stash remains (`pdca-reviewer-282-artifacts/final-checks.log:1`). No additional `INTEGRATION.md` was supplied in the target. No production deployment or browser-visual outcome is claimed.

<!-- pdca:leaf-complete -->

### Advisory — adversary

# Adversarial review: issue 282 / verify-published-mermaid

The fix itself held up: I could not get wrong bytes published or cached. One finding is left. It is about when CI runs the new test, not about the renderer code.

## Findings

- NEEDS-HUMAN [human] — `.github/workflows/ci.yml:75`: **CI skips the new test on a PR that changes only the renderer.** The filter treats every `docs/*` path as "not code", and `docs/publishing/tools/render_site.py` is under `docs/`. The `rust` job is then skipped (`ci.yml:87`) and `gate` counts the skip as a pass (`ci.yml:267`).
  - **Failing case:** a PR touching only `render_site.py` removes the check in `ensure_mermaid` (`docs/publishing/tools/render_site.py:588-620`). `docs-check` (`.github/workflows/docs-check.yml:41-45`) is the only remaining job that runs the renderer. I ran its lint and render steps on the pre-fix renderer with the genuine library, and both passed. On merge, `docs.yml` deploys with no digest check. The new test first goes red on a later, unrelated code PR.
  - **What still works:** a wrong `MERMAID_SHA256`, or a version bump without a new digest, does fail `docs-check`, because the real file then mismatches. Only loss of the check itself goes unnoticed.
  - **Why it is new here:** I found no other Rust test that runs a script under `docs/`. The reason given at `ci.yml:8-9` ("nothing under docs/ … can affect the Rust build") no longer covers the test suite.
  - **Decision:** the brief fixed the test's location and did not list `ci.yml`, so this is a scope choice. Either count `docs/publishing/tools/*` as code in the filter, here or in a follow-up issue, or accept the gap. #284 edits the same file next.

## Tried to refute, could not

- **Red to green** (`xtask/tests/docs_render_mermaid_digest.rs:231-396`): reproduced in a scratch clone. 10 of 10 pass with the fix; 6 of 10 fail with the base renderer, the same six as `gate-logs/C4-verify.log`. The legs run the real `render_site.py`, not a copy of its logic.
- **Weak assertions:** I broke `ensure_mermaid` by hand. The tests caught each of these: no download check, no cache check, a wrong `MERMAID_JS` file replaced by a download, a second read of the cache before publishing, never writing the cache, and not creating the cache directory.
- **Mutations that survived, none worth a rebuild:**
  - A non-atomic cache write (`render_site.py:619`): a torn entry fails the digest and is downloaded again.
  - A wrong committed digest (`render_site.py:82`): the docs render catches it, as the brief intends.
  - Treating a missing `MERMAID_JS` file as an error: the patch keeps the base behaviour, which downloads to that path.
- **The digest** (`render_site.py:82`): recomputed from the npm tarball and from jsDelivr. Both give `a43bc1af…6f9e`.
- **Whole-script runs:** the genuine file through `MERMAID_JS` renders 102 pages and passes the link audit. A tampered file and an empty file both exit 1, publish nothing, and name the source and both digests. The tampered file was left unchanged.
- **Concurrent renders** (`render_site.py:598-620`): 25 rounds of 8 renders sharing one corrupt cache entry gave no crash, no wrong output and no leftover temporary directories. The round 1 defect is fixed.
- **Missing Python packages** (`docs_render_mermaid_digest.rs:92`): the warning now shows on a passing local run, and all 10 tests fail when `CI` is set. The round 2 defect is fixed. The workflows that run `cargo xtask ci` install the packages (`ci.yml:117`, `fdb-conformance.yml:181`), and `mutants.yml` does not select `xtask`.

<!-- pdca:leaf-complete -->

### Advisory — code-review

- No findings on either advisory lens: no introduced correctness bugs or actionable reuse, simplification, or efficiency issues found in `docs/publishing/tools/render_site.py:110`, `docs/publishing/tools/render_site.py:588`, `xtask/tests/docs_render_mermaid_digest.rs:29`, or `docs/publishing/tools/README.md:32`. Source inspection confirms validation precedes publication, cached bytes are read once, and verified replacements are installed atomically.

Validation evidence: frozen `gate-logs/C4-verify.log` records 10 passing tests with the fix and six failures without it; `gate-logs/C4-ci.log` records a successful real-library render and full CI run. Gates were not rerun for this advisory review.

<!-- pdca:leaf-complete -->

### Advisory — security-review

Assets and boundaries: published documentation JavaScript integrity; CDN, local cache and `MERMAID_JS` bytes → build output → readers' browsers (supply chain). No storage-runtime assets or boundaries change.

- Threat-model currency — `docs/publishing/tools/render_site.py:604` and `docs/publishing/tools/render_site.py:613` add a committed-digest check for all three Mermaid sources, but `docs/design/architecture/14-threat-model.md:116` (§14.5 Supply-chain compromise) and `docs/design/architecture/14-threat-model.md:160` (§14.7 Supply-chain) omit this mitigation and its tests. Record the documentation-publishing boundary, rejection/recovery behavior, and `xtask/tests/docs_render_mermaid_digest.rs:231` regression coverage in those living sections. This is a documentation update, not a weakened defence or an absent test.

No defence-weakening findings. The renderer publishes the same bytes it verified (`docs/publishing/tools/render_site.py:620`), rejects mismatched overrides/downloads, and checks replacement downloads before caching them. The diff adds no external dependencies or workflow permissions. Tests cover refusal across all three sources, valid inputs, and cache disappearance (§14.6–§14.7).

Read-only review of the target, `SECURITY.md`, applicable ADRs, patch and frozen gate evidence; no builds or tests run. `gate-logs/C4-verify.log` records 10 passing tests with the fix and six failures without it; `gate-logs/C4-ci.log` records a successful full documentation render.

<!-- pdca:leaf-complete -->

### Finding triage — shadow mode, does not route (docs/finding-triage.md)

**Would:** stop-for-human — 2 HUMAN finding\(s\).  
**Today's rule (auto-iterate, as `pdca flow` applies it) decides:** stop-for-human.  
**Success criterion met (model's view):** yes.

| Type | Prio | Finding | Where | Source |
|---|---|---|---|---|
| HUMAN | P2 | CI's path filter treats \`docs/\*\` as non-code, so a PR that changes only \`render\_site.py\` skips the \`rust\` job and never runs the new digest test. | .github/workflows/ci.yml:75 | check-advisory-adversary \(also carried in §6, deferred from earlier rounds\) |
| IMPL | P3 | The threat model's supply-chain sections do not yet record the new Mermaid digest check, its rejection and recovery behaviour, or its regression test. | docs/design/architecture/14-threat-model.md:116 | check-advisory-security-review |
| HUMAN | P3 | An earlier round's C4 \`cargo xtask ci\` run failed once and passed on re-run; it was recorded as a pass, and it is unconfirmed whether the failure was environmental. | gate-logs/C4-ci.log | §6 open items \(deferred C4 flaky sample\) |

Proposed follow-up issues (IMPL P3):

* Record the Mermaid digest check in threat model §14.5/§14.7

Notes: Every gating gate is green: C4-ci passes, C4-verify shows 6 red without the fix and 10 green with it, and the T4 batch review had 3 clean passes. The reviewer and the adversary both independently confirmed the success criterion for all three sources, the concurrent-cache fix, and the visible skip warning. The §6 list holds the CI path-filter gap three times \(one adversary row and two deferred rows from earlier rounds\); they are the same finding and can be ticked together. #284 edits \`render\_site.py\` next, so a decision on the CI filter matters soon. C5-mutants reports no mutants because the production change is Python, so it gives no mutation evidence. T4-contribution is deferred to publish.

## 6. NEEDS-HUMAN — items the human must clear before sign-off
- [x] Validation — fitness-to-purpose — Accept the demonstrated fail-closed behavior as satisfying #282's intended publishing guarantee — the technical invariant is exercised, but fitness-to-purpose remains the maintainer's sign-off decision (`brief.md:15`, `target/.github/workflows/docs.yml:51`).
- [x] `.github/workflows/ci.yml:75`: **CI skips the new test on a PR that changes only the renderer.** The filter treats every `docs/*` path as "not code", and `docs/publishing/tools/render_site.py` is under `docs/`. The `rust` job is then skipped (`ci.yml:87`) and `gate` counts the skip as a pass (`ci.yml:267`).
- [x] `.github/workflows/ci.yml:75`: the new test does not run on a PR that touches only `docs/**`, and that includes `render_site.py`, the file it guards. The filter classes such a PR as docs-only and skips the Rust gate.
- [x] C4 Wyrd gate: cargo xtask ci (fmt/clippy/build/test/deny/conformance) FLAKY — first run fail, confirm re-run pass (attempts: fail → pass); recorded pass (both runs in gate-logs/C4-ci.log). Confirm the red sample was environmental, not the patch — xtask ci: all checks passed
- [x] `.github/workflows/ci.yml:75`: CI does not run the new test on a PR that changes only the file it protects. The `changes` job skips `docs/*`, and the `rust` job (`ci.yml:87`) runs only when some other file changed. I ran that filter's `case` logic on `docs/publishing/tools/render_site.py` alone and got `code=false`. The push to `main` uses the same filter.

## 7. Proven / not proven
- Proven by which oracle: gates overall = pass (stub oracles).
- Unproven / needs manual run: anything flagged in §6.

## 8. Ready-to-ship attachments
- patch.diff
- tracker-comment.md     (ALWAYS, every tracker item)
- build-notes.md         (builder rationale — for the human, not the reviewer)

## 9. Check sign-off                     ← human completes Check here
- Disposition confirmed / overridden:
- Outcome: merged-wider
- Iteration delta (if iterating):
- By / date: Eduard Ralph / 2026-12-27

## 10. Act candidates (hints for the next Act review)
- Plan advisory: 0 finding(s); brief revised: no (plan-advisory-*.md)
- (empty is the common case)
- Follow-up (CI): `.github/workflows/ci.yml:75` treats `docs/*` as non-code, so a PR changing only `docs/publishing/tools/render_site.py` skips `docs_render_mermaid_digest`; count `docs/publishing/tools/*` as code, alongside #874 (same filter, `*.md` files).
- Follow-up (docs): list the Mermaid digest check and its test in the threat model's supply-chain rows, `docs/design/architecture/14-threat-model.md:116` and `:160`.
