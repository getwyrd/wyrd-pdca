# Adversarial review: issue 1141 / core-metadata-split (move-only)

**Bottom line:** I could not refute the patch. The move is token-faithful and every check I replayed is green. One gating gate, `C4-ci`, never finished, but my replay narrows what it didn't run to steps this diff cannot affect. I found one literal exception to "no behaviour changes": the default tracing target of one counter event changes. A human needs to accept it or allow a one-line edit outside Scope.

All replays ran on the patched tree. `patch.diff` applied to base `c4644a2` gives the target worktree byte for byte (`diff -r` is clean).

## Findings

- NEEDS-HUMAN [human] — `check-gates.json:3` reports `"overall": "pass"`, but the gating row `check-gates.json:33-42` (`C4-ci`, `gating: true`) is `unverifiable` after its 7200 s timeout. The brief's success criterion (i), "`cargo xtask ci` is green", was never observed in a single run, so I think this rollup is unwarranted.
  - **Where it stopped:** `gate-logs/C4-ci.log:3429-3438` shows the run stuck in `crates/server/tests/request_capacity_planes.rs` (5 tests still running after 60 s).
  - **Never reached** (`xtask/src/main.rs:1743-1749`): the other 19 `wyrd-server` test files, the tests for telemetry, testkit, traits, validate and xtask, then cargo-machete, cargo-deny, conformance, statics, the orchestrator guard and the madsim DST leg.
  - **This is not a refutation; the hang is environmental.** On the patched tree, `request_capacity_planes` passes 7/7 in 0.24 s. It is a d-server gRPC and telemetry-flush test with no metadata involvement.
  - **What I replayed:**
    - Full `cargo test -p wyrd-server`: 56 binaries, 426 passed, 0 failed.
    - `RUSTFLAGS=--cfg madsim cargo clippy -p wyrd-dst --all-targets`: clean, and it recompiles `wyrd-core`.
    - `MADSIM_TEST_NUM=50 cargo test -p wyrd-dst`: 121 passed, 0 failed, 2 ignored.
    - The statics-gate search strings (`xtask/src/main.rs:1253-1262`) have zero hits in `crates/core/src/metadata*`.
  - **Still not replayed:** machete and deny (no manifest touched), conformance (chunk-format vectors), and the telemetry, testkit and traits tests (none of those crates depends on `wyrd-core`).
  - **Decision needed:** require a fresh `cargo xtask ci` on a quiet host before sign-off, or accept this replay. The verdict is provisional until then.

- NEEDS-HUMAN [human] — `crates/core/src/metadata/ops.rs:557-560` (base `metadata.rs:2692-2695`): `tracing::warn!(monotonic_counter.recovery_unaccounted_inode_row = 1_u64, action)` has no explicit `target:`, so its target comes from `module_path!()`.
  - **The change:** the target is `wyrd_core::metadata` on base and `wyrd_core::metadata::ops` after the patch. That changes the `target` field of this WARN event in the server's log output. A log query or alert keyed on the exact string `target="wyrd_core::metadata"` would stop matching.
  - **Impact is limited:**
    - The MetricsLayer is added without a filter (`crates/server/src/logging.rs:293`), so the Prometheus/OTLP counter is unaffected.
    - `EnvFilter` matches targets by prefix, so `RUST_LOG=wyrd_core::metadata=…` still selects it.
    - No test or doc pins the target.
    - It is the only event in the moved code without an explicit target; the events at `ops.rs:407` and `:561` set theirs.
  - **Decision needed:** this is the one concrete exception to the brief's invariant "no behaviour changes". Fixing it means adding `target: "wyrd_core::metadata"`, which is an edit Scope forbids. Either accept it as inherent to the move, or allow that one-line edit.

