# Brief — issue 1164 / deny-unmaintained-scope-all

> The Plan artifact (docs 02 §PLAN). Do reads ONLY this file.

- **Slug:** deny-unmaintained-scope-all
- **Track:** foundations
- **Defect:** cargo-deny 0.22.0 changed the default of an unset `[advisories] unmaintained` from `all` to `workspace`, which means only advisories against wyrd's own crates. CI installs the latest cargo-deny (0.22.x) through `taiki-e/install-action` with no version pin (`.github/workflows/ci.yml:109-111` at `359fbbe`, now install-action v2.90.11). Neither advisory config sets the key: `deny.toml`'s `[advisories]` (`:61-89`) and `deny-all-features.toml`'s (`:41-…`). Every crate wyrd links is transitive, so in CI both advisory walls now report no unmaintained advisories at all. The waivers that exist only because transitive unmaintained crates used to be reported have gone dead: bincode RUSTSEC-2025-0141 (`deny.toml:79-83`, `deny-all-features.toml:108`), chrono RUSTSEC-2026-0543 (`deny.toml:84-88`, `deny-all-features.toml:109`) and rustls-pemfile RUSTSEC-2025-0134 (`deny-all-features.toml:136`). This is the same blind spot #543 closed for `unsound`.
- **Success criterion:**
  - **Config.** Both `deny.toml` and `deny-all-features.toml` set `unmaintained = "all"` as an active (uncommented) key inside their `[advisories]` table. Each has a comment giving the reason: the `unsound = "all"` reasoning, citing #1164.
  - **Test.** The existing #543 test `the_shipped_artifact_wall_carries_no_off_by_default_backend_exception` in `xtask/tests/fdb_harness.rs` asserts the **active** setting, not a substring. Its check strips `#` comments, looks only between the `[advisories]` header and the next table header, and requires a key line `unmaintained = "all"`. It must fail when EITHER config, independently (with the other config left correct):
    - has the line removed,
    - has it commented out, or
    - has it set to another value (e.g. `"workspace"`).
  - **Self-check.** The test proves its own check is not a substring match: the same helper is run on in-test synthetic config strings (commented-out, absent, `"workspace"`, and the key placed under a different table) and must reject each, and accept the real line.
  - **`unsound`.** The existing `unsound = "all"` check in the same loop goes through the same helper, because it shares the weakness (`:1297` is a raw `cfg.contains`).
  - **Deny walls.** On the pinned advisory DB, at `origin/main` = `359fbbe`, both walls stay `advisories ok` with the existing waivers unchanged:
    - `cargo deny --offline check advisories` (default graph),
    - `cargo deny --offline --all-features --config deny-all-features.toml check advisories`.

    The waiver for RUSTSEC-2025-0141 is *used*: there is no `advisory-not-detected` warning for it.
- **Falsifiability:** Both REDs can be shown on this host, which has cargo-deny 0.20.2 and the DB pinned at advisory-db `40f5be6`, the commit the `.github/advisory-db` submodule records on `359fbbe` (unchanged since `6286eb9`).
  - **(a) The deny wall itself.** Use a copy of `deny.toml`'s `[advisories]` block with an absolute `db-path`. Set `unmaintained = "workspace"` explicitly, which is 0.22's default, so that 0.20.2 behaves like 0.22. Then `cargo deny --offline --config <cfg> check advisories`, run from the checkout, prints **two** `warning[advisory-not-detected]`: RUSTSEC-2025-0141 (bincode, now unused) and RUSTSEC-2026-0543. With `unmaintained = "all"` it prints only the RUSTSEC-2026-0543 pair. With `all` and an empty `ignore`, it fails with `error[unmaintained]: Bincode is unmaintained … RUSTSEC-2025-0141` and nothing else. Plan reproduced this on the pre-re-pin base `6286eb9`. Since then `359fbbe` changed only `Cargo.lock` (AWS SDK/runtime and `time` bumps) and workflow pins, so Do re-records (a) at `359fbbe`. If the warnings differ, Do reports it in build-notes rather than adjusting waivers.
  - **(b) The test, per config.** Against the patched tree, these four single-file breakages each turn the test red:
    - `deny.toml`'s new line removed,
    - `deny.toml`'s new line commented out,
    - `deny-all-features.toml`'s new line removed,
    - `deny-all-features.toml`'s new line commented out.

    In each, the other file stays correct. The commented-out variants are the ones a substring check would wrongly pass. The in-test synthetic self-check makes the commented / absent / wrong-section rejection mechanical on every run.
  - **Caveat:** with cargo-deny 0.20.2, leaving the key unset still means `all`. So the local whole-tree C4-ci deny step does **not** go red before the fix. Only CI's 0.22.x shows the defect live.
