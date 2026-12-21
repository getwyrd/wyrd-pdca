# #1245 build notes — CLI chunk ids leave the inode (iteration 2)

Base: getwyrd/wyrd `origin/main` @ `41ef9cf12734018c5144e8cab2eaa8813e52ebb4` (worktree
`$PDCA_WORKTREE` was clean at that commit). Line numbers below are on that base unless marked
"patched".

## What the patch does

Both CLI `put` paths now mint chunk ids through the gateway's `ChunkIds` (ADR-0019), one fresh
minter per write, so the inode id a write is handed plays no part in its chunk ids.

| Change | Base location |
|---|---|
| `local_store_put`: `chunk_id_minter(inode_id)` → `crate::ChunkIds::new()`, closure `\|\| chunk_ids.mint()` | `crates/server/src/cli/put_get.rs:108`, `:126` |
| `local_store_put` made `pub` (was private) | `put_get.rs:99` |
| re-export `pub use put_get::local_store_put;` | `crates/server/src/cli.rs:64` (inserted before) |
| `cluster_store_put`: same minter swap | `crates/server/src/cli/store.rs:396`, `:414` |
| `chunk_id_minter` deleted | `store.rs:299-308` |
| its unit test deleted | `crates/server/src/cli/tests.rs:459-472` |
| its mutants exclusion deleted | `.cargo/mutants.toml:31-34` |
| `ChunkId` import dropped (now unused) | `cli.rs:36-38` |
| docs: `seed_next_inode_floor` (two paragraphs named `chunk_id_minter`) | `store.rs:163-171`, `:175-179` |
| docs: static-endpoints section note | `store.rs:319-320` |
| docs: `cluster_store_put` | `store.rs:382-383` |
| docs: `ChunkIds` and `random_chunk_epoch` | `crates/server/src/lib.rs:480`, `:488`, `:515`, `:522` |
| docs: `high_water_marks` | `crates/core/src/metadata/ops.rs:686-688` |
| docs: totality test | `crates/core/src/metadata/segmented_shape_invariants.rs:744-745` |
| carry-forward: module doc | `crates/server/tests/gateway_cluster.rs:21-23` |
| carry-forward: `Writer::LocalPut` calls the real `local_store_put` | `crates/server/tests/s3_bucket_delete.rs:900-929` (+ imports `:70`, `:78`, `:83`; dead consts `:137-140`; docs `:22-23`, `:722`) |
| new test | `crates/server/tests/cli_chunk_ids_leave_the_inode.rs` |

`git grep chunk_id_minter` is empty after the patch. No new persisted key namespace or record
kind, and the write phases (intent → fragments → commit, `crates/core/src/write.rs`) are
untouched — the STOP rule does not trigger. ADR-0019's scheme is unchanged; I only call it.

The peer callsite the brief cites (`lib.rs:494-522`, `ChunkIds::new` / `mint`) is what both CLI
paths now use. `ChunkIds` is crate-private and the CLI is a child module, so no visibility
change was needed for it.

## Carry-forward from iteration 1 — how each item is addressed

