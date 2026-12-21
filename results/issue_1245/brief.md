# cli: chunk ids leave the inode (687.1)

> Do reads ONLY this file. First of four children of #687, split at Plan round 2 on 2026-12-17.
> **Read first:** ADR-0019 decision 2 (`docs/design/adr/0019-chunk-format-layout.md:37-42`).
> Line numbers are getwyrd/wyrd @ `origin/main` `41ef9cf`.

- **Slug:** cli-chunk-ids-leave-the-inode
- **Track:** alpha
- **Defect:** a CLI write handed a reused inode id destroys another object's bytes. Both CLI
  `put` paths mint chunk ids from the inode, `(inode_id << 64) | seq` (`chunk_id_minter`,
  `crates/server/src/cli/store.rs:301-308`, used at `crates/server/src/cli/put_get.rs:107-108`
  and `store.rs:395-396`). `write_new_object` writes fragments before the create commit
  (`crates/core/src/write.rs:401-402`). So a write given a **live** object's id writes over that
  object's fragment files before its own commit loses with `Conflict`, and the acknowledged
  object is lost. A write given a **deleted** object's id re-mints the chunk ids `unlink` just
  queued as orphans (`crates/core/src/metadata/ops.rs:162`), so GC can reclaim the new object's
  fragments. Today the allocator hands out such ids whenever `meta:next_inode` is absent or stale
  (`store.rs:93`). Child-3 fixes the allocator. This child makes a reused id harmless to bytes,
  as it already is on the gateway, which mints from ADR-0019's random epoch (`ChunkIds`,
  `crates/server/src/lib.rs:494-513`).
- **Success criterion:** the NEW file `crates/server/tests/cli_chunk_ids_leave_the_inode.rs`
  passes, over redb on disk and `FsChunkStore` in a tempdir, through
  `wyrd_server::cli::cluster_store_put` / `cluster_store_get` (`store.rs:387`, `:423`):
  - **(A) Absent counter.** Put `a` = `A`. Delete `meta:next_inode`. Put `b` = `B`. Then `get a`
    returns `A` byte for byte. B's own answer is **not** asserted: it is `Conflict` on this base,
    and child-3 makes it commit.
  - **(B) Stale counter.** As (A), with `meta:next_inode` set to `a`'s id instead of deleted.
  - **(C) Deleted id re-issued.** Put `a`, record its chunk ids, delete `a`, set the counter to
    `a`'s id, put `c`. `c` commits, and none of `c`'s chunk ids equals any of `a`'s.
  - **(D) Two writers share an id across the fragment-write window.** Writer W1 (key `w1`,
    bytes `P`) is held after it has written its fragments and before its create commit. While it
    is held, `meta:next_inode` is set to W1's inode id and writer W2 (key `w2`, bytes `Q`) runs
    up to the same point and is held too. **Then W1's commit runs, then W2's.** (This order is
    what makes the leg red on main: W2's fragments replace W1's files before W1 commits. If W2
    ran to completion first, W1 would simply lose with `Conflict` and the leg would be green on
    main.) Hold each writer with a `MetadataStore` wrapper that recognises its create commit by
    content, not position: the batch whose `WriteBatch::puts` (`crates/traits/src/lib.rs:1516`)
    include `dirent_key(ROOT, <key>)`; the `inode:` key it puts gives the id. The allocator
    commits through the same store, so counting commits would stop at the wrong one. Use an
    object with more than one fragment. Assert both holds were reached. Then assert, each one
    explicitly: **W1 returns `Committed`** and `get w1` returns `P` byte for byte; W2 returns
    `Conflict` and left no `w2` dirent; only `w1` is bound to that id. (W1 must commit with the
    fix: its create needs inode N and name `w1` absent and its own `pending:` leases live,
    `crates/core/src/metadata/ops.rs:59-73`, and with independent chunk ids W2 does not touch
    W1's leases or fragments. An outcome where both writers answer `Conflict` fails this leg; it
    must not pass as "nothing lost".)

  `local_store_put` (`put_get.rs:99`) is private to `put_get`, so its leg (put A, damage the
  counter, put B, A reads back) is a unit test that can see it: either in `put_get.rs`'s own
  test module, or in `crates/server/src/cli/tests.rs` with `local_store_put` made `pub(super)`
  (the visibility `chunk_id_minter` has today). It replaces the deleted minter test.
  `git grep chunk_id_minter` is empty.
- **Falsifiability:** assertion-red, in-process, no network. On `41ef9cf`, (A) and (B) read back
  `B`'s fragments or a decode error under `a`, (C) finds shared chunk ids, and (D) loses writer
  1's acknowledged bytes. The test names only API that is public on the base, so RED is an
  assertion failure, not a build error. Record the base commit and RED counts in
  `build-notes.md`.
