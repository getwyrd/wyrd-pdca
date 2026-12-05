## Summary
**User impact:** none at runtime apart from one log target name (below). This is a
maintainer-facing change: the `wyrd` command line no longer lives in one 5,468-line file, so
CLI changes are cheaper to review.

`crates/server/src/cli.rs` is split into modules by backend, role and subcommand. Behaviour and
every public path are unchanged.

Reported in [#1142](https://github.com/getwyrd/wyrd/issues/1142). Part of #1139, which splits
the four largest source files one PR at a time.

## What to look at
- **`crates/server/src/cli.rs`** (now 346 lines): the module docs and imports, the shared
  constants, the entry point (`run`, `log_config`, `install_logging`, `usage`), then the
  `mod` declarations.
- **Read the diff with moves highlighted:**
  `git diff --color-moved=plain --color-moved-ws=allow-indentation-change origin/main...`.
  Apart from moved blocks you'll see `mod`/`use` lines, `pub(super)` visibility and a few
  rustfmt reflows of moved lines.
- **One log target changes.** The `recovery_unreadable_inode_counter` warning
  (`cli/store.rs:283`, was `cli.rs:2603`) is the only event in the moved code without an
  explicit `target:`. It defaults to the module path, so its target becomes
  `wyrd_server::cli::store` instead of `wyrd_server::cli`. `EnvFilter` matches by prefix, so a
  directive on `wyrd_server::cli` still selects it. The metrics layer doesn't filter on target,
  and nothing in the repo refers to the old target.

| Was (`cli.rs` on `main`) | Now |
|---|---|
| `MetadataBackend`, `CoordinationBackend`, backend opens | `cli/backend.rs` |
| `GrpcDServerConnector` | `cli/connector.rs` |
| `ParsedArgs`, `StoreSpelling`, flag parsing | `cli/args.rs` |
| `cmd_put` / `cmd_get`, cluster put/get | `cli/put_get.rs` |
| `cmd_d_server`, health bind, `run_d_server` | `cli/dserver_role.rs` |
| `cmd_custodian` and its helpers | `cli/custodian_role.rs` |
| `cmd_s3` and the S3 role | `cli/s3_role.rs` |
| `cmd_mpu` (abort, expire) | `cli/mpu.rs` |
| local store opens, static-endpoints client | `cli/store.rs` |
| `cmd_demo` | `cli/demo.rs` |
| inline `mod tests` (`:3971-5468`) | `cli/tests.rs` |

## Verification
- **No caller changed.** The diff touches only `crates/server/src/cli.rs` and
  `crates/server/src/cli/`.
- **Behaviour unchanged.** `cargo xtask ci` is green on the patched tree, with no test edited
  except in location. `cargo clippy -p wyrd-server --tests` is clean with each of `fdb`,
  `etcd`, `tikv`, `fdb,etcd` and `tikv,fdb,etcd`, which covers the feature-gated arms that
  default CI doesn't build.
- **The move is exact.** A script checked that every one of the 5,468 base lines is kept,
  moved, a blank separator or the test-module wrapper, exactly once.
- **Sizes.** The largest file is now `cli/tests.rs` at 1,492 lines. The largest production
  file is `cli/custodian_role.rs` at 1,236. No inline test module is left in a production file.

Fixes #1142
