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
- C4 per-fix red->green: this patch's test red pre-fix, green post-fix: pass — run-verify.sh: PASS — red without the fix, green with it (5 test(s) ran, 4 red without the fix).
- C4 diff coverage: changed lines executed by the patch's tests: pass — diff coverage n/a — no production Rust lines changed
- C5 surviving mutants on the bundle diff (cargo mutants --in-diff): pending — deferred to the settled round (rounds = "settled")

## 4. Conformance (Check — stack)
- T1 Structure: none — (no gate configured)
- T2 Shape: none — (no gate configured)
- T3 Runtime: none — (no gate configured)
- T4 batched multi-pass rubric review (3x codex, union, triaged): fail — review-branch: 1 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_282/review-b
- T4 contribution artifacts complete (user-impact opener + tracker id in both): deferred — pr-description.md not drafted yet — the substantive T4 audit of the contribution artifacts runs at publish
- T4 tikv feature compiles (crate + server selection arms): pass —     Finished `dev` profile [unoptimized + debuginfo] target(s) in 14.92s
- T5 Judgment: none — reviewer + human sign-off
- T5 judgment: → see §5.

## 5. Advisory review (artifact-only, decorrelated)
Reviewer ran without build-notes.md. Summary:

Issue #282: verify Mermaid bytes from download, cache, and `MERMAID_JS` before publishing — the integrity checks pass, with one reproducible concurrent-cache reliability defect remaining.

| Item | Verdict | Basis |
|------|---------|-------|
| C1 Spec | PASS | The acceptance boundary is explicit and falsifiable: only the committed digest may reach the site, with rejection permitted for each invalid source (`brief.md:15`; `target/docs/publishing/tools/render_site.py:81`). |
| C2 Reproduction (red pre-fix) | PASS | Independently stashing the production fix while retaining its tests produced four assertion failures covering all three sources, with dependencies present and `CI=1` (`pdca-reviewer-282-artifacts/red.log:25`; `target/xtask/tests/docs_render_mermaid_digest.rs:142`). |
| C3 Change | PASS | The three-file patch stays within the approved digest, source-handling, documentation, and regression-test scope; reverse-apply and whitespace checks pass (`patch.diff:1`; `target/docs/publishing/tools/README.md:32`; `pdca-reviewer-282-artifacts/final-checks.log:4`). |
| C4 Verification (red→green) | PASS | Restoring the identical fix makes all five tests pass; actual CDN and npm assets match the pin, and both full-site renders pass their link audits (`pdca-reviewer-282-artifacts/green.log:14`; `pdca-reviewer-282-artifacts/asset-provenance.log:2`; `pdca-reviewer-282-artifacts/render.log:5`). |
| C5 Causal adequacy | PASS | The missing content-authentication boundary is restored: the same bytes checked against the committed digest are published, and invalid downloads never reach the cache; no production capability probe masks a load-time cause (`target/docs/publishing/tools/render_site.py:295`, `:599`, `:611`, `:616`). |
| T1 Structure | PASS | Verification remains local to the renderer, adds only a standard-library dependency, and keeps the new integration-test crate unsafe-free (`target/docs/publishing/tools/render_site.py:52`; `target/xtask/tests/docs_render_mermaid_digest.rs:9`). |
| T2 Shape | PASS | Source-specific diagnostics and version-update instructions support maintenance; formatting, changed-file spelling, and targeted Clippy checks pass (`target/docs/publishing/tools/render_site.py:300`; `target/docs/publishing/tools/README.md:32`; `pdca-reviewer-282-artifacts/clippy.log:15`). |
| T3 Runtime | FAIL | Two renders sharing an invalid cache can lose one otherwise viable build to `FileNotFoundError` during eviction; the other render publishes the valid replacement (`target/docs/publishing/tools/render_site.py:605`; `pdca-reviewer-282-artifacts/concurrent-cache.log:6`). |
| T4 Contribution | NEEDS-HUMAN | Confirm the affected-path merged and closed/rejected prior-art search — the brief records it, but the supplied target has one synthetic commit, no remote, and no archived PR-search results to corroborate it (`brief.md:70`; `pdca-reviewer-282-artifacts/final-checks.log:6`). |
| T5 Judgment | NEEDS-HUMAN [impl] | Concurrent cache recovery needs a builder correction and regression coverage — a competing eviction currently causes intermittent docs-build failure, independently confirming the frozen review finding (`target/docs/publishing/tools/render_site.py:605`; `gate-logs/T4-batch-review.log:13`; `pdca-reviewer-282-artifacts/concurrent-cache.log:7`). |
| Validation — fitness-to-purpose | NEEDS-HUMAN | Accept the evidence and remaining reliability disposition for the publishing workflow — executable checks establish byte integrity, while fitness for deployment remains the maintainer's decision (`brief.md:27`; `target/.github/workflows/docs.yml:51`). |

