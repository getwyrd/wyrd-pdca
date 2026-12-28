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
- C4 per-fix red->green: this patch's test red pre-fix, green post-fix: pass — run-verify.sh: PASS — red without the fix, green with it (7 test(s) ran, 5 red without the fix).
- C4 diff coverage: changed lines executed by the patch's tests: pass — diff coverage n/a — no production Rust lines changed
- C5 surviving mutants on the bundle diff (cargo mutants --in-diff): pending — deferred to the settled round (rounds = "settled")

## 4. Conformance (Check — stack)
- T1 Structure: none — (no gate configured)
- T2 Shape: none — (no gate configured)
- T3 Runtime: none — (no gate configured)
- T4 batched multi-pass rubric review (3x codex, union, triaged): fail — review-branch: 2 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_284/review-b
- T4 contribution artifacts complete (user-impact opener + tracker id in both): deferred — pr-description.md not drafted yet — the substantive T4 audit of the contribution artifacts runs at publish
- T4 tikv feature compiles (crate + server selection arms): pass —     Finished `dev` profile [unoptimized + debuginfo] target(s) in 15.30s
- T5 Judgment: none — reviewer + human sign-off
- T5 judgment: → see §5.

## 5. Advisory review (artifact-only, decorrelated)
Reviewer ran without build-notes.md. Summary:

Issue #284 prevents documentation text from becoming executable page content; advisory review identifies one publishing regression to fix before sign-off.

| Item | Verdict | Basis |
|------|---------|-------|
| C1 Spec | PASS | The acceptance criteria distinguish literal source text from trusted templates and require existing formatting and published output to remain stable; brief.md:18, brief.md:27, brief.md:56. |
| C2 Reproduction (red pre-fix) | PASS | Frozen evidence shows five assertion failures with production reverted, rather than dependency/setup failures; independent inert-markup checks confirm the underlying parser behavior; gate-logs/C4-verify.log:17, gate-logs/C4-verify.log:28, pdca-reviewer-284-checks/safe-checks.log:4. |
| C3 Change | PASS | The changes address the specified rendering boundary and its CI coverage without adding a sanitizer or changing Mermaid; the additional template and filename escaping address the same source-as-data invariant; target/docs/publishing/tools/render_site.py:296, target/docs/publishing/tools/render_site.py:385, target/.github/workflows/ci.yml:76. |
| C4 Verification (red→green) | PASS | The frozen regression log supports five failures before and seven passes after; independent CI=1 compatibility tests, pinned formatting, lint, and full-site comparison pass, with executable injection replay excluded; gate-logs/C4-verify.log:254, pdca-reviewer-284-checks/rust-controls-pinned.log:24, pdca-reviewer-284-checks/site-compare.log:8. |
| C5 Causal adequacy | PASS | Disabling raw HTML and preventing repeated template substitution remove the relevant causes; the added dependency probe is test setup explicitly required by the brief, not a production capability guard masking a load-time cause; target/docs/publishing/tools/render_site.py:218, target/docs/publishing/tools/render_site.py:296, brief.md:72. |
| T1 Structure | PASS | Rendering policy remains at the shared parser, template, and attribute boundaries; no new dependency, trait seam, clock lifecycle, or DST-reachable mutable global is introduced; target/docs/publishing/tools/render_site.py:216, target/docs/publishing/tools/render_site.py:385, target/xtask/tests/docs_render_raw_html.rs:6. |
| T2 Shape | PASS | The workflow routes non-Markdown renderer files into CI while preserving ordinary docs-only skips; all four required file-list cases and nested/mixed cases pass, and the behavior is documented; target/.github/workflows/ci.yml:76, pdca-reviewer-284-checks/safe-checks.log:8, target/docs/publishing/tools/README.md:3. |
| T3 Runtime | FAIL | Publishing a generated link to an existing ampersand-containing filename now fails the link audit because encoded attribute text is treated as a literal filesystem path; target/docs/publishing/tools/render_site.py:533, target/docs/publishing/tools/render_site.py:615, pdca-reviewer-284-checks/safe-checks.log:7. |
| T4 Contribution | NEEDS-HUMAN | Confirm prior-art coverage by affected path across merged and closed/rejected work — the brief records only a renderer-path search, while the supplied one-commit snapshot cannot establish that history; brief.md:80, pdca-reviewer-284-checks/target-state.log:7. |
| T5 Judgment | NEEDS-HUMAN [impl] | Repair attribute decoding in the link audit and extend the filename regression through that audit — the current string-only assertion accepts output that publishing rejects; target/docs/publishing/tools/render_site.py:614, target/xtask/tests/docs_render_raw_html.rs:316. |
| Validation — fitness-to-purpose | NEEDS-HUMAN | Approve the literal-HTML and refused-link publishing policy after the filename regression is corrected — byte-identical output for today's corpus supports compatibility but does not decide fitness for future documentation; brief.md:40, pdca-reviewer-284-checks/site-compare.log:8. |