- **Invariant to restore:** the inode id a write is given plays no part in the chunk ids it
  mints, so a reused, stale or deleted inode id can never make a write mint a chunk id that a
  committed map, a `pending:` lease or the orphan ledger still names (parent invariant (i),
  narrowed at plan review). Every write path mints chunk ids one way (ADR-0019). Uniqueness
  across minters is ADR-0019's own assumption, and it is probabilistic: each minter draws a
  random epoch with 63 random bits (top bit set, `lib.rs:525-526`) over a sequence from 0
  (`lib.rs:501-511`), and nothing checks for a clash with another minter or with stored ids.
  This child removes the **deterministic** reuse that comes from the inode; it does not, and
  must not try to, make ADR-0019's scheme collision-proof (changing the scheme is out of
  scope).
- **Repo + branch target:** getwyrd/wyrd @ main
- **Ordering note:** wave 1 or 2. Independent of child-2 (#1246) but conflicts with it: both
  edit `crates/server/src/lib.rs` (this child: the `ChunkIds` docs, `:480-526`; #1246: the
  GET/HEAD and overwrite paths), so they run in different waves. Child-3 (#1247, the allocator)
  depends on this child and on #1246; child-4 (#1248, paged recovery) depends on #1247. Source:
  the split's lineage record (`split-lineage.json`: parent #687, siblings 1246, 1247, 1248) and
  the parent brief's ordering note.
- **Surfaces:** data
- **Difficulty:** medium
- **Do model:** opus
- **Size budget:** small: 2 call sites, one deleted function and test, doc corrections, one new
  test file. Under 25 KB.
- **Scope:** both CLI `put` paths (`put_get.rs:107-108`, `store.rs:395-396`) mint through
  `ChunkIds` (`lib.rs:494-513`). The CLI is a child module of the crate root, and a crate-root
  private item is already visible to its child modules, so no visibility change is needed. `chunk_id_minter` (`store.rs:301-308`) and its unit test
  (`crates/server/src/cli/tests.rs:459-472`) are deleted, not kept as a second scheme. The stale
  mutants exclusion for it goes too (`.cargo/mutants.toml`, the `chunk_id_minter` entry under
  `exclude_re`). Correct every doc that describes inode-derived ids: `lib.rs:488`, `:522`,
  `ops.rs:684-687`, `store.rs:310-325`,
  `crates/core/src/metadata/segmented_shape_invariants.rs:738-749`.
  / out of scope: the allocator and seed (child-3), name binding (child-2), recovery paging
  (child-4), changing ADR-0019's scheme itself.
  **STOP rule:** no new persisted key namespace or record kind, and no reordering of the write
  phases (intent → fragments → commit). If the invariant cannot be met without either, stop, say
  so in `build-notes.md`, and return to Plan.
- **Repro instruction:** on `origin/main` (`41ef9cf`), open a redb store and an `FsChunkStore`
  in a tempdir. `cluster_store_put` key `a` with bytes `A`, delete `meta:next_inode`,
  `cluster_store_put` key `b` with bytes `B` (answers `Conflict`). Then `cluster_store_get` key
  `a` no longer returns `A`.
- **External dependencies:** `typos`
- **Test file:** `crates/server/tests/cli_chunk_ids_leave_the_inode.rs` (new)
- **Citations expected:** cite `path:line` on the target branch for every change. Peer callsite
  to mirror: the gateway's own use of `ChunkIds` in its put path (`lib.rs:494-522`).
- **Prior-art check (triage cycles):** the parent is #687 (bundle `results/issue_687/`).
  Round 1 (`results/issue_687/iteration-v1/`) built all four children as one patch. Its minter
  change, inlined here because Do reads only this file: `chunk_id_minter` lost its `inode_id`
  argument and became `let ids = crate::ChunkIds::new(); move || ids.mint()`, called as
  `chunk_id_minter()` at `put_get.rs:107-108` and `store.rs:395-396`. This child goes one step
  further and deletes `chunk_id_minter` (maintainer decision (5) of 2026-12-17, recorded in the
  parent brief: "one chunk-id minter"). The round-1 review raised no finding against the minter
  change: `iteration-v1/check-review.md:46` notes both CLI paths use the same minter, and
  `check-advisory-adversary.md:7` confirms the re-minted `(1<<64)|seq` ids went red and then
  green. The security review asked for a threat-model update covering the whole round-1 patch,
  "independent chunk IDs" among it (`check-advisory-security-review.md:7`,
  `docs/design/architecture/14-threat-model.md` §14.5/§14.7). That is not in this child's scope.
  Round 1's test legs 1–3 and 7 are this child's (A)–(D), with legs 1–2 cut down to "A reads
  back".
- **Disposition hint:** likely-fix
- **Conflicts with:** 1246

Plan-review response: all three findings accepted and the brief revised: the invariant now promises only that the inode id plays no part in chunk ids, and states that ADR-0019's cross-minter uniqueness is probabilistic and not this child's to change; leg (D) now requires W1 `Committed` with `get w1 = P` and W2 `Conflict`, so a both-`Conflict` outcome fails; the round-1 minter change, its review evidence (with file:line in `results/issue_687/iteration-v1/`) and the sibling issue ids are now written into the brief.

## Iteration 1 — carry-forward (from the previous attempt)
- Sign-off rationale: Auto-iterate (round 1): rebuilding for the implementation-level findings — T2 Shape — Approve the 37,999-byte patch against the explicit under-25-KB budget, or request trimming — the promised review-size bound is exceeded even though functional scope stays within child 1; brief.md:78, reviewer-checks.log:21.; `crates/server/tests/s3_bucket_delete.rs:900-913` keeps a byte-for-byte copy of the deleted `chunk_id_minter` (`(u128::from(inode_id) << 64) | seq`, :908-913) as its model of the CLI's local put. The comment at :902-903 still says this is "`local_store_put`'s composition (`put_get.rs:99-120`) … chunk ids minted from it". After this patch that is false: production `local_store_put` mints through `crate::ChunkIds` (`crates/server/src/cli/put_get.rs:113`, `:131`). So the `Writer::LocalPut` arm now drives a write path production no longer has. The brief asks for "one chunk-id minter" and an empty `git grep chunk_id_minter`. Only the name was removed; the scheme lives on under a different spelling. That falls under the rubric's *Test fidelity* class (a model must mirror the production adapter). It does not make `s3_bucket_delete` fail: the mirror's ids are < 2^127 and `ChunkIds`' ids are ≥ 2^127, so they cannot collide. Fix: mint the mirror's ids the way production does (a random-epoch closure, since `ChunkIds` is crate-private), or expose `local_store_put` to integration tests and call it; then correct the comment and its stale `put_get.rs:99-120` cite.; `crates/server/tests/gateway_cluster.rs:20-23`: the module doc still says objects survive across compositions because of "the persisted `meta:next_inode` allocator (and inode-derived chunk ids), exactly as the local-disk path does". After this patch the CLI cluster path has no inode-derived chunk ids; it keeps the objects apart by random epoch. The brief says "Correct every doc that describes inode-derived ids". Its list missed this file, and so did the patch (`grep -rn "inode-derived" crates` finds only this line plus the patch's own past-tense mentions). This is a one-line comment fix.. Deferred, not addressed here: 3 finding(s) that need human judgment, held in deferred-findings.json for the human at handover — not build work
- Failing gate: C4 diff coverage: changed lines executed by the patch's tests (advisory) — diff coverage 25.0% — 2 of 8 instrumentable changed lines executed (below the 80% floor); 8 of 122 changed lines were in
- Full previous attempt preserved in `iteration-v1/` (patch.diff, build-notes.md, SUMMARY.md, check-*).
- Address the above; do NOT re-attempt the rejected approach unchanged. Satisfy the brief's Success criterion (the end result).

## Iteration 2 — carry-forward (from the previous attempt)
- Sign-off rationale: Auto-iterate (round 2): rebuilding for the implementation-level findings — T2 Shape — Approve the 31,648-byte patch above the explicit under-25-KB budget, or require further trimming — the promised review-size bound remains exceeded (`brief.md:78`, `reviewer-checks.log:2`).. Deferred, not addressed here: 4 finding(s) that need human judgment, held in deferred-findings.json for the human at handover — not build work
- Failing gate: C4 diff coverage: changed lines executed by the patch's tests (advisory) — diff coverage 71.4% — 5 of 7 instrumentable changed lines executed (below the 80% floor); 7 of 27 changed lines were ins
- Full previous attempt preserved in `iteration-v2/` (patch.diff, build-notes.md, SUMMARY.md, check-*).
- Address the above; do NOT re-attempt the rejected approach unchanged. Satisfy the brief's Success criterion (the end result).

## Iteration 3 — carry-forward (from the previous attempt)
- Sign-off rationale: Auto-iterate (round 3): rebuilding for the implementation-level findings — `crates/server/tests/cli_chunk_ids_leave_the_inode.rs:103` (leg C) and `:78`, `:180`, `:214` (A/B, D, L): every leg gives the reused inode id to a **different key** (`c`, `b`, `w2`). So the suite never pins the brief's invariant that "the inode id a write is given plays no part in the chunk ids it mints". Concrete case: I replaced both call sites (`put_get.rs:108`, `store.rs:375`) with a deterministic minter, `epoch = DefaultHasher((inode_id, key)) | 1<<63`, which still derives ids from the inode. **All 5 legs passed.** Under that minter, the real hazard happens: put `a`, unlink it, set `meta:next_inode` to `a`'s id, put `a` again. The new object re-mints exactly the ids that `unlink` queued as orphans (`[80903a464d365419_0000000000000000 … _02]`), so GC reclaims the live object's fragments. A one-leg variant of C that re-puts key **`a`** instead of `c` fails on that minter and passes on the real fix (`ChunkIds`, 3/3 runs). Fix: in leg C use the same key for the second put (`"c"` → `"a"`). That costs no bytes against the 25 KB budget (the patch is at 24,912). Severity is low. The shipped fix is correct. This only stops a future "make it deterministic again" change from passing the suite. Rubric class: *Absent or unsupported entries*, an assertion that can pass while the property fails.. Deferred, not addressed here: 3 finding(s) that need human judgment, held in deferred-findings.json for the human at handover — not build work
- Full previous attempt preserved in `iteration-v3/` (patch.diff, build-notes.md, SUMMARY.md, check-*).
- Address the above; do NOT re-attempt the rejected approach unchanged. Satisfy the brief's Success criterion (the end result).
