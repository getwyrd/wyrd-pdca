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
