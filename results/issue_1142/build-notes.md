# Build notes — issue 1142 / server-cli-split

Target: getwyrd/wyrd @ main, base `c4644a2`. Every `cli.rs:N` below is a line of
`crates/server/src/cli.rs` at `c4644a2`; every `cli/<file>:N` is a line of the patched tree.
Patch: `patch.diff` (sha256 `4e2e5cef0fecee2c3abaffc43a46e4fc934f9ce23d603524c10caa18bb3ceac2`),
12 files, all under `crates/server/src/cli.rs` and `crates/server/src/cli/`.

## What the patch does

`cli.rs` stays the module root and keeps only its module doc and imports (`cli.rs:1-46`), the
shared constants (`cli.rs:47-122`) and the entry point — `run`, `log_config`,
`install_logging`, `usage` (`cli.rs:412-599`). Everything else moves, by exact line span, into
ten private submodules plus the file-backed test module.

| BASE span | Destination | Items |
|---|---|---|
| `cli.rs:1-46` | `cli.rs:1-46` (stays) | module doc, imports |
| `cli.rs:47-122` | `cli.rs:80-155` (stays) | shared consts, `BoxError` |
| `cli.rs:123-183` | `cli/backend.rs:3-63` | `MetadataBackend` + impl (brief seam `:146`) |
| `cli.rs:185-300` | `cli/dserver_role.rs:3-118` | `default_health_bind`, `binds_collide`, `dual_stack_overlap_risk`, `resolve_health_bind` |
| `cli.rs:302-410` | `cli/backend.rs:65-176` | `resolve_backend`, `open_tikv_meta`, `open_fdb_meta`, `CoordinationBackend` + impl (brief seam `:368`), `resolve_coordination_backend`, `open_etcd_coordination` |
| `cli.rs:412-599` | `cli.rs:156-343` (stays) | `run`, `log_config`, `install_logging`, `usage` |
| `cli.rs:601-808` | `cli/put_get.rs:3-210` | `parse_durability`, `durability_label`, `cmd_put`, `local_store_put`, `cmd_get`, `local_store_get` |
| `cli.rs:810-942` | `cli/dserver_role.rs:120-252` | `cmd_d_server` |
| `cli.rs:944-2132` | `cli/custodian_role.rs:3-1191` | `DEFAULT_CUSTODIAN_*`, `cmd_custodian` … `run_reconstruction_over_backend`, `require_aligned_topology` (23 items) |
| `cli.rs:2134-2153` | `cli/connector.rs:3-22` | `GrpcDServerConnector` + `DServerConnector` impl (brief seam `:2142`) |
| `cli.rs:2155-2198` | `cli/custodian_role.rs:1193-1236` | `wall_clock_millis`, `parse_u64_list`, `parse_str_list` |
| `cli.rs:2200-2279` | `cli/dserver_role.rs:254-333` | `DServerParams`, `run_d_server` |
| `cli.rs:2281-2289` | `cli/args.rs:3-15` | `parse_u64_flag` |
| `cli.rs:2291-2321` | `cli/demo.rs:3-33` | `cmd_demo` |
| `cli.rs:2323-2760` | `cli/store.rs:3-440` | local store opens, `alloc_inode`, `seed_next_inode_floor`, counter audit, `chunk_id_minter`, the static-endpoints client mode (`GrpcFanout` … `cluster_store_get`), `tokio_runtime` |
| `cli.rs:2762-3141` | `cli/s3_role.rs:3-382` | `cmd_s3`, `serve_s3_role`, `serve_s3_dispatch`, `compose_s3_gateway`, `parse_s3_chunk_size`, `check_s3_chunk_size`, `serve_s3` |
| `cli.rs:3143-3237` | `cli/put_get.rs:212-306` | `cluster_put`, `cluster_get` |
| `cli.rs:3239-3391` | `cli/mpu.rs:3-155` | `cmd_mpu`, `MPU_ABORT_FLAGS`, `cmd_mpu_abort`, `absolute_path`, `operator_abort_over_backend` |
| `cli.rs:3393-3496` | `cli/args.rs:17-123` | `StoreSpelling` + impl (brief seam `:3410`), `store_spelling`, `path_environment`, `shell_quoted` |
| `cli.rs:3498-3888` | `cli/mpu.rs:157-547` | `report_operator_abort` … `operator_expire_answer` (abort + expire bodies) |
| `cli.rs:3890-3969` | `cli/args.rs:125-204` | `VALUELESS_FLAGS`, `ParsedArgs` + impl (brief seam `:3909`) |
| `cli.rs:3973-5467` | `cli/tests.rs:1-1492` | the inline `mod tests` body, de-indented 4 spaces |
| `cli.rs:3971-3972`, `:5468` | `cli.rs:345-346` | `#[cfg(test)] mod tests {` … `}` → `#[cfg(test)] mod tests;` |

