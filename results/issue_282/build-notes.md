# Build notes: issue 282, verify-published-mermaid (iteration 3)

Line numbers: "base" is `origin/main @ e343dac`, "new" is the patched tree.
I worked from `brief.md` only. I did not open `iteration-v1/` or `iteration-v2/`; the
carry-forward blocks were enough.

## What changed

| Change | Base | New |
|---|---|---|
| `MERMAID_SHA256` beside the version, with a comment that the two change together | `docs/publishing/tools/render_site.py:75-78` | `:77-83` |
| `mermaid_mismatch`: hashes the bytes, returns an error naming source, expected and found digest | none | `:110-117` |
| `ensure_mermaid`: one read of the cache or `MERMAID_JS` file, digest check, then publish those same bytes | `:574-588` | `:588-620` |
| README: the bytes are checked; how to get the digest for a new version | `docs/publishing/tools/README.md:32` | `:32-40` |
| Test, 10 tests | none | `xtask/tests/docs_render_mermaid_digest.rs` |

Peer mirrored for the package probe: `docs_check`, `xtask/src/main.rs:2181-2213`.

Behaviour per source, when the bytes are wrong:

- **`MERMAID_JS` file:** exit 1. The file is not touched and nothing is downloaded.
- **Download:** exit 1. Checked in memory, so it is written neither to the cache nor to the output.
- **`.cache/` file:** a warning, then a fresh download that is checked the same way.

A `MERMAID_JS` path that does not exist is still filled by a (now checked) download, as on base.

## Digest

Computed again at Do, both sources equal to the brief's value `a43bc1af…db6f9e`: the jsDelivr
file, and `package/dist/mermaid.min.js` in `mermaid-11.4.1.tgz` from registry.npmjs.org. The two
commands now in the README are the ones I ran.

## Carry-forward items

1. **Concurrent cache recovery (round 1).** The cause was the `unlink()` of a shared file. There is
   no `unlink()` now: a bad entry is overwritten in one step (`Path.replace` from a temporary
   directory beside it), and only once a good download is in hand. An entry that disappears before
   the read is a miss. `cache_entry_deleted_by_another_render_is_downloaded_again` deletes the entry
   just before and just after the read. Putting `unlink()` back turns it red.
   - Ruled out: keeping the delete as `unlink(missing_ok=True)`. It is one line instead of four, but
     it still takes the entry away from other renders, and a plain `write_bytes` lets another render
     read a half-written file.
   - Consequence: if the cache is bad and the new download is bad too, the old bad entry stays in
     `.cache/`. It is checked on every build, so it cannot be published.
2. **A correct `MERMAID_JS` file is accepted (round 1).** `genuine_mermaid_js_file_is_published`.
   The mutation the reviewer described (reject every `MERMAID_JS` file) turns it red.
3. **The skip warning was hidden (round 2).** The harness captures `eprintln!` in passing tests. The
   warning is now written to `std::io::stderr()` directly, which it does not capture. Checked by
   hiding `markdown_it` behind a module that raises `ImportError`:
   - `CI` unset: exit 0, and a plain `cargo test` shows
     `warning: docs renderer deps not installed; every docs_render_mermaid_digest test is SKIPPED and proves nothing, although it reports `ok`. …`
   - `CI=1`: 0 passed, all tests failed with "required in CI".
   libtest cannot mark a test ignored at run time, so the result line still says `ok`; the warning
   says so.
4. **Prior-art search (T4, both rounds).** Repeated at Do:
   - `git log -G'sha256|sha384|integrity|hashlib'` over `docs/publishing` and
     `.github/workflows/docs.yml`: no commit.
   - GitHub's public search (`gh` has no credentials in this sandbox) for PRs matching `mermaid`
     (5) or `render_site` (15): two were closed without merging, #781 (a `taiki-e/install-action`
     bump) and #336 (ADR-0040). Neither touches this. No PR was open.

## Refute your own test

The renderer's packages were present for every run below (markdown-it-py 3.0.0, PyYAML 6.0.3,
Python 3.14.4). CI pins PyYAML 6.0.2.

- **(a) Genuine red? Yes.** With `render_site.py` put back to base:
  `cargo test -p xtask --test docs_render_mermaid_digest` gave 4 passed, 6 failed, with at least one
  failure for each source. Five failed on `left: Some("tampered")`, that is, on wrong bytes having
  been published. The sixth is the deleted-cache test, which crashed. The 4 that pass on base are
  the ones where the bytes are right. With the fix: 10 passed.
- **(b) Production path? Yes.** One leg runs `render_site.py` as a script against its committed
  digest. The others import that file and call its `ensure_mermaid`. Only `REPO_ROOT`, `MERMAID_URL`
  and `MERMAID_SHA256` are replaced. The two tests with a competing deletion also wrap
  `Path.read_bytes`, to delete the file at a fixed moment; the real read still happens.
- **(c) Fixture includes the fault? Yes.** The wrong bytes are really in the `MERMAID_JS` file, the
  cache file or the `file://` download, and the competing deletion really removes the file.

Mutations of the fixed renderer, each of which turned the test red: reject every `MERMAID_JS` file;
fall back to a download for a wrong `MERMAID_JS` file; `cache.unlink()` put back; a vanished entry
not caught; download not checked; publish by reading the cache a second time.

## Other checks

- Brief's repro: exit 1, no `mermaid.min.js` in the output, `t.js` still holds `tampered`.
- Whole site with the real library, `--check`: 102 pages, link audit OK, published digest correct.
- Whole site from a copied tree with an empty cache, real download from jsDelivr: correct digest in
  the cache and in the output, no temporary directory left behind.
- `cargo fmt --check`, `typos`, `git diff --check`, and `gitleaks` (the repo's commit hook) over the
  three files: clean.
- `cargo xtask ci`: all checks passed (exit 0), with the docs render and all 10 new tests run, not skipped.

## Limits

- The digest proves that the bytes are the ones reviewed when the version was pinned. It does not
  say that Mermaid 11.4.1 itself is safe.
- The download still has no timeout (out of scope in the brief).