One confirmed implementation finding accounts for both frozen batch findings. The renderer correctly escapes generated links, but `audit()` never decodes HTML character references before resolving paths. An existing `/adr/a&b.html` passes the base audit and fails the patched audit as `index.html -> /adr/a&amp;b.html` (pdca-reviewer-284-checks/safe-checks.log:6). The same escape/audit mismatch applies to diagram indexes at target/docs/publishing/tools/render_site.py:554. Both frozen findings describe this one cause (gate-logs/T4-batch-review.log:13); they are not two independent defects. Preserve output escaping, decode attribute values before fragment/path handling, and cover an existing ordinary filename through rendering and the final link audit. The current test stops at HTML substring assertions (target/xtask/tests/docs_render_raw_html.rs:316).

Independent checks support compatibility for the current corpus. Both actual renderer versions produced 102 pages, passed `--check`, and yielded 110 byte-identical files, including the real downloaded Mermaid asset (pdca-reviewer-284-checks/site-compare.log:1). The baseline module came directly from the supplied target's `HEAD`; it was loaded in memory without changing production files. Inert formatting text exercised all four text entry points. The pinned Rust 1.96.0 compiler ran the two benign compatibility tests with `CI=1`: two passed, five security-case tests deliberately filtered out (pdca-reviewer-284-checks/rust-controls-pinned.log:20). Pinned rustfmt, documentation lint, and `git diff --check` passed (pdca-reviewer-284-checks/rustfmt-pinned.log:1, pdca-reviewer-284-checks/docs-lint.log:1, pdca-reviewer-284-checks/target-state.log:8). The actual Python packages were available: markdown-it-py 3.0.0, linkify-it-py 2.0.3, and PyYAML 6.0.3; the latter differs from CI's 6.0.2 pin (pdca-reviewer-284-checks/safe-checks.log:1; target/.github/workflows/ci.yml:120).

Frozen gates have the following supported dispositions; these are not claims of independent full-gate reruns:

- **C4-ci — PASS, log-supported:** captured output includes documentation lint/render, Rust formatting/clippy/build/tests, dependency checks and conformance, ending in success (gate-logs/C4-ci.log:13, gate-logs/C4-ci.log:6631).
- **C4-verify — PASS, log-supported:** seven green tests and five genuine pre-fix assertion failures are captured (gate-logs/C4-verify.log:12, gate-logs/C4-verify.log:254). Executable injection cases were assessed from that evidence and were not recreated; the independent checks above are narrower.
- **C4-diff-cov — N/A:** no production Rust lines changed; this log does not establish Python coverage (gate-logs/C4-diff-cov.log:10).
- **C5-mutants — pending:** the configured run belongs to the settled round; no mutation result is claimed here (check-gates.json:69).
- **T4-batch-review — FAIL:** its two findings remain unresolved in the supplied evidence and deduplicate to the independently confirmed runtime regression above (gate-logs/T4-batch-review.log:13).
- **T4-contribution — N/A:** contribution artifacts are intentionally drafted later; their substantive audit must rerun at publish (gate-logs/T4-contribution.log:10).
- **host-tikv — PASS, log-supported:** both feature compilation commands completed successfully; this is compilation evidence, not live TiKV integration evidence (gate-logs/host-tikv.log:2, gate-logs/host-tikv.log:114, gate-logs/host-tikv.log:213).

