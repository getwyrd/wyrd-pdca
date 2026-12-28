# Adversarial review: issue 282, verify-published-mermaid

**Result:** I could not refute the fix. No input I tried got wrong bytes published. Two findings concern the
test: one is a gap in when CI runs it, the other a hidden skip warning.

## Findings

- NEEDS-HUMAN [human] — `.github/workflows/ci.yml:75`: CI does not run the new test on a PR that changes only
  the file it protects. The `changes` job skips `docs/*`, and the `rust` job (`ci.yml:87`) runs only when some
  other file changed. I ran that filter's `case` logic on `docs/publishing/tools/render_site.py` alone and got
  `code=false`. The push to `main` uses the same filter.
  - **Failing case:** a PR changes `if found == MERMAID_SHA256:` (`docs/publishing/tools/render_site.py:114`)
    to `if True:`. The `rust` job is skipped. `docs-check.yml:45` still runs `render_site.py --check`, but that
    only covers the genuine library. With that edit, the same command on a `tampered` file exited 0 and
    published `tampered`.
  - **Limits:** the filter is older than this patch, and this PR does run the test because it adds a file under
    `xtask/`. The gap affects later PRs.
  - **Decision:** either count `docs/publishing/tools/*.py` as code in `ci.yml`, add a wrong-bytes check to
    `docs-check.yml`, or accept the gap with a tracking issue. The brief's scope covers no workflow edit.
- NEEDS-HUMAN [impl] — `xtask/tests/docs_render_mermaid_digest.rs:101`: without the Python packages, a local run
  looks like a full pass. The brief says "Missing packages must not read as a pass" and asks for a warning. The
  warning uses `eprintln!`, which `cargo test` hides for passing tests.
  - **Failing case:** with `CI` unset and `markdown_it` not importable, the brief's own command
    `cargo test -p xtask --test docs_render_mermaid_digest` printed seven `ok` lines, `7 passed`, and no
    warning. The warning appeared only with `--nocapture`.
  - `docs_check` does not have this problem, because it is not run under the test harness.
  - **Fix:** write to `std::io::stderr()` directly. I tried this, and the warning then showed in a normal run.
    With `CI=true` the test correctly fails 7 of 7, so this affects local runs only.

## Minor, no action requested

- `docs/publishing/tools/render_site.py:626` and `:629`: two properties of the code are correct but untested.
  All seven tests still pass if `part.replace(cache)` becomes `cache.write_bytes(data)`, or if
  `dest.write_bytes(data)` becomes `dest.write_bytes(cache.read_bytes())`. The second would publish bytes read
  again after the check.

## Attempted and could not refute

- **Red to green:** reproduced. The base fails 5 of 7 and the fix passes 7 of 7. The two that pass on the base
  are the genuine-file cases, as expected. The gate log shows only the `before-read` half of the race test
  failing, because the loop stops there. I ran `after-read` alone on the base and it fails too, by publishing
  `tampered`.
- **Production path:** the tests call the real `ensure_mermaid`, and the `MERMAID_JS` case runs the real script.
- **Previous round's findings:** both are fixed. Rejecting every `MERMAID_JS` file now fails a test, and so does
  removing the `FileNotFoundError` handling (`render_site.py:606`).
- **Concurrent renders:** I ran 25 rounds of 12 processes sharing one bad cache file. Of 300 renders, none
  failed or published wrong bytes, and no round left a wrong or stray cache file.
- **The digest (`render_site.py:82`):** I downloaded the jsDelivr file and the npm package separately. Both give
  `a43bc1af…db6f9e`, and the README's `tar … | sha256sum` step works.
- **Other CI jobs:** I found no workflow that runs this test without installing the packages first. The mutation
  jobs do not include `xtask`.

I did not run `cargo xtask ci` or a mutation sweep myself. For the first I relied on `gate-logs/C4-ci.log`. The
`C5-mutants` row is still pending, and the patch changes no production Rust.

<!-- pdca:leaf-complete -->
