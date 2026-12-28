# Brief — issue 284 / docs-text-cannot-carry-script

> The Plan artifact (docs 02 §PLAN). Do reads ONLY this file. Line numbers: `origin/main @ e343dac`.

- **Slug:** docs-text-cannot-carry-script
- **Track:** alpha
- **Defect:** the docs renderer copies raw HTML from the documentation source into the published site.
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
- **Success criterion:** source text cannot put executable content on a published page. Given a
  `<script>` block, an inline `<img src=x onerror=…>`, and a `javascript:` `href` field, neither
  `render_markdown`, `inline`, `home_content` nor `references_content` returns a live tag, event
  handler or script link built from that input. Raw HTML in text comes out escaped, so the reader sees
  it as written. Each of the three cases is RED on `origin/main`, GREEN with the fix.
- **Falsifiability:** RED with python3 and the renderer's two packages, no network. At Plan, on
  `e343dac`, `render_markdown` and `inline` both returned `<script>alert(1)</script>` and
  `<img src=x onerror=alert(1)>` unchanged. `references_content` and `home_content`
  both returned `href="javascript:alert(1)"`. Controls
  that must stay green, so that an over-strict change fails: bold, a normal link, an entity such as
  `&mdash;`, a table, a task list, and a Mermaid fence still render as today.
- **Invariant to restore:** documentation source is data. No text in it, in Markdown or in the YAML
  files, becomes markup that runs code on the published site. The renderer's own templates and its
  fixed Mermaid start-up script are the only source of script.
- **Repo + branch target:** getwyrd/wyrd @ main
- **Conflicts with:** 282
- **Ordering note:** 282 and this brief both edit `docs/publishing/tools/render_site.py` (different
  functions), so they build in different waves. Over the intake cap by the human's explicit override
  for this id (session of 2026-12-27): when it was written, `scripts/plan-cap --track alpha` showed
  11/6, or 7/6 without the four close-only briefs the rule exempts.
- **Surfaces:** data
- **Difficulty:** low (one Python file, one path filter in a workflow, one test)
- **Scope:** stop documentation source from reaching the published site as executable markup, on every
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
- **Repro instruction:** from the target checkout,
  `python3 -B -c 'import sys; sys.path.insert(0,"docs/publishing/tools"); import render_site; print(render_site.make_md().render("<script>alert(1)</script>"))'`
  prints the tag unchanged. As a test, always with `CI` set, so that missing packages fail it:
  `CI=1 cargo test -p xtask --test docs_render_raw_html`.
- **External dependencies:** `docs-renderer`
- **Test file:** `xtask/tests/docs_render_raw_html.rs` (NEW file, `#![forbid(unsafe_code)]`). It runs
  `python3 -B`, imports `render_site` from the checkout, and calls the four functions named in the
  criterion. It writes only to a temp directory. A Rust test file is used because C4-verify proves red
  to green only for an added `*/tests/*.rs`; a Python unittest would not count.
  **Missing packages must not read as a pass.** With the packages absent the test fails when `CI` is
  set, and otherwise prints a warning and returns, the rule `docs_check` already follows
  (`xtask/src/main.rs:2181-2213`). So a run **without** `CI` proves nothing by itself: red and green
  are shown with the `CI=1` command above. A missing package or a Python import error fails with a
  message that starts `setup:`, so it cannot be taken for the regression's own failure. Do puts the
  red run's output in `build-notes.md`, showing the unescaped tag or link and not `setup:`.
- **Citations expected:** Do must cite path:line on the target branch for every change. Peer for running
  the renderer from Rust and probing its packages: `docs_check`, `xtask/src/main.rs:2181` onward.
- **Prior-art check (triage cycles):** searched by path (`render_site.py`) over merged history and PRs.
  The file has seven commits, none about raw HTML. No closed-unmerged PR attempted it. No PR is open.
- **Disposition hint:** likely-fix

## STOP discipline

Draft only until Check sign-off. Pushing to a feature/draft branch and opening a
draft PR MAY happen during the cycle (useful for CI feedback). The PR MUST NOT be
marked ready before sign-off accepts.

## Iteration 1 — carry-forward (from the previous attempt)
- Sign-off rationale: Auto-iterate (round 1): rebuilding for the implementation-level findings — T4 Contribution — Confirm prior-art coverage by affected path across merged and closed/rejected work — the brief records only a renderer-path search, while the supplied one-commit snapshot cannot establish that history; brief.md:80, pdca-reviewer-284-checks/target-state.log:7.; T5 Judgment — Repair attribute decoding in the link audit and extend the filename regression through that audit — the current string-only assertion accepts output that publishing rejects; target/docs/publishing/tools/render_site.py:614, target/xtask/tests/docs_render_raw_html.rs:316.; **The new `html.escape(u)` breaks `--check` for file names that worked before.** `docs/publishing/tools/render_site.py:533` and `:554` now escape the generated list URLs, but `audit()` (`:611-620`) looks up the raw attribute text on disk without decoding entities. I added one page to `docs/design/specs/`, then one diagram to `docs/design/architecture/diagrams/`, and ran `render_site.py --check` before and after the patch:; **The new test depends on files that the new CI filter still skips.** `xtask/tests/docs_render_raw_html.rs:299` asserts the literal `<meta name="description" content="{{CONTENT}}">`. That text comes from `docs/publishing/templates/page.html:7` and `home.html:7`, which `.github/workflows/ci.yml:79` still counts as documentation.; `docs/publishing/tools/render_site.py:533` and `docs/publishing/tools/render_site.py:554`: Escaping generated index URLs makes `--check` reject existing pages whose filenames contain ampersands. A target `/adr/a&b.html` now produces `href="/adr/a&amp;b.html"`, but `audit()` at `docs/publishing/tools/render_site.py:614` checks the escaped spelling as a literal filesystem path, falsely blocking docs checks and publishing. Confirmed with the target renderer/audit against an in-memory filesystem containing that target; the two frozen T4 findings describe this same defect. Decode HTML character references before resolving audited paths, retain the output escaping, and extend `xtask/tests/docs_render_raw_html.rs:316` to check auditing with an existing target, rather than only the emitted link text.; T4 batched multi-pass rubric review (3x codex, union, triaged) FAILED (gating) — review-branch: 2 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_284/review-b. Deferred, not addressed here: 2 finding(s) that need human judgment, held in deferred-findings.json for the human at handover — not build work
- Failing gate: T4 batched multi-pass rubric review (3x codex, union, triaged) — review-branch: 2 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_284/review-b
- Full previous attempt preserved in `iteration-v1/` (patch.diff, build-notes.md, SUMMARY.md, check-*).
- Address the above; do NOT re-attempt the rejected approach unchanged. Satisfy the brief's Success criterion (the end result).
