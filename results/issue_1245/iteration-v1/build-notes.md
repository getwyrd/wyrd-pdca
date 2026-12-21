# Build notes — #1245 cli: chunk ids leave the inode (687.1)

Base: getwyrd/wyrd `origin/main` @ `41ef9cf` (the cycle worktree's HEAD). All `path:line`
citations below are post-patch lines on that base unless marked "base".

## What changed

- **Both CLI `put` paths mint through `ChunkIds`.**
  - `crates/server/src/cli/store.rs:388` — `cluster_store_put` builds `crate::ChunkIds::new()`
    and passes `|| chunk_ids.mint()` as `write_new_object`'s `next_id` (`store.rs:406`).
    Base: `let next_id = chunk_id_minter(inode_id);` at `store.rs:396` (base).
  - `crates/server/src/cli/put_get.rs:113` / `:131` — the same for `local_store_put`.
    Base: `put_get.rs:108` (base).
  - Mirrors the gateway peer the brief cites: `ChunkIds` at `crates/server/src/lib.rs:499-519`
    (`new`, `mint`). `ChunkIds` is a crate-root private item; `cli` is a child module of the
    crate root, so `crate::ChunkIds` is visible without any visibility change (as the brief said).
- **`chunk_id_minter` deleted** (base `store.rs:299-308`) together with its unit test (base
  `cli/tests.rs:459-472`) and its mutants exclusion (base `.cargo/mutants.toml:31-34`).
  `git grep chunk_id_minter` is empty. With it gone, `ChunkId` is unused in `cli`, so it drops
  out of the `wyrd_traits` import (`crates/server/src/cli.rs:36`) — `-D warnings` fails the
  build otherwise.
- **`local_store_put` is `pub(super)`** (`put_get.rs:104`), the visibility the brief named, so
  the unit test in `cli/tests.rs` can call it. `cli.rs` already glob-imports `put_get::*`.
- **Docs corrected** (every place that described inode-derived chunk ids):
  - `crates/server/src/lib.rs:480-498` (`ChunkIds`) and `:521-528` (`random_chunk_epoch`):
    no more "the cluster path's `(inode << 64) | seq` ids"; states that every write path in the
    crate mints through `ChunkIds`, and that cross-minter disjointness is ADR-0019's
    probabilistic assumption (brief: must not claim collision-proof). "within a process" became
    "within a minter", because the CLI now builds one minter per write.
  - `crates/server/src/cli/store.rs:294-312` — the "Static-endpoints gateway client mode"
    section note (base `:310-325`).
  - `crates/server/src/cli/store.rs:369-376` — `cluster_store_put`'s doc ("deriving chunk ids
    from it").
  - `crates/server/src/cli/store.rs:163-175` — **not in the brief's list**, but it linked
    `[`chunk_id_minter`]` twice (base `:167`, `:178`) as "the path that does derive chunk ids
    from the inode". Deleting the function without this would leave dangling intra-doc links
    and a false statement, and the brief requires `git grep chunk_id_minter` to be empty. Kept
    the `deferred: getwyrd/wyrd#687` marker (the allocator half is child-3's).
  - `crates/core/src/metadata/ops.rs:686-690` (base `:684-687`).
  - `crates/core/src/metadata/segmented_shape_invariants.rs:742-749` (base `:738-749`). Also
    dropped the stale `cli.rs:1809-1816` / `lib.rs:246-258` line cites there, which no longer
    point at anything.
  - Architecture docs: no change needed. `docs/design/architecture/m4-first-deployment-blueprint.md:85`
    and `:735-740` already say chunk ids are coordination-free and not derived from the inode;
    this patch makes that true for the CLI too. No port, API op, RPC, CLI flag or persisted
    field changes, so the docs-currency rule does not require more.

## STOP rule

Not triggered. No new persisted key namespace or record kind; the write phases are unchanged
(`write_new_object` at `crates/core/src/write.rs:385-413`, untouched). The fix only changes
which closure is passed as `next_id`.

## Tests

- **New file** `crates/server/tests/cli_chunk_ids_leave_the_inode.rs` — four legs, all through
  `wyrd_server::cli::cluster_store_put` / `cluster_store_get`, over redb on disk (opened with
  the CLI's own `open_cluster_meta`) and `FsChunkStore` in a tempdir, `rs(2,1)` with 1 KiB
  chunks and 3000-byte objects (3 chunks × 3 fragments each):
  - (A) `an_absent_counter_leaves_the_committed_object_intact` (`:148`)
  - (B) `a_stale_counter_leaves_the_committed_object_intact` (`:163`)
  - (C) `a_deleted_id_handed_out_again_mints_none_of_its_chunk_ids` (`:181`) — also asserts the
    orphan ledger names exactly `a`'s chunks after the unlink, that `c` was handed `a`'s id, and
    that `c` reads back its own bytes.
  - (D) `two_writers_sharing_an_id_across_the_fragment_window_keep_the_first_writers_bytes`
    (`:323`) — `Gated` wrapper recognises a create by the batch that puts
    `dirent_key(ROOT, key)` and reads the inode id from its `inode:` put; holds are oneshot
    channels, each wait bounded by 30 s. Asserts both holds reached, W2 handed W1's id, W1
    `Committed` and `get w1 == P`, W2 `Conflict`, no `w2` dirent, and only `w1` bound to the id
    (scan of `dirent:0/`). A both-`Conflict` outcome fails at the W1 assertion.
- **Unit test** `local_store_put_chunk_ids_leave_the_inode`, `crates/server/src/cli/tests.rs:471`,
  at the spot of the deleted minter test (brief option 2: `local_store_put` made `pub(super)`).
- Every payload pair has equal length and differs at every byte, so on the base a shared chunk
  id swaps whole fragments and the read returns the *other* object's bytes (the failure
  message says so), not just a decode error.

### Red → green (base `41ef9cf`)

- Integration file, through the project's gate `engine/scripts/run-verify.sh`
  (`PDCA_BUNDLE=results/issue_1245 PDCA_BRIEF_BASE=origin/main`, wrapped in `timeout`):
  - GREEN (fix applied): `4 passed; 0 failed`.
  - RED (production reverted, test kept): `0 passed; 4 failed` — **4 assertion failures, no
    build error**:
    - (A) and (B): `` `a` must read back its own 3000 bytes byte for byte; it read back the
      other write's bytes: its fragments were replaced``
    - (C): `c minted 3 of the deleted a's chunk ids, which the orphan ledger hands to GC:
      [10000000000000000, 10000000000000001, 10000000000000002]` (i.e. `(1 << 64) | 0..2`)
    - (D): W1's `Committed` assertion passed and then `` `w1` must read back its own 3000
      bytes byte for byte; it read back the other write's bytes `` — W1's acknowledged bytes
      lost, exactly the brief's predicted red.
  - Gate verdict: `run-verify.sh: PASS — red without the fix, green with it (4 test(s) ran red).`
- Unit test: `run-verify.sh` only runs added `*/tests/*.rs` files, so it cannot see this one
  (it lives in a modified file). Checked by hand with a bounded run
  (`timeout 1500 cargo test -p wyrd-server --lib cli::tests::local_store_put_chunk_ids_leave_the_inode`):
  - GREEN with the fix: `1 passed`.
  - RED with base `cli.rs`, `cli/store.rs`, `cli/put_get.rs` restored (only `local_store_put`
    raised to `pub(super)` so the test compiles): `1 failed` — `a must read back its own bytes
    after a put handed a's inode id; read gave b's bytes`. Files then restored from a scratch
    copy; the regenerated diff was byte-identical to the `patch.diff` written before the run.

## Refuting my own test

- **(a) Genuine red? Yes.** Reverting the production change makes all 4 integration legs and
  the unit test fail on assertions (counts and messages above), not on a build error — the test
  names only API public on the base (`cluster_store_put`, `cluster_store_get`,
  `open_cluster_meta`, core `metadata::*`).
- **(b) Production path? Yes.** The legs call the CLI's own `cluster_store_put` /
  `cluster_store_get` and `local_store_put`, which drive the real `write::write_new_object` and
  `read::read_path` over a real on-disk redb store and a real `FsChunkStore`. The only wrapper
  is `Gated` in leg (D): it delegates every call to the real redb store and only delays the one
  create commit it recognises; it does not change any outcome.
- **(c) Fixture includes the fault? Yes.** The fault is "a write is handed an inode id another
  object holds or held". (C) asserts `c` was handed `a`'s deleted id and that the orphan ledger
  names `a`'s chunks; (D) asserts W2 was handed W1's id while W1 was held between fragments and
  commit. (A) and (B) do not assert `b`'s id in-test, on purpose: the brief says `b`'s answer
  must stay unasserted because child-3 (#1247) fixes the allocator, after which these legs pass
  trivially. On this base the RED run proves the fault is reached: `a` read back `b`'s bytes.

## Ruled out

- **Keeping `chunk_id_minter` as a thin wrapper** (round 1's `chunk_id_minter()` returning
  `move || ids.mint()`): the brief records maintainer decision (5) "one chunk-id minter", so the
  function goes. The wrapper would save nothing — each call site is one line either way.
- **One shared `ChunkIds` per CLI process** (a `static`/`OnceLock`): the CLI runs one `put` per
  process, so a fresh minter per write is equivalent there, and a process-wide static is the
  shared mutable global state the statics gate (ADR-0035) rejects.
- **Threading a `ChunkIds` in from `cmd_put`**: changes two signatures and four call sites
  (`put_get.rs:72-92`, `cluster_put` at `put_get.rs:220`) for no behaviour difference.
- **Asserting `b`'s outcome in (A)/(B)**: brief forbids it (it flips when #1247 lands).

## Rubric self-review

- One clock per lifecycle: no clock read added or changed; the `|| NOW_MILLIS` arguments are
  untouched.
- No new statics; `ChunkIds::new()` is a local per call. DST (`crates/dst`) does not reach the
  CLI put paths (`grep` for `cluster_store_put|local_store_put|wyrd_server::cli` in
  `crates/dst` is empty), so the new `random_u64` draw on these paths is not DST-reachable.
- Await discipline (test): every wait on a held writer is under `tokio::time::timeout(30 s)`,
  and the `Gated` release wait is bounded too, so a writer that never reaches its hold fails
  rather than hangs.
- Docs currency: see above — no surface change; blueprint already correct.
- Absent/unsupported entries: (D) asserts W2's `Conflict` and the dirent state explicitly; no
  count-only assertion stands in for the property.

## Commit-readiness

- `cargo fmt --all -- --check`: clean after `cargo fmt --all`.
- `typos` over every touched file: clean (`typos` is installed, the brief's one external
  dependency).
- `cargo xtask ci` on the worktree (typos, docs lint + render/link audit, gitlink/unsafe/
  blackbox guards, fmt, clippy, build, workspace tests, DST tier): `xtask ci: all checks
  passed`, exit 0.
- Two comment-only rewordings in `store.rs:163-170` landed while that run was in flight (they
  cannot change a build or test result). On the final tree I re-ran `cargo fmt --check`,
  `typos`, `cargo clippy -p wyrd-server --all-targets` (clean), and `run-verify.sh` on the
  final `patch.diff` (again `PASS — red without the fix, green with it (4 test(s) ran red)`).

## Out of scope, left alone

- Threat-model update (`docs/design/architecture/14-threat-model.md` §14.5/§14.7) asked for by
  round 1's security review: the brief says not this child's.
- The equivalent `| → ^` mutant in `ChunkIds::mint` (`lib.rs:517`) has no exclusion entry on
  the base either; not added here. The new legs do catch a `<< → >>` mutant there (ids collapse
  to `0..n`, shared across writers).
