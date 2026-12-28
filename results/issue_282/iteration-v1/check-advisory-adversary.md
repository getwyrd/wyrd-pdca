# Adversarial review: issue 282

Every path:line is in the patched `$PDCA_TARGET`. I ran experiments on scratch copies only.

**Verdict:** I could not get wrong bytes published. One robustness defect is real (it is also T4's blocking finding), and one accept path is untested.

## Findings

- NEEDS-HUMAN [impl] — `docs/publishing/tools/render_site.py:605`: two renders sharing one bad `.cache/` file can crash with `FileNotFoundError`. T4-batch-review's blocking finding is correct, but it names only one of two windows.
  - **Line 605, seen without forcing it.** Both renders read the bad file, and the second `cache.unlink()` finds it gone. With real `ensure_mermaid` processes started together on one bad cache, 3 of 40 pairs and 25 of 60 triples had at least one crash.
  - **Lines 598-599, forced only.** If another render unlinks the file between `cache.exists()` and `cache.read_bytes()`, line 599 raises the same error. `unlink(missing_ok=True)` alone leaves this window open.
  - **Impact.** It fails closed: the crashed render exits non-zero and publishes no Mermaid file. But a cache the README says is "discarded and downloaded again" aborts the build instead. The base never unlinked this file, so the crash is new.
  - **A fix that worked here.** Replace the `exists()` check with `try: read_bytes()` / `except FileNotFoundError`, and use `unlink(missing_ok=True)`. Both forced cases then pass, 60 of 60 triples are clean, and the five tests stay green.

- NEEDS-HUMAN [impl] — `xtask/tests/docs_render_mermaid_digest.rs:142`: nothing tests that a *correct* `MERMAID_JS` file is accepted. Changing `if problem and override:` to `if override:` at `docs/publishing/tools/render_site.py:601` rejects every `MERMAID_JS` file, and all five tests still pass. `cargo xtask ci` does not set `MERMAID_JS` for its docs render, so it does not cover this either. The patch itself is correct: a full render with the genuine file succeeded. One more leg using the existing `DRIVER`, with `MERMAID_JS` set to a file holding `GENUINE`, would close the gap.

- NEEDS-HUMAN [human] — `.github/workflows/ci.yml:75`: the new test does not run on a PR that touches only `docs/**`, and that includes `render_site.py`, the file it guards. The filter classes such a PR as docs-only and skips the Rust gate.
  - **Concrete case.** A PR that edits only `render_site.py` and drops the digest check passes `docs-check.yml`, which renders with the genuine library. On merge, `docs.yml` deploys it. The first run of this test is then the nightly `cargo xtask ci` (`.github/workflows/fdb-conformance.yml:190-192`) or the next code PR.
  - **Not covered by this gap.** A version bump with a stale digest is still caught, because the `docs-check.yml` render fails.
  - **Decision.** The brief fixed the test's location and did not include workflow changes. Accept the gap, or open a follow-up to exempt `docs/publishing/tools/` from the docs-only skip.

## Attempted and not refuted

- **Red to green.** I compiled the test file directly with `rustc` and ran it against both renderer versions: 4 of 5 fail on the base for the intended reason, 5 of 5 pass with the patch. This matches `gate-logs/C4-verify.log`. The legs run the real script or import the real module, not a copy of its logic.
- **Pinned digest** (`docs/publishing/tools/render_site.py:81`). I downloaded the jsDelivr file and the npm tarball separately, and both hash to `a43bc1af…6f9e`.
- **Bad `MERMAID_JS` inputs.** Truncated, empty, and trailing-newline files, a directory, and a missing path with the network refused all exit non-zero and publish nothing.
- **Weak assertions.** Of 12 mutations to the renderer, the tests caught 10, including publishing or caching before the check, deleting the user's file, and skipping either check. The survivors are the `MERMAID_JS` one above and a wrong committed digest, which the real docs render in `cargo xtask ci` catches.
- **CI jobs without the Python packages.** The test fails when `CI` is set and the packages are missing. The workflows that run `cargo xtask ci` install them (`ci.yml:117`, `fdb-conformance.yml:181`), and `mutants.yml` selects packages that exclude `xtask`.
- **The flaky `C4-ci` row.** Attempt 1 failed on a connection reset while downloading Mermaid (`gate-logs/C4-ci.log`), not on the patch's logic. The download itself is unchanged from the base, and attempt 2 passed.

<!-- pdca:leaf-complete -->