The target snapshot is usable but differs from the frozen gate worktree. It contains the supplied patch over the synthetic e343dac base and passes reverse-application checking (pdca-reviewer-284-checks/target-state.log:4, pdca-reviewer-284-checks/target-state.log:10). Frozen CI also ran the Mermaid-digest prerequisite tests, which this target lacks (gate-logs/C4-ci.log:5563; pdca-reviewer-284-checks/target-state.log:19). Accordingly, the frozen finding locations 547/568 are grounded here at target lines 533/554. That snapshot difference is a target-state caveat, not a patch application or compilation defect. Instance-root gate wrappers are absent as expected; their captured logs were used. No INTEGRATION.md was supplied or found in the target, so no additional §4 human-only checklist could be checked (pdca-reviewer-284-checks/target-state.log:18). The standing rubric was applied, including settled-deferral and DCO-noise rules; no DCO finding or already tracked deferral is raised.

The outstanding human prior-art decision is specific: establish merged and closed/rejected-work coverage for `.github/workflows/ci.yml`, `docs/publishing/tools/README.md`, `docs/publishing/tools/render_site.py`, and `xtask/tests/docs_render_raw_html.rs`. The brief records a renderer-path search but provides no underlying history/PR evidence, and the target has only its synthetic base commit. This limitation is not evidence that conflicting prior art exists.

<!-- pdca:leaf-complete -->

### Advisory — adversary

# Adversarial review: issue 284 / docs-text-cannot-carry-script

Line numbers are those of the target source at `$PDCA_TARGET`. In `render_site.py`, `patch.diff` and
the T4 log number the same lines 14 higher (see "Limits").

## Refuted

- NEEDS-HUMAN [impl] — **The new `html.escape(u)` breaks `--check` for file names that worked before.**
  `docs/publishing/tools/render_site.py:533` and `:554` now escape the generated list URLs, but
  `audit()` (`:611-620`) looks up the raw attribute text on disk without decoding entities. I added one
  page to `docs/design/specs/`, then one diagram to `docs/design/architecture/diagrams/`, and ran
  `render_site.py --check` before and after the patch:
  - `0099-don't-panic`: exit 0 before, exit 1 after (`dangling link … /specs/0099-don&#x27;t-panic.html`).
  - `0099-a&b` and `0099-a<b`: exit 0 before, exit 1 after.
  - `docs-check.yml`, `docs.yml` and `cargo xtask ci` all run this command, so one such file blocks
    PRs and publishing.

  This is the defect behind both T4-batch-review blockers, and they are correct. The apostrophe is the
  likeliest case and T4 does not name it.
  - **Fix the audit, do not remove the escaping.** The escaping closes a real hole. Before the patch, a
    page named `0099-x.html"onfocus="alert(1)" autofocus=".md` next to `0099-x.md` passed `--check` and
    published a live `onfocus` handler.
  - `html.unescape(ref)` must run **before** `.partition("#")` at `:615`, because `&#x27;` contains a
    `#`. With that one change, all four names I tried (`'`, `&`, `<`, `"`) passed `--check`.
  - No test would catch this: `xtask/tests/docs_render_raw_html.rs:308-326` checks the emitted `href`
    but never calls `audit()`. The regression test should run the audit on such a name.