The runtime concern is an availability defect in the chosen recovery path, not evidence that unchecked bytes can be published. Two concurrent `Renderer.ensure_mermaid()` calls used the same invalid cache, separate output directories, and the independently verified npm asset as their replacement source. Barriers aligned the real validation and unlink operations. One call succeeded with the pinned digest; the second raised `FileNotFoundError` and published nothing (`pdca-reviewer-282-artifacts/concurrent-cache.log:1`). Make eviction tolerate a competing removal and add a regression for that interleaving. The brief expressly permits rejecting an invalid cache (`brief.md:17`), so this concern does not turn the demonstrated C4 integrity result into a failure.

The required external dependency was exercised. The reviewer used the actual Python renderer with installed `markdown-it-py` and PyYAML, compiled and ran the Rust tests with `CI=1`, and independently fetched Mermaid 11.4.1 from jsDelivr and the npm package. Both assets were 2,571,900 bytes with SHA-256 `a43bc1afd446f9c4cc66ac5dd45d02e8d65e26fc5344ec0ef787f88d6ddb6f9e` (`pdca-reviewer-282-artifacts/asset-provenance.log:2`). A normal network-backed render and an npm-backed `MERMAID_JS` render each generated 102 pages with clean link audits. Published files and the normal cache were independently hashed afterward (`pdca-reviewer-282-artifacts/render.log:4`; `pdca-reviewer-282-artifacts/render-override.log:4`; `pdca-reviewer-282-artifacts/final-checks.log:1`). The positive evidence therefore does not rest solely on the test fixture's substituted digest.

Frozen gate adjudications retain their actual evidence limits:

- **C4-ci — PASS, frozen full-suite evidence plus independent focused reruns.** Attempt one failed on a CDN connection reset; attempt two fetched the real library, rendered successfully, and completed the suite (`gate-logs/C4-ci.log:66`, `:6705`, `:12299`). The first failure is an environmental/network caveat. The reviewer independently reran docs lint/render, workspace formatting, changed-file typos, and targeted Clippy/tests; the instance-root wrapper and the entire Rust workspace/DST suite were not rerun here.
- **C4-verify — PASS.** The captured four-red/five-green result was independently reproduced with `git stash`/`git stash pop`, retaining the added test file (`gate-logs/C4-verify.log:14`, `:57`; `pdca-reviewer-282-artifacts/red.log:54`; `pdca-reviewer-282-artifacts/green.log:14`). The production diff was restored unchanged and no reviewer stash remains.
- **C4-diff-cov — N/A.** No production Rust lines changed; this gate does not measure Python coverage (`gate-logs/C4-diff-cov.log:10`).
- **C5-mutants — N/A for this Python production change.** The row is pending for the settled round, not an executed green mutation check; no production Rust code is changed (`check-gates.json:74`; `patch.diff:14`).
- **T4-batch-review — FAIL, independently corroborated.** Its one reported cache-eviction finding is supported by target line 605 and the controlled concurrent run; two other passes were clean (`gate-logs/T4-batch-review.log:10`; `pdca-reviewer-282-artifacts/concurrent-cache.log:7`).
- **T4-contribution — N/A.** Contribution artifacts are intentionally absent at Check; their substantive audit must rerun at publish (`gate-logs/T4-contribution.log:10`). This deferred row creates no human-clearance item.
- **host-tikv — PASS from frozen compilation evidence.** The log shows both requested feature selections reaching successful Clippy completion; these unrelated backend builds were not rerun (`gate-logs/host-tikv.log:114`, `:213`).

