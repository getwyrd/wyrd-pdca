## Summary
**User impact:** readers of the documentation site run a diagram script (the Mermaid library) that the docs build downloaded and published without checking its content. If that download, or a saved copy of it, had been altered or damaged, every reader's browser would get the bad script, and later builds could keep publishing it.

This PR makes the build publish the script only when it is exactly the file recorded in the repository for the pinned version.

Reported in [#282](https://github.com/getwyrd/wyrd/issues/282). The other half of that issue, pinning workflow actions to commit hashes, is already in place, so this PR covers only the script.

## What to look at
The change is in the docs renderer, `docs/publishing/tools/render_site.py`. A wrong file now stops the build, except for a wrong saved (cached) copy, which is downloaded again and checked.

To try it, with the renderer's Python packages installed:

```sh
printf tampered > /tmp/t.js
MERMAID_JS=/tmp/t.js python3 -B docs/publishing/tools/render_site.py --out /tmp/site
```

Before this change the render succeeds and publishes `tampered`. Now it fails, publishes no Mermaid script, and leaves `/tmp/t.js` as it was.

One limit to know about: the pull request CI skips the Rust tests when only files under `docs/` (or Markdown files) change. A later change that touches only the renderer would therefore not run the new test. This PR does not change that filter.

## Root cause
`ensure_mermaid` pinned the Mermaid version in the URL but never compared the bytes with anything. It copied whatever the download, the `.cache/` file or the `MERMAID_JS` file held into the site.

## Fix
- `MERMAID_SHA256` sits next to `MERMAID_VERSION`; the two change together.
- `ensure_mermaid` checks the bytes from all three sources and publishes the same bytes it checked, without reading the file a second time.
- A wrong `MERMAID_JS` file or download exits non-zero and names the source, the expected digest and the digest found. A wrong download is never cached.
- A wrong cache file is reported and downloaded again. It is replaced only once a good copy is in hand, and never deleted, because other renders may share it. If the new download is also wrong, the build fails and the old entry stays, to be rejected again next time.
- The publishing tools README explains the check and how to get the digest for a new version.

## Verification
- **Claim:** `assets/mermaid.min.js` is published only when its SHA-256 matches the committed one, whichever of the three sources it came from.
- **Checked:** `docs/publishing/tools/render_site.py:81-83` (version, digest, URL), `:110-116` (comparison), `:595-620` (all three sources are checked before the only write to the output).
- **Checked:** the committed digest matches Mermaid 11.4.1 from both jsDelivr and the npm package.
- **Checked:** `.github/workflows/docs.yml:50-51` renders the site before the deploy step, so a failed render stops the deploy.
- **Checked:** a full render with the real library passes the link audit and publishes the expected digest. `cargo xtask ci` passed; one earlier run of it failed and the re-run passed.
- **Test:** `xtask/tests/docs_render_mermaid_digest.rs` (10 tests, no network). With the old renderer 6 fail, covering all three sources; with the fix all 10 pass. It includes a cache entry deleted by another render mid-build.
- **Test limit:** without the renderer's Python packages the tests fail in CI. Locally they print a warning and are skipped, although they report `ok`.

Fixes #282
