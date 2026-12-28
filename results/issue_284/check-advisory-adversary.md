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
