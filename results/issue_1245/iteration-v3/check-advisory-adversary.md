# Adversarial review: #1245 (cli: chunk ids leave the inode)

**Bottom line:** I could not break the fix. I re-ran the proof and it holds. The one gap I found is in the tests: they would also pass if the minter still used the inode, as long as it mixed in the key name.

## What I re-ran (scratch copy of `$PDCA_TARGET`, cold build, cargo 1.96)

- Patched tree: `cargo test -p wyrd-server --test cli_chunk_ids_leave_the_inode` passed 5/5. It passed again on three more runs after I added my extra leg (6/6 each time). No flakes.
- I reverted **only** the local-disk call site (`crates/server/src/cli/put_get.rs:108`) to the old `(inode_id << 64) | seq` closure. Leg L went red at `cli_chunk_ids_leave_the_inode.rs:68` and legs A–D stayed green. So each CLI call site has its own red leg. The gate's all-at-once revert (`gate-logs/C4-verify.log`, 5 red) showed this only for both sites together.
- The red results in `C4-verify.log` fail for the right reason. A, B, D and L fail in `reads_back` (`:68`): the other writer's bytes come back under `a`/`w1`, with length 3000. Leg C fails at `:107` and names the shared ids `0x1_0000…0000..02`. In leg D on base, the `W1 Committed` and `W2 Conflict` assertions pass first. So the red is lost bytes, not a both-`Conflict` outcome.
- Every test leg goes through production code: `cluster_store_put`/`cluster_store_get`, and argv `run` for leg L. None of them uses a copy of the production code.

## Findings

- NEEDS-HUMAN [impl] — `crates/server/tests/cli_chunk_ids_leave_the_inode.rs:103` (leg C) and `:78`, `:180`, `:214` (A/B, D, L): every leg gives the reused inode id to a **different key** (`c`, `b`, `w2`). So the suite never pins the brief's invariant that "the inode id a write is given plays no part in the chunk ids it mints". Concrete case: I replaced both call sites (`put_get.rs:108`, `store.rs:375`) with a deterministic minter, `epoch = DefaultHasher((inode_id, key)) | 1<<63`, which still derives ids from the inode. **All 5 legs passed.** Under that minter, the real hazard happens: put `a`, unlink it, set `meta:next_inode` to `a`'s id, put `a` again. The new object re-mints exactly the ids that `unlink` queued as orphans (`[80903a464d365419_0000000000000000 … _02]`), so GC reclaims the live object's fragments. A one-leg variant of C that re-puts key **`a`** instead of `c` fails on that minter and passes on the real fix (`ChunkIds`, 3/3 runs). Fix: in leg C use the same key for the second put (`"c"` → `"a"`). That costs no bytes against the 25 KB budget (the patch is at 24,912). Severity is low. The shipped fix is correct. This only stops a future "make it deterministic again" change from passing the suite. Rubric class: *Absent or unsupported entries*, an assertion that can pass while the property fails.

## Refutation attempts that failed (no finding)

- **Other mint sites still derived from the inode.** `grep "<< 64"` and every `next_id`/`plan_write`/`stream_write_data`/`.mint()` caller in `crates/`: the only production minters left are `ChunkIds` (`crates/server/src/lib.rs:183`, `:476`, `:517`) and multipart's `chunk_ids.mint()` (`crates/server/src/multipart.rs:1352`). `git grep chunk_id_minter` is empty, and the `mutants.toml` entry is gone.
- **The `minter(self)` closure** (`lib.rs:516-518`): it moves an owned `ChunkIds` into an `FnMut`. Each call does a `fetch_add` on its own `Arc<AtomicU64>`, so ids within one write never repeat. No interaction with the gateway's shared minter.
- **Per-write epochs vs per-process.** The CLI now draws one 63-bit epoch per write, so the chance of a collision between minters grows with the total number of CLI writes, not the number of processes. That is still about 5e-8 at 10^6 writes. The brief says ADR-0019's probabilistic uniqueness is not this child's to change, so I am not raising it.
- **`random_u64` within one thread** (`lib.rs:551-555`): std's `RandomState::new()` bumps its thread-local `k0` on each call, so successive epochs are SipHash outputs under distinct keys. They are well spread, not sequential.
- **Leg D's hold** (`:144-155`): it matches the create commit by the dirent put, not by position. The allocator's CAS commit and the intent commit don't trip it. Both holds are reached and asserted with `W2 got W1's id`.
- **Docs currency.** The edited comments (`ops.rs:683-687`, `store.rs:163-164`, `store.rs:297-299`, `store.rs:361-363`, `lib.rs:480-489`, `lib.rs:521-528`, `segmented_shape_invariants.rs:745`, `gateway_cluster.rs:22`) now match the code. The living architecture doc already said chunk ids are "not derived from the inode" (`docs/design/architecture/m4-first-deployment-blueprint.md:737-739`). That was false for the CLI on base and is true now. No port, RPC, CLI flag or persisted field changed.
- **The `s3_bucket_delete.rs` mirror** (`crates/server/tests/s3_bucket_delete.rs:900-915`): it is still a re-implementation of `local_store_put`, but it now mints a random top-bit-set epoch like production. Its cite `put_get.rs:99-128` matches the real span (fn at `:99`, `.await?` at `:128`). This is the option the round-2 carry-forward accepted.
- **Brief deviation on leg L.** The brief asked for a unit test in the `cli` module. The patch drives argv `run` from the integration test instead. That covers more of the production path (runtime, store open, `local_store_put`), and my partial revert shows it is the leg that guards `put_get.rs:108`. Not a defect.
- **Size budget.** `patch.diff` is 24,912 bytes, under the 25 KB bound that failed rounds 1 and 2.

<!-- pdca:leaf-complete -->
