# Build notes — issue 284 / docs-text-cannot-carry-script (iteration 2)

Line numbers are post-patch, in the worktree. The base is `c886570` (`origin/main` `e343dac` plus
the integrated #282). The patch also applies cleanly on `e343dac` itself.

## What changed and why

| Change | Where |
|---|---|
| The one shared parser is built with `html: False`, so raw HTML is escaped on every text path. | `docs/publishing/tools/render_site.py:233-235` |
| `Renderer.href` checks the YAML `href` fields. A script target fails the build and the error names the value. Both callers use it. | `render_site.py:396-404`, `:415`, `:496` |
| `fill_template` fills the template slots in one pass, for `page.html` and `home.html`. | `render_site.py:188-191`, `:371`, `:468` |
| File names in the generated lists are escaped. | `render_site.py:545`, `:566` |
| `audit()` decodes character references before it resolves a link. | `render_site.py:644-647` |
| Non-Markdown files under `docs/publishing/tools/` count as code; the two comments are corrected. | `.github/workflows/ci.yml:8-10`, `:38-41`, `:77-79` |
| One sentence: raw HTML is shown as text, and a script `href` fails the build. | `docs/publishing/tools/README.md:3` |
| Regression test. | `xtask/tests/docs_render_raw_html.rs` (new) |

- **`href` check.** It reuses the parser's own `validateLink`, so a YAML link and a Markdown link
  follow one rule. The value is checked without controls and spaces, because a browser drops them:
  `java<TAB>script:` is a live script link. The value itself is published unchanged.
- **Template slots.** The old code chained `.replace()`. A document titled `{{CONTENT}}` therefore had
  its rendered body put inside `<meta content="…">`, where the body's first quote ends the attribute
  and link text becomes attributes of the `<meta>` tag. That is source text turning into markup, so
  the invariant covers it.

## Carry-forward from iteration 1

- **Escaped list links broke `--check` for names such as `a&b.md`.** Fixed at the cause: `audit()`
  now decodes. It decodes before splitting on `#`, because `'` is escaped as `&#x27;`. The output
  escaping stays. This also repairs a fault already on the base: a Markdown link to `a&b.md` is
  escaped by the parser, so the old audit reported it as dangling.
- **The file-name test only compared strings.** It now runs what `--check` runs, on a scratch docs tree
  whose names contain `&`, `'` and `"`, with existing targets. A second test keeps a dangling link of
  the same kind failing.
- **The test depended on templates the CI filter skips.** The test now brings its own templates and
  pages. `render_site.py` is the only file it reads under `docs/`. I did not widen the filter to
  `docs/publishing/templates/`, because the brief says every other docs-only PR still skips the job.
- **Prior art by path (T4).** Merged history on this checkout: `render_site.py` has 8 commits (7, plus
  #282), the tools README 4 and `ci.yml` 34. By title, none deals with raw HTML or link schemes. The filter
  itself comes from `373b977` and `8e47b88`. **Not checked:** closed, unmerged PRs. `gh` has no login
  in this sandbox, so the brief's own search is all there is for those.

## Evidence

Command for red and green: `CI=1 cargo test -p xtask --test docs_render_raw_html`.

**Green with the fix:** 8 passed. **Red on the base renderer:** 6 failed, 2 passed (the two controls).
From the red run, shortened; no `setup:` line appears in it:

```
a_script_block_is_shown_as_text
<script>alert(1)</script> must read as text in every place:
--- render_markdown:
<script>alert(1)</script>
<p>see <script>alert(1)</script></p>
--- inline:
<script>alert(1)</script>
--- home_content:            (all 15 text fields)
    <h1><script>alert(1)</script></h1>
--- references_content:      (all 6 text fields)
<h1><script>alert(1)</script></h1>

an_image_with_an_event_handler_is_shown_as_text   (the same four functions)
--- render_markdown:
<img src=x onerror=alert(1)>

a_script_href_fails_the_build
home_content, "javascript:alert(1)": published Some("    <a class=\"btn\" href=\"javascript:alert(1)\">go</a>")
references_content, "javascript:alert(1)": published Some("    <li><a href=\"javascript:alert(1)\">go</a></li>")

a_file_name_is_escaped_in_links_and_passes_the_audit
render_site: ERROR dangling link in output: specs/index.html -> /specs/it's
render_site: ERROR dangling link in output: specs/it's "x" onclick="y.html -> /specs/a&amp;b.html
```

Each of the three cases in the criterion is its own test. It reports every function that let the input
through, so all of them are shown red, not only the first.

**Each part reverted alone** turns the test red:

| Reverted | Failing tests |
|---|---|
| `html: False` | the script-block test and the image test |
| the `href` check, in `home_content` alone or in `references_content` alone | `a_script_href_fails_the_build` |
| only the removal of controls and spaces before the check | `a_script_href_fails_the_build` |
| the decoding in `audit()` (the iteration 1 defect) | the file-name test and the dangling-link test |
| escaping in the section list, or in the diagram list | the file-name test |
| single-pass slots | `a_template_slot_named_in_text_is_not_filled` |

**Setup failures** were simulated. Missing packages with `CI=1`, and a syntax error in
`render_site.py`, each fail all 8 tests with a message starting `setup:`. Missing packages without
`CI` print the SKIPPED warning and pass.

**Published pages do not change.** I rendered the real site before and after with `--check`: 110 files
(102 pages) each, `diff -r` found no difference, and the link audit passed both times.

**CI filter.** I ran the `run:` script from `ci.yml` with a stub `gh` that prints the file list:

| Changed file | Result |
|---|---|
| `docs/publishing/tools/render_site.py` | `code=true` (base filter: `code=false`) |
| `docs/design/architecture/01-overview.md` | `code=false` |
| `docs/publishing/tools/README.md` | `code=false` |
| `xtask/src/main.rs` | `code=true` |

A `.mermaid` diagram, `templates/page.html` and `docs/index.yml` still give `code=false`. The script
holds no `${{` and passes `shellcheck`.

**Full gate:** `CI=1 cargo xtask ci` on the final tree: all checks passed (exit 0).
`gitleaks`, the repo's commit hook, found nothing in the staged change.

## Refuting the test

- **(a) Genuine red?** Yes. With the base renderer 6 of 8 tests fail, and each part reverted alone
  fails at least one.
- **(b) Production path?** Yes. Every case imports the checkout's `render_site.py` and calls the real
  functions, or the real `run(check=True)`. The only thing stubbed is the Mermaid download, which #282's
  test covers.
- **(c) Fixture includes the fault?** Yes. The inputs are the live payloads: the script block, the
  `onerror` image, `javascript:` links (also with a tab, newline, control or space), slot names, and
  file names with quotes and `&`.

## Ruled out

- **An allowlist of schemes for `href`.** It would be stricter than the rule for Markdown links in the
  same file, so one URL could be valid in a `note` and refused in the `href` beside it.
- **Dropping a bad link and going on.** The brief prefers a failure, and a dropped link is easy to miss.

## For the human

- Outside this scope, unchanged: the filter still skips the Rust job for two kinds of file that Rust
  code does read. These are the conformance vectors in `docs/design/specs/conformance/`
  (`xtask/src/vectors.rs:20`, `:25`) and the runbook that
  `crates/server/tests/restore_runbook_command.rs:17` checks. A PR that changes only those is not
  tested by `ci.yml`. The brief keeps them skipped; this may deserve its own issue.
