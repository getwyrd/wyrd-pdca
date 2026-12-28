# Result — issue 284 / docs-text-cannot-carry-script

## 1. Spec (from brief.md)              ← Check verifies against THIS
- Defect: the docs renderer copies raw HTML from the documentation source into the published site.
  A merged docs change that contains `<script>…</script>` or `<img onerror=…>` runs in the browser of
  everyone who opens that page on getwyrd.dev. `make_md` builds the parser as
  `MarkdownIt("gfm-like")` (`docs/publishing/tools/render_site.py:212-213`), which lets raw HTML
  through. Every text path shares that one parser: `render_markdown` for the Markdown documents
  (`:362-367`) and `inline` for the text fields of `docs/index.yml` and `docs/references.yml`
  (`:370-373`).
  A second way in: the `href` fields of those two YAML files are HTML-escaped but their scheme is not
  checked (`home_content` and `references_content`), so `href: "javascript:…"` is published as a live
  link. Markdown links do not have this problem: the parser already refuses `javascript:` and `data:`
  targets there (run at Plan).
- Success criterion: source text cannot put executable content on a published page. Given a
  `<script>` block, an inline `<img src=x onerror=…>`, and a `javascript:` `href` field, neither
  `render_markdown`, `inline`, `home_content` nor `references_content` returns a live tag, event
  handler or script link built from that input. Raw HTML in text comes out escaped, so the reader sees
  it as written. Each of the three cases is RED on `origin/main`, GREEN with the fix.
