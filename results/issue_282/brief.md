# Brief — issue 282 / verify-published-mermaid

> The Plan artifact (docs 02 §PLAN). Do reads ONLY this file. Line numbers: `origin/main @ e343dac`.

- **Slug:** verify-published-mermaid
- **Track:** alpha
- **Defect:** the docs build publishes whatever bytes it gets for the Mermaid library (the diagram
  script every reader's browser runs). `ensure_mermaid`
  (`docs/publishing/tools/render_site.py:574-588`) downloads it from jsDelivr, stores it in `.cache/`
  and copies it into the site without comparing it to anything. The version is pinned (`:77-78`) but
  the content is not. A bad copy in the cache, or behind the `MERMAID_JS` override, is reused and
  published on every later build.
  **The issue's other half is done already:** every `uses:` line in every workflow is pinned to a full
  commit hash, and AGENTS.md § *Workflows* requires it.
- **Success criterion:** `render_site.py` publishes `assets/mermaid.min.js` only when its bytes match a
  SHA-256 committed next to the pinned version. With other bytes from any of the three sources (the
  download, the `.cache/` file, the `MERMAID_JS` file), the render exits non-zero, or, for a bad cache
  file only, may download again and check that copy. In every case the wrong bytes are not in the
  output directory, and wrong bytes from a download are not left in the cache. RED on `origin/main`
  for each source, GREEN with the fix.
- **Falsifiability:** RED with python3 and the renderer's two packages, no network. At Plan, on
  `e343dac`, a render with `MERMAID_JS` pointing at a file holding `tampered` finished normally and
  published `tampered`, and a download of the same bytes was cached and published. The positive case
  (the genuine file is accepted) is covered by `cargo xtask ci`, whose docs step renders the whole
  site with the real library. The test also covers it without network by replacing the module's
  expected digest with that of its own sample bytes.
- **Invariant to restore:** third-party code reaches the published site only if its content matches a
  digest committed in this repository, whichever way it arrived. The job that renders the site is the
  one that then deploys it with `DOCS_DEPLOY_KEY` (`.github/workflows/docs.yml:51-57`), so a failed
  render stops the deploy.
- **Repo + branch target:** getwyrd/wyrd @ main
- **Conflicts with:** 284
- **Ordering note:** 284 and this brief both edit `docs/publishing/tools/render_site.py` (different
  functions), so they build in different waves. Over the intake cap by the human's explicit override
  for this id (session of 2026-12-27): when it was written, `scripts/plan-cap --track alpha` showed
  10/6, or 6/6 without the four close-only briefs the rule exempts.
- **Surfaces:** data
- **Difficulty:** low (one function in one Python file, one test)
- **Scope:** check the Mermaid bytes against a committed digest before they are published, for all three
  sources. Included:
  - The digest sits beside `MERMAID_VERSION` as `MERMAID_SHA256`, with a comment that the two change
    together. For 11.4.1 it is
    `a43bc1afd446f9c4cc66ac5dd45d02e8d65e26fc5344ec0ef787f88d6ddb6f9e`. At Plan the jsDelivr file and
    `dist/mermaid.min.js` from the npm package `mermaid-11.4.1.tgz` both gave this value. Do computes
    it again.
  - The error names the source, the expected digest and the digest found. A file named by `MERMAID_JS`
    belongs to the user: it is never deleted or overwritten when it does not match.
  - `docs/publishing/tools/README.md:32`, which describes the download, says the bytes are checked and
    how to update the digest when the version changes. /
  **out of scope:** pinning actions (done); committing `mermaid.min.js` to the repository; upgrading
  Mermaid; hash-pinning the renderer's pip packages (`docs.yml:45` and three other workflows pin
  versions only; the issue does not ask for it); raw HTML in docs (#284); a timeout on the download.
- **Repro instruction:** from the target checkout,
  `printf tampered > <scratch>/t.js; MERMAID_JS=<scratch>/t.js python3 -B docs/publishing/tools/render_site.py --out <scratch>/site`
  succeeds, and `<scratch>/site/assets/mermaid.min.js` holds `tampered`. As a test:
  `cargo test -p xtask --test docs_render_mermaid_digest`.
- **External dependencies:** `docs-renderer`
- **Test file:** `xtask/tests/docs_render_mermaid_digest.rs` (NEW file, `#![forbid(unsafe_code)]`), one leg
  per source. The `MERMAID_JS` leg runs the script. The cache and download legs run `python3 -B`, import
  `render_site`, and set its `REPO_ROOT` to a temp directory and its `MERMAID_URL` to a `file://` URL,
  then call `ensure_mermaid` with `needs_mermaid` set. This works on the base (run at Plan), so keep
  those names. It never touches the checkout's own `.cache/` and never uses the network. A Rust test
  file is used because C4-verify proves red to green only for an added `*/tests/*.rs`.
  **Missing packages must not read as a pass.** With the packages absent the test fails when `CI` is
  set, and otherwise prints a warning and returns, the rule `docs_check` already follows
  (`xtask/src/main.rs:2181-2213`). Do states in `build-notes.md` that the packages were present and
  that the red was seen.
- **Citations expected:** Do must cite path:line on the target branch for every change. Peer for running
  the renderer from Rust and probing its packages: `docs_check`, `xtask/src/main.rs:2181` onward.
- **Prior-art check (triage cycles):** searched by path (`render_site.py`, `.github/workflows/docs.yml`)
  over merged history and PRs. No commit checks the Mermaid bytes, and no closed-unmerged PR
  attempted it. No PR is open.
- **Disposition hint:** likely-fix

## STOP discipline

Draft only until Check sign-off. Pushing to a feature/draft branch and opening a
draft PR MAY happen during the cycle (useful for CI feedback). The PR MUST NOT be
marked ready before sign-off accepts.

## Iteration 1 — carry-forward (from the previous attempt)
- Sign-off rationale: Auto-iterate (round 1): rebuilding for the implementation-level findings — T4 Contribution — Confirm the affected-path merged and closed/rejected prior-art search — the brief records it, but the supplied target has one synthetic commit, no remote, and no archived PR-search results to corroborate it (`brief.md:70`; `pdca-reviewer-282-artifacts/final-checks.log:6`).; T5 Judgment — Concurrent cache recovery needs a builder correction and regression coverage — a competing eviction currently causes intermittent docs-build failure, independently confirming the frozen review finding (`target/docs/publishing/tools/render_site.py:605`; `gate-logs/T4-batch-review.log:13`; `pdca-reviewer-282-artifacts/concurrent-cache.log:7`).; `docs/publishing/tools/render_site.py:605`: two renders sharing one bad `.cache/` file can crash with `FileNotFoundError`. T4-batch-review's blocking finding is correct, but it names only one of two windows.; `xtask/tests/docs_render_mermaid_digest.rs:142`: nothing tests that a *correct* `MERMAID_JS` file is accepted. Changing `if problem and override:` to `if override:` at `docs/publishing/tools/render_site.py:601` rejects every `MERMAID_JS` file, and all five tests still pass. `cargo xtask ci` does not set `MERMAID_JS` for its docs render, so it does not cover this either. The patch itself is correct: a full render with the genuine file succeeded. One more leg using the existing `DRIVER`, with `MERMAID_JS` set to a file holding `GENUINE`, would close the gap.; `docs/publishing/tools/render_site.py:605`: Concurrent renders with separate output directories still share the repository cache. If both read the same corrupt entry, the first removes it and the second's unconditional `cache.unlink()` raises `FileNotFoundError`, aborting recovery even when a valid replacement is available. The new deletion also allows the entry to disappear between `exists()` and `read_bytes()`. Treat disappearance during cache reading/invalidation as a cache miss and add regression coverage for concurrent recovery. This agrees with the finding recorded in `gate-logs/T4-batch-review.log`.; T4 batched multi-pass rubric review (3x codex, union, triaged) FAILED (gating) — review-branch: 1 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_282/review-b. Deferred, not addressed here: 2 finding(s) that need human judgment, held in deferred-findings.json for the human at handover — not build work
- Failing gate: T4 batched multi-pass rubric review (3x codex, union, triaged) — review-branch: 1 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_282/review-b
- Full previous attempt preserved in `iteration-v1/` (patch.diff, build-notes.md, SUMMARY.md, check-*).
- Address the above; do NOT re-attempt the rejected approach unchanged. Satisfy the brief's Success criterion (the end result).

## Iteration 2 — carry-forward (from the previous attempt)
- Sign-off rationale: Auto-iterate (round 2): rebuilding for the implementation-level findings — T4 Contribution — Corroborate the carried-forward affected-path merged and closed/rejected prior-art search — the brief asserts it, but this bundle has one synthetic commit, no remote, and no search transcript, so duplication or a previously rejected approach cannot be independently ruled out (`brief.md:70`, `brief.md:82`, `pdca-reviewer-282-artifacts/checks.log:12`).; `xtask/tests/docs_render_mermaid_digest.rs:101`: without the Python packages, a local run looks like a full pass. The brief says "Missing packages must not read as a pass" and asks for a warning. The warning uses `eprintln!`, which `cargo test` hides for passing tests.. Deferred, not addressed here: 1 finding(s) that need human judgment, held in deferred-findings.json for the human at handover — not build work
- Full previous attempt preserved in `iteration-v2/` (patch.diff, build-notes.md, SUMMARY.md, check-*).
- Address the above; do NOT re-attempt the rejected approach unchanged. Satisfy the brief's Success criterion (the end result).