- Four hunks fall outside Scope's permitted-edit list. They are rustfmt reflows caused by the 4-space de-indent when the inline test modules became files:
  - `crates/core/src/metadata/placement_move.rs:386` (`fn padded`, base `:5156-5160`)
  - `placement_move.rs:685` (base `:5459-5460`)
  - `placement_move.rs:738` (base `:5513-5514`)
  - `crates/core/src/metadata/overwrite_modified_rule.rs:20` (`fn seed`, base `:5606-5610`)

  The tokens are identical apart from dropped trailing commas, which change nothing, and `cargo fmt --check` would fail without the reflows. `git diff --color-moved` will show them as un-moved lines. `build-notes.md` (withheld from me) should list them as non-moved hunks; if it doesn't, that is a gap in the notes, not in the code.

- The `T4-batch-review` pass is weak evidence. `gate-logs/T4-batch-review.log:10-13` shows 3 passes of 29–59 s, each using 749–1,227 reasoning tokens, returning "NO FINDINGS" on a 537 KB diff with 5,689 added lines. That is not credible as a full read, and none of the passes noticed `ops.rs:557`. The move-only property should rest on the mechanical checks below, not on that pass.

## Attempted to refute, could not

- **Move fidelity.** I compared the token multiset of base `metadata.rs` against all 13 new files. The only differences are:
  - 5 removed module wrappers (`mod x {` and `}`);
  - in `crates/core/src/metadata.rs`, the `mod` and `pub use x::*` declarations at `:26-40` and the five `#[cfg(test)] mod x;` lines at `:229-267`;
  - 7 `use super::*;` headers;
  - 7 `pub(super)` widenings;
  - the 4 reflows above.

  A whitespace-insensitive alignment of each file against base finds no reordered, duplicated or dropped block. Base and patch both have 46 test attributes, and the core unit-test binary still runs 79 tests under unchanged `metadata::<module>::` paths (`C4-ci.log:849-932`).
- **Visibility and public API.** Each widening is needed by a sibling or child test module: `inode.rs:131`, `:207`, `pending.rs:264`, `resolve.rs:865`, `:878`, `segmented.rs:389`, `:428`. Nothing became `pub`. Every new module is private, so no new public path appears. The glob re-exports cannot collide, because these items already shared one namespace. The workspace builds with no edit outside `crates/core/src/metadata.rs` and `crates/core/src/metadata/`.
- **Name resolution.** `use super::*` gives each child the parent's explicit imports at glob priority, which beats the std prelude, so names like `Result` still resolve to `wyrd_traits::Result`. Workspace clippy (lints set `all = "deny"`) passes with no warnings (`C4-ci.log:32-320`).
- **Behaviour that depends on module paths.** The moved code has no `type_name`, `module_path!`, `#[instrument]` or doctests. Serde attribute paths compile in place. The explicit target pinned by the test at `overwrite_modified_rule.rs:298` is unchanged. The only hit is finding 2.
- **Rustdoc.** The workspace sets `broken_intra_doc_links = "deny"` (`Cargo.toml:291`), but no CI step runs `cargo doc`, so I ran `cargo doc -p wyrd-core --no-deps` on base and on the patch. Both fail with the identical set of 23 errors. They already exist on base: 14 of them were in `metadata.rs` and now sit in `inode.rs`, `ops.rs` and `pending.rs`. The move adds no broken link. I'm not filing this existing debt.
- **Limits and scope.** The largest file is 890 lines (`resolve.rs`) and `metadata.rs` is 267. No inline `#[cfg(test)]` module is left in a production file. The patch touches only `crates/core/src/metadata.rs` and `crates/core/src/metadata/`. No workflow, mutants, typos or CODEOWNERS path filter names `metadata.rs`.
- **Stale line citations.** About 57 external `core/src/metadata.rs:NNNN` citations across 22 files now point into a 267-line module root. They were already wrong on base (for example `:93`, `:333-341` and `:2069-2083` don't hold the cited content), so this is existing drift and I'm not filing it.
<!-- pdca:leaf-complete -->
