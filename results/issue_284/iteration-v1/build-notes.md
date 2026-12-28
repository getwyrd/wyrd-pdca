# Build notes: issue 284

Line numbers are on the worktree base, `c886570` (`main @ e343dac` plus the folded #282). The patch applies to both.

## What changed

| Where (base line) | Change |
|---|---|
| `docs/publishing/tools/render_site.py:227` | `MarkdownIt("gfm-like", {"html": False})`: the parser escapes raw HTML. Covers `render_markdown` and `inline`. |
| `render_site.py:389` (new `href_attr`), used at `:398` and `:480` | YAML `href` fields go through the Markdown parser's own `validateLink`. A refused link ends the build with `render_site: ERROR href '<value>' is not an allowed link`. |
| `render_site.py:305` (new `fill`), used at `:363-370` and `:451-458` | Templates are filled in one pass (see "Two more ways in"). |
| `render_site.py:529`, `:550` | The page URL in the generated lists is escaped. |
| `render_site.py:34`, `:466` | Docstrings. `:466` said hrefs are "emitted verbatim". |
| `docs/publishing/tools/README.md:3` | One sentence: raw HTML, comments included, is shown as text. |
| `.github/workflows/ci.yml:75-76` | Non-Markdown files in `docs/publishing/tools/` count as code. Comments at `:8-9` and `:37-39` corrected. |
| `xtask/tests/docs_render_raw_html.rs` | New test; it is also inside `patch.diff`, which C4-verify needs. |

## Two more ways in, beyond the three the brief names

The brief's invariant covers all text, so I looked for paths that bypass the parser.
**These two go past the brief's "Included" list; please confirm you want them here.**

1. **Template placeholders.** The template was filled by chained `.replace` calls, so a
   document titled `{{CONTENT}}` had its rendered body pasted into
   `<meta property="og:title" content="...">`. The quotes of a link in that body then end the
   attribute. With the link target `/contenteditable/autofocus/onfocus=alert(1)//`, an HTML
   parser reads a live `onfocus` attribute on three `<meta>` tags, even with raw HTML off.
   I did not get it to fire by itself (no browser was used), but the criterion says "no event
   handler".
2. **File names.** The generated lists put the page URL into `href` unescaped, so a `"` in a
   file name ends the attribute. Two `html.escape` calls.

## Choices

- **Fail, not drop,** for a bad `href`, as the brief prefers. `sys.exit` with an `ERROR` line is
  how `ensure_mermaid` in the same file reports a bad `MERMAID_JS`.
- **`validateLink` rather than a scheme list of my own:** one rule for Markdown and YAML links. It
  refuses `javascript:`, `vbscript:`, `file:` and `data:` (except four image types). It does not
  see through `java<TAB>script:` or a leading control character, which browsers ignore, so
  `href_attr` removes characters 0x00-0x20 before the check. The published value is unchanged.

## Evidence

**(a) Genuine red? Yes.** With `render_site.py` put back to the base and
`CI=1 cargo test -p xtask --test docs_render_raw_html`: 5 failed, 2 passed. The two that pass are
the controls. No failure starts with `setup:`.

```
raw_html_in_a_markdown_document_is_escaped
  left: "<script>alert(1)</script>"
 right: "<p>&lt;script&gt;alert(1)&lt;/script&gt;</p>\n"
raw_html_in_a_yaml_text_field_is_escaped
  left: "<script>alert(1)</script>"
 right: "&lt;script&gt;alert(1)&lt;/script&gt;"
script_link_in_a_yaml_href_field_fails_the_build
  renderer.home_content(data) published the script link "javascript:alert(1)": ...
    <a class="btn" href="javascript:alert(1)">x</a>
template_placeholder_in_text_is_not_filled
  document(data) filled a placeholder in the source's text: ...
quote_in_a_file_name_does_not_end_the_link_attribute
    <li><a href="/architecture/diagrams/a"onfocus="alert(1).html">x</a></li>
```

A test stops at its first failing assertion, so I also called the base functions directly:

```
render_markdown '<script>alert(1)</script>'
inline          '<script>alert(1)</script>'
render_markdown '<p>a <img src=x onerror=alert(1)></p>\n'
inline          'a <img src=x onerror=alert(1)>'
home_content        <a class="btn" href="javascript:alert(1)">x</a>
references_content  <li><a href="javascript:alert(1)">x</a></li>
```

With the fix: 7 passed.

**(b) Production path? Yes.** The test imports the checkout's `render_site.py` and calls its
functions. The only thing replaced is `HOME_DATA`, a path, to feed `render_home` a scratch file.

**(c) Fixture includes the fault? Yes.** The inputs are the payloads themselves: in every text field
of both YAML files, and seven spellings of a script link through both `href` paths.

**Missing packages** (simulated with a `python3` that always fails): with `CI` set, all 7 fail with a
message starting `setup:`; without it, a warning says the tests were skipped.

**Published pages do not change.** Rendered with `--check` before and after:
102 pages, 110 files, `diff -r` reports no difference.

**CI path filter.** I ran the step's script, taken from `ci.yml`, with a stub `gh`:

| Changed files | `code` |
|---|---|
| `docs/publishing/tools/render_site.py` | true |
| `docs/design/README.md` | false |
| `docs/publishing/tools/README.md` | false |
| `xtask/src/main.rs` | true |
| extra: `docs/design/README.md` and `render_site.py` | true |
| extra: `docs/index.yml` | false |

The script contains no `${{`, and `shellcheck` is clean.

**Whole gate:** `cargo xtask ci` passed. After it, only `fill` moved within `render_site.py`; I re-ran
both docs renderer tests and the before/after comparison, with the same results. `gitleaks` over the patch found nothing.

## Left alone

- The filter sees only a renamed file's new name, so moving `render_site.py` to elsewhere under
  `docs/` would still skip the Rust job. This was already so for any code file moved into `docs/`.
- A change only to `docs/publishing/templates/` still skips the Rust job; the brief limits the
  exception to `tools/`.
