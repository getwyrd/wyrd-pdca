## Summary
**User impact:** a merged documentation change could run a script in the browser of everyone who opened the affected page on getwyrd.dev.

This PR makes the site generator show HTML written in the docs as plain text, and stop the build on a link in the site's data files that could run script.

Reported in [#284](https://github.com/getwyrd/wyrd/issues/284).

## What to look at
The change is in the docs site generator, plus a small CI adjustment so its new test runs when the generator changes.

To see the old behaviour, run this from the repository root on `main`. It prints the script tag unchanged; with this PR it prints it as text.

```
python3 -B -c 'import sys; sys.path.insert(0,"docs/publishing/tools"); import render_site; print(render_site.make_md().render("<script>alert(1)</script>"))'
```

What authors will notice:
- Any HTML in a document now appears on the page as written. This includes `<!-- ... -->` comments, such as the guidance notes in the document templates, if they are left in a new page.
- A `javascript:`, `data:` or similar link in `index.yml` or `references.yml` fails the build and names the value.

The currently published pages do not change. This PR does not change the Mermaid diagram library or add a Content-Security-Policy.

## Root cause
The one Markdown parser behind every text field was set up to copy raw HTML into the page, and the link fields in the two YAML files were escaped without checking their scheme. Page templates were also filled one slot after another, so a title reading `{{CONTENT}}` pulled the page body into an HTML attribute.

## Fix
All line numbers are in `docs/publishing/tools/render_site.py` unless noted.

- Build the shared parser with `html: False` (`:235`).
- Check YAML `href` values with the parser's own link rule, after removing the control characters and spaces a browser ignores (`:396-404`).
- Fill template slots in a single pass (`:188-191`).
- Escape file names in the generated document and diagram lists (`:545`, `:566`).
- Decode character references in the link audit before looking a target up, so the added escaping does not report existing pages as missing (`:644-647`).
- Count `docs/publishing/tools/` as code in the CI path filter; Markdown there, and the rest of `docs/`, still skips the Rust job (`.github/workflows/ci.yml:77-79`).
- Document the authoring rule (`docs/publishing/tools/README.md:3`).

## Verification
- **Claim:** raw HTML in Markdown or YAML text comes out as text.
  **Checked:** `render_site.py:235`; the tests call `render_markdown`, `inline`, `home_content` and `references_content` with a script block and an image with an event handler.
- **Claim:** script links in the YAML files are not published.
  **Checked:** `render_site.py:396-404`, used at `:415` and `:496`; ordinary site paths and `https:` links are unchanged.
- **Claim:** published pages are unaffected.
  **Checked:** the real site rendered before and after with `--check` gives identical output (110 files, 102 of them pages).
- **Claim:** the CI filter selects the right changes.
  **Checked:** the filter script gives `code=true` for `render_site.py` and a `.rs` file, and `code=false` for a design page and the tools README.
- **Test:** `xtask/tests/docs_render_raw_html.rs`, run with `CI=1 cargo test -p xtask --test docs_render_raw_html`. Without the renderer change 6 of 8 tests fail (the other 2 are controls); with it all 8 pass.
- **Full gate:** `cargo xtask ci` passed with this change on top of the Mermaid checksum change for #282.

Fixes #284