- NEEDS-HUMAN [impl] — **The new test depends on files that the new CI filter still skips.**
  `xtask/tests/docs_render_raw_html.rs:299` asserts the literal
  `<meta name="description" content="{{CONTENT}}">`. That text comes from
  `docs/publishing/templates/page.html:7` and `home.html:7`, which `.github/workflows/ci.yml:79` still
  counts as documentation.
  - Concrete case: a PR that only swaps the two attributes in `page.html:7`, or writes the tag as
    `… />`. I ran both. `render_site.py --check` stays OK, so `docs-check` is green, and the filter
    returns `code=false`, so the Rust job is skipped. `template_placeholder_in_text_is_not_filled`
    then fails on the next unrelated code PR.
  - It also makes the corrected comment at `ci.yml:8-10` untrue, since it says only the docs tools
    affect the Rust job.
  - The brief requires every other docs-only PR to keep skipping the Rust job, so the fix that fits it
    is in the test: point `render_site.TEMPLATE` and `HOME_TEMPLATE` at small fixture templates in the
    scratch directory, as the driver already does for `HOME_DATA` (`:53`). Adding
    `docs/publishing/templates/*` to the filter would also work, but departs from the brief.

## Attempted, could not refute

- **Red→green.** I re-ran it in a scratch clone with `CI=1`: 7 of 7 pass with the fix. With only
  `render_site.py` reverted, 5 fail and the 2 controls pass, none with `setup:`. The tests import the
  production `render_site.py`, not a copy.
- **Tests passing for the wrong reason.** Reverting only the `html: False` option
  (`render_site.py:218`) fails exactly the two raw-HTML tests. Removing only the control-character
  stripping (`:390`) fails exactly the `href` test.
- **Raw HTML and Markdown links.** About 30 hostile inputs gave no live tag, handler or script link.
  They covered block and inline HTML, comments, table cells, task items, code-fence info strings,
  Mermaid fences, image alt and title text, autolinks, reference links, and entity- or
  control-character-obfuscated `javascript:` targets.
- **YAML `href` fields (`:385-392`).** Refused: `javascript:` with mixed case, embedded tab, CR or LF,
  or a leading NBSP or U+2028; also `vbscript:`, `file:` and `data:image/svg+xml`. Accepted but not a
  script link: `javascript&colon;…` (the `&` is escaped), and a leading U+007F, a leading U+FEFF or an
  embedded soft hyphen (not a valid scheme, so by the URL rules a relative link; not run in a browser).
- **"The published pages do not change."** Confirmed: 102 pages rendered before and after, and
  `diff -r` found no difference. I used a placeholder Mermaid file.
- **CI filter.** `render_site.py` and a `.rs` file return `true`; a `docs/design/` page and the tools
  README return `false`, as the brief asks.

## Limits

- `patch.diff` was cut from a different base than the target tree. Its base blob for `render_site.py`
  is `235a866`, and the target has `46b9d32`; the tools README differs too. The patch applies cleanly
  with line offsets, but my runs do not cover the roughly 14 extra renderer lines in the patch's own
  base. C4-ci and C4-verify ran in the harness worktree, not in this tree.
- C5-mutants is still pending. The patch changes no production Rust, so it would say little about
  this fix.
- I did not test Mermaid's own handling of hostile diagram text; the brief leaves that to #282.

<!-- pdca:leaf-complete -->

### Advisory — code-review

- NEEDS-HUMAN [impl] — `docs/publishing/tools/render_site.py:533` and `docs/publishing/tools/render_site.py:554`: Escaping generated index URLs makes `--check` reject existing pages whose filenames contain ampersands. A target `/adr/a&b.html` now produces `href="/adr/a&amp;b.html"`, but `audit()` at `docs/publishing/tools/render_site.py:614` checks the escaped spelling as a literal filesystem path, falsely blocking docs checks and publishing. Confirmed with the target renderer/audit against an in-memory filesystem containing that target; the two frozen T4 findings describe this same defect. Decode HTML character references before resolving audited paths, retain the output escaping, and extend `xtask/tests/docs_render_raw_html.rs:316` to check auditing with an existing target, rather than only the emitted link text.