- **Invariant to restore:** Every advisory wall `cargo xtask ci` runs audits each advisory class it relies on across the whole dependency graph, not only workspace crates. The scope must be set explicitly, and actively, in each config. Otherwise a tool-default change, or a commented-out line, can silently narrow it, and every ignore for a transitive crate then goes dead. Source: the #543 rule recorded at `deny.toml:69-76` and enforced by `xtask/tests/fdb_harness.rs:1286-1303`, plus the cargo-deny 0.22.0 CHANGELOG entry quoted in #1164.
- **Repo + branch target:** getwyrd/wyrd @ main
- **Ordering note:** Standalone. Re-pinned at plan review to `origin/main` `359fbbe` (7 Dependabot bumps since `6286eb9`). `deny.toml`, `deny-all-features.toml`, `xtask/tests/fdb_harness.rs` and the advisory-db submodule are byte-identical between the two, so every citation below holds at `359fbbe`.
- **Surfaces:** data
- **Difficulty:** low
- **Scope:**
  - **Configs.** Set `unmaintained = "all"` in `[advisories]` of `deny.toml` and of `deny-all-features.toml`, next to each file's `unsound = "all"` (`deny.toml:77`, `deny-all-features.toml:53`). Give each a reason comment citing #1164.
  - **Test helper.** In `xtask/tests/fdb_harness.rs`, add a small private helper that answers "does this config's `[advisories]` table actively set `<key> = "all"`?". It strips each line's `#` comment, considers only the lines between `[advisories]` and the next line that starts with `[`, and compares the trimmed key line. Hand-roll it over the string `read()` (`:59-62`) already returns. Do **not** add a `toml` dev-dependency.
  - **Test loop.** Route the existing `unsound` check and the new `unmaintained` check through the helper in the existing `for (name, cfg)` loop of `the_shipped_artifact_wall_carries_no_off_by_default_backend_exception`. Use the same message style. Add the synthetic self-check of the helper inside that same test function.

  **Out of scope:**
  - Any `ignore` entry. No waiver is added, removed or reworded: on the pinned DB, `all` surfaces nothing the existing waivers do not cover.
  - The `unknown-advisory` / `advisory-not-detected` warning for RUSTSEC-2026-0543. The pinned DB (2026-10-28) predates that ID. It is a warning on base, it is unchanged by this fix, and the next pin bump clears it.
  - The CI workflow and its cargo-deny version. #1154 owns the install-action bump.
  - Any other cargo-deny 0.22 default change.
  - Any other substring check in `fdb_harness.rs` (e.g. the waiver-inheritance `contains("RUSTSEC-2025-0141")` at `:1280-1284`).
- **Repro instruction:** From the root of a getwyrd/wyrd checkout at `359fbbe`, with `target/advisory-dbs` at the pinned commit (`cargo xtask advisories` puts it there):
  1. Follow `Falsifiability` (a): run `cargo deny --offline --config <tmp cfg> check advisories` once with `unmaintained = "workspace"` and once with `"all"`, and compare the `advisory-not-detected` warnings.
  2. Apply the fix and run `cargo test -p xtask --test fdb_harness the_shipped_artifact_wall_carries_no_off_by_default_backend_exception`. It is green.
  3. Make each of the four single-file breakages in `Falsifiability` (b), one at a time. Each is red.
  4. Run `cargo xtask advisories`: both walls are ok.
- **External dependencies:** `cargo-deny`
- **Test file:** xtask/tests/fdb_harness.rs (extend `the_shipped_artifact_wall_carries_no_off_by_default_backend_exception`; the `for (name, cfg)` loop is at `:1286-1303`)
- **Verification posture:** C4-verify gives **green-only** by construction. This gate earns a mechanical RED only from a NEW `*/tests/*.rs` file (`engine/scripts/run-verify.sh:389-392,495-505`). Here the test is appended to an existing file, because it mirrors the #543 precedent assertion exactly rather than inventing a new test. So C4-verify runs `cargo test -p xtask`, all green, with no isolated red. Partial mitigation: the in-test synthetic self-check runs on every gate invocation, and fails if the helper degrades to a substring match. Do MUST also capture the following in `build-notes.md`, pasting the output for each:
  1. The extended test fails under each of the four independent single-file breakages in `Falsifiability` (b).
  2. The `workspace` vs `all` cargo-deny comparison from `Falsifiability` (a), at `359fbbe`.
  3. `cargo xtask advisories` passes post-fix.

  Built and exercised at Check: the config change (the C4-ci deny walls) and the extended assertion (the xtask tests). Deferred off-Check: the live 0.22.x behaviour, confirmed by the PR's CI `rust` job. No `advisory-not-detected` warning may name RUSTSEC-2025-0141 or RUSTSEC-2025-0134 there.
