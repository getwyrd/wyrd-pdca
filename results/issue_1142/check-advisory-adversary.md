# Adversarial review — issue 1142 (server-cli-split)

Scope: try to show the split of `crates/server/src/cli.rs` is not a pure move, breaks a public path, or changes behaviour. All `path:line` below are on `$PDCA_TARGET` (patched working tree; the base is `HEAD`, which matches origin/main c4644a2).

## Bottom line

I could not refute the fix. I made seven independent attempts (A1–A7); none landed. There is one real but tiny observable difference (a log `target` string), raised below for the human to accept. Neither NEEDS-HUMAN item is `[impl]`: the builder could fix neither without breaking the brief's Scope.

## Findings

- NEEDS-HUMAN [human] — **One observable runtime difference: a log event's `target` changes.** The brief's invariant says "no behaviour changes", and that is literally false in one place. `crates/server/src/cli/store.rs:283` (`tracing::warn!(monotonic_counter.recovery_unreadable_inode_counter = 1_u64)`, previously base `cli.rs:2603`) is the only `tracing` macro in the moved code without an explicit `target:`. Every other event (`custodian_role.rs:243`, `dserver_role.rs:318`, `mpu.rs:167`, `mpu.rs:410`, `s3_role.rs:103`, `store.rs:285`) pins its target. This one defaults to `module_path!()`, so the log record's `target` field changes from `wyrd_server::cli` to `wyrd_server::cli::store`.
  - **Impact is nil in practice.** `EnvFilter` matches targets by prefix, so any directive written against `wyrd_server::cli` or a parent still selects it. The OTel `MetricsLayer` does not filter on target (`crates/telemetry/src/lib.rs:127`, composed unfiltered). Nothing in the repo (docs, deploy, tests) references `wyrd_server::cli` as a log target or references this counter's name.
  - **The builder can't fix it within Scope.** Pinning `target: "wyrd_server::cli"` would be a non-permitted edit, so this needs a human to accept it. Recommended disposition: accept, and mention it in the PR description.
- **C4-verify's red is not the one the brief predicted, but the patch didn't cause it.** The brief (Verification posture) says C4-verify "has no red here by design", i.e. no failing test to flip before the fix. The log shows something else: the **post-fix GREEN leg failed** on `health_probe::checks_still_answer_with_watch_streams_held_open` (`crates/server/tests/health_probe.rs:711`, gRPC `Unimplemented`). A reviewer reading the row as "fail by design" would be right for the wrong reason. I cleared the patch anyway:
  - The test never touches `cli`. It drives `DServer::bind` in-process.
  - It reserves its probe port with a bind-then-drop helper (`health_probe.rs:73-80`), a known race where another test's gRPC server can take the port, which fits a peer that returns `Unimplemented` for `Watch`.
  - The same test passed in C4-ci (`gate-logs/C4-ci.log:3293`).
  - I re-ran `--test health_probe` on the patched tree 3/3 green (13/13 each time).
  - The flake predates this patch and is out of scope; if it isn't already tracked, file it separately.
- **Evidence gap in the gates; I closed it and found nothing.** No Check gate compiled `wyrd-server --features fdb,etcd`. C4-ci builds default features only, and `host-tikv` covers only `tikv,etcd`. The moved `#[cfg(feature = "fdb")]` arms in `backend.rs`, `custodian_role.rs`, `store.rs` and `args.rs` are what the production FDB stack runs (`xtask/src/lib.rs:115-137`). I ran `cargo clippy -p wyrd-server --tests` with each of `fdb`, `etcd`, `tikv`, `fdb,etcd` and `tikv,fdb,etcd`: all clean, zero warnings. With `tikv,fdb,etcd`, `cargo test -p wyrd-server --lib cli::` passes 40/40, including the 4 backend-gated tests now in `crates/server/src/cli/tests.rs`.
- **Informational only (not raised for action): a misplaced doc comment moved files, verbatim.** `crates/server/src/cli/dserver_role.rs:3-4` holds the 2-line "Resolve the metadata backend from config…" doc fragment. In base (`cli.rs:185-186`) it was already attached to the health-bind function rather than to `resolve_backend`, which is now `backend.rs:65` and has no doc. The move carried it over unchanged, which is right under "no comment rewrites", but it now sits in a different file from the function it describes. Worth a follow-up issue; not this PR.

## Refutation attempts that failed

- **A1 — Is it really move-only?** I compared every original line against the new files (ignoring whitespace), in order. All 5,468 base lines land in exactly one destination, with no duplicates and no losses. The only lines that aren't moved verbatim are:
  - the `mod` / `use` / `pub use` declarations (`crates/server/src/cli.rs:48-79`, `:345-346`, and `use super::*;` at line 1 of each submodule);
  - the `pub(super)` widenings on moved items and their fields;
  - rustfmt re-wrapping, forced by the 4-column dedent of `tests` and the longer `pub(super)` signatures (`cargo fmt --check` gates CI). The wrapped spots are `args.rs:4-8`, `args.rs:57-60`, `backend.rs:155-157`, `backend.rs:169-170`, `tests.rs:94`, `tests.rs:140-141`, `tests.rs:324` and `tests.rs:1467`. Tokens are identical apart from rustfmt's trailing commas in the 3 signatures it now splits one parameter per line.
- **A2 — Did any `#[cfg]` or doc comment come loose at a cut?** I inspected all 19 cut points. Every cut falls on a blank line or at the start of a doc block. No `#[cfg(feature = …)]` or `#[cfg(any(test, …))]` was separated from its item.
- **A3 — Did a public path break?** Base `cli.rs` has 18 top-level `pub` items (plus one `pub(crate)`, `LEASE_TTL_MILLIS`, which stays in `cli.rs`). `run` stays in `cli.rs`; the other 17 are re-exported at `crates/server/src/cli.rs:59-68`. Nothing was widened to `pub`.
- **A4 — Did any test change, disappear or get renamed?** The test bodies are the same lines in the same order. `cargo test -p wyrd-server --lib -- --list` gives the same 86 tests in base and patched builds, all still under `cli::tests::`. `#[cfg(test)] mod tests;` is at `cli.rs:345-346`.
- **A5 — Could glob imports change name resolution?** The submodules see exactly what the old single module saw: `use super::*` brings in all of `cli`'s imports, nothing else is imported, and the std prelude ranks below glob imports in both cases. An ambiguity would have been a compile error, and every feature combination compiles (above).
- **A6 — Did any file path or path-keyed config go stale?**
  - CI path filters use `crates/server/**` (`.github/workflows/fdb-conformance.yml:43`, `fdb-image.yml:40`), so there's no blind spot.
  - `xtask/tests/readme_dev_section.rs:73` still finds `Some("demo")` in `cli.rs`.
  - The `.cargo/mutants.toml` `cli\.rs:375` exclusion and the roughly 80 `cli.rs:NNN` citations elsewhere were already stale on base (for example, `chunk_id_minter` was at base `cli.rs:2621`). That's existing debt, not something this diff introduced.
- **A7 — Did rustdoc get worse?** I ran `cargo doc -p wyrd-server --no-deps --document-private-items` on base and on the patch. The diagnostics are the same multiset: 20 pre-existing link diagnostics in `cli` files, none new, none lost.

Size criteria: the largest file is `crates/server/src/cli/tests.rs` at 1,492 lines (limit 2,500). No inline `#[cfg(test)]` module is left in a production file. `patch.diff` touches only `crates/server/src/cli.rs` and `crates/server/src/cli/`.
<!-- pdca:leaf-complete -->
