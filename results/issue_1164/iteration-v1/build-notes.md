# Build notes — issue 1164 / deny-unmaintained-scope-all

Target: getwyrd/wyrd @ main, base `359fbbe` (worktree `$PDCA_WORKTREE`). Advisory DB at
`target/advisory-dbs/advisory-db-3157b0e258782691` = `40f5be6fb12e…`, equal to the
`.github/advisory-db` gitlink on `359fbbe` (`git ls-tree HEAD .github/advisory-db`).
Host cargo-deny: 0.20.2.

## Changes (base line → patched line)

- `deny.toml:77` (`unsound = "all"`) — new reason comment + `unmaintained = "all"` added
  right after it, inside `[advisories]` (`deny.toml:61`). Patched: key at `deny.toml:83`,
  comment `:78-82`, cites #1164.
- `deny-all-features.toml:53` (`unsound = "all"`) — same, mirrors the file's existing
  "Must match `deny.toml`" comment style (`:49-52`). Patched: key at
  `deny-all-features.toml:58`, comment `:54-57`, cites #1164.
- `xtask/tests/fdb_harness.rs` — new private helper `advisories_scope_is_all(cfg, key)`
  (patched `:1225-1251`, inserted just above the test's doc comment at base `:1225`). Strips
  each line's `#` comment, tracks whether the current table header is exactly
  `[advisories]` (any line starting `[` ends/starts a section), and accepts only a line that
  splits on `=` into `key` / `"all"` after trimming. Hand-rolled over `read()`'s string
  (`:59-62`); no `toml` dev-dependency.
- Same file, the `for (name, cfg)` loop (base `:1286-1303`): the raw
  `cfg.contains(r#"unsound = "all""#)` at base `:1297` is replaced by
  `advisories_scope_is_all(cfg, "unsound")` (patched `:1331`) and a new
  `advisories_scope_is_all(cfg, "unmaintained")` assert follows (patched `:1338`), same message
  style. Then, in the same test function, a synthetic self-check (patched `:1346-1376`):
  accepts the real line and a line with a trailing comment; rejects commented-out, absent,
  `"workspace"`, under another table (`[licenses]`), before the `[advisories]` header, and
  only-inside-a-comment.

No waiver touched; CI workflow untouched; no new test function.

### Design choices / ruled out
- Stripping at the first `#` is naive w.r.t. a `#` inside a TOML string, but harmless here:
  the only line we accept is `key = "all"`, and a `#` inside some other value can only cause a
  non-match on a line we would not accept anyway. Documented in the helper's doc comment.
- Comparing `k.trim()`/`v.trim()` rather than the literal line `unmaintained = "all"`: a
  reformatted `unmaintained="all"` is still an active setting; rejecting it would be a false
  red. Stricter in the safe direction is not needed.
- A `toml` dev-dependency: excluded by the brief.
- A new test file (mechanical C4 red): rejected by the human's decision in the brief.

## Self-refutation (forced)

- **(a) Genuine red?** Yes. With both configs reverted to `359fbbe` (`git show HEAD:<file>`)
  and the new test in place, the test fails on `deny.toml must set unmaintained = "all"`.
  Also each single-file breakage is red (below). Additionally, replacing the helper body with
  the old substring check (`cfg.contains(&format!("{key} = \"all\""))`) makes the in-test
  self-check fail on the "commented out" synthetic case — the self-check binds.
- **(b) Production path?** Yes. The test reads the real shipped `deny.toml` /
  `deny-all-features.toml` from the workspace root via `read()`; the cargo-deny evidence
  below runs the real tool against the real lockfile graph and the pinned DB.
- **(c) Fixture includes the fault?** Yes. The faulty state (key absent ⇒ `workspace` under
  0.22) is the base files themselves; the commented-out and `"workspace"` variants were
  injected into the real files, one file at a time with the other left correct.

## Evidence

### 1. Falsifiability (b) — four single-file breakages, each red (plus extras)

Command each time: `timeout 900 cargo test -q -p xtask --test fdb_harness
the_shipped_artifact_wall_carries_no_off_by_default_backend_exception`; files restored between
runs. Post-fix baseline: `test result: ok. 1 passed`.

```
=== deny.toml line removed
deny.toml must set `unmaintained = "all"` in `[advisories]`: since cargo-deny 0.22.0 the unset scope is `workspace`, ... (#1164)
test result: FAILED. 0 passed; 1 failed
=== deny.toml line commented out
deny.toml must set `unmaintained = "all"` in `[advisories]`: ... (#1164)
test result: FAILED. 0 passed; 1 failed
=== deny-all-features.toml line removed
deny-all-features.toml must set `unmaintained = "all"` in `[advisories]`: ... (#1164)
test result: FAILED. 0 passed; 1 failed
=== deny-all-features.toml line commented out
deny-all-features.toml must set `unmaintained = "all"` in `[advisories]`: ... (#1164)
test result: FAILED. 0 passed; 1 failed
=== deny.toml set to workspace
deny.toml must set `unmaintained = "all"` in `[advisories]`: ... (#1164)
test result: FAILED. 0 passed; 1 failed
=== deny-all-features.toml set to workspace
deny-all-features.toml must set `unmaintained = "all"` in `[advisories]`: ... (#1164)
test result: FAILED. 0 passed; 1 failed
=== deny.toml unsound commented out (was green under old contains)
deny.toml must set `unsound = "all"` in `[advisories]`: cargo-deny's default scope is `workspace`, ... (#543)
test result: FAILED. 0 passed; 1 failed
=== fix reverted: both configs at 359fbbe
deny.toml must set `unmaintained = "all"` in `[advisories]`: ... (#1164)
test result: FAILED. 0 passed; 1 failed
=== helper degraded to substring match (self-check)
advisories_scope_is_all must reject a config with the key commented out: "[advisories]\n# unmaintained = \"all\"\nignore = []\n"
test result: FAILED. 0 passed; 1 failed
```

### 2. Falsifiability (a) — `workspace` vs `all`, at `359fbbe`

Config = base `deny.toml`'s `[advisories]` block, `db-path` made absolute, with
`unmaintained = …` inserted after `unsound = "all"`; run from the checkout:
`cargo deny --offline --config <cfg> check advisories`.

```
===== unmaintained = "workspace"
warning[unknown-advisory]: advisory not found in any advisory database
29 │     "RUSTSEC-2026-0543",
warning[advisory-not-detected]: advisory was not encountered
24 │     "RUSTSEC-2025-0141",
warning[advisory-not-detected]: advisory was not encountered
29 │     "RUSTSEC-2026-0543",
advisories ok            (exit 0)
===== unmaintained = "all"
warning[unknown-advisory]: advisory not found in any advisory database
29 │     "RUSTSEC-2026-0543",
warning[advisory-not-detected]: advisory was not encountered
29 │     "RUSTSEC-2026-0543",
advisories ok            (exit 0)
===== unmaintained = "all", ignore = []
error[unmaintained]: Bincode is unmaintained
   ├ ID: RUSTSEC-2025-0141
advisories FAILED        (exit 1)
```

Identical to what Plan recorded at `6286eb9` — no difference at `359fbbe`.

Extra (all-features wall, base `deny-all-features.toml` + `unmaintained = "workspace"`,
`--all-features`): `advisory-not-detected` for RUSTSEC-2025-0134 (rustls-pemfile),
RUSTSEC-2025-0141 (bincode) and RUSTSEC-2026-0543 — confirming the brief's claim that all
three waivers go dead there under 0.22's default. With the patched config, only the
RUSTSEC-2026-0543 pair remains (below).

### 3. `cargo xtask advisories` post-fix — both walls ok

```
$ cargo deny --offline check advisories
warning[unknown-advisory]: advisory not found in any advisory database
94 │     "RUSTSEC-2026-0543",
warning[advisory-not-detected]: advisory was not encountered
94 │     "RUSTSEC-2026-0543",
advisories ok
$ cargo deny --offline --all-features --config deny-all-features.toml check advisories
warning[unknown-advisory]: advisory not found in any advisory database
114 │     { id = "RUSTSEC-2026-0543", ... },
warning[advisory-not-detected]: advisory was not encountered
114 │     { id = "RUSTSEC-2026-0543", ... },
advisories ok
exit=0
```

No `advisory-not-detected` for RUSTSEC-2025-0141 or RUSTSEC-2025-0134 — both waivers are
used. The RUSTSEC-2026-0543 pair is the pre-existing, out-of-scope DB-age warning.

## Commit-readiness
- `cargo fmt --all --check`: clean. `cargo clippy -p xtask --all-targets -- -D warnings`: clean.
- Target pre-commit (`.pre-commit-config.yaml`) is a secret guard only (machine-local file
  block + gitleaks): `git diff | gitleaks stdin` → no leaks; no machine-local file touched.
- Docs currency: no port/API/RPC/CLI flag/persisted field changed — config + test only.

## Caveats (honest)
- Test runner: ran `cargo test -p xtask --test fdb_harness <name>` under `timeout 900`
  (the command the brief's Repro names); C4-verify runs the full `cargo test -p xtask` and is
  green-only by construction, as the brief states.
- Live 0.22.x behaviour is not observable on this host (cargo-deny 0.20.2, where unset still
  means `all`); it is emulated by setting `workspace` explicitly. Final confirmation is the
  PR's CI `rust` job, deferred off-Check per the brief.
