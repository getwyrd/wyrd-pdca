# Build notes — issue 1164 / deny-unmaintained-scope-all (iteration 2)

Target: getwyrd/wyrd @ main, base `359fbbe` (worktree `$PDCA_WORKTREE`). Advisory DB at
`target/advisory-dbs/advisory-db-3157b0e258782691` = `40f5be6fb12e…` (2026-10-28), equal to
the `.github/advisory-db` gitlink on `359fbbe` (`git ls-tree HEAD .github/advisory-db`).
Host cargo-deny: 0.20.2.

## Iteration 1 carry-forward — what changed and why

The sign-off asked for one thing: correct the rationale's claim that `workspace` means "only
Wyrd's own crates". The fix itself (both `unmaintained = "all"` keys, the comment-aware helper,
the loop, the synthetic self-check) is **unchanged from iteration 1**. Only comment and message
wording differs: diff the `xtask/` hunk of `iteration-v1/patch.diff` against `patch.diff`.
No waiver touched, no new function, no CI change.

**What `workspace` really covers.** I checked the source, not only the docs. In cargo-deny
0.22.3, `src/advisories.rs:145-158` (registry cache
`~/.cargo/registry/src/…/cargo-deny-0.22.3`): under `Scope::Workspace` an unmaintained or
unsound advisory is emitted for a crate only if one of its `direct_dependents` is a workspace
member. Any crate deeper than that is skipped with `continue 'krate`. Workspace crates are not
published, so `workspace` in practice means DIRECT dependencies of our crates. The default
changed in CHANGELOG `PR#924`: "changing `advisories.unmaintained` to default to `workspace`
scope instead of `all`". `src/advisories/cfg.rs:455-456` confirms both keys default to
`Workspace` when unset.

**The waived crates are all deeper than direct** (`cargo tree --offline --all-features
--target all -e normal,dev,build -i <crate>` at `359fbbe`):

```
bincode v1.3.3        <- madsim v0.2.34 <- (dev) wyrd-dst
chrono v0.4.45        <- madsim-tonic <- wyrd-chunkstore-grpc / wyrd-proto / (dev) wyrd-dst
rustls-pemfile v1.0.4 <- tonic v0.10.2 <- tikv-client v0.4.0
rand v0.7.3           <- fail v0.4.0 <- tikv-client v0.4.0          (the unsound comment's case)
anyhow v1.0.103       <- prost-derive 0.12/0.13/0.14                (the unsound comment's case)
```

No workspace manifest declares any of them: `git grep '^anyhow\|^bincode\|^chrono\|^rustls-pemfile'
-- '*Cargo.toml'` finds nothing. `git log -S anyhow -- '*Cargo.toml'` is empty, so anyhow was
never a direct dependency, and the #543 story ("the wall said nothing" about RUSTSEC-2026-0190
under `workspace`) holds. Graph size (`cargo metadata --all-features`): 477 external crates, 52
of them direct dependencies of workspace crates, 425 deeper. That is the basis for "most of
what we link is transitive". I dropped "every crate we link is transitive", which is false: 52
are direct.

**Wording corrected (all patched line numbers):**
- `deny.toml:71-73`: the pre-existing `unsound` comment (base `:71-72`) said "only advisories
  against OUR OWN crates … every crate we link is transitive". It now says "only advisories
  against a DIRECT dependency of one of our crates, never a TRANSITIVE one deeper in the graph
  … most of what we link is transitive". The carry-forward said "correct it there too". The
  rest of that comment (base `:73-76`) is unchanged, apart from a reflow at RUSTSEC-2026-0190.
- `deny.toml:79-85`: the new `unmaintained` comment. It states that `workspace` means DIRECT
  dependencies of our crates only, and that both waived crates are TRANSITIVE, deeper than
  that: bincode via `madsim`, chrono via `madsim-tonic`. Under `workspace` neither is reported,
  so both ignores waive nothing. Cites #1164. `:85` is the one-line #1166 mention: "A dead
  ignore is only a warning (`advisory-not-detected`) — that fail-open is #1166."