- Repo + branch target: getwyrd/wyrd @ main
- Scope: stop documentation source from reaching the published site as executable markup, on every
  path that renders it. Included:
  - Raw HTML in all rendered text, through the shared parser.
  - Script-bearing schemes in the `href` fields of `index.yml` and `references.yml`. Whether the
    renderer fails the build or drops the link is Do's choice; failing with the offending value named
    is preferred, as the `--check` audit does for broken links. Site paths (`/adr/`) and `https:`
    links stay as they are.
  - One sentence in `docs/publishing/tools/README.md` saying raw HTML in docs is shown as text.
  - **The regression runs when the renderer changes.** `.github/workflows/ci.yml:75` counts every
    `docs/*` file as documentation and skips the Rust job, so a later PR that changes only
    `render_site.py` would never run the new test. A change to a non-Markdown file under
    `docs/publishing/tools/` must count as code there. Every other docs-only PR still skips the Rust
    job. Correct the comments that say nothing under `docs/` matters to it (`ci.yml:8-9`, `:37-39`).
    Do runs the filter's shell loop on four file lists (only `render_site.py`; only a page under
    `docs/design/`; only the tools README; a `.rs` file) and records the four results in
    `build-notes.md`. Put no `${{` expression in a `run:` script (#289 forbids it).
  - **The published pages do not change.** At Plan the parser found no raw-HTML token in any published
    document, nor in the 113 text strings of the two YAML files. Do renders the site before and after
    the fix, compares the two output directories, and reports the result in `build-notes.md`. /
  **out of scope:** a Content-Security-Policy for the site (the issue lists it as optional; the pages
  use an inline start-up script and Google Fonts, so it is a change of its own); an HTML sanitizer
  package or an allowlist of tags; the Mermaid library itself (#282); `lint_docs.py`; the wording of
  existing documents.

## 2. Disposition claimed               ← sign-off confirms or overrides
- Outcome: likely-fix
- Confidence: medium
- Recommendation: (set by Do)

## 3. Correctness (Check — chain)
- C1 Spec: none — brief.md
- C2 Reproduction (red pre-fix): none — (no gate configured)
- C3 Change: none — patch.diff
- C4 Wyrd gate: cargo xtask ci (fmt/clippy/build/test/deny/conformance): pass — xtask ci: all checks passed
- C4 per-fix red->green: this patch's test red pre-fix, green post-fix: pass — run-verify.sh: PASS — red without the fix, green with it (8 test(s) ran, 6 red without the fix).
- C4 diff coverage: changed lines executed by the patch's tests: pass — diff coverage n/a — no production Rust lines changed
- C5 surviving mutants on the bundle diff (cargo mutants --in-diff): pass —  INFO No mutants to filter

## 4. Conformance (Check — stack)
- T1 Structure: none — (no gate configured)
- T2 Shape: none — (no gate configured)
- T3 Runtime: none — (no gate configured)
- T4 batched multi-pass rubric review (3x codex, union, triaged): pass — review-branch: 0 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_284/review-b
- T4 contribution artifacts complete (user-impact opener + tracker id in both): deferred — pr-description.md not drafted yet — the substantive T4 audit of the contribution artifacts runs at publish
- T4 tikv feature compiles (crate + server selection arms): pass —     Finished `dev` profile [unoptimized + debuginfo] target(s) in 15.37s
- T5 Judgment: none — reviewer + human sign-off
- T5 judgment: → see §5.

## 5. Advisory review (artifact-only, decorrelated)
Reviewer ran without build-notes.md. Summary:

Issue #284’s fix to keep documentation text from becoming executable page content passes this advisory review; human fitness-to-purpose sign-off remains.

| Item | Verdict | Basis |
|------|---------|-------|
| C1 Spec | PASS | The authoring boundary is falsifiable across Markdown and both YAML entry points, with explicit compatibility controls and exclusions; brief.md:18, brief.md:40. |
| C2 Reproduction (red pre-fix) | PASS | The frozen run records six substantive failures, and independent stash-based checks reproduce incorrect treatment of inert HTML and literal template tokens without setup failures; gate-logs/C4-verify.log:189, pdca-reviewer-284-checks/benign-red.log:4, pdca-reviewer-284-checks/template-red.log:12. |
| C3 Change | PASS | The four affected files stay within the publishing boundary, its authoring documentation, and regression execution; the additional template and filename corrections support the same invariant; brief.md:29, patch.diff:60, target/docs/publishing/tools/README.md:3. |
| C4 Verification (red→green) | PASS | Frozen evidence establishes six-red/eight-green and the complete CI pass; independent benign red→green, five compiled compatibility tests, and real site audits also pass; gate-logs/C4-verify.log:192, gate-logs/C4-ci.log:6632, pdca-reviewer-284-checks/rerun.log:6, pdca-reviewer-284-checks/cargo-controls-pinned.log:27. |
| C5 Causal adequacy | PASS | The change removes interpretation of source HTML and repeated template substitution at their shared causes; URL validation enforces an input boundary, without introducing a production capability fallback; target/docs/publishing/tools/render_site.py:174, target/docs/publishing/tools/render_site.py:221, target/docs/publishing/tools/render_site.py:382. |
| T1 Structure | PASS | The existing parser remains the common text boundary and supplies link policy for both YAML consumers, avoiding divergent validation rules or a new dependency; target/docs/publishing/tools/render_site.py:377, target/docs/publishing/tools/render_site.py:401, target/docs/publishing/tools/render_site.py:482. |
| T2 Shape | PASS | The workflow selects renderer code while preserving documentation-only skips; the new test root follows the unsafe-code convention, and formatting/spelling checks pass; target/.github/workflows/ci.yml:74, target/xtask/tests/docs_render_raw_html.rs:8, pdca-reviewer-284-checks/workflow.log:1, pdca-reviewer-284-checks/validators.log:1. |
| T3 Runtime | PASS | Existing publication behavior is preserved: both real site audits pass and all 110 output files, including 102 HTML pages, are byte-identical before and after; pdca-reviewer-284-checks/site-after.log:5, pdca-reviewer-284-checks/rerun.log:9. |
| T4 Contribution | PASS | Affected-path merged history and all 28 closed/unmerged PR file lists reveal no competing prior fix; the frozen multi-pass review is clean; contribution-artifact audit is N/A until publish; pdca-reviewer-284-checks/prior-art.log:4, pdca-reviewer-284-checks/prior-art.log:87, gate-logs/T4-batch-review.log:13, gate-logs/T4-contribution.log:10. |
| T5 Judgment | PASS | The prior round’s concerns are resolved: escaped filenames now survive the real link audit, dangling links still fail, and template tests no longer depend on files skipped by CI; target/docs/publishing/tools/render_site.py:614, target/xtask/tests/docs_render_raw_html.rs:105, target/xtask/tests/docs_render_raw_html.rs:366, target/xtask/tests/docs_render_raw_html.rs:404. |
| Validation — fitness-to-purpose | NEEDS-HUMAN | Accept the documented authoring contract and scope — literal HTML becomes visible text and unsafe YAML links stop publication, while CSP and Mermaid-library policy remain outside this fix; brief.md:18, brief.md:59, target/docs/publishing/tools/README.md:3. |

**No new implementation defect was found.** The conclusion rests on causal coverage of the publishing boundary, independently verified compatibility, and completed prior-art review. This report is advisory and does not authorize publication.

**Independent checks support compatibility and causal repair.** Only the supplied disposable target was changed temporarily, using `git stash` and `git stash pop`; its patch and untracked regression test are restored, with no remaining stash. Inert emphasis markup fails the literal-text expectation through all four rendering functions before the fix and passes afterward. The existing literal-template-token regression independently changes from exit 101 to exit 0. Five compatibility tests pass with `CI=1` on the pinned Rust 1.96.0 toolchain. The three security-specific regression cases were assessed from the supplied frozen log, not freshly replayed. See pdca-reviewer-284-checks/rerun.log:1, pdca-reviewer-284-checks/benign-green.log:4, pdca-reviewer-284-checks/cargo-controls-pinned.log:20, and gate-logs/C4-verify.log:18.

The full before/after render used the repository’s real documents, templates, assets, and downloaded Mermaid library. Both `--check` runs succeed, and the complete output comparison finds zero changed files. Thus the `docs-renderer` dependency was exercised; the unit tests’ isolated templates and disabled library download are supplemented by actual site rendering. The exact workflow loop also gives the required renderer/design-page/tools-README/Rust results of true/false/false/true, with nested-tool and mixed-list controls passing. Formatting, docs lint, spelling, statics, conformance, and whitespace checks pass. See pdca-reviewer-284-checks/site-before.log:6, pdca-reviewer-284-checks/rerun.log:9, pdca-reviewer-284-checks/workflow.log:1, and pdca-reviewer-284-checks/validators.log:1.

**Frozen gates support the portions not independently repeated.** The instance-scoped wrappers were adjudicated from their captured command headers and output; the full workspace CI and TiKV builds were not rerun here.

- `C4-ci`: PASS from the frozen run, including real docs rendering/audit, compilation, tests, dependency checks, and DST; gate-logs/C4-ci.log:16, gate-logs/C4-ci.log:5885, gate-logs/C4-ci.log:6632.
- `C4-verify`: PASS from six failures without the production fix to eight passing tests with it; the red output identifies assertion failures rather than dependency setup errors; gate-logs/C4-verify.log:14, gate-logs/C4-verify.log:189.
- `C4-diff-cov`: N/A because no production Rust lines changed; gate-logs/C4-diff-cov.log:10.
- `C5-mutants`: N/A for this production diff, which is Python/workflow/documentation; the configured Rust mutation row is pending for the settled round and supplies no executed mutation verdict; check-gates.json:69, gate-logs/C4-diff-cov.log:10.
- `T4-batch-review`: PASS from the recorded three clean passes; gate-logs/T4-batch-review.log:10.
- `T4-contribution`: N/A because contribution artifacts are drafted after Check and the substantive audit must rerun at publish; gate-logs/T4-contribution.log:10.
- `host-tikv`: PASS from actual compiler output completing both feature builds; gate-logs/host-tikv.log:114, gate-logs/host-tikv.log:213.

**Target staleness limits equivalence to the frozen build, without constituting a patch defect.** The disposable target has one synthetic base commit and renderer base blob `46b9d32`, whereas the supplied patch names `235a866`; the frozen run also includes the prerequisite Mermaid-digest tests absent from this target. The supplied changes are applied and independently testable. Source citations above use the actual target’s line numbers; prerequisite-specific evidence is grounded on patch.diff:53 and gate-logs/C4-ci.log:5563. Local Python uses markdown-it-py 3.0.0, PyYAML 6.0.3, and linkify-it-py 2.0.3; CI specifies PyYAML 6.0.2. These local runs supplement the frozen build rather than claim an identical environment; pdca-reviewer-284-checks/target-state.log:1.

**Prior-art coverage is now complete by affected path.** GitHub history returned 34 workflow commits, three tools-README commits, seven renderer commits, and no existing commits for the new regression file. Every one of the 28 closed/unmerged PRs had its changed-file list checked, including previous filenames; the five overlapping PRs only changed CI action versions. No competing or rejected implementation of this fix was found. The queries, identifiers, and source URLs are recorded in pdca-reviewer-284-checks/prior-art.log:4 and pdca-reviewer-284-checks/prior-art.log:57. The standing rubric was applied at target/AGENTS.md:137; no additional `INTEGRATION.md` was supplied or found under the target.

<!-- pdca:leaf-complete -->

### Advisory — adversary

# Adversarial review: issue 284 / docs-text-cannot-carry-script

**Result: I could not refute the patch against its success criterion.** The red→green proof reproduces. The brief's wider invariant ("no text in it … becomes markup that runs code on the published site") still fails through Mermaid diagrams, which the brief put out of scope. Two items need a human decision; none needs a rebuild.

## Needs a human decision

- NEEDS-HUMAN [human] — **A diagram in a docs page can still run script, because the pinned Mermaid 11.4.1 does not sanitize two kinds of label.** `docs/publishing/tools/render_site.py:77` pins 11.4.1. `render_fence` (`:231-237`) escapes the diagram text, but the browser decodes it again before Mermaid reads it, as the comment at `:236` says.
  - **Failing case:** a fence containing `architecture-beta` and `service db "<img src=x onerror=alert(1)>" [Database]`. The patched `render_site.py --check` renders it and exits clean.
  - **Cause:** I downloaded the pinned file from `MERMAID_URL` (`:78`). Its architecture renderer does `.append("div").html(n.iconText)` with no sanitizing. Its sequence-diagram size calculation also assigns unsanitized text to `innerHTML` when a participant label contains `$$…$$`. In 11.10.0 both go through `sanitizeText`.
  - **Limit of this evidence:** I read this in the library source and did not see it run. Chrome cannot start in this sandbox.
  - **Decision:** the brief assigns "the Mermaid library itself" to #282. From its test names, #282 checks the download's digest, which alone would keep 11.4.1 in place. Decide whether the version bump to 11.10.0 or later goes into #282 or a new issue, and do not treat #284 as closing the whole hole until then.

- NEEDS-HUMAN [human] — **The gates ran on a tree that is not `main` plus this patch, so merge order matters.** `patch.diff` was made against `render_site.py` blob `235a866` and tools README blob `c416d14`. On the brief's base (`e343dac`) those blobs are `46b9d32` and `ad00d8f`. `gate-logs/C4-ci.log:5563` also runs `docs_render_mermaid_digest.rs`, which is not in the target or in this diff, so the bundle appears to be stacked on #282.
  - **Failing case:** if #284 merges first, `xtask/tests/docs_render_raw_html.rs:39` points readers to a test file that does not exist, and the full `xtask ci` pass does not describe the merged tree.
  - **What I checked on the target (base plus patch):** the new test, the site comparison, and `fmt` and `clippy` for `xtask` all pass. I did not run the full `xtask ci` there.
  - **Decision:** merge #282 first, or re-run C4-ci on `main` plus this patch and reword that comment.

## For information, no action required

- **Guidance comments left over from the templates now show on the page.** `docs/design/templates/adr.md:13`, `spec.md:20` and `architecture.md:13,28` contain `<!-- … -->` notes. With `html: False` (`docs/publishing/tools/render_site.py:221`), a new ADR that keeps the note publishes it as visible text; before, it was hidden. `lint_docs.py:39,51` strips comments before checking, so nothing warns the author. This follows from the brief's rule, and no published page is affected today.

## Refutation attempts that failed

- **Red→green evidence.** Re-run in a scratch copy with `CI=1`: 8 of 8 pass with the fix, and 6 of 8 fail with `render_site.py` reverted, none with a `setup:` message. The two that stay green are the intended controls. The test imports the real `render_site.py`, not a copy (`xtask/tests/docs_render_raw_html.rs:17-48`).
- **Tests passing for the wrong reason.** I undid four parts of the fix one at a time: `html: False`, the control-character stripping in `href`, the escaping of generated list links, and the `html.unescape` in the audit. Each made at least one test fail.
- **`href` bypasses** (`docs/publishing/tools/render_site.py:387`). I tried entity-encoded schemes, tabs and newlines, a leading control character, NBSP, U+2028, BOM, `data:image/svg+xml`, and an attribute breakout with `"`. None produced a live script link.
- **Markdown bypasses.** I tried encoded `javascript:` links, reference links, autolinks, quotes in image alt text and titles, and a fence info string containing `"onclick=`. All came out refused or escaped.
- **Previous round's audit defect** (`docs/publishing/tools/render_site.py:614`). Fixed: file names with `&`, `'` and `"` pass `--check`, and a dangling `a&c.html` is still reported.
- **Published pages change.** They do not: 102 pages rendered before and after are byte-identical (with a stub `mermaid.min.js` in both).
- **CI filter** (`.github/workflows/ci.yml:76-81`). `render_site.py` gives true, a `docs/design/` page false, the tools README false, and a `.rs` file true, as the brief asks. The new test no longer reads the real templates, so skipping template-only changes is safe.

<!-- pdca:leaf-complete -->

### Advisory — code-review

No findings on either advisory lens: no introduced correctness bugs or actionable reuse, simplification, or efficiency issues identified.

Reviewed the renderer changes, including template substitution (`docs/publishing/tools/render_site.py:174`) and attribute decoding (`docs/publishing/tools/render_site.py:614`), the regression fixtures (`xtask/tests/docs_render_raw_html.rs:335`), and the CI filter (`.github/workflows/ci.yml:76`). Citations refer to the read-only target source.

The frozen gate evidence records eight regression tests passing, with six failing when the production fix is reverted. Additional read-only checks passed for ordinary Markdown and URLs, template substitution and slot compatibility, and all four required CI filter cases. The full Cargo suite was not rerun.

<!-- pdca:leaf-complete -->

### Advisory — security-review

Assets and boundaries: published documentation integrity and visitors’ browser execution context; Markdown/YAML/filenames → generated HTML; contributor changes → CI validation. Storage-system assets and boundaries are unchanged.

No weakened defence, new disclosure, fail-open path, supply-chain expansion, or missing abuse-case test identified in this diff. The patch strengthens rendering protections and expands CI coverage for renderer changes.

- Threat-model update — `docs/publishing/tools/render_site.py:221` and `docs/publishing/tools/render_site.py:382` establish documentation-source validation, alongside single-pass template substitution and filename escaping. However, `docs/design/architecture/14-threat-model.md:35` (§14.2 Trust boundaries), §14.1 Assets, §14.5 Attack catalog, and §14.7 Threat → test map omit this publishing surface. Record the source-to-browser boundary, its trusted templates/scripts, these mitigations, and the regression coverage in `xtask/tests/docs_render_raw_html.rs:247`. This is a model-currency finding, not an implementation weakening.

Reading-only review of the target and frozen gate evidence: C4-verify records eight passing tests with the fix and six failures without it; C4-ci records a successful rendered-site link audit. No builds or tests were run for this review.

<!-- pdca:leaf-complete -->

### Finding triage — shadow mode, does not route (docs/finding-triage.md)

**Would:** stop-for-human — 2 HUMAN finding\(s\).  
**Today's rule (auto-iterate, as `pdca flow` applies it) decides:** stop-for-human.  
**Success criterion met (model's view):** yes.

| Type | Prio | Finding | Where | Source |
|---|---|---|---|---|
| HUMAN | P1 | Mermaid diagrams can still run script on a published page, because the pinned Mermaid 11.4.1 renders architecture-beta icon text and $$…$$ sequence-participant labels without sanitizing them. | docs/publishing/tools/render\_site.py:77 | check-advisory-adversary |
| HUMAN | P2 | The gates ran on e343dac plus #282 rather than on main plus this patch, so the green xtask ci result depends on merge order, and the test comment at :39 names a #282 test file. | xtask/tests/docs\_render\_raw\_html.rs:39 | check-advisory-adversary |
| IMPL | P3 | With html: False, the guidance comments \(&lt;\!-- … --&gt;\) in the docs authoring templates now publish as visible text when an author leaves them in a new page, and lint\_docs strips comments, so nothing warns the author. | docs/design/templates/adr.md:13 | check-advisory-adversary |
| IMPL | P3 | The threat model \(§14.1, §14.2, §14.5, §14.7\) does not record the docs source-to-browser publishing boundary, its mitigations or its regression test. | docs/design/architecture/14-threat-model.md:35 | check-advisory-security-review |
| IMPL | P3 | The ci.yml docs filter still skips the Rust job for files that Rust code reads: the conformance vectors under docs/design/specs/conformance/ and the restore runbook. | xtask/src/vectors.rs:20 | build-notes |

Proposed follow-up issues (IMPL P3):

* Remove or lint HTML guidance comments in docs/design/templates now that raw HTML renders as text
* Add the docs publishing surface \(source → published HTML\) and its mitigations to the threat model §14
* CI filter: count conformance vectors and the restore runbook under docs/ as code for the Rust job

Notes: All gating gates pass. C4-verify shows 6 red → 8 green, and the adversary reproduced it with no setup: failures; the before/after site render is byte-identical. The reviewer also confirmed the prior-art search of 28 closed PRs that the builder could not run. The adversary's Mermaid and merge-order items are already open in §6. The other two §6 human items \(the proof command passing without CI, and the regression not running on renderer-only changes\) appear resolved by the revised brief and patch: the brief now requires CI=1 and setup:-prefixed failures, the reviewer verified the CI filter gives true/false/false/true, and the builder simulated setup failures. The human can likely tick those two after a check. The brief's ordering note already puts #282 in a separate wave, so merging #282 first is the natural answer to the merge-order item.

## 6. NEEDS-HUMAN — items the human must clear before sign-off
- [x] Validation — fitness-to-purpose — Accept the documented authoring contract and scope — literal HTML becomes visible text and unsafe YAML links stop publication, while CSP and Mermaid-library policy remain outside this fix; brief.md:18, brief.md:59, target/docs/publishing/tools/README.md:3.
- [x] **A diagram in a docs page can still run script, because the pinned Mermaid 11.4.1 does not sanitize two kinds of label.** `docs/publishing/tools/render_site.py:77` pins 11.4.1. `render_fence` (`:231-237`) escapes the diagram text, but the browser decodes it again before Mermaid reads it, as the comment at `:236` says.
- [x] **The gates ran on a tree that is not `main` plus this patch, so merge order matters.** `patch.diff` was made against `render_site.py` blob `235a866` and tools README blob `c416d14`. On the brief's base (`e343dac`) those blobs are `46b9d32` and `ad00d8f`. `gate-logs/C4-ci.log:5563` also runs `docs_render_mermaid_digest.rs`, which is not in the target or in this diff, so the bundle appears to be stacked on #282.
- [x] **The advertised proof command can pass without exercising the criterion.** `brief.md:57` specifies plain `cargo test -p xtask --test docs_render_raw_html`, while `brief.md:63-66` says “Missing packages must not read as a pass” but explicitly permits warning and returning when `CI` is unset. The cited precedent at `$PDCA_TARGET/xtask/src/main.rs:2196-2213` does intentionally skip the local renderer audit; carrying that behavior into a Rust test makes an unexecuted regression report success. The required build-notes attestation helps review but does not fix this command's ambiguous result. Revise the red/green invocation to require dependencies, for example by setting `CI=1`, and distinguish a dependency/setup failure from the expected regression failure.
- [x] **The regression will not run for subsequent renderer-only changes.** `brief.md:59-62` places the only proposed regression in `xtask/tests/` to satisfy C4, but `$PDCA_TARGET/.github/workflows/ci.yml:75` excludes every `docs/*` change and `:87` skips the Rust job when no code change remains. The always-running docs workflow runs lint/render and tests under `.github/docs-check` only (`$PDCA_TARGET/.github/workflows/docs-check.yml:38-49`). Adding the Rust test triggers its initial CI run, but a later change solely to `docs/publishing/tools/render_site.py` will skip it. The current corpus has no raw-HTML tokens, as the brief claims, so merely rendering that corpus does not exercise the proposed regression cases. Revise the scope to include wiring that executes this regression on docs/renderer changes; retain the Rust wrapper if C4 requires it.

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
- Plan advisory: 2 finding(s); brief revised: yes (plan-advisory-*.md)
- (empty is the common case)
- Follow-up issue: upgrade the docs site's Mermaid from 11.4.1 to 11.10.0 or later, with its new checksum, after PR #1367; a hostile sequence diagram ran script in Chrome on 11.4.1 and not on 11.10.0.
- Follow-up issue: guidance comments left in from `docs/design/templates/` now show as text on published pages; remove them or lint for them.
- Follow-up issue: add the docs publishing surface (source to published HTML) and its mitigations to the threat model, §14.
- Follow-up issue: the `ci.yml` docs filter skips the Rust job for docs files that Rust code reads (conformance vectors, restore runbook).
- Follow-up issue: add a Content-Security-Policy to the docs site as a second line of defence.
