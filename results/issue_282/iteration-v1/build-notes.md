# Build notes: issue 282

Citations are against `origin/main @ e343dac`.

## What changed

- `docs/publishing/tools/render_site.py:51`: import `hashlib`.
- `render_site.py:75-78`: `MERMAID_SHA256` next to `MERMAID_VERSION`, with the comment that they
  change together. `MERMAID_URL` keeps its name.
- `render_site.py:291` (before `class Renderer`): new `mermaid_mismatch(data, source)`, which returns
  the error text (source, expected digest, digest found) or `None`.
- `render_site.py:581-588`, in `ensure_mermaid`: the bytes are read once, checked, and those same
  bytes are written, so nothing unchecked reaches the output.
  - `MERMAID_JS` file does not match: exit 1, the file is left alone.
  - `.cache/` file does not match: warning, the file is deleted, download again and check that.
  - Download does not match: exit 1 before anything is written to the cache or the output.
- `docs/publishing/tools/README.md:32`: the check, and how to update the digest.
- `xtask/tests/docs_render_mermaid_digest.rs`: new. The package probe follows `docs_check`,
  `xtask/src/main.rs:2193-2220`.

Digest computed again in Do: the npm tarball `mermaid-11.4.1.tgz`, the jsDelivr file and the
checkout's cached copy all give `a43bc1af…db6f9e`.

## Choices

- **A bad cache file is replaced, not fatal.** The brief allows both. Failing would leave every
  later build red until someone deletes the file by hand. If the new download fails too, the render
  exits non-zero and the bad file is already gone.
- **`MERMAID_JS` naming a file that does not exist** still downloads to that path, as before, but
  now only checked bytes are written there. No test covers this case.
- `sys.exit`, not `assert`: `python -O` strips asserts.

## Is the test binding?

The renderer's packages were present (markdown-it-py 3.0.0, PyYAML 6.0.3; CI pins 6.0.2), so no leg
was skipped.

- **(a) Genuine red? Yes.** With `render_site.py` put back to `e343dac`, four of the five tests
  failed: `MERMAID_JS`, download and cache+download with "wrong bytes accepted", and the cache leg
  with `left: Some("tampered")`. The fifth, the genuine file, passes on both sides by design: it
  shows the check does not reject everything. With the fix all five pass.
- **(b) Production path? Yes.** The `MERMAID_JS` leg runs `render_site.py` itself and renders the
  whole site. The other legs import the real module and call the real `ensure_mermaid`; they only
  set `REPO_ROOT`, `MERMAID_URL` and the expected digest.
- **(c) Fixture includes the fault? Yes.** Each source really holds the wrong bytes (`tampered`) and
  is read by production code. The download goes through `urlopen` on a `file://` URL, not HTTP.

Also run by hand: a full `--check` render with the genuine library passed and published the pinned
digest; the brief's repro now exits 1 and publishes no `mermaid.min.js`.

## Gates

`cargo xtask ci` on the patched worktree: exit 0, "all checks passed" (fmt, clippy, typos, the docs
render with the real library, and this test included). The gitleaks pre-commit hook was not run.

The patch applies to a clean export of the base with no whitespace errors.

## For the human

`ci.yml` skips the Rust gate when a PR touches only `docs/**` (`.github/workflows/ci.yml:73-75`).
`render_site.py` is under `docs/`, so a later PR that edits only that file would not run this new
test. `docs-check.yml` still renders the site there, which catches a wrong digest but not a removed
check. Changing the filter is outside this brief; it may deserve its own issue.