The separator lines between spans (`cli.rs:184, 301, 411, 600, 809, 943, 2133, 2154, 2199,
2280, 2290, 2322, 2761, 3142, 3238, 3392, 3497, 3889, 3970`) are blank; `split.py` asserts it,
and asserts every one of the 5,468 BASE lines is kept, moved, a separator or the test-module
shell exactly once.

Line counts after: `cli.rs` 346, `custodian_role.rs` 1,236, `tests.rs` 1,492, `mpu.rs` 547,
`store.rs` 440, `s3_role.rs` 382, `dserver_role.rs` 333, `put_get.rs` 306, `args.rs` 204,
`backend.rs` 176, `demo.rs` 33, `connector.rs` 22 — all under 2,500; no inline
`#[cfg(test)]` module remains in a production file.

### Grouping decisions

- **Seams as the brief names them.** Backend selection → `backend.rs`; the D-server connector
  → `connector.rs`; argument parsing (`StoreSpelling`, `ParsedArgs`) → `args.rs`; each
  subcommand's body → its own file (`put_get`, `dserver_role`, `custodian_role`, `s3_role`,
  `mpu`, `demo`).
- `StoreSpelling` sits in `args.rs` because the brief puts it under argument parsing. It is used
  only by `wyrd mpu`, so `mpu.rs` would also be a reasonable home. It renders the CLI words
  (`wyrd … --metadata-backend X --data-dir Y`), so it is the inverse of parsing, and I kept
  Plan's seam rather than overrule it.
- `parse_u64_flag` (`cli.rs:2281-2289`) → `args.rs`: a `ParsedArgs` helper shared by `d-server`
  and `custodian`. `parse_u64_list` / `parse_str_list` / `wall_clock_millis` are custodian-only,
  so they go to `custodian_role.rs`.
- The health-bind helpers (`cli.rs:185-300`) are `d-server` flag resolution, not backend
  selection, so they go to `dserver_role.rs`.
- `cli.rs:2323-2760` stays one block in `store.rs`. The static-endpoints comment at
  `cli.rs:2630-2645` says the cluster path reuses "`alloc_inode` + `chunk_id_minter`, above".
  Keeping the block together keeps that sentence true.
- `run` and its dispatch stay in `cli.rs` on purpose: `xtask/tests/readme_dev_section.rs:73-77`
  reads `crates/server/src/cli.rs` and asserts it contains `Some("demo")`.
- Module names avoid names that `cli.rs` already binds. `cli.rs:46` binds `s3`
  (`use wyrd_gateway_s3 as s3`), so `mod s3` would be an E0255. `cli.rs:41` binds `dserver`
  (`use crate::dserver::{self, …}`), so the same applies. A `cli::custodian` would also
  read as `crate::custodian`. Hence the `*_role` names for the three long-running roles.

### How names keep resolving (no edit inside moved code)

Each new production submodule starts with `use super::*;`. `cli.rs` re-imports each
submodule with a private glob (`use args::*;` …, `cli.rs:70-79`). The result: every moved item
is reached by exactly the bare name it had in the single file. This holds in the root, in every
sibling, and in `cli::tests`, whose own `use super::*;` (`cli.rs:3973`) is unchanged. So no moved
line needed a path rewrite, which Scope forbids. The public surface is re-exported explicitly
(`cli.rs:59-68`): all 17 `pub` items that moved, plus `run` which stayed, are still
`wyrd_server::cli::<name>`. `verify.py` checks all 18 mechanically, and the workspace's
external users compile and pass under `cargo xtask ci`: `crates/server/tests/*`,
`crates/validate/tests/payload_and_sizes.rs`, `lib.rs:209,323`, and `custodian.rs:115`
(`LEASE_TTL_MILLIS` stays in `cli.rs:115`).

Rejected alternative: explicit per-name imports instead of the ten private globs. They would
need one root import per crate-internal name reached across files — about 47 item names,
counted as the 62 `WIDEN` entries below minus 9 fields and 6 methods. Every name reached only by
`cli::tests` (18 of them) would then be an unused import in the non-test build, which
`warnings = "deny"` (root `Cargo.toml` `[workspace.lints.rust]`) turns into an error. Each of
those would need a `#[cfg(test)]` import line, and the feature-gated names (`open_tikv_meta`,
`open_fdb_meta`, `open_etcd_coordination`, `TIKV_PD_ENDPOINTS_ENV`) would each need a
`#[cfg(feature = …)]` attribute. Each sibling file would also need its own explicit import list.
That comes to roughly 60–80 non-moved `use` lines against 10 glob lines here, for no change in
what resolves. `clippy::wildcard_imports` is pedantic and off in this workspace (`clippy.all =
"deny"` only); clippy is green.