- **Citations expected:** Do must cite path:line on `origin/main` (`359fbbe`) for every change. Peer callsites to mirror:
  - The config line and comment: `unsound = "all"` with its comment at `deny.toml:69-77` and `deny-all-features.toml:49-53`.
  - The assertion: the `unsound` loop at `xtask/tests/fdb_harness.rs:1286-1303`. Keep the checks in that loop and that test function. Do not add a new test function.
- **Prior-art check (triage cycles):**
  - By path (`deny.toml`, `deny-all-features.toml`, `xtask/tests/fdb_harness.rs`), merged history: #543/#544 set `unsound = "all"` and added the assertion. 4a1453b (#1088) added the chrono waiver. 203ea9f (ADR-0049) pinned the DB. None touch `unmaintained`, and the 7 bumps up to `359fbbe` touch none of these paths.
  - Tracker search for "unmaintained": open/closed PRs and issues show only #1164 itself, and nothing rejected.
  - #1154 (install-action bump) is where Codex found this. It does not touch deny configs, so there is no conflict.
- **Disposition hint:** likely-fix

Plan-review response: the finding is addressed in the brief. Plan confirmed it at `359fbbe`: `fdb_harness.rs:1297` is a raw `cfg.contains`, and `read()` keeps comments, so a commented-out line would pass. The criterion now requires a comment-stripped, `[advisories]`-scoped check of the active setting, inside the existing test, and routes `unsound` through it too. A synthetic in-test self-check makes the commented / absent / wrong-section rejection mechanical. RED (b) is now four independent single-file breakages, not one joint revert. The `Do model: sonnet` pin is dropped, because the slice now adds a parser helper and self-check.

## Open decision (human) — DECIDED 2026-12-06

**DECIDED 2026-12-06 (Eduard Ralph): (1) both `deny.toml` and `deny-all-features.toml` are in scope; (2) extend the existing assertion in `xtask/tests/fdb_harness.rs`, with a green-only C4-verify and the REDs recorded in build-notes.md; the `unsound` check moves to the same comment-aware helper, as briefed.**

1. **Scope widened to `deny-all-features.toml`.** #1164 names only `deny.toml`. The all-features wall has the same unset key and loses the same reporting under 0.22: its bincode/chrono mirrors and rustls-pemfile RUSTSEC-2025-0134 go dead. The #543 test already requires the two configs to agree on `unsound`. I put both in scope as one logical fix. Narrow it back to `deny.toml` only if you prefer.
2. **Test appended to `fdb_harness.rs` rather than shipped as a new file.** I followed your "do not invent a Rust test" by extending the existing #543 assertion. The cost is a green-only C4-verify. The red is carried in `build-notes.md`, reproducible by the commands above, and partly made mechanical by the in-test self-check. The alternative is a new `xtask/tests/deny_scope.rs`, which would earn a mechanical red.
3. **Hardening the existing `unsound` check** (now in scope, because it shares the loop and the substring weakness the review found). Say if you would rather leave `unsound` on its raw `contains` and harden only the new key.

## Iteration 1 — carry-forward (from the previous attempt)
- Sign-off rationale: Fix the rationale comment in deny.toml:79 and deny-all-features.toml:55. The `workspace` scope checks the workspace crates AND their direct dependencies, not "only Wyrd's own crates" (counterexample: reviewer-deny.log:186). Say exactly what `workspace` covers and why `all` is needed: the waived crates (bincode via madsim, chrono via madsim-tonic, rustls-pemfile) are transitive, deeper than direct. If the same wording is in the `unsound` comment, correct it there too. The general fail-open on a dead waiver (advisory-not-detected is only a warning) is out of scope, deferred to getwyrd/wyrd#1166; mention it in one line in the comment. No other change.
- Full previous attempt preserved in `iteration-v1/` (patch.diff, build-notes.md, SUMMARY.md, check-*).
- Address the above; do NOT re-attempt the rejected approach unchanged. Satisfy the brief's Success criterion (the end result).