- `deny-all-features.toml:49-53`: the pre-existing `unsound` comment (base `:49-52`) said "—
  only our own crates —". It now says "— only DIRECT dependencies of our crates —". The rand
  0.7.3 via tikv-client example is kept.
- `deny-all-features.toml:55-61`: the new `unmaintained` comment, with the same corrected
  scope. It names all three waived crates and their paths (bincode via `madsim`, chrono via
  `madsim-tonic`, rustls-pemfile via `tonic` 0.10 <- tikv-client). It cites #1164 and has the
  same one-line #1166 mention at `:61`.
- `xtask/tests/fdb_harness.rs:1314-1316`: the pre-existing #543 loop comment (base
  `:1286-1288`) said "`workspace` — our own crates only —", which is the same wrong wording in
  the `unsound` rationale. It now says "direct dependencies of our crates only", reflowed.
- `xtask/tests/fdb_harness.rs:1321-1325`: my iteration-1 comment said `workspace` "emptied
  that class in CI". It now says that `workspace` "never reports the transitive bincode /
  chrono / rustls-pemfile and so left their ignores waiving nothing".
- `xtask/tests/fdb_harness.rs:1333-1337,1341-1345`: both assert messages. The `unsound` one is
  pre-existing wording that my patch already reflows. Both said "every crate we link is
  transitive". They now say `workspace` "raises an … advisory only for a DIRECT dependency of
  one of our crates, never a TRANSITIVE one".

**Scope judgement, flagged for sign-off.** The carry-forward names the two config comments and
"the `unsound` comment", and says "No other change". I also corrected the same false claim in
the test's comment and assert messages (last three bullets). The patch already touches those
lines, and leaving "every crate we link is transitive" there would ship the very misstatement
sign-off rejected, a guaranteed T5 repeat. None of these is a functional change. If you read
"No other change" strictly, revert the `xtask/` wording hunks to their iteration-1 text: the
test behaviour is identical either way.

Not changed: the comment at base `fdb_harness.rs:1275-1276`, "cargo-deny's default unsound
scope (`workspace`) never looks at transitive crates like rand 0.7.3". It is already correct.

## Changes (base `359fbbe` line → patched line)

- `deny.toml:77` (`unsound = "all"`, inside `[advisories]` at `:61`): `unmaintained = "all"`
  added right after it, at patched `:86`, with its reason comment at `:79-85`. Also the
  `unsound` comment wording fix at `:71-73` (see above).
- `deny-all-features.toml:53` (`unsound = "all"`): `unmaintained = "all"` at patched `:62`,
  comment `:55-61`. `unsound` comment wording fix at `:49-53`.
- `xtask/tests/fdb_harness.rs`: private helper `advisories_scope_is_all(cfg, key)` at patched
  `:1225-1251`, inserted before the test's doc comment at base `:1225`. It strips each line's
  `#` comment and tracks whether the current table header is exactly `[advisories]` (any line
  starting with `[` ends or starts a section). It accepts only a line that splits on `=` into
  `key` / `"all"` after trimming. Hand-rolled over `read()`'s string (`:59-62`), with no `toml`
  dev-dependency.
- Same file, the `for (name, cfg)` loop (base `:1286-1303`): the raw
  `cfg.contains(r#"unsound = "all""#)` at base `:1297` is now `advisories_scope_is_all(cfg,
  "unsound")` (patched `:1331`). A new `advisories_scope_is_all(cfg, "unmaintained")` assert
  follows at `:1339`. Then, in the same test function, the synthetic self-check (patched
  `:1348-1390`) accepts the real line and a line with a trailing comment. It rejects
  commented-out, absent, `"workspace"`, under another table (`[licenses]`), before the
  `[advisories]` header, and only-inside-a-comment.