1. **T2 size (37,999 B vs the brief's "under 25 KB").** Now **31,648 B**, down 6.4 KB. I cut the
   doc rewrites to the lines that actually named the old scheme (lib.rs went 3.2 KB → 2.3 KB,
   store.rs 6.6 → 5.4 KB), dropped a doc sentence on `local_store_put`, and tightened the test
   (14.3 KB → 11.7 KB in diff form). It is still over 25 KB, and I don't think 25 KB was
   reachable for this scope. Per-file diff bytes:

   | File | Bytes | Why it is in the patch |
   |---|---|---|
   | new test | 11,745 | brief: legs A–D + the local leg |
   | `store.rs` | 5,406 | brief: call site, deleted minter, 3 docs that named it |
   | `s3_bucket_delete.rs` | 4,564 | carry-forward finding (test fidelity) |
   | `lib.rs` | 2,292 | brief: `ChunkIds` docs |
   | `ops.rs` | 1,353 | brief |
   | `segmented_shape_invariants.rs` | 1,293 | brief |
   | `put_get.rs` | 1,264 | brief: call site (+ `pub`) |
   | `cli.rs` | 1,138 | unused-import removal (warnings are errors) + re-export |
   | `cli/tests.rs` | 1,016 | brief: deleted test |
   | `gateway_cluster.rs` | 971 | carry-forward finding |
   | `mutants.toml` | 606 | brief |

   The brief-scoped files alone total 26.1 KB (everything except `s3_bucket_delete.rs` and
   `gateway_cluster.rs`), already over 25 KB with standard 3-line diff context. The two
   carry-forward files add 5.5 KB. I did not shrink diff context (`-U1`) to game the number.
   The one remaining cut I could make is item 2's cheaper option (−~3.3 KB, see "Ruled out"),
   which still would not reach 25 KB and would keep a second minting scheme in test code. So
   **the human should either accept ~31.6 KB or say which leg/doc to drop.**

2. **`s3_bucket_delete.rs` kept a byte-for-byte copy of the old minter** (base `:900-929`). The
   `Writer::LocalPut` arm now calls the production `wyrd_server::cli::local_store_put`, mapping
   its `Ok(ExitCode::SUCCESS)` / `Ok(ExitCode::FAILURE)` (its answer to `Conflict`,
   `put_get.rs:140-142`) to the arm's committed/not-committed bool. That needed
   `local_store_put` to be public (re-exported beside `cluster_store_put`, which is public for the
   same reason). The stale `put_get.rs:99-120` / `:109` cites and the now-unused
   `CLI_NOW_MILLIS` / `CLI_LEASE_TTL_MILLIS` consts, `alloc_inode` / `write` / `ChunkId` imports
   are gone with it.

3. **`gateway_cluster.rs:20-23` said "inode-derived chunk ids".** Corrected to "chunk ids from a
   random-epoch minter, ADR-0019". `git grep -n "inode-derived"` now finds nothing in `crates/`.

4. **C4-diff-cov 25% (2 of 8): `put_get.rs:104,113,131` missed.** The gate runs only
   `-p wyrd-server --test cli_chunk_ids_leave_the_inode` for the server crate, so the
   iteration-1 local leg (a unit test in `cli/tests.rs`) never executed `local_store_put`. The
   local leg now lives in the named test file as `leg_l_…` and drives `local_store_put` from
   argv through the public `wyrd_server::cli::run` (`cli.rs:159` → `cmd_put` →
   `put_get.rs:79` → `local_store_put`). So every changed code line in `put_get.rs` and
   `store.rs` is executed by the named test. The three "missed" lines iteration 1 reported in
   `segmented_shape_invariants.rs:743-745` are doc-comment lines; the stored
   `coverage/lcov.info` has no `DA:` record for them (only `DA:732`, `DA:751`), and the gate
   treats a line with no `DA:` as unscored, so I could not reproduce why they scored as missed.
   If they show up again it is a measurement quirk, not unexecuted code: this patch changes only
   doc text in `wyrd-core`.

## Deviation from the brief, and why

The brief says the `local_store_put` leg "is a unit test that can see it" (in `put_get.rs` or
`cli/tests.rs`). I put it in the integration test instead, reached through `cli::run`, which
**is public on the base**. Reasons: (1) a unit test cannot satisfy the C4-diff-cov gate (item 4
above); (2) going through `cli::run` keeps the base build compiling, so the leg's red on base is
an assertion failure as the brief's Falsifiability requires — calling the newly-public
`local_store_put` directly would make it a build error on base; (3) it drives more of the real
path (argv parsing, backend selection, `open_local_meta_redb`, `open_local_chunks`). The deleted
minter test is replaced by this leg. The test module doc says (L) goes through `cli::run`.

## Red → green

Run with `timeout 1800 cargo test -p wyrd-server --test cli_chunk_ids_leave_the_inode` in the
worktree (bounded; there is no single-test subcommand in `cargo xtask`, and `run-verify.sh`
works in the shared `../wyrd-verify` worktree that Check uses).

- **GREEN (patched):** `5 passed; 0 failed`.
- **RED (base `41ef9cf`, production reverted, new test kept):** `0 passed; 5 failed`, all
  assertion failures, no build error:
  - (A) `leg_a_absent_counter…` and (B) `leg_b_stale_counter…`: "`a` must read back its own
    bytes; it read Ok(Some(3000))" — 3000 bytes that are not `a`'s (`b`'s fragments replaced
    them).
  - (C) `leg_c_deleted_id…`: "c re-minted the deleted a's chunk ids [10000000000000000,
    10000000000000001, 10000000000000002]" — `(1 << 64) | seq`, all three of `a`'s chunks.
  - (D) `leg_d_two_writers…`: W1 returned `Committed` and W2 `Conflict` (both assertions passed),
    then "`w1` must read back its own bytes; it read Ok(Some(3000))" — W1's acknowledged bytes
    lost.
  - (L) `leg_l_local_put…`: "`a` must read back its own bytes; it read Ok(Some(3000))".