## Every non-moved hunk, with its reason

`git diff --color-moved=plain --color-moved-ws=allow-indentation-change c4644a2` shows
5,101 added and 5,085 removed lines as moved. The non-moved lines are exactly the ones below:
104 added and 71 removed, which I enumerated by classifying the ANSI move colours of that
output.

1. **`cli.rs:47-79` — the inserted block** (permitted: `mod` / `use` / `pub use`): a blank line,
   10 `mod` declarations, 4 `pub use` re-exports over 9 lines, and 10 private `use <mod>::*;`.
2. **`cli.rs:346` `mod tests;`** replaces `cli.rs:3972` `mod tests {` and `cli.rs:5468` `}`.
   The `#[cfg(test)]` at `cli.rs:3971` is kept as `cli.rs:345`.
3. **`use super::*;` + a blank line at the top of each of the ten production submodules**
   (permitted `use`). git colours these lines as moved because they match `cli.rs:3973`, but
   they are new lines.
4. **62 visibility widenings to `pub(super)`** (permitted: "visibility widened … on a moved item
   that its old module still reaches"). `pub(super)` is the narrowest restriction that works,
   because every reach is inside `cli`. None is `pub` or `pub(crate)`. Each was added only in
   answer to a compiler error, a lint, or a rustdoc regression:
   - *Reached by `run` in `cli.rs`*: `cmd_put` 635, `cmd_get` 746, `cmd_d_server` 819,
     `cmd_s3` 2770, `cmd_mpu` 3247, `cmd_demo` 2293.
   - *Reached by a sibling file*: `MetadataBackend::flag_value` 174 (args); `resolve_backend`
     302, `resolve_coordination_backend` 392 (put_get/custodian/mpu/s3, dserver/s3);
     `open_tikv_meta` 314, `open_fdb_meta` 342, `open_etcd_coordination` 404 (feature-gated
     arms in put_get/custodian/mpu/s3/dserver). The `tikv,etcd` and `fdb` builds reported the
     `tikv` and `etcd` ones. I added `open_fdb_meta` alongside: its `#[cfg(feature = "fdb")]`
     callers are in four other files, and the `fdb` build is green only with it.
     Further: `reaper_store_name` 1896 (mpu); `TIKV_PD_ENDPOINTS_ENV` 1913 (args, tikv arm, +tests);
     `GrpcDServerConnector` 2139 (custodian); `parse_u64_flag` 2282 (dserver, custodian);
     `open_local_chunks` 2325, `local_meta_redb_path` 2333, `open_local_meta_redb` 2339,
     `open_existing_local_meta_redb` 2359, `open_existing_local_meta_redb_for` 2371,
     `chunk_id_minter` 2621, `tokio_runtime` 2756 (put_get/custodian/mpu/s3);
     `absolute_path` 3348 (args); `StoreSpelling` 3400, `StoreSpelling::command` 3413,
     `store_spelling` 3433 (mpu); `ParsedArgs` 3904 and `parse` 3910, `parse_exact` 3940,
     `positional` 3962, `flag` 3966 (root and every subcommand file).
   - *Reached only by `cli::tests`* (E0425/E0616/E0451 in the test build): `default_health_bind`
     194, `binds_collide` 220, `dual_stack_overlap_risk` 245, `resolve_health_bind` 257,
     `parse_durability` 602, `restore_verdict` 1492 and fields `RestoreVerdict.lines` 1466 /
     `.needs_human` 1468, `NAMED_UNREADABLE_RECORDS` 1712, `reaper_one_shot_conflict` 1834,
     `tikv_store_name` 1922, `fdb_store_name` 1933, `compose_s3_gateway` 3041,
     `parse_s3_chunk_size` 3062, fields `StoreSpelling.backend` 3402 / `.data_dir` 3404 /
     `.environment` 3407 (tests construct the struct), `path_environment` 3483, `shell_quoted`
     3494, fields `AbortAudit.action` 3529 / `.epoch` 3531 / `.message` 3533,
     `operator_abort_audit` 3540, `operator_abort_answer` 3569, `operator_expire_audit` 3773,
     `operator_expire_answer` 3801, field `ParsedArgs.positionals` 3905.
   - *Forced by `private_interfaces`* (deny via `warnings = "deny"`): `struct RestoreVerdict`
     1462 and `struct AbortAudit` 3527. Widened functions return them.
   - *Forced by a moved doc link*: `open_no_fleet_meta` 1990. The doc of
     `open_existing_local_meta_redb_for` (`cli.rs:2368-2370`, now in `cli/store.rs`) links
     ``[`open_no_fleet_meta`]``. A private item in `custodian_role` is invisible to the glob, so
     the link broke: `cargo doc --document-private-items` gained `unresolved link to
     open_no_fleet_meta`. With the widening, rustdoc diagnostics are **identical to base** in
     both the public and the `--document-private-items` builds. Editing the doc comment is not
     permitted, so widening is the only in-Scope fix. If the human prefers the item stay
     private, the cost is one broken private-docs link and nothing else.
5. **8 rustfmt re-wraps**, forced by the target's `cargo fmt --all -- --check` gate
   (`xtask/src/main.rs:1671`). They change whitespace only, plus the trailing comma rustfmt adds
   when it goes vertical. `verify.py` proves this: each such file is identical to the
   BASE spans once whitespace is removed and `,)`→`)`. String literals are untouched.
   - Widening pushed four signatures past 100 columns, so rustfmt wrapped them:
     `parse_u64_flag` (`cli.rs:2282` → `cli/args.rs:4-8`), `store_spelling` (`cli.rs:3433` →
     `cli/args.rs:57-60`), `resolve_coordination_backend` (`cli.rs:392` →
     `cli/backend.rs:155-157`), `open_etcd_coordination` (`cli.rs:404` →
     `cli/backend.rs:169-170`).
   - The 4-space dedent let four test statements fit on fewer lines, so rustfmt joined them:
     `cli.rs:4066-4067` → `cli/tests.rs:94`, `cli.rs:4113-4114` → `cli/tests.rs:140-141`,
     `cli.rs:4297-4298` → `cli/tests.rs:324`, `cli.rs:5441-5442` → `cli/tests.rs:1467`.
6. **The test body's 4-space dedent** (`cli.rs:3973-5467` → `cli/tests.rs`). rustfmt requires it
   for a file module, and `--color-moved-ws=allow-indentation-change` treats it as moved. I
   checked first that no string literal in that span continues across a newline without a
   trailing `\`, so the dedent cannot change a literal's value.

There are no renames, signature changes, reordering inside a block, comment edits or fixes.

## Replay (for Check)

From a wyrd checkout that has `c4644a2`:

```sh
python3 split.py            # rewrites crates/server/src/cli.rs + crates/server/src/cli/*.rs from c4644a2
cargo fmt --all             # the 8 re-wraps above; nothing else changes
git add -N crates/server/src/cli/ && git diff c4644a2 -- crates/server/src/cli.rs crates/server/src/cli/
python3 verify.py <dir-with-split.py>                         # EXACT/FMT per file + public-path check
python3 structure_check.py <tree-root>                        # the success criterion's line limits
```

I ran this replay in the worktree, and the regenerated diff is byte-identical to `patch.diff`.
`patch.diff` also `git apply`s cleanly onto a pristine `git archive c4644a2` export, and
reproduces the worktree's `crates/server/src` exactly (`diff -r` clean).

### split.py

```python
#!/usr/bin/env python3
"""Mechanical, replayable split of crates/server/src/cli.rs (getwyrd/wyrd#1142).

Run from the wyrd checkout root:  python3 split.py
It reads cli.rs at BASE (git show), never the working tree, and writes
crates/server/src/cli.rs + crates/server/src/cli/*.rs. Every moved line is an
exact copy of a BASE line span; the only edits are:
  * `use super::*;` at the top of each new submodule,
  * the `mod` / `use` / `pub use` block inserted into cli.rs,
  * `#[cfg(test)] mod tests;` replacing the inline test module,
  * `pub(super) ` inserted after the leading whitespace of the WIDEN lines,
  * the inline test module's body de-indented by exactly 4 spaces.
"""
import os
import subprocess

BASE = "c4644a2"
SRC = "crates/server/src/cli.rs"
OUT_DIR = "crates/server/src/cli"

src = subprocess.run(
    ["git", "show", f"{BASE}:{SRC}"], check=True, capture_output=True, text=True
).stdout
assert src.endswith("\n")
lines = src[:-1].split("\n")  # lines[n-1] is BASE line n
assert len(lines) == 5468, len(lines)


def L(n):
    return lines[n - 1]


# --- visibility widenings: BASE line -> expected text prefix (after indentation) ---
# Each line gets `pub(super) ` inserted after its leading whitespace. Only items (and
# fields/methods) that code left in another module of `cli` still reaches are listed.
WIDEN = {
    # filled in from the compiler's privacy errors; see build-notes.md
    174: "fn flag_value",
    194: "fn default_health_bind",
    220: "fn binds_collide",
    245: "fn dual_stack_overlap_risk",
    257: "fn resolve_health_bind",
    302: "fn resolve_backend",
    314: "async fn open_tikv_meta",
    342: "async fn open_fdb_meta",
    392: "fn resolve_coordination_backend",
    404: "async fn open_etcd_coordination",
    602: "fn parse_durability",
    635: "fn cmd_put",
    746: "fn cmd_get",
    819: "fn cmd_d_server",
    1462: "struct RestoreVerdict",
    1466: "lines:",
    1468: "needs_human:",
    1492: "fn restore_verdict",
    1712: "const NAMED_UNREADABLE_RECORDS",
    1834: "fn reaper_one_shot_conflict",
    1896: "fn reaper_store_name",
    1913: "const TIKV_PD_ENDPOINTS_ENV",
    1922: "fn tikv_store_name",
    1933: "fn fdb_store_name",
    1990: "async fn open_no_fleet_meta",
    2139: "struct GrpcDServerConnector",
    2282: "fn parse_u64_flag",
    2293: "fn cmd_demo",
    2325: "fn open_local_chunks",
    2333: "fn local_meta_redb_path",
    2339: "fn open_local_meta_redb",
    2359: "fn open_existing_local_meta_redb",
    2371: "fn open_existing_local_meta_redb_for",
    2621: "fn chunk_id_minter",
    2756: "fn tokio_runtime",
    2770: "fn cmd_s3",
    3041: "fn compose_s3_gateway",
    3062: "fn parse_s3_chunk_size",
    3247: "fn cmd_mpu",
    3348: "fn absolute_path",
    3400: "struct StoreSpelling",
    3402: "backend:",
    3404: "data_dir:",
    3407: "environment:",
    3413: "fn command",
    3433: "fn store_spelling",
    3483: "fn path_environment",
    3494: "fn shell_quoted",
    3527: "struct AbortAudit",
    3529: "action:",
    3531: "epoch:",
    3533: "message:",
    3540: "fn operator_abort_audit",
    3569: "fn operator_abort_answer",
    3773: "fn operator_expire_audit",
    3801: "fn operator_expire_answer",
    3904: "struct ParsedArgs",
    3905: "positionals:",
    3910: "fn parse",
    3940: "fn parse_exact",
    3962: "fn positional",
    3966: "fn flag",
}

for n, expect in WIDEN.items():
    line = L(n)
    body = line.lstrip(" ")
    indent = line[: len(line) - len(body)]
    assert body.startswith(expect), (n, line, expect)
    lines[n - 1] = f"{indent}pub(super) {body}"

# --- every gap between spans must be a blank separator line ---
SEPARATORS = [184, 301, 411, 600, 809, 943, 2133, 2154, 2199, 2280, 2290, 2322,
              2761, 3142, 3238, 3392, 3497, 3889, 3970]
for n in SEPARATORS:
    assert L(n) == "", (n, L(n))
assert L(3971) == "#[cfg(test)]" and L(3972) == "mod tests {" and L(5468) == "}"

# --- destination -> ordered BASE spans (inclusive) ---
MODULES = {
    "backend.rs": [(123, 183), (302, 410)],
    "dserver_role.rs": [(185, 300), (810, 942), (2200, 2279)],
    "put_get.rs": [(601, 808), (3143, 3237)],
    "custodian_role.rs": [(944, 2132), (2155, 2198)],
    "connector.rs": [(2134, 2153)],
    "args.rs": [(2281, 2289), (3393, 3496), (3890, 3969)],
    "demo.rs": [(2291, 2321)],
    "store.rs": [(2323, 2760)],
    "s3_role.rs": [(2762, 3141)],
    "mpu.rs": [(3239, 3391), (3498, 3888)],
}
ROOT_KEEP = [(1, 46), (47, 122), (412, 599)]
TESTS_BODY = (3973, 5467)

# coverage: every BASE line is kept, moved, a separator, or the test-module shell
covered = set(SEPARATORS) | {3971, 3972, 5468}
for spans in list(MODULES.values()) + [ROOT_KEEP, [TESTS_BODY]]:
    for a, b in spans:
        r = set(range(a, b + 1))
        assert not (covered & r), (a, b)
        covered |= r
assert covered == set(range(1, 5469))


def span(a, b):
    return lines[a - 1 : b]


os.makedirs(OUT_DIR, exist_ok=True)
for name, spans in MODULES.items():
    out = ["use super::*;", ""]
    for i, (a, b) in enumerate(spans):
        if i:
            out.append("")
        out.extend(span(a, b))
    with open(os.path.join(OUT_DIR, name), "w") as f:
        f.write("\n".join(out) + "\n")

tests = []
for line in span(*TESTS_BODY):
    if line == "":
        tests.append(line)
    else:
        assert line.startswith("    "), line
        tests.append(line[4:])
with open(os.path.join(OUT_DIR, "tests.rs"), "w") as f:
    f.write("\n".join(tests) + "\n")

ROOT_DECLS = [
    "",
    "mod args;",
    "mod backend;",
    "mod connector;",
    "mod custodian_role;",
    "mod demo;",
    "mod dserver_role;",
    "mod mpu;",
    "mod put_get;",
    "mod s3_role;",
    "mod store;",
    "",
    "pub use backend::{CoordinationBackend, MetadataBackend};",
    "pub use custodian_role::{",
    "    cmd_custodian, require_aligned_topology, run_reaper_once_over_backend,",
    "    run_reconstruction_over_backend, run_restore_reconcile_over_backend,",
    "};",
    "pub use s3_role::{serve_s3, serve_s3_role};",
    "pub use store::{",
    "    alloc_inode, cluster_store_get, cluster_store_put, connect_fanout, open_cluster_meta,",
    "    parse_endpoints, seed_next_inode_floor, GrpcFanout,",
    "};",
    "",
    "use args::*;",
    "use backend::*;",
    "use connector::*;",
    "use custodian_role::*;",
    "use demo::*;",
    "use dserver_role::*;",
    "use mpu::*;",
    "use put_get::*;",
    "use s3_role::*;",
    "use store::*;",
]
root = span(1, 46) + ROOT_DECLS + span(47, 122) + span(412, 599)
root += ["", "#[cfg(test)]", "mod tests;"]
with open(SRC, "w") as f:
    f.write("\n".join(root) + "\n")
```

### verify.py (output: 9 files EXACT, `args.rs`/`backend.rs`/`tests.rs` FMT with exactly the 8 hunks above, 18/18 public items nameable)

```python
#!/usr/bin/env python3
"""Independent check of the split. Run from the wyrd checkout root after split.py + cargo fmt:
    python3 verify.py <dir holding split.py>

Rebuilds each destination file's expected text from the BASE line spans in split.py
(MODULES / ROOT_KEEP / TESTS_BODY), with ONLY the permitted edits applied
(`use super::*;` header, `pub(super) ` prefixes, the root `mod`/`use` block, the 4-space
test dedent) — then compares with the file on disk:
  * EXACT   — byte-identical to the expectation;
  * FMT     — differs only where rustfmt (the target's `cargo fmt --check` gate) re-wrapped
              a line: identical once whitespace is removed and a formatter-inserted trailing
              comma before `)` is dropped. Every such hunk is printed, so none hides;
  * BAD     — anything else.
It also checks that every `pub` item of BASE cli.rs is still nameable at `cli::<name>`."""
import difflib
import re
import subprocess
import sys

BASE = "c4644a2"
base = subprocess.run(["git", "show", f"{BASE}:crates/server/src/cli.rs"],
                      check=True, capture_output=True, text=True).stdout[:-1].split("\n")
txt = open(sys.argv[1] + "/split.py").read()
MODULES = eval(re.search(r"MODULES = (\{.*?\n\})", txt, re.S).group(1))
WIDEN = eval(re.search(r"WIDEN = (\{.*?\n\})", txt, re.S).group(1))

lines = list(base)
for n, expect in WIDEN.items():
    body = lines[n - 1].lstrip(" ")
    assert body.startswith(expect), (n, expect)
    lines[n - 1] = lines[n - 1][: len(lines[n - 1]) - len(body)] + "pub(super) " + body


def spans(sp):
    out = []
    for i, (a, b) in enumerate(sp):
        if i:
            out.append("")
        out.extend(lines[a - 1:b])
    return out


def norm(s):
    s = re.sub(r"\s+", "", s)
    return s.replace(",)", ")")


ok = True


def check(name, actual, expected):
    global ok
    if actual == expected:
        print(f"EXACT {name}")
        return
    if norm(actual) == norm(expected):
        print(f"FMT   {name}  (rustfmt re-wrap only; hunks follow)")
        for d in difflib.unified_diff(expected.split("\n"), actual.split("\n"),
                                      "expected", "on-disk", lineterm="", n=0):
            if not d.startswith(("---", "+++")):
                print("      " + d)
        return
    ok = False
    print(f"BAD   {name}")


for name, sp in MODULES.items():
    expected = "\n".join(["use super::*;", ""] + spans(sp)) + "\n"
    check(f"cli/{name}", open(f"crates/server/src/cli/{name}").read(), expected)

expected_tests = "\n".join(l[4:] if l else l for l in base[3972:5467]) + "\n"
check("cli/tests.rs", open("crates/server/src/cli/tests.rs").read(), expected_tests)

root = open("crates/server/src/cli.rs").read()
decl = re.search(r"\nmod args;\n.*?\nuse store::\*;\n", root, re.S).group(0)
expected_root = "\n".join(lines[0:46]) + "\n" + decl + "\n".join(lines[46:122] + lines[411:599])
expected_root += "\n\n#[cfg(test)]\nmod tests;\n"
check("cli.rs", root, expected_root)
print("root insert block (the only new lines in cli.rs):" + decl.rstrip("\n").replace("\n", "\n      "))

pubs = [re.match(r"pub (?:async )?(?:fn|enum|struct|type|const) (\w+)", l).group(1)
        for l in base[:3970] if re.match(r"pub (?:async )?(?:fn|enum|struct|type|const) ", l)]
reexported = set(re.findall(r"\w+", " ".join(re.findall(r"pub use \w+::(\{[^}]*\}|\w+);", root))))
own = set(re.findall(r"^pub (?:async )?(?:fn|enum|struct|type|const) (\w+)", root, re.M))
missing = [p for p in pubs if p not in reexported | own]
print(f"public items in BASE cli.rs: {len(pubs)}; not nameable at cli::<name> now: {missing}")
ok &= not missing
sys.exit(0 if ok else 1)
```

### structure_check.py

```python
#!/usr/bin/env python3
"""Success-criterion structure check for #1142, over a tree root given as argv[1]:
no file in crates/server/src/cli* over 2,500 lines, and no inline #[cfg(test)] module
over 300 lines in a production file (tests.rs, a file-backed test module, is not one)."""
import glob, os, re, sys
root = sys.argv[1]
files = sorted(glob.glob(f"{root}/crates/server/src/cli.rs") + glob.glob(f"{root}/crates/server/src/cli/*.rs"))
bad = []
for f in files:
    lines = open(f).read().split("\n")[:-1]
    rel = os.path.relpath(f, root)
    if len(lines) > 2500:
        bad.append(f"{rel}: {len(lines)} lines > 2500")
    print(f"{len(lines):6} {rel}")
    if rel.endswith("cli/tests.rs"):
        continue
    for i, l in enumerate(lines):
        if l.strip() == "#[cfg(test)]" and i + 1 < len(lines) and re.match(r"\s*mod \w+ \{", lines[i + 1]):
            depth, j = 0, i + 1
            while True:
                depth += lines[j].count("{") - lines[j].count("}")
                if depth == 0:
                    break
                j += 1
            n = j - i + 1
            if n > 300:
                bad.append(f"{rel}:{i+1}: inline #[cfg(test)] module of {n} lines > 300")
print("\n".join(bad) or "OK: every cli* file <= 2500 lines; no inline test module > 300 lines")
sys.exit(1 if bad else 0)
```

## Evidence

- **`cargo xtask ci` via the project runner** (`./engine/xtask.sh ci`, `PDCA_WORKTREE` = this
  worktree) ended with **`xtask ci: all checks passed`, exit 0**. That covers typos, docs
  lint/render, guards, `fmt --check`, workspace clippy/build/test, machete, deny, conformance,
  statics, deploy-guard and DST.
- **Same tests, same names, new location.** The gate ran 36 `cli::tests::*` tests, all `ok`. That
  name set is identical to the 36 non-feature-gated `#[test]` fns in the base inline module
  (`LC_ALL=C sort` + `diff`). The base module has 40 test attributes and so does `cli/tests.rs`.
  Four are `#[cfg(feature)]`-gated and never run in the default gate, so I ran them under their
  features, wrapped in `timeout`:
  - `cargo test -p wyrd-server --features tikv,etcd --lib cli::tests` — 38 passed, including
    `the_tikv_arm_names_…` and `the_tikv_spelling_carries_…`;
  - `cargo test -p wyrd-server --features fdb --lib cli::tests` — 38 passed, including
    `the_fdb_arm_names_…` and `the_fdb_spelling_carries_…` (libfdb_c is installed).
- **Feature-gated arms compile.** `cargo clippy -p wyrd-server --features tikv,etcd --tests` and
  `--features fdb --tests` are both clean. These are `xtask::feature_gated_checks`' rows
  (`xtask/src/lib.rs:81-138`), which the default gate skips unless the toolchain env vars are set.
  `cargo check --features fdb --tests` is also clean.
- **rustdoc**: `cargo doc -p wyrd-server --no-deps`, with and without
  `--document-private-items`, gives diagnostics **identical** to base. Base already fails `cargo
  doc` on pre-existing errors (e.g. `lib.rs:9` ``[`s3`]``, the cfg'd-out `open_tikv_meta` link,
  `private_intra_doc_links` on `cmd_custodian`). That is out of Scope and unchanged here.
- **Structure (success criterion)**: `structure_check.py` on base exits 1 with
  `cli.rs: 5468 lines > 2500` and `cli.rs:3971: inline #[cfg(test)] module of 1498 lines > 300`.
  On the patched tree it exits 0, and the largest file is 1,492 lines.

## Refute-your-own-test

- **(a) Genuine red?** Yes, for what this cycle can make red. The brief's verification posture is
  (a) net-new structure: a move-only refactor has no failing assertion to flip. The red→green is
  the success criterion's structural check. With the fix reverted (base `c4644a2`),
  `structure_check.py` exits **1**: 5,468 lines, and a 1,498-line inline test module at
  `cli.rs:3971`. With the patch it exits **0**. The named test file `cli/tests.rs` is the
  regression net, not a red test. With the fix reverted it does not exist, and the same 36 tests
  run green inline under the same `cli::tests::` names. That is the no-behaviour-change
  invariant, and by design it is not a red.
- **(b) Production path?** Yes. `cli/tests.rs` is the real `cli::tests` module. Its `use super::*;`
  reaches the moved production items themselves: `resolve_health_bind` in `dserver_role.rs`,
  `restore_verdict` in `custodian_role.rs`, `ParsedArgs::parse` in `args.rs`, `store_spelling`,
  `operator_*_answer` and so on. Nothing is copied or mocked. The `pub use` re-exports are driven
  by the crate's integration tests through `wyrd_server::cli::{…}`
  (`crates/server/tests/backend_selection.rs:23`, `custodian_day_one.rs:68`,
  `closed_write_path.rs:65`, `s3_gateway_cluster.rs:41`, `gateway_cluster.rs:31`, …) and by
  `crates/validate/tests/payload_and_sizes.rs:35`, all of which the gate compiled and ran.
- **(c) Fixture includes the fault?** Yes. The structure check globs the real
  `crates/server/src/cli.rs` and `cli/*.rs` of each tree, not a curated list. The
  broken-public-path risk was exercised by building the whole workspace (every external user).
  The broken-feature-arm risk was exercised by compiling and testing with the real `tikv,etcd`
  and `fdb` features, not by reading the code.

## Out of Scope — for the human

- **Positional prose that the move made stale.** Scope forbids comment rewrites, so these are
  left verbatim:
  - "Pure; unit-tested below." at `cli/dserver_role.rs:11, 37, 62, 74` (`cli.rs:193, 219,
    244, 256`). The tests are now in `cli/tests.rs`.
  - "(`restore_needs_human_agrees_with_every_paragraph_it_prints` below)" and "the test below
    pins …" at `cli/custodian_role.rs:534-535, 540` (`cli.rs:1475-1476, 1481`).
  - "(see NOW_MILLIS above)" at `cli/put_get.rs:120` and `cli/store.rs:408` (`cli.rs:718,
    2728`). `NOW_MILLIS` stays in `cli.rs:114`.

  The other "above"/"below" references are still true within their file. A one-line-each
  touch-up is a natural follow-up, or an in-PR permitted edit if the human widens Scope.
- **Pre-existing doc oddity, preserved.** `cli.rs:185-186` ("Resolve the metadata backend from
  config: …") is the orphaned doc of `resolve_backend` (`cli.rs:302`). It is glued onto
  `default_health_bind`'s doc block, and it moves with that block to `cli/dserver_role.rs:3-4`.
  Fixing it would be a comment move, which Scope does not permit.
- **Line-number citations elsewhere** (e.g. `.github/workflows/fdb-image.yml:88`
  "`crates/server/src/cli.rs:277-278`", `crates/core/src/read.rs:325` "`cli.rs:110`",
  `lib.rs:190,207,320`). These were already stale before this patch, and the patch cannot touch
  files outside `cli.rs` / `cli/`. The CI path filters are `crates/server/**`
  (`fdb-conformance.yml:43`, `fdb-image.yml:40`), so they still cover the new files.

## Self-review against the AGENTS.md rubric

No clock read is added: `wall_clock_millis` moves with its `#[allow(clippy::disallowed_methods)]`
and its clock comment. No trait seam or dependency direction changes, no crate is added (so no
`forbid(unsafe_code)` is owed), and no `static` is added (the statics gate is green). No port,
API operation, RPC, CLI flag or persisted field changes, so no architecture-doc update is owed.
No recurring-defect surface is behaviourally touched, and no workflow is edited.

No NEEDS-HUMAN external dependency: `protoc`, the FDB headers / `libfdb_c` and the cached
`tikv-client` tree were all present, so the feature rows were really compiled and run.