No additional correctness or reuse/simplification/efficiency findings. The workflow filter passed all four brief cases and a nested tools case; test and full-build results were assessed from the frozen gate logs.

<!-- pdca:leaf-complete -->

### Advisory — security-review

Assets/boundaries touched: published-site integrity; documentation text, YAML links and source filenames → browser HTML; renderer changes → CI regression checks. No storage-runtime assets or boundaries are changed.

- Threat-model currency — `docs/publishing/tools/render_site.py:218`, `docs/publishing/tools/render_site.py:296` and `docs/publishing/tools/render_site.py:385` establish HTML escaping, single-pass template substitution and fail-closed link validation. The living model does not describe this publishing boundary or these mitigations (§14.2, `docs/design/architecture/14-threat-model.md:35`; §14.5, `docs/design/architecture/14-threat-model.md:93`), and §14.7 (`docs/design/architecture/14-threat-model.md:142`) omits the new regressions in `xtask/tests/docs_render_raw_html.rs:156`. Record the documentation-source/browser boundary, the trusted renderer/templates, and the mitigation-to-test mapping. This is a documentation update, not a missing implementation test.

No weakened defence, new disclosure, fail-open path or supply-chain expansion identified in this diff. The patch strengthens publishing security; the CI filter includes renderer changes without changing dependency pins or permissions. The frozen C4 evidence reports seven passing renderer tests and five failing with the production fix reverted. Review was read-only; no builds or tests were run.

<!-- pdca:leaf-complete -->

### Finding triage — shadow mode, does not route (docs/finding-triage.md)