All source citations above ground in the supplied disposable `target/`; evidence citations ground in this review directory. Reverse application of `patch.diff` succeeds, so no target-staleness caveat is needed. The standing root review rubric was applied. No `INTEGRATION.md` was supplied or found in the target, so no additional project-specific human-only items could be enumerated. The path-based prior-art assertion is present in `brief.md:70`, but its underlying merged-history and closed/rejected-work evidence is unavailable in this artifact-only review.

<!-- pdca:leaf-complete -->

### Advisory — adversary

# Adversarial review: issue 282

Every path:line is in the patched `$PDCA_TARGET`. I ran experiments on scratch copies only.

**Verdict:** I could not get wrong bytes published. One robustness defect is real (it is also T4's blocking finding), and one accept path is untested.

## Findings

- NEEDS-HUMAN [impl] — `docs/publishing/tools/render_site.py:605`: two renders sharing one bad `.cache/` file can crash with `FileNotFoundError`. T4-batch-review's blocking finding is correct, but it names only one of two windows.
  - **Line 605, seen without forcing it.** Both renders read the bad file, and the second `cache.unlink()` finds it gone. With real `ensure_mermaid` processes started together on one bad cache, 3 of 40 pairs and 25 of 60 triples had at least one crash.
  - **Lines 598-599, forced only.** If another render unlinks the file between `cache.exists()` and `cache.read_bytes()`, line 599 raises the same error. `unlink(missing_ok=True)` alone leaves this window open.
  - **Impact.** It fails closed: the crashed render exits non-zero and publishes no Mermaid file. But a cache the README says is "discarded and downloaded again" aborts the build instead. The base never unlinked this file, so the crash is new.
  - **A fix that worked here.** Replace the `exists()` check with `try: read_bytes()` / `except FileNotFoundError`, and use `unlink(missing_ok=True)`. Both forced cases then pass, 60 of 60 triples are clean, and the five tests stay green.

- NEEDS-HUMAN [impl] — `xtask/tests/docs_render_mermaid_digest.rs:142`: nothing tests that a *correct* `MERMAID_JS` file is accepted. Changing `if problem and override:` to `if override:` at `docs/publishing/tools/render_site.py:601` rejects every `MERMAID_JS` file, and all five tests still pass. `cargo xtask ci` does not set `MERMAID_JS` for its docs render, so it does not cover this either. The patch itself is correct: a full render with the genuine file succeeded. One more leg using the existing `DRIVER`, with `MERMAID_JS` set to a file holding `GENUINE`, would close the gap.

- NEEDS-HUMAN [human] — `.github/workflows/ci.yml:75`: the new test does not run on a PR that touches only `docs/**`, and that includes `render_site.py`, the file it guards. The filter classes such a PR as docs-only and skips the Rust gate.
  - **Concrete case.** A PR that edits only `render_site.py` and drops the digest check passes `docs-check.yml`, which renders with the genuine library. On merge, `docs.yml` deploys it. The first run of this test is then the nightly `cargo xtask ci` (`.github/workflows/fdb-conformance.yml:190-192`) or the next code PR.
  - **Not covered by this gap.** A version bump with a stale digest is still caught, because the `docs-check.yml` render fails.
  - **Decision.** The brief fixed the test's location and did not include workflow changes. Accept the gap, or open a follow-up to exempt `docs/publishing/tools/` from the docs-only skip.

## Attempted and not refuted

- **Red to green.** I compiled the test file directly with `rustc` and ran it against both renderer versions: 4 of 5 fail on the base for the intended reason, 5 of 5 pass with the patch. This matches `gate-logs/C4-verify.log`. The legs run the real script or import the real module, not a copy of its logic.
- **Pinned digest** (`docs/publishing/tools/render_site.py:81`). I downloaded the jsDelivr file and the npm tarball separately, and both hash to `a43bc1af…6f9e`.
- **Bad `MERMAID_JS` inputs.** Truncated, empty, and trailing-newline files, a directory, and a missing path with the network refused all exit non-zero and publish nothing.
- **Weak assertions.** Of 12 mutations to the renderer, the tests caught 10, including publishing or caching before the check, deleting the user's file, and skipping either check. The survivors are the `MERMAID_JS` one above and a wrong committed digest, which the real docs render in `cargo xtask ci` catches.
- **CI jobs without the Python packages.** The test fails when `CI` is set and the packages are missing. The workflows that run `cargo xtask ci` install them (`ci.yml:117`, `fdb-conformance.yml:181`), and `mutants.yml` selects packages that exclude `xtask`.
- **The flaky `C4-ci` row.** Attempt 1 failed on a connection reset while downloading Mermaid (`gate-logs/C4-ci.log`), not on the patch's logic. The download itself is unchanged from the base, and attempt 2 passed.

<!-- pdca:leaf-complete -->

### Advisory — code-review

- NEEDS-HUMAN [impl] — `docs/publishing/tools/render_site.py:605`: Concurrent renders with separate output directories still share the repository cache. If both read the same corrupt entry, the first removes it and the second's unconditional `cache.unlink()` raises `FileNotFoundError`, aborting recovery even when a valid replacement is available. The new deletion also allows the entry to disappear between `exists()` and `read_bytes()`. Treat disappearance during cache reading/invalidation as a cache miss and add regression coverage for concurrent recovery. This agrees with the finding recorded in `gate-logs/T4-batch-review.log`.

No additional correctness, reuse, simplification, or efficiency findings. Reviewed the target source and frozen gate evidence; no gates were rerun. The recorded validation shows five tests passing, four failing without the fix, and the full CI gate passing after a download connection-reset retry.

<!-- pdca:leaf-complete -->

### Advisory — security-review

Assets: published documentation JavaScript integrity; boundaries: CDN/cache/`MERMAID_JS` bytes → docs publisher → readers' browsers (supply chain). No storage-runtime assets or boundaries change.

- Threat-model update — `docs/publishing/tools/render_site.py:600` and `docs/publishing/tools/render_site.py:611` introduce digest enforcement for all three Mermaid sources, but `docs/design/architecture/14-threat-model.md:115` (§14.5 Supply-chain compromise) and `docs/design/architecture/14-threat-model.md:158` (§14.7 Supply-chain) omit this mitigation and its regression coverage. Record the publication boundary, the repository-pinned digest requirement, and the tampering tests in `xtask/tests/docs_render_mermaid_digest.rs:142`. This is a documentation finding, not a weakened defence or a missing test.

No weakened defence found. Verification precedes publication, and `docs/publishing/tools/render_site.py:616` writes the same verified buffer; rejected downloads are never cached, and mismatching override files remain untouched. The patch adds no external dependency, unsafe code, or workflow permission.

Read-only review; no builds or tests run. Frozen `gate-logs/C4-verify.log` records five passing tests with the fix and four tampering tests failing without it. `gate-logs/C4-ci.log` records a successful full render on retry. The cache-deletion race recorded in `gate-logs/T4-batch-review.log` aborts the build; it does not bypass verification and is already covered by the correctness review.

<!-- pdca:leaf-complete -->

### Finding triage — shadow mode, does not route (docs/finding-triage.md)

**Would:** rebuild — 2 IMPL P0-P2 finding\(s\); gating gate red: T4 batched multi-pass rubric review \(3x codex, union, triaged\); 2 HUMAN finding\(s\) held for the handover.  
**Today's rule (auto-iterate, as `pdca flow` applies it) decides:** rebuild.  
**Success criterion met (model's view):** yes.

| Type | Prio | Finding | Where | Source |
|---|---|---|---|---|
| IMPL | P0 | Concurrent renders sharing one corrupt \`.cache/\` Mermaid file can crash with \`FileNotFoundError\`, either at the unconditional \`cache.unlink\(\)\` or between \`exists\(\)\` and \`read\_bytes\(\)\`, which keeps the T4 batch-review gate red. | docs/publishing/tools/render\_site.py:605 | T4-batch-review \(gating\); corroborated by reviewer T3/T5, advisory adversary and advisory code-review |
| IMPL | P2 | No test checks that a genuine \`MERMAID\_JS\` file is accepted, so mutating \`if problem and override:\` to \`if override:\` rejects every override file and all five tests still pass. | xtask/tests/docs\_render\_mermaid\_digest.rs:142 | advisory adversary |
| IMPL | P3 | The CI docs-only path filter skips the Rust gate, so a PR touching only \`render\_site.py\` would not run the new digest test before deploy. | .github/workflows/ci.yml:75 | advisory adversary; build-notes |
| IMPL | P3 | The threat model's supply-chain sections do not record the new Mermaid digest enforcement or its tamper tests. | docs/design/architecture/14-threat-model.md:115 | advisory security-review |
| HUMAN | P3 | The prior-art search recorded in the brief \(merged history and closed or rejected PRs by path\) could not be corroborated, because the review target has one synthetic commit and no remote. | brief.md:70 | reviewer \(T4 Contribution NEEDS-HUMAN\) |
| HUMAN | P3 | The C4 \`cargo xtask ci\` gate was flaky \(first attempt failed, retry passed\), and the human must confirm the failure was environmental. | gate-logs/C4-ci.log:66 | C4-ci gate \(flaky\) |

Proposed follow-up issues (IMPL P3):

* Run the Rust gate \(or the Mermaid digest test\) on PRs that touch docs/publishing/tools/
* Record Mermaid digest pinning in threat model §14.5/§14.7

Notes: The integrity criterion is met: all three sources reject wrong bytes, red→green is reproduced \(4 red, 5 green\), the pinned digest matches both jsDelivr and npm, and no reviewer could get wrong bytes published. The round is still gated by the T4 batch-review finding. The cache race is reported by five sources and merged here into one finding. The fix the adversary validated \(try \`read\_bytes\` / except \`FileNotFoundError\` treated as a miss, plus \`unlink\(missing\_ok=True\)\`\) closes both race windows; a regression test should go with it. The positive \`MERMAID\_JS\` test leg can land in the same rebuild. The CI path-filter gap is filed as a follow-up rather than a stop, because it is outside the brief's scope; the human may still choose to prioritise it.

## 6. NEEDS-HUMAN — items the human must clear before sign-off
- [ ] T4 Contribution — Confirm the affected-path merged and closed/rejected prior-art search — the brief records it, but the supplied target has one synthetic commit, no remote, and no archived PR-search results to corroborate it (`brief.md:70`; `pdca-reviewer-282-artifacts/final-checks.log:6`).
- [ ] T5 Judgment — Concurrent cache recovery needs a builder correction and regression coverage — a competing eviction currently causes intermittent docs-build failure, independently confirming the frozen review finding (`target/docs/publishing/tools/render_site.py:605`; `gate-logs/T4-batch-review.log:13`; `pdca-reviewer-282-artifacts/concurrent-cache.log:7`).
- [ ] Validation — fitness-to-purpose — Accept the evidence and remaining reliability disposition for the publishing workflow — executable checks establish byte integrity, while fitness for deployment remains the maintainer's decision (`brief.md:27`; `target/.github/workflows/docs.yml:51`).
- [ ] `docs/publishing/tools/render_site.py:605`: two renders sharing one bad `.cache/` file can crash with `FileNotFoundError`. T4-batch-review's blocking finding is correct, but it names only one of two windows.
- [ ] `xtask/tests/docs_render_mermaid_digest.rs:142`: nothing tests that a *correct* `MERMAID_JS` file is accepted. Changing `if problem and override:` to `if override:` at `docs/publishing/tools/render_site.py:601` rejects every `MERMAID_JS` file, and all five tests still pass. `cargo xtask ci` does not set `MERMAID_JS` for its docs render, so it does not cover this either. The patch itself is correct: a full render with the genuine file succeeded. One more leg using the existing `DRIVER`, with `MERMAID_JS` set to a file holding `GENUINE`, would close the gap.
- [ ] `.github/workflows/ci.yml:75`: the new test does not run on a PR that touches only `docs/**`, and that includes `render_site.py`, the file it guards. The filter classes such a PR as docs-only and skips the Rust gate.
- [ ] `docs/publishing/tools/render_site.py:605`: Concurrent renders with separate output directories still share the repository cache. If both read the same corrupt entry, the first removes it and the second's unconditional `cache.unlink()` raises `FileNotFoundError`, aborting recovery even when a valid replacement is available. The new deletion also allows the entry to disappear between `exists()` and `read_bytes()`. Treat disappearance during cache reading/invalidation as a cache miss and add regression coverage for concurrent recovery. This agrees with the finding recorded in `gate-logs/T4-batch-review.log`.
- [ ] C5 surviving mutants on the bundle diff (cargo mutants --in-diff) NEVER RAN — deferred to the settled round, which did not run on this patch; `pdca run <id>` runs it
- [ ] C4 Wyrd gate: cargo xtask ci (fmt/clippy/build/test/deny/conformance) FLAKY — first run fail, confirm re-run pass (attempts: fail → pass); recorded pass (both runs in gate-logs/C4-ci.log). Confirm the red sample was environmental, not the patch — xtask ci: all checks passed
- [ ] T4 batched multi-pass rubric review (3x codex, union, triaged) FAILED (gating) — review-branch: 1 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_282/review-b

## 7. Proven / not proven
- Proven by which oracle: gates overall = fail (stub oracles).
- Unproven / needs manual run: anything flagged in §6.

## 8. Ready-to-ship attachments
- patch.diff
- tracker-comment.md     (ALWAYS, every tracker item)
- build-notes.md         (builder rationale — for the human, not the reviewer)

## 9. Check sign-off                     ← human completes Check here
- Disposition confirmed / overridden:
- Outcome: iterated-to-Do
- Iteration delta (if iterating): Auto-iterate (round 1): rebuilding for the implementation-level findings — T4 Contribution — Confirm the affected-path merged and closed/rejected prior-art search — the brief records it, but the supplied target has one synthetic commit, no remote, and no archived PR-search results to corroborate it (`brief.md:70`; `pdca-reviewer-282-artifacts/final-checks.log:6`).; T5 Judgment — Concurrent cache recovery needs a builder correction and regression coverage — a competing eviction currently causes intermittent docs-build failure, independently confirming the frozen review finding (`target/docs/publishing/tools/render_site.py:605`; `gate-logs/T4-batch-review.log:13`; `pdca-reviewer-282-artifacts/concurrent-cache.log:7`).; `docs/publishing/tools/render_site.py:605`: two renders sharing one bad `.cache/` file can crash with `FileNotFoundError`. T4-batch-review's blocking finding is correct, but it names only one of two windows.; `xtask/tests/docs_render_mermaid_digest.rs:142`: nothing tests that a *correct* `MERMAID_JS` file is accepted. Changing `if problem and override:` to `if override:` at `docs/publishing/tools/render_site.py:601` rejects every `MERMAID_JS` file, and all five tests still pass. `cargo xtask ci` does not set `MERMAID_JS` for its docs render, so it does not cover this either. The patch itself is correct: a full render with the genuine file succeeded. One more leg using the existing `DRIVER`, with `MERMAID_JS` set to a file holding `GENUINE`, would close the gap.; `docs/publishing/tools/render_site.py:605`: Concurrent renders with separate output directories still share the repository cache. If both read the same corrupt entry, the first removes it and the second's unconditional `cache.unlink()` raises `FileNotFoundError`, aborting recovery even when a valid replacement is available. The new deletion also allows the entry to disappear between `exists()` and `read_bytes()`. Treat disappearance during cache reading/invalidation as a cache miss and add regression coverage for concurrent recovery. This agrees with the finding recorded in `gate-logs/T4-batch-review.log`.; T4 batched multi-pass rubric review (3x codex, union, triaged) FAILED (gating) — review-branch: 1 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_282/review-b. Deferred, not addressed here: 2 finding(s) that need human judgment, held in deferred-findings.json for the human at handover — not build work
- By / date: auto-iterate / 2026-12-27

## 10. Act candidates (hints for the next Act review)
- Plan advisory: 0 finding(s); brief revised: no (plan-advisory-*.md)
- (empty is the common case)