## Refuting my own test

- **(a) Genuine red?** Yes. I reverted every non-test file to base (`git checkout -- .cargo
  crates/core crates/server/src crates/server/tests/s3_bucket_delete.rs
  crates/server/tests/gateway_cluster.rs`), kept the new test, and ran it: 5 of 5 failed on
  assertions (above). Re-applying `patch.diff` reproduced the identical diff (`cmp` clean) and
  5 of 5 passed.
- **(b) Production path?** Yes. Legs A–D call `wyrd_server::cli::cluster_store_put` /
  `cluster_store_get` (the production functions, `store.rs:387`, `:423`); leg L calls
  `wyrd_server::cli::run` with real argv, which runs `local_store_put`. The only test-side
  `MetadataStore` is leg D's `Gated`, which forwards every call to the real on-disk
  `RedbMetadataStore` and only *delays* the one create commit it matches by content (the batch
  that puts `dirent_key(ROOT, key)`), reporting the `inode:` id that batch puts. It never changes
  a batch or an answer.
- **(c) Fixture includes the fault?** Yes. A/B actually damage `meta:next_inode` (delete it / set
  it to `a`'s id) so the allocator really hands out a live id; C really unlinks `a`, checks the
  orphan ledger names exactly `a`'s chunks, and checks `c` really took `a`'s id; D asserts W2
  was handed W1's id (`w2_id == id`) and that both holds were reached before releasing W1 then
  W2 in the order that is red on base; L deletes the counter between two real CLI runs. Every
  object is 3000 bytes over 1 KiB chunks with rs(2,1): three chunks of three fragments
  (`chunk_ids_of` asserts more than one chunk). Payloads differ at every byte, so a swapped
  fragment shows as wrong bytes, not just a decode error.

## Gates

- `cargo fmt --all -- --check`: clean.
- `typos`: clean (first `cargo xtask ci` run; brief's external dependency is present).
- First `cargo xtask ci` run: clippy found two issues in the new test (`clippy::precedence` on
  `(i % 251) as u8 ^ seed * 37`, `clippy::type_complexity` on the hold map); both fixed
  (`^ (seed * 37)`, a `type Hold`). That run then hung in
  `crates/server/tests/request_capacity_planes.rs` (4 tests idle >10 min on established loopback
  sockets, 0% CPU). That test does not touch the CLI put paths. Run alone, it passes 7/7 in
  0.25 s both on base and with the patch, and it passed in iteration 1's Check gate, so I treat
  it as a timing flake under load, not a regression. I stopped that run (my own processes only).
- Second `cargo xtask ci` run (`./engine/xtask.sh ci`, the project's gate runner, under
  `timeout 3000`) on the exact tree `patch.diff` describes (`git diff | cmp` clean):
  **`xtask ci: all checks passed`, exit 0.** typos, docs lint + render, fmt, clippy
  (`--workspace --all-targets`), build, every test binary (256 `test result: ok`, 0 FAILED —
  including `cli_chunk_ids_leave_the_inode` 5/5, `s3_bucket_delete` 30/30, `gateway_cluster`
  1/1, `request_capacity_planes` 7/7), and `cargo deny` (advisories, bans, licenses, sources;
  default and all-features) all green.

## Ruled out

- **Random-epoch closure in `s3_bucket_delete.rs`** instead of calling `local_store_put`
  (the review's first option). Cost: ~1.2 KB of diff vs 4.6 KB now, so about −3.3 KB. Rejected:
  it keeps a copy of the local-put composition *and* a second hand-written minter in test code,
  which is the exact thing the finding objected to ("the scheme lives on under a different
  spelling"), and `ChunkIds` is crate-private, so the copy would need its own entropy source.
  Calling production removes the copy entirely.
- **Local leg as a unit test** (the brief's wording): leaves `put_get.rs` unexecuted by the
  named test, which is what failed C4-diff-cov in iteration 1.
- **Calling `local_store_put` directly from the new test**: red on base would be a compile error
  (the function was private), which the brief rules out.
- **`git diff -U1`** to get under 25 KB: same change, less context for the reviewer; that is
  gaming the measure, not meeting the budget.
