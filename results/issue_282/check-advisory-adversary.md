# Adversarial review: issue 282 / verify-published-mermaid

The fix itself held up: I could not get wrong bytes published or cached. One finding is left. It is about when CI runs the new test, not about the renderer code.

## Findings

- NEEDS-HUMAN [human] — `.github/workflows/ci.yml:75`: **CI skips the new test on a PR that changes only the renderer.** The filter treats every `docs/*` path as "not code", and `docs/publishing/tools/render_site.py` is under `docs/`. The `rust` job is then skipped (`ci.yml:87`) and `gate` counts the skip as a pass (`ci.yml:267`).
  - **Failing case:** a PR touching only `render_site.py` removes the check in `ensure_mermaid` (`docs/publishing/tools/render_site.py:588-620`). `docs-check` (`.github/workflows/docs-check.yml:41-45`) is the only remaining job that runs the renderer. I ran its lint and render steps on the pre-fix renderer with the genuine library, and both passed. On merge, `docs.yml` deploys with no digest check. The new test first goes red on a later, unrelated code PR.
  - **What still works:** a wrong `MERMAID_SHA256`, or a version bump without a new digest, does fail `docs-check`, because the real file then mismatches. Only loss of the check itself goes unnoticed.
  - **Why it is new here:** I found no other Rust test that runs a script under `docs/`. The reason given at `ci.yml:8-9` ("nothing under docs/ … can affect the Rust build") no longer covers the test suite.
  - **Decision:** the brief fixed the test's location and did not list `ci.yml`, so this is a scope choice. Either count `docs/publishing/tools/*` as code in the filter, here or in a follow-up issue, or accept the gap. #284 edits the same file next.

## Tried to refute, could not

- **Red to green** (`xtask/tests/docs_render_mermaid_digest.rs:231-396`): reproduced in a scratch clone. 10 of 10 pass with the fix; 6 of 10 fail with the base renderer, the same six as `gate-logs/C4-verify.log`. The legs run the real `render_site.py`, not a copy of its logic.
- **Weak assertions:** I broke `ensure_mermaid` by hand. The tests caught each of these: no download check, no cache check, a wrong `MERMAID_JS` file replaced by a download, a second read of the cache before publishing, never writing the cache, and not creating the cache directory.
- **Mutations that survived, none worth a rebuild:**
  - A non-atomic cache write (`render_site.py:619`): a torn entry fails the digest and is downloaded again.
  - A wrong committed digest (`render_site.py:82`): the docs render catches it, as the brief intends.
  - Treating a missing `MERMAID_JS` file as an error: the patch keeps the base behaviour, which downloads to that path.
- **The digest** (`render_site.py:82`): recomputed from the npm tarball and from jsDelivr. Both give `a43bc1af…6f9e`.
- **Whole-script runs:** the genuine file through `MERMAID_JS` renders 102 pages and passes the link audit. A tampered file and an empty file both exit 1, publish nothing, and name the source and both digests. The tampered file was left unchanged.
- **Concurrent renders** (`render_site.py:598-620`): 25 rounds of 8 renders sharing one corrupt cache entry gave no crash, no wrong output and no leftover temporary directories. The round 1 defect is fixed.
- **Missing Python packages** (`docs_render_mermaid_digest.rs:92`): the warning now shows on a passing local run, and all 10 tests fail when `CI` is set. The round 2 defect is fixed. The workflows that run `cargo xtask ci` install the packages (`ci.yml:117`, `fdb-conformance.yml:181`), and `mutants.yml` does not select `xtask`.

<!-- pdca:leaf-complete -->