### Design choices / ruled out (unchanged from iteration 1)
- Cutting each line at the first `#` mishandles a `#` inside a TOML string, but that is
  harmless here. The only line we accept is `key = "all"`, and a `#` inside some other value
  can only cause a non-match on a line we would reject anyway.
- I compare `k.trim()` / `v.trim()` rather than the literal line, so a reformatted
  `unmaintained="all"` still counts as active. Rejecting it would be a false red.
- A `toml` dev-dependency is excluded by the brief. A new test file is ruled out by the human's
  decision in the brief.

## Self-refutation (forced)

- **(a) Genuine red?** Yes. With both configs reverted to `359fbbe` (`git show HEAD:<file>`)
  and the patched test in place, the test fails on `deny.toml must set unmaintained = "all"`.
  Each of the four single-file breakages is red too (§1). With the helper body replaced by a
  substring match (`cfg.contains(&format!(r#"{key} = "all""#))`), the in-test self-check fails
  on the "commented out" synthetic case, so the self-check binds.
- **(b) Production path?** Yes. The test reads the real shipped `deny.toml` /
  `deny-all-features.toml` from the workspace root via `read()`. The cargo-deny evidence runs
  the real tool against the real lockfile graph and the pinned DB.
- **(c) Fixture includes the fault?** Yes. The faulty state (key absent, which means
  `workspace` under 0.22) is the base files themselves. The commented-out and `"workspace"`
  variants were injected into the real files, one file at a time, with the other left correct.

## Evidence (re-run in this iteration, on the patched tree)

### 1. Falsifiability (b): the four single-file breakages, each red (plus extras)

Each run: `timeout 900 cargo test -q --offline -p xtask --test fdb_harness
the_shipped_artifact_wall_carries_no_off_by_default_backend_exception`. Files were restored
from a byte copy between runs and confirmed identical at the end. Post-fix baseline:
`test result: ok. 1 passed; 0 failed; … 29 filtered out`. Messages are elided to `…`.

```
=== deny.toml unmaintained line removed
deny.toml must set `unmaintained = "all"` in `[advisories]`: … (#1164)
test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 29 filtered out
=== deny.toml unmaintained line commented out
deny.toml must set `unmaintained = "all"` in `[advisories]`: … (#1164)
test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 29 filtered out
=== deny-all-features.toml unmaintained line removed
deny-all-features.toml must set `unmaintained = "all"` in `[advisories]`: … (#1164)
test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 29 filtered out
=== deny-all-features.toml unmaintained line commented out
deny-all-features.toml must set `unmaintained = "all"` in `[advisories]`: … (#1164)
test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 29 filtered out
=== deny.toml unmaintained set to workspace
deny.toml must set `unmaintained = "all"` in `[advisories]`: … (#1164)
test result: FAILED. 0 passed; 1 failed
=== deny-all-features.toml unmaintained set to workspace
deny-all-features.toml must set `unmaintained = "all"` in `[advisories]`: … (#1164)
test result: FAILED. 0 passed; 1 failed
=== deny.toml unsound commented out (green under base contains())
deny.toml must set `unsound = "all"` in `[advisories]`: … (#543)
test result: FAILED. 0 passed; 1 failed
=== deny-all-features.toml unsound commented out
deny-all-features.toml must set `unsound = "all"` in `[advisories]`: … (#543)
test result: FAILED. 0 passed; 1 failed
=== fix reverted: both configs at 359fbbe
deny.toml must set `unmaintained = "all"` in `[advisories]`: … (#1164)
test result: FAILED. 0 passed; 1 failed
=== helper degraded to substring match (self-check)
advisories_scope_is_all must reject a config with the key commented out: "[advisories]\n# unmaintained = \"all\"\nignore = []\n"
test result: FAILED. 0 passed; 1 failed
```

### 2. Falsifiability (a): `workspace` vs `all` at `359fbbe`

Config = base `deny.toml`'s `[advisories]` block with `db-path` made absolute and
`unmaintained = …` inserted after `unsound = "all"`, run from the checkout:
`cargo deny --offline --config <cfg> check advisories`.

