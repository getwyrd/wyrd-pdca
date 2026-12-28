# Build notes: issue 282, verify-published-mermaid (iteration 2)

Base: `origin/main @ e343dac`. "base" lines are on that commit, "patch" lines are with
`patch.diff` applied.

## What changed

| Change | base | patch |
|---|---|---|
| `MERMAID_SHA256` beside `MERMAID_VERSION`, comment that the two change together | `docs/publishing/tools/render_site.py:75-78` | `:76-82` |
| `mermaid_mismatch(data, source)`: names the source, the expected digest and the digest found | new | `:108` |
| `ensure_mermaid`: check the bytes from every source, then publish those same bytes | `:574-588` | `:591-629` |
| `import hashlib`, `import tempfile` | after `:51` and `:56` | `:52`, `:58` |
| README: the bytes are checked; how to update the digest | `docs/publishing/tools/README.md:32` | `:32-39` |
| Test | new | `xtask/tests/docs_render_mermaid_digest.rs` |

Behaviour per source:

- **`MERMAID_JS` file, wrong bytes:** exit 1. The file is not touched.
- **Cache file, wrong bytes:** warning, download again, check that copy.
- **Download, wrong bytes:** exit 1. Nothing is written to the cache or to the output.

The digest was computed again here. The jsDelivr file and `package/dist/mermaid.min.js` in
the npm tarball both give `a43bc1af…db6f9e`, and the tarball's SHA-512 equals the registry's
`dist.integrity`.

## The carry-forward from round 1

I read only the brief's carry-forward block, not `iteration-v1/`, and wrote the change fresh.

1. **Concurrent recovery (the blocking finding).** Both windows are closed by removing the
   steps that raced:
   - There is no `exists()` before the read. The file is read once, and a missing file is a
     miss (patch `:602-607`).
   - There is no `unlink()`. A bad cache file stays until a checked download replaces it in
     one step (patch `:620-626`). `unlink(missing_ok=True)` would also stop the crash, but a
     slow render could then delete the good copy a faster one had just stored.
   - Regression leg: `a_cache_file_another_render_removes_is_downloaded_again`, one case per
     window. It removes the file at a fixed point inside the read, so it does not depend on
     timing, and it fails if the read is never intercepted.
2. **A correct `MERMAID_JS` file was not tested.** New leg:
   `a_genuine_mermaid_js_file_is_published_without_a_download`. The mutation the reviewer
   described now fails it.
3. **Prior-art search could not be corroborated.** This is about the brief's record; nothing
   in the patch can answer it.

## Refute your own test

- **(a) Genuine red? Yes.** With the base `render_site.py` put back and the test kept: 5 failed,
  2 passed. The three sources each fail because the wrong bytes were accepted
  (`wrong bytes were accepted`, or `tampered` published in place of the genuine text). The race
  leg fails on the base with `FileNotFoundError`. The 2 that pass are the "genuine file is
  accepted" legs, which the base also satisfies.
- **(b) Production path? Yes.** The `MERMAID_JS` tampered leg runs the script itself. The others
  import the real `render_site` and call `Renderer.ensure_mermaid`; only `REPO_ROOT`,
  `MERMAID_URL` and `MERMAID_SHA256` are replaced, as the brief sets out.
- **(c) Fixture includes the fault? Yes.** The tampered bytes are really in the cache file, the
  downloaded file or the override file, and the race leg really deletes the cache file.

The python packages were present (markdown-it-py 3.0.0, PyYAML 6.0.3; CI pins 6.0.2), so no leg
was skipped. With the packages hidden, all 7 fail when `CI` is set, and all 7 warn and return
when it is not.

Mutations of the fixed renderer, each caught:

| Mutation | Legs that fail |
|---|---|
| reject every `MERMAID_JS` file | genuine `MERMAID_JS` |
| `exists()` then read | race |
| `unlink()` after a bad read | race |
| download not checked | tampered download; bad cache with wrong download |
| cache not checked | both bad-cache legs; race |
| download cached before the check | tampered download; bad cache with wrong download |

## Other runs

- `engine/xtask.sh ci` (the C4-ci gate): exit 0, including this test and the docs step's render
  with the real library.
- The brief's repro command now exits 1, and `assets/` holds only `og.png` and `style.css`.
- Full `--check` renders with the genuine file, from `MERMAID_JS` and from the cache: exit 0,
  published digest correct.
- Real concurrency, not shipped: 100 rounds of 8 processes sharing one bad cache file, 800 of
  800 succeeded, and each round left one file in the cache.
- `cargo fmt`, clippy with `-D warnings`, `typos`, `lint_docs.py`, `docs_links.py`,
  `adr_index.py`: clean. `gitleaks` (the scanner the commit hook uses) found nothing in the
  three files. I ran it with its default rules, not through the pre-commit hook.

## For the human at sign-off

- **A `MERMAID_JS` path that does not exist** still downloads to that path, as on the base. The
  download is now checked first. I left the behaviour alone because the brief does not ask for
  a change, but a mistyped path is easy to miss.
- **After a bad cache file and a failed or wrong download,** the bad cache file stays. It is
  never published, and the next render tries again.
- **The download still has no timeout.** The brief puts that out of scope.
- **Upgrading Mermaid needs no test change.** The test reads the pinned version and digest from
  `render_site.py`.
