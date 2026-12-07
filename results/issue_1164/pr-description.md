## Summary
**User impact:** Since cargo-deny 0.22, our CI dependency audit has stopped
warning about unmaintained libraries that Wyrd pulls in indirectly, and most of
what we link is indirect. The audit still passes, so nobody can see the gap. If
an unmaintained crate entered the build through another dependency, CI would say
nothing. The exceptions we keep for known unmaintained crates have also stopped
matching anything.

This PR tells cargo-deny to check the whole dependency graph for unmaintained
crates again, in both audit configs. It also makes the existing test catch it
if that setting is removed or commented out.

## What to look at
- **The config change.** `deny.toml` and `deny-all-features.toml` each gain
  one line, `unmaintained = "all"`, next to the existing `unsound = "all"`,
  with a comment that gives the reason. No exception is added, removed or
  reworded.
- **The test.** The existing check in `xtask/tests/fdb_harness.rs` that both
  audit configs use the full scope. It now reads the active setting instead of
  searching for text.
- **To try it:** `cargo xtask advisories` still passes. To check the test,
  comment out the new line in either config and run
  `cargo test -p xtask --test fdb_harness the_shipped_artifact_wall_carries_no_off_by_default_backend_exception`.
  It fails, where the old text search would have passed.

## Root cause
cargo-deny 0.22.0 changed the default of an unset `[advisories] unmaintained`
from `all` to `workspace`. Under `workspace`, an advisory is raised only for a
direct dependency of a workspace crate (cargo-deny 0.22.3
`src/advisories.rs:145-158`). Neither config set the key, and CI installs the
latest cargo-deny with no version pin. Every unmaintained crate we waive is
deeper than a direct dependency:

- bincode via `madsim`,
- chrono via `madsim-tonic`,
- rustls-pemfile via `tonic` 0.10 ← `tikv-client`.

So CI stopped reporting them, and their `ignore` entries matched nothing. This
is the same gap that 8fb1b7088bc203c8bb4a86b724790f4db1a31ce3 (#543) closed
for `unsound`.

## Fix
- **`deny.toml` and `deny-all-features.toml`:** set `unmaintained = "all"` in
  `[advisories]`. The reason comment cites #1164 and notes that a dead
  `ignore` entry only produces a warning (that is tracked separately in
  #1166). The existing `unsound` comments said `workspace` meant "only our own
  crates"; they now say it means direct dependencies only.
- **`xtask/tests/fdb_harness.rs`:** adds a private helper,
  `advisories_scope_is_all(cfg, key)`. It strips each line's `#` comment,
  looks only inside the `[advisories]` table, and requires a key line
  `key = "all"`. Both the existing `unsound` assertion (until now a raw
  `cfg.contains`) and a new `unmaintained` assertion use it. The same test
  also runs the helper on synthetic configs and expects it to reject each of
  these:
  - the key commented out,
  - the key absent,
  - the key set to `"workspace"`,
  - the key under another table,
  - the key before the `[advisories]` header,
  - the key only inside a comment.

  No new dependency and no new test function.

## Verification
- **Claim:** both audit configs actively set `unmaintained = "all"` and
  `unsound = "all"` in `[advisories]`.
  **Checked:** `deny.toml:79-86` and `deny-all-features.toml:55-62` (new key
  plus comment, directly after `unsound = "all"` at `deny.toml:77` /
  `deny-all-features.toml:53`).
- **Claim:** the test reads the active setting, not text.
  **Checked:** helper at `xtask/tests/fdb_harness.rs:1225-1251`; assertions in
  the existing `for (name, cfg)` loop at `:1331` (`unsound`) and `:1339`
  (`unmaintained`); synthetic self-check at `:1348-1390`.
- **Test:** `xtask/tests/fdb_harness.rs`,
  `the_shipped_artifact_wall_carries_no_off_by_default_backend_exception`.
  - **Passes** after the fix.
  - **Fails** with both configs reverted to `359fbbe`.
  - **Fails** for each single-file break, with the other config left correct:
    - the new line removed from `deny.toml`,
    - the new line commented out in `deny.toml`,
    - the new line removed from `deny-all-features.toml`,
    - the new line commented out in `deny-all-features.toml`,
    - the new line set to `"workspace"` in either config,
    - `unsound` commented out in either config. The old `contains` check
      passed that case.
  - **Fails** on the "commented out" synthetic case if the helper is replaced
    with a substring match.
- **Claim:** the change is real and the walls stay green. Run on `359fbbe`
  with the pinned advisory DB.
  - Default graph with `unmaintained = "workspace"`: prints
    `advisory-not-detected` for RUSTSEC-2025-0141 (bincode). Its waiver is dead.
  - Same with `"all"`: that warning is gone.
  - With `"all"` and an empty `ignore`: fails with
    `error[unmaintained]: Bincode is unmaintained`.
  - All-features wall with `"workspace"`: the RUSTSEC-2025-0134
    (rustls-pemfile) and RUSTSEC-2025-0141 waivers both go dead.
  - After the fix, both walls run by `cargo xtask advisories` report
    `advisories ok`, and neither waiver gets an `advisory-not-detected` warning.
  - Every run also shows the `unknown-advisory` / `advisory-not-detected` pair
    for RUSTSEC-2026-0543. That warning was there before this change: the
    pinned DB predates that advisory.
- **Not checked locally:** CI behaviour with cargo-deny 0.22.x. The local host
  has 0.20.2, where an unset key still means `all`. I set `"workspace"`
  explicitly to reproduce 0.22's behaviour. In this PR's CI `rust` job, no
  `advisory-not-detected` warning should name RUSTSEC-2025-0141 or
  RUSTSEC-2025-0134.

Fixes #1164