```
===== unmaintained = workspace
warning[unknown-advisory]: advisory not found in any advisory database
29 │     "RUSTSEC-2026-0543",
warning[advisory-not-detected]: advisory was not encountered
24 │     "RUSTSEC-2025-0141",
warning[advisory-not-detected]: advisory was not encountered
29 │     "RUSTSEC-2026-0543",
advisories ok
(exit 0)
===== unmaintained = all
warning[unknown-advisory]: advisory not found in any advisory database
29 │     "RUSTSEC-2026-0543",
warning[advisory-not-detected]: advisory was not encountered
29 │     "RUSTSEC-2026-0543",
advisories ok
(exit 0)
===== unmaintained = all, ignore = []
error[unmaintained]: Bincode is unmaintained
   ├ ID: RUSTSEC-2025-0141
advisories FAILED
(exit 1)
```

These match Plan's recording at `6286eb9`, so there is no difference at `359fbbe`. The
`workspace` run also shows the scope correction in action: bincode is transitive (via madsim),
so `workspace` never reports it and its waiver goes dead.

Extra, the all-features wall: base `deny-all-features.toml` plus `unmaintained = "workspace"`,
run with `--all-features`:

```
warning[unknown-advisory]: … RUSTSEC-2026-0543
warning[advisory-not-detected]: … RUSTSEC-2025-0134 (rustls-pemfile)
warning[advisory-not-detected]: … RUSTSEC-2025-0141 (bincode)
warning[advisory-not-detected]: … RUSTSEC-2026-0543
advisories ok
(exit 0)
```

All three transitive waivers go dead there, and the wall still says `advisories ok`. That is
the #1166 fail-open the new comment line points at.

### 3. `cargo xtask advisories` post-fix: both walls ok

```
$ cargo fetch --locked
$ cargo deny --offline check advisories
warning[unknown-advisory]: advisory not found in any advisory database
97 │     "RUSTSEC-2026-0543",
warning[advisory-not-detected]: advisory was not encountered
97 │     "RUSTSEC-2026-0543",
advisories ok
$ cargo deny --offline --all-features --config deny-all-features.toml check advisories
warning[unknown-advisory]: advisory not found in any advisory database
118 │     { id = "RUSTSEC-2026-0543", … },
warning[advisory-not-detected]: advisory was not encountered
118 │     { id = "RUSTSEC-2026-0543", … },
advisories ok
exit=0
```

There is no `advisory-not-detected` for RUSTSEC-2025-0141 or RUSTSEC-2025-0134, so both
waivers are used. The RUSTSEC-2026-0543 pair is the pre-existing, out-of-scope DB-age warning.

## Commit-readiness
- `cargo fmt --all --check`: clean. `cargo clippy --offline -p xtask --all-targets -- -D
  warnings`: clean. `git diff --check`: clean.
- The target's pre-commit (`.pre-commit-config.yaml`) is a secret guard only (machine-local
  file block plus gitleaks). `git diff | gitleaks stdin` found no leaks, and no machine-local
  file is touched.
- Docs currency: no port, API, RPC, CLI flag or persisted field changed. This is config plus
  test only.
- `git apply --check -R patch.diff` against the worktree succeeds, so the patch matches the
  tree.

## Caveats (honest)
- Test runner: I ran the brief's Repro command (`cargo test -p xtask --test fdb_harness
  <name>`) under `timeout 900`. C4-verify runs the full `cargo test -p xtask` and is
  green-only by construction, as the brief states.
- Live 0.22.x behaviour can't be observed on this host (cargo-deny 0.20.2, where unset still
  means `all`). I emulated it by setting `workspace` explicitly. The scope semantics above
  come from the 0.22.3 source, but the final confirmation is the PR's CI `rust` job, deferred
  off-Check per the brief. No `advisory-not-detected` may name RUSTSEC-2025-0141 or
  RUSTSEC-2025-0134 there.