**Would:** rebuild — 2 IMPL P0-P2 finding\(s\); gating gate red: T4 batched multi-pass rubric review \(3x codex, union, triaged\); 1 HUMAN finding\(s\) held for the handover.  
**Today's rule (auto-iterate, as `pdca flow` applies it) decides:** rebuild.  
**Success criterion met (model's view):** yes.

| Type | Prio | Finding | Where | Source |
|---|---|---|---|---|
| IMPL | P0 | Escaping the generated index URLs \(html.escape at render\_site.py:533 and :554\) makes \`--check\` reject existing pages and diagrams whose filenames contain an apostrophe, ampersand, \`&lt;\` or quote, because \`audit\(\)\` resolves the entity-encoded attribute text as a literal path without decoding it. | docs/publishing/tools/render\_site.py:614 | T4 batched multi-pass rubric review \(gating, fail\); also check-review T3/T5, advisory adversary, advisory code-review |
| IMPL | P2 | The new test \`template\_placeholder\_in\_text\_is\_not\_filled\` asserts a literal \`&lt;meta name="description" content="\{\{CONTENT\}\}"&gt;\` taken from \`docs/publishing/templates/page.html:7\` and \`home.html:7\`, which the CI filter still treats as docs-only, so a template-only PR skips the Rust job and the test then breaks on a later unrelated code PR. | xtask/tests/docs\_render\_raw\_html.rs:299 | advisory adversary |
| IMPL | P3 | The living threat model \(§14.2, §14.5, §14.7\) does not describe the documentation-source-to-browser publishing boundary, the new escaping and link-validation mitigations, or their regression tests. | docs/design/architecture/14-threat-model.md:35 | advisory security-review |
| HUMAN | P3 | Prior-art coverage for the affected paths \(ci.yml, tools README, render\_site.py, the new test\) cannot be confirmed: the brief records only a renderer-path search, and the target snapshot has a single synthetic commit. | brief.md:80 | check-review T4 Contribution \(NEEDS-HUMAN\) |

Proposed follow-up issues (IMPL P3):

* Threat model: record the docs-source→published-site boundary and the renderer escaping mitigations with their tests

Notes: The success criterion itself is met. C4-verify shows 5 red tests turning green, and the reviewers found no live tag, handler or script link across about 30 hostile inputs. Output for the current corpus is byte-identical before and after. The round still fails on the gating T4 batch review, whose two blockers are one defect: the audit does not decode the newly escaped filename URLs. The builder asks you to confirm two hardenings beyond the brief's Included list: single-pass template filling and filename-URL escaping. The reviewer judged both within the brief's invariant; the escaping is also what exposed the audit regression. The two \[human\] rows in §6 \(the proof command passing without CI=1, and the regression not running on renderer-only changes\) look like earlier plan-review items. The current brief and patch already address them \(CI=1 with setup: failures; the ci.yml filter now counts tools/ non-Markdown files as code\), so they appear stale. The patch was cut from a base that includes the folded #282, about 14 lines offset from the reviewed target. PyYAML locally is 6.0.3 against CI's 6.0.2 pin. C5 mutants \(pending\) and T4 contribution \(deferred to publish\) are not findings.

## 6. NEEDS-HUMAN — items the human must clear before sign-off
- [ ] T4 Contribution — Confirm prior-art coverage by affected path across merged and closed/rejected work — the brief records only a renderer-path search, while the supplied one-commit snapshot cannot establish that history; brief.md:80, pdca-reviewer-284-checks/target-state.log:7.
- [ ] T5 Judgment — Repair attribute decoding in the link audit and extend the filename regression through that audit — the current string-only assertion accepts output that publishing rejects; target/docs/publishing/tools/render_site.py:614, target/xtask/tests/docs_render_raw_html.rs:316.
- [ ] Validation — fitness-to-purpose — Approve the literal-HTML and refused-link publishing policy after the filename regression is corrected — byte-identical output for today's corpus supports compatibility but does not decide fitness for future documentation; brief.md:40, pdca-reviewer-284-checks/site-compare.log:8.
- [ ] **The new `html.escape(u)` breaks `--check` for file names that worked before.** `docs/publishing/tools/render_site.py:533` and `:554` now escape the generated list URLs, but `audit()` (`:611-620`) looks up the raw attribute text on disk without decoding entities. I added one page to `docs/design/specs/`, then one diagram to `docs/design/architecture/diagrams/`, and ran `render_site.py --check` before and after the patch:
- [ ] **The new test depends on files that the new CI filter still skips.** `xtask/tests/docs_render_raw_html.rs:299` asserts the literal `<meta name="description" content="{{CONTENT}}">`. That text comes from `docs/publishing/templates/page.html:7` and `home.html:7`, which `.github/workflows/ci.yml:79` still counts as documentation.
- [ ] `docs/publishing/tools/render_site.py:533` and `docs/publishing/tools/render_site.py:554`: Escaping generated index URLs makes `--check` reject existing pages whose filenames contain ampersands. A target `/adr/a&b.html` now produces `href="/adr/a&amp;b.html"`, but `audit()` at `docs/publishing/tools/render_site.py:614` checks the escaped spelling as a literal filesystem path, falsely blocking docs checks and publishing. Confirmed with the target renderer/audit against an in-memory filesystem containing that target; the two frozen T4 findings describe this same defect. Decode HTML character references before resolving audited paths, retain the output escaping, and extend `xtask/tests/docs_render_raw_html.rs:316` to check auditing with an existing target, rather than only the emitted link text.
- [ ] C5 surviving mutants on the bundle diff (cargo mutants --in-diff) NEVER RAN — deferred to the settled round, which did not run on this patch; `pdca run <id>` runs it
- [ ] T4 batched multi-pass rubric review (3x codex, union, triaged) FAILED (gating) — review-branch: 2 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_284/review-b
- [ ] **The advertised proof command can pass without exercising the criterion.** `brief.md:57` specifies plain `cargo test -p xtask --test docs_render_raw_html`, while `brief.md:63-66` says “Missing packages must not read as a pass” but explicitly permits warning and returning when `CI` is unset. The cited precedent at `$PDCA_TARGET/xtask/src/main.rs:2196-2213` does intentionally skip the local renderer audit; carrying that behavior into a Rust test makes an unexecuted regression report success. The required build-notes attestation helps review but does not fix this command's ambiguous result. Revise the red/green invocation to require dependencies, for example by setting `CI=1`, and distinguish a dependency/setup failure from the expected regression failure.
- [ ] **The regression will not run for subsequent renderer-only changes.** `brief.md:59-62` places the only proposed regression in `xtask/tests/` to satisfy C4, but `$PDCA_TARGET/.github/workflows/ci.yml:75` excludes every `docs/*` change and `:87` skips the Rust job when no code change remains. The always-running docs workflow runs lint/render and tests under `.github/docs-check` only (`$PDCA_TARGET/.github/workflows/docs-check.yml:38-49`). Adding the Rust test triggers its initial CI run, but a later change solely to `docs/publishing/tools/render_site.py` will skip it. The current corpus has no raw-HTML tokens, as the brief claims, so merely rendering that corpus does not exercise the proposed regression cases. Revise the scope to include wiring that executes this regression on docs/renderer changes; retain the Rust wrapper if C4 requires it.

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
- Iteration delta (if iterating): Auto-iterate (round 1): rebuilding for the implementation-level findings — T4 Contribution — Confirm prior-art coverage by affected path across merged and closed/rejected work — the brief records only a renderer-path search, while the supplied one-commit snapshot cannot establish that history; brief.md:80, pdca-reviewer-284-checks/target-state.log:7.; T5 Judgment — Repair attribute decoding in the link audit and extend the filename regression through that audit — the current string-only assertion accepts output that publishing rejects; target/docs/publishing/tools/render_site.py:614, target/xtask/tests/docs_render_raw_html.rs:316.; **The new `html.escape(u)` breaks `--check` for file names that worked before.** `docs/publishing/tools/render_site.py:533` and `:554` now escape the generated list URLs, but `audit()` (`:611-620`) looks up the raw attribute text on disk without decoding entities. I added one page to `docs/design/specs/`, then one diagram to `docs/design/architecture/diagrams/`, and ran `render_site.py --check` before and after the patch:; **The new test depends on files that the new CI filter still skips.** `xtask/tests/docs_render_raw_html.rs:299` asserts the literal `<meta name="description" content="{{CONTENT}}">`. That text comes from `docs/publishing/templates/page.html:7` and `home.html:7`, which `.github/workflows/ci.yml:79` still counts as documentation.; `docs/publishing/tools/render_site.py:533` and `docs/publishing/tools/render_site.py:554`: Escaping generated index URLs makes `--check` reject existing pages whose filenames contain ampersands. A target `/adr/a&b.html` now produces `href="/adr/a&amp;b.html"`, but `audit()` at `docs/publishing/tools/render_site.py:614` checks the escaped spelling as a literal filesystem path, falsely blocking docs checks and publishing. Confirmed with the target renderer/audit against an in-memory filesystem containing that target; the two frozen T4 findings describe this same defect. Decode HTML character references before resolving audited paths, retain the output escaping, and extend `xtask/tests/docs_render_raw_html.rs:316` to check auditing with an existing target, rather than only the emitted link text.; T4 batched multi-pass rubric review (3x codex, union, triaged) FAILED (gating) — review-branch: 2 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_284/review-b. Deferred, not addressed here: 2 finding(s) that need human judgment, held in deferred-findings.json for the human at handover — not build work
- By / date: auto-iterate / 2026-12-27

## 10. Act candidates (hints for the next Act review)
- Plan advisory: 2 finding(s); brief revised: yes (plan-advisory-*.md)
- (empty is the common case)
