<!-- pdca:split-proposal v1 -->
# Split proposal — issue 687

> Plan cap (`wyrd-pdca-P1`): `scripts/plan-cap --track alpha --need 4` on 2026-12-17 →
> "planned 1/6 (cap, track alpha) — room for 5, need 4: Plan intake open". No override needed.
> Line numbers are getwyrd/wyrd @ `origin/main` `41ef9cf` (spot-checked 2026-12-17). Children 2–4
> build on an integration branch that already holds the earlier children; re-locate lines there.

## Why this slice is oversized

#687 is four fixes that share one invariant but not one mechanism, which is why round 1
(`iteration-v1/`: 15 production files, 180 KB, 10 review findings) could not land as one patch.
Each of the four below has its own harm, its own red-on-main test and its own reviewable diff.
The parent brief already draws these seams with the maintainer (decisions 1–5, 2026-12-17), and
the sizer found the same four outcomes (`sizing.json`); this proposal turns them into briefs.

- **Chunk ids derived from the inode (child-1).** The CLI's two `put` paths mint
  `(inode_id << 64) | seq` (`crates/server/src/cli/store.rs:301-308`). That alone turns any reused
  inode id into overwritten fragments or re-minted orphan chunk ids. Fixing it touches only the
  CLI minter and the docs that describe it. It is the smallest change and closes the worst data
  loss.
- **Name-to-id binding not held (child-2).** Overwrite, GET, HEAD and the segmented resolver's
  restart use a resolved id without re-checking the name. This is read- and overwrite-path work in
  `read.rs`, `resolve.rs`, `write.rs`/`ops.rs` and the gateway. It also carries the riskiest open
  design point, so a STOP-rule return to Plan here holds back nothing else.
- **Allocator trusts the counter (child-3).** `alloc_inode` and the seed move to core and stop
  trusting `meta:next_inode`, with the seeded DST leg. This is the largest child, and the one
  whose new behaviour (re-issuing deleted ids, starting again from 1) is only safe once child-1
  and child-2 hold.
- **Recovery scans in one call (child-4).** `high_water_marks` pages instead of one `scan`. It is
  small, but only safe after child-3 makes the recovered floor a hint.

Fewer children is not possible without rejoining what round 1 failed on. Folding child-4 into
child-3 would make the largest child larger. Folding child-1 into child-2 would mix a minter
change with read-path design work that may stop at Plan.

## Wave sketch

Four waves, strictly in order: **child-1 → child-2 → child-3 → child-4** (child-1 and child-2 may
run in either order).

- **child-1 and child-2** do not need each other's result. Each test goes red on `41ef9cf` and
  green with its own fix alone. They are marked `Conflicts with` each other because both edit
  `crates/server/src/lib.rs` (child-1 the `ChunkIds` block and its docs, `:480-522`; child-2 the
  whole-object GET at `:470-475`, only ~15 lines above, plus `:368-374`, `:647-660`, `:743-753`,
  `:855`, `:1145`). Both may also edit `crates/core/src/metadata/ops.rs` (child-1 the doc at
  `:684-687`; child-2 the overwrite commit at `:532-535`). The parent brief agreed this conflict
  with the maintainer. If the human prefers three waves, dropping the conflict lets 1 and 2 share
  a wave. The hunks are apart, so a fold would most likely merge cleanly, at the risk of one
  manual merge at `lib.rs:470-490`.
- **child-3 depends on child-1 and child-2.** Its allocator re-issues deleted ids: it starts
  again from 1 past `u64::MAX` and takes the first free id. Main does not do this. Without
  child-1, a re-issued id re-mints chunk ids the orphan ledger has queued, and GC reclaims the
  new object's fragments. Without child-2, a reader or overwriter in flight on the deleted name
  reaches the new object. Releasing child-3 first would make main worse.
- **child-4 depends on child-3** (and so on 1 and 2 transitively). `scan_page` gives no snapshot
  (`crates/traits/src/lib.rs:1061`), so a paged floor can land below a live id. That is harmless
  only once the allocator skips occupied ids. Paging first is exactly how #652 v5–v7 failed. The
  two also edit the same `high_water_marks` doc (`ops.rs:666-693`) and the same blueprint
  paragraph.

<!-- pdca:child child-1 -->
# cli: chunk ids leave the inode (687.1)

> Do reads ONLY this file. First of four children of #687, split at Plan round 2 on 2026-12-17.
> **Read first:** ADR-0019 decision 2 (`docs/design/adr/0019-chunk-format-layout.md:37-42`).
> Line numbers are getwyrd/wyrd @ `origin/main` `41ef9cf`.

- **Slug:** cli-chunk-ids-leave-the-inode
- **Track:** <leave as is — `pdca split --accept` writes the parent's track in>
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
    object with more than one fragment. Assert both holds were reached. Every put that returned
    `Committed` reads back byte-identical, at most one of `w1`/`w2` is bound to that id, and a
    writer that did not commit left no dirent.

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
- **Invariant to restore:** no chunk id a write mints equals one that a committed map, a
  `pending:` lease or the orphan ledger still names, whatever inode id the write was given
  (parent invariant (i)). Every write path mints chunk ids one way (ADR-0019).
- **Repo + branch target:** getwyrd/wyrd @ main
- **Ordering note:** wave 1 or 2. Independent of child-2 but conflicts with it (`lib.rs`).
  Child-3 depends on this.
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
- **Prior-art check (triage cycles):** see the parent brief. Round 1's minter change
  (`iteration-v1/patch.diff`, `cli/put_get.rs`, `cli/store.rs`) drew no review finding and is a
  usable model. Its test legs 1–3 and 7 are this child's (A)–(D), with legs 1–2 cut down to "A
  reads back".
- **Disposition hint:** likely-fix
- **Conflicts with:** child-2
<!-- pdca:end child-1 -->

<!-- pdca:child child-2 -->
# core,server: a resolved id is used only while its name binds it (687.2)

> Do reads ONLY this file. Second of four children of #687, split at Plan round 2 on 2026-12-17.
> The maintainer put **segmented resolution in scope** and **ListObjects out** (getwyrd/wyrd#1244).
> Line numbers are getwyrd/wyrd @ `origin/main` `41ef9cf`.

- **Slug:** name-resolution-holds-its-binding
- **Track:** <leave as is — `pdca split --accept` writes the parent's track in>
- **Defect:** a name is resolved to an inode id in one read, and the id is then used in later
  reads with no check that the name still binds it. If the name is deleted and its id re-issued
  anywhere in that sequence, an overwrite commits over another object, and a GET or HEAD serves
  another object's bytes or metadata under the old name (a data leak).
  - **Flat overwrite:** `crates/server/src/lib.rs:368-374` resolves, reads the record, and
    commits requiring only that record's bytes (`write::commit_overwrite` →
    `crates/core/src/metadata/ops.rs:532-535`). The dirent is not in the batch.
  - **Reads:** `read::read_path` (`crates/core/src/read.rs:625-634`) sits behind the gateway's
    whole-object GET (`lib.rs:471`) and `cluster_store_get` (`cli/store.rs:428`).
    `read::committed_inode` (`read.rs:578-593`) sits behind the streamed GET, ranged GET and HEAD
    (`lib.rs:647`, `:743`, `:855`). The gateway then calls the chunk-map resolver with
    `inode_key(inode_id)` (`lib.rs:660`, `:753`).
  - **Resolver restart:** when a generation is retired mid-resolve, the resolver restarts by
    inode key alone (`crates/core/src/metadata/resolve.rs:466`; `resolve_current_chunk_map`
    `:605-640`). Round 1 pinned only the first read, and this restart escaped it (round-1 review
    finding 1).

  The staged supersede flip already pins the dirent with the record
  (`crates/core/src/staged_publication.rs:1062-1064`). That is the model.
- **Success criterion:** the NEW file `crates/server/tests/name_binding_across_id_reuse.rs`
  passes, in-process (redb, `FsChunkStore`, `MemCoordination`, Tokio test). Reuse is set up by
  writing the second object at the deleted id **directly** with
  `wyrd_core::write::write_new_object` (it takes `inode_id`, `crates/core/src/write.rs:385-397`),
  not through the allocator. That way the test means the same before and after child-3. Each leg
  runs the operation through a `MetadataStore` wrapper (around redb) with a one-shot hook that
  acts on the inner store **before answering** the read it is armed on. Every leg asserts its
  hook fired, so a hook that is never reached fails the leg instead of passing it. In every leg,
  the operation either acts on an object that name `a` bound when it read it, whole, or answers
  not-found / conflict / an error. It never acts on another name's object:
  - **(A) Flat overwrite.** Armed on the first `get` of `inode_key(N)` that follows a `get` of
    `dirent_key(ROOT, "a")`: unlink `a`, write `x` (bytes `X`) at N. Then `put_object("a", C)`
    runs. Afterwards `x` reads back `X` with its record unchanged; `a`'s PUT either fails or
    commits, and if it commits, `a` reads back `C`.
  - **(B) Whole-object GET** (`Gateway::get_object` → `read::read_path`, `lib.rs:471`; and
    `cluster_store_get`): same hook. Never returns `X` under `a`.
  - **(C) Streamed GET, ranged GET, HEAD** (through the `ObjectGateway` trait): same hook, re-armed
    per verb. Never answer with `x`'s bytes, size or ETag for `a`.
  - **(D) Segmented resolver restart.** `a` (id N) is segmented. The hook is armed on the
    resolver's read of `a`'s `seg:` range, i.e. **after** the name was resolved and the root
    read, so a check placed only before resolution does not pass this leg. Before answering, it
    removes `a`'s `seg:` rows, unlinks `a`, and publishes a segmented `x` at N under name `x`, so
    the resolver finds `a`'s generation gone and restarts (`resolve.rs:466`,
    `resolve_current_chunk_map` `:605-640`). Assert the restart happened (the wrapper sees
    `inode_key(N)` read again after the `seg:` read). The GET of `a` (streamed and ranged) never
    serves `x`'s bytes or framing.
  - **(E) Id re-issued twice inside one lookup.** Armed on the first `get` of `inode_key(N)`
    after the dirent read, and acting on both sides of it: before the inner read, unlink `a` and
    write `x` at N; perform the inner read (it returns `x`'s record); then unlink `x` and write a
    new `a` (bytes `A2`) at N; then return `x`'s record. Any later dirent re-read now sees
    `a → N`, byte-equal to the first. HEAD and GET of `a` never answer with `x`'s bytes, size or
    ETag; an answer of new-`a` (`A2`, with new-`a`'s size and ETag together) is correct. This is
    the leg that makes a dirent byte compare alone fail (round-1 finding: that path was never
    executed by any test).
  - **(F) A binding that never settles.** A hook that re-issues N on every record read. The
    lookup ends in bounded time with not-found or an error, never with `x`'s data.
- **Falsifiability:** assertion-red, in-process, no network. On `41ef9cf` the overwrite commits
  over `x` because its CAS requires only the record it just read, which is `x`'s (A); the reads
  serve the record they read, which is `x`'s (B, C, E, F); the segmented restart re-reads by inode
  key and lands on `x` (D). The test names only API public on the base. Record the base commit
  and RED counts in `build-notes.md`.
- **Invariant to restore:** a record is served or overwritten for name N only if N was bound to
  that record's id when the record was read, on every path including a resolver restart (parent
  invariant (iii)). **Structure (maintainer decision 2026-12-17):** exactly one place in core
  turns a name into a served generation and holds the binding over everything it returns,
  restarts included. Every name-addressed read in the gateway gets its record from there,
  including the two direct `inode_key` resolver calls (`lib.rs:660`, `:753`). The inode-keyed
  resolver stays for the custodian, which addresses by inode on purpose (`gc.rs:1425`,
  `backfill.rs:156`, `rebalance.rs:372`, `reconstruction.rs:702`, `restore.rs:1418`,
  `orphan_identity.rs:1388`).
- **Repo + branch target:** getwyrd/wyrd @ main
- **Ordering note:** wave 1 or 2. Independent of child-1 but conflicts with it (`lib.rs`,
  `ops.rs`). Child-3 depends on this. If this child returns to Plan under the STOP rule, child-1
  is unaffected, and child-3 and child-4 wait.
- **Surfaces:** data
- **Difficulty:** high
- **Do model:** opus
- **Size budget:** medium: core `read.rs`, `resolve.rs`, `write.rs`/`ops.rs`, gateway `lib.rs`
  call sites, one new test file. Aim under 60 KB.
- **Scope:** the flat overwrite pins the dirent in its commit batch (the way
  `staged_publication.rs:1062-1064` does). `read_path`/`read_object`, `committed_inode`, HEAD and
  the streamed and ranged GET get their generation from the one core lookup. The resolver's
  restart after a mid-resolve retirement keeps the name binding. A dirent byte compare alone is
  not enough, per (E). The ListObjects site (`lib.rs:1145`) gets `// deferred: #1244`.
  / out of scope: the allocator (child-3), the CLI minter (child-1), ListObjects itself (#1244),
  the custodian's inode-keyed resolves, chunk reading and streaming, recovery.
  **STOP rule:** no new persisted key namespace or record kind, and no reordering of the write
  phases (intent → fragments → commit). If holding the binding across the restart cannot be done
  without either, stop, say so in `build-notes.md`, and return to Plan.
- **Repro instruction:** on `origin/main` (`41ef9cf`), put `a`. Begin a HEAD of `a` through a
  store wrapper that pauses after `committed_inode` (`read.rs:578`). Delete `a`, and
  `write_new_object` a different object `x` at `a`'s inode id. Resume: HEAD answers with `x`'s
  size and ETag for `a`.
- **External dependencies:** `typos`
- **Test file:** `crates/server/tests/name_binding_across_id_reuse.rs` (new)
- **Citations expected:** cite `path:line` on the target branch for every change. Peer callsites
  to mirror: `staged_publication.rs:1062-1064` (dirent pinned with the record);
  `resolve.rs:605-640` (the restart being bound). For building a segmented object in a server
  test through public API: `write_flat` and `reshape_into_segments`,
  `crates/server/tests/segmented_object_read.rs:63-136`. For a gateway over real backends:
  `open_gateway`, `crates/server/tests/gateway_recover_totality.rs:133-139`.
- **Prior-art check (triage cycles):** see the parent brief. Round 1's legs 8–9
  (`iteration-v1/patch.diff`, `crates/server/tests/inode_allocator_safety.rs`) and its
  `read.rs:545` pin are the starting point. The review showed the restart escaping that pin
  (`iteration-v1/check-review.md` finding 1).
- **Disposition hint:** likely-fix
- **Conflicts with:** child-1
<!-- pdca:end child-2 -->

<!-- pdca:child child-3 -->
# core,server: the inode allocator stops trusting the counter (687.3)

> Do reads ONLY this file. Third of four children of #687, split at Plan round 2 on 2026-12-17.
> Builds on child-1 (CLI chunk ids no longer derive from the inode) and child-2 (name lookups
> hold their binding). Both are on your base. Maintainer decisions (3) and (4) of 2026-12-17
> govern `u64::MAX` and the budget. Line numbers are getwyrd/wyrd @ `origin/main` `41ef9cf`;
> re-locate them on your base.

- **Slug:** inode-allocator-stops-trusting-the-counter
- **Track:** <leave as is — `pdca split --accept` writes the parent's track in>
- **Defect:** `alloc_inode` (`crates/server/src/cli/store.rs:86-119`) returns whatever
  `meta:next_inode` says:
  - an absent counter answers `1` (`store.rs:93`);
  - a stale one answers an id below a live or deleted object, so the create answers `Conflict`
    and the write fails;
  - unparseable bytes fail every allocation for good (`store.rs:92`);
  - at `u64::MAX`, the `id + 1` (`store.rs:99`) panics in debug and wraps to `0` (ROOT) in
    release.

  A re-issued deleted id restarts at version 1, so its `retire:bytes:g:<id>:1` can collide with
  the deleted object's outstanding obligation (round-1 finding 2). The startup seed
  (`seed_next_inode_floor`, `store.rs:186`) retries without a bound. The allocator lives in the
  CLI module, and the gateway and multipart reach into `crate::cli` for it (`lib.rs:229`, `:382`,
  `multipart.rs:508`).
- **Success criterion:** the NEW file `crates/server/tests/inode_allocator_safety.rs` passes
  (redb on disk, `FsChunkStore`, `MemCoordination`, Tokio test), red on this child's base and
  green with the fix, driving only API that is public on `origin/main`
  (`wyrd_server::cli::{alloc_inode, cluster_store_put, cluster_store_get,
  seed_next_inode_floor}`, `wyrd_server::Gateway::{new, recover}`, `RedbMetadataStore`,
  `FsChunkStore`, `MemCoordination`); it must not call the new core allocator API, or the red leg
  fails to compile and C4-verify reports UNVERIFIABLE. Supplementary, not part of the binding
  criterion: the seeded DST leg appended to `crates/dst/tests/concurrency.rs` passes under
  `cargo xtask dst` inside the gating `cargo xtask ci` (see Verification posture). Legs:
  - **(A) Absent counter** / **(B) stale counter (set to a live id):** put `a`, damage the
    counter, put `b`. `b` **commits**, both read back, and the counter ends readable and above
    every committed id.
  - **(C) Outstanding retirement:** an id with no `inode:` record but an outstanding
    `retire:bytes:g:<id>:<v>` key is not handed out. The key builder is in a private module
    (`crates/core/src/multipart/keys.rs:688`, `:694`: `retire:bytes:` + `g:<inode>:<version>`),
    so the test writes the key bytes itself, then sets `meta:next_inode` to that id.
  - **(D) No successor:** with a stray `inode:<u64::MAX>` record and the counter at or near
    `u64::MAX`, allocation starts again from 1 and returns the first free id. There is no panic,
    no `Ok(0)`, no occupied id. `Gateway::recover()` over that store returns `Ok` and the next put
    commits.
  - **(E) Unparseable counter:** it is replaced by compare-and-set on the exact bytes read, and
    the audit event (`attribute_unreadable_next_inode`, `store.rs:281`) fires. A wrapper makes
    that replacement land but answer `CommitUnknownResult`; the event still fires and names the
    outcome as unknown (round-1 finding 3).
  - **(F) Bounded seed:** over a `MetadataStore` wrapper (around redb) whose every `commit`
    answers `Conflict` while a test switch is on, and whose `meta:next_inode` bytes do not parse
    (`not-a-number`), `Gateway::recover` returns `Ok(())` within a fixed test timeout (mirror
    `within` / `recover_within`, `crates/server/tests/gateway_recover_totality.rs:179-213`) and
    leaves the counter bytes as they were. Its audit outcome says "left in place" only after a
    re-read saw them so (round-1 finding 4). The switch then goes off and, through the same
    wrapper, a new-key `cluster_store_put` commits, reads back byte-identical, and
    `meta:next_inode` afterwards parses as a number above every committed inode id.
  - **(G) Retry budget:** under paused Tokio time, a wrapper delays each commit and records the
    instant it starts. No commit, including a progress write, starts after the allocation budget
    is spent. (This leg may be green on the base, where the budget is checked before each
    backoff, `store.rs:107`; it guards the moved allocator. Say so in `build-notes.md`.)
  - **DST leg (supplementary):** concurrent allocate-then-create writers over the core
    allocator, commit ambiguity armed on the simulated store, and the counter **damaged
    directly** at a seed-chosen point while at least one writer is between allocation and its
    create commit: delete it, lower it to an id already handed out, or write unparseable bytes.
    (Calling the seed is not damage: it only ever raises the counter.) Every seed must force at
    least one such event while a writer is in flight, and must observe that a later allocation
    was offered an id already handed out or committed; a seed that never reaches that state
    fails. The ledger counts creates from store state, including those that landed with an
    unknown result (round-1 finding 5). Across seeds it asserts: no id was handed out while
    durable state keyed by it existed; no allocation returns 0 or wraps; every allocation
    returns within its budget; every acknowledged object reads back intact and a writer that
    lost left no dirent. It mints chunk ids with its own minter, so it claims the allocator
    property only, not the fragment harm (child-1 owns that).
- **Falsifiability:** assertion-red, in-process, on the base this child builds on (main + child-1
  + child-2). (A)/(B): `b` answers `Conflict`. (C): the obligated id is handed out. (D): panic or
  `Ok(0)`. (E): every allocation fails. (F): the seed does not return. Name in `build-notes.md`
  any leg that is green on the base and why it stays. Record the base commit and RED counts.
- **Invariant to restore:** an id is handed out only when nothing durable is keyed by it — no
  inode record and no outstanding `retire:bytes:g:<id>:` obligation — at the moment the
  allocation commits. Two writers handed the same id cannot both commit. The id space never wraps,
  never yields ROOT, and is never closed for good while free ids remain. Every allocation and seed
  finishes in bounded time, and a seed that gives up never leaves the store unable to allocate
  (parent invariants (ii), (iv)). One core module owns every write of `meta:next_inode`.
- **Repo + branch target:** getwyrd/wyrd @ main
- **Ordering note:** wave 3. Depends on child-1 and child-2: this allocator re-issues deleted ids,
  which is safe only once chunk ids leave the inode and name lookups hold their binding.
  Child-4 depends on this.
- **Surfaces:** data
- **Difficulty:** high
- **Do model:** opus
- **Size budget:** the largest child. Moving the allocator and seed with their doc comments
  counts on both sides of the diff (~35 KB); with the logic, the DST leg and the new test, aim
  under 90 KB.
- **Scope:**
  - **Move.** `alloc_inode` and `seed_next_inode_floor` move into one `wyrd-core` module,
    reachable from `crates/dst`. Core has no runtime, so the caller supplies the wait and the
    clock, as multipart Create does. The `wyrd_server::cli` names stay as delegates with
    unchanged signatures. The gateway and multipart call core directly (`lib.rs:229`, `:382`,
    `multipart.rs:508`).
  - **Which ids it hands out.** It never hands out an id with an inode record or an outstanding
    `retire:bytes:g:<id>:` obligation. Once it has passed an occupied id, no later allocation
    re-examines it. With no successor it starts again from 1, failing only when no free id is
    found within the budget.
  - **Damaged counter.** It is repaired as in (E).
  - **Budget.** The budget is a retry budget: no commit starts once it is spent, and a commit in
    flight runs to the backend's own deadline. Document it that way.
  - **Seed.** The seed retry is bounded, as in (F).
  - **Markers and docs.** Discharge `deferred: getwyrd/wyrd#687` at `store.rs:180`, `store.rs:248`,
    `lib.rs:228` and `ops.rs:676`. Update the allocator paragraph of
    `docs/design/architecture/m4-first-deployment-blueprint.md` (`:219-232`).

  / out of scope: the CLI minter (child-1), name binding (child-2), recovery paging (child-4), a
  writer that never reads `meta:next_inode` (pre-#477 binary; ADR-0050 decision 2, #1134),
  seeded DST for the bucket paths (#1226), a reserving record or reordered commit for the inode
  id.
  **STOP rule:** no new persisted key namespace or record kind, and no reordering of the write
  phases (intent → fragments → commit). If the invariant cannot be met without either, stop, say
  so in `build-notes.md`, and return to Plan.
- **Repro instruction:** on `origin/main` (`41ef9cf`), put `a`, delete `meta:next_inode`, put
  `b`: `b` answers `Conflict`. Set `meta:next_inode` to `u64::MAX` and call `alloc_inode`: it
  panics in a debug build.
- **External dependencies:** `typos`, `docs-renderer`
- **Test file:** `crates/server/tests/inode_allocator_safety.rs` (new). It must be the patch's
  **only** new test file. The per-fix gate runs every added test in one `cargo test` invocation
  and adds `--cfg madsim` when any added test needs it, and `wyrd-server` does not compile under
  `--cfg madsim`; a second, new DST file would leave both with no test run. So the DST leg is
  **appended to the existing** `crates/dst/tests/concurrency.rs` (`#![cfg(madsim)]`, `:36`). Do
  not add a new file under `crates/dst/tests/`. Gate dry-run on the expected file set:
  `ADDED_TEST crates/server/tests/inode_allocator_safety.rs`, `CRATE crates/core`,
  `CRATE crates/server`, `CRATE crates/dst`.
- **Verification posture:** DEFAULT for the binding test: red on this child's base (the wave's
  folded branch, main + child-1 + child-2), green with the fix, at Check (C4-verify). The DST leg
  is **net-new coverage**: it calls the core allocator API this child adds, so it has no pre-fix
  red to flip and C4-verify does not run it. Its green is confirmed at Check by the gating C4-ci
  (`cargo xtask ci` runs `cargo xtask dst`). Do demonstrates its red with a temporary negation
  (drop the occupied-id refusal, or the retirement-key refusal, from the core allocator), runs
  `cargo xtask dst` to see it fail, restores it, and records the failing seed and assertion in
  `build-notes.md`. Built and exercised at Check: the core allocator and seed through the binding
  test; the DST leg through C4-ci.
- **Citations expected:** cite `path:line` on the target branch for every change. Peer callsites
  to mirror: core code that needs a wait and a clock but has no runtime, `CreateRuntime`
  (`crates/core/src/multipart/create.rs:72-87`), its production impl `GatewayRuntime`
  (`crates/server/src/multipart.rs:1252`) and its simulator impl `SimRuntime`
  (`crates/dst/tests/multipart_admission.rs:199`); seeded DST with commit ambiguity,
  `crates/dst/tests/multipart_admission.rs:1-60`; a counter replacement attributed on the audit
  seam, `attribute_unreadable_next_inode` (`crates/server/src/cli/store.rs:281`, called at
  `:221-229`); the retirement key layout (`crates/core/src/multipart/keys.rs:688-697`); a bounded
  allocator test over a perpetual-conflict store (`crates/server/tests/backend_selection.rs:128-131`).
  Existing tests that must stay green: #652's counter-repair race
  (`the_counter_repair_yields_to_an_allocator_that_won_the_race`,
  `crates/server/tests/gateway_recover_totality.rs:515`), the unparseable-counter recover test
  (`:387`), `crates/server/tests/backend_selection.rs:81-131`, `gateway_multi_writer.rs:282`,
  `s3_bucket_delete.rs:904`, and the other callers in `s3_http_wire.rs` and
  `s3_multipart_complete.rs`. A test whose *setup* relied on the allocator handing out an
  occupied id (round 1 found `gateway_lease_expiry.rs`, which forces a create conflict by
  pre-occupying the inode) is reworked to test the same thing another way, and
  `build-notes.md` names each one and why; no test's assertion is weakened.
- **Prior-art check (triage cycles):** see the parent brief. Round 1's `inode_alloc.rs` is the
  starting point. Its review findings 2–6 (`iteration-v1/check-review.md`) are this child's (C),
  (E), (F), the DST ledger, and (G). Round 1's leg 4 asserted `Err` at `u64::MAX`; maintainer
  decision (3) replaced that with "start again from 1".
- **Disposition hint:** likely-fix
- **Depends on:** child-1, child-2
<!-- pdca:end child-3 -->

<!-- pdca:child child-4 -->
# core: recovery reads inode: in pages (687.4)

> Do reads ONLY this file. Last of four children of #687, split at Plan round 2 on 2026-12-17.
> Builds on child-3: the allocator no longer hands out an occupied id, so the recovered floor is
> a starting point, not a safety property. Line numbers are getwyrd/wyrd @ `origin/main`
> `41ef9cf`; re-locate them on your base.

- **Slug:** recovery-pages-inode-walk
- **Track:** <leave as is — `pdca split --accept` writes the parent's track in>
- **Defect:** a gateway on a store merely too large to scan never starts. `metadata::
  high_water_marks` walks `inode:` with one `scan` (`crates/core/src/metadata/ops.rs:695`). That
  scan fails with `ScanCapExceeded` past `SCAN_CAP = 2^20` (`crates/traits/src/lib.rs:286`), so
  `Gateway::recover` (`crates/server/src/lib.rs:222-230`) fails.
- **Success criterion:** the NEW file `crates/server/tests/recovery_pages_past_scan_cap.rs`
  passes, driving only API public on `origin/main` (`Gateway::{new, recover}`,
  `wyrd_server::cli::alloc_inode`, `RedbMetadataStore` incl. `with_scan_cap`). The store is a
  real redb store opened with `with_scan_cap(k)` (or a wrapper around one) holding more than `k`
  committed `inode:` records, so `scan(b"inode:")` answers `ScanCapExceeded` while `scan_page`
  works and the walk spans several pages. **`meta:next_inode` is deleted before recovery** in
  every leg (a counter left above the records would make the floor check pass whatever the walk
  did). Use inode ids whose decimal order differs from their byte order (e.g. 2 and 10, so the
  largest id is not the last key), since pages arrive in byte order.
  - **(A)** `Gateway::recover()` returns `Ok(())`, and the next `alloc_inode` returns exactly
    (highest stored inode id + 1), the floor an uncapped store seeds.
  - **(B)** Damaged `inode:` rows that fall on a page boundary are attributed on the audit seam
    and skipped, as #652's totality rules require (key before value), and (A)'s floor still
    holds.
  - **(C)** A store fault injected on a later page (a wrapper's `scan_page` answers an error
    after the first page) propagates from `recover` as **that** error. Assert the error's
    identity, not merely `Err`: `ScanCapExceeded` does not satisfy this leg.
  - **(D)** A page that breaks `scan_page`'s contract (more rows than the limit asked for, or a
    cursor that does not move past `after`) makes `recover` return an error naming the broken
    page, within a fixed test timeout, never an accepted page or a loop. Again assert the error,
    not merely `Err`.

  #652's `crates/server/tests/gateway_recover_totality.rs` stays green.
- **Falsifiability:** assertion-red, in-process. On the base (main + children 1–3) `recover`
  returns `ScanCapExceeded` before reading a row: (A) and (B) fail on `Err`, and (C) and (D) fail
  because the error is `ScanCapExceeded`, not the injected fault or a page-contract error. Record
  the base commit and RED counts in `build-notes.md`.
- **Invariant to restore:** recovery reads `inode:` in bounded pages, and the floor it derives is
  a starting point, not a safety property (parent invariant (v)).
- **Repo + branch target:** getwyrd/wyrd @ main
- **Ordering note:** wave 4. Depends on child-3, and through it on child-1 and child-2. A paged
  floor can land below a live id (`scan_page` gives no snapshot, `crates/traits/src/lib.rs:1061`).
  That is harmless only because child-3's allocator skips occupied ids.
- **Surfaces:** data
- **Difficulty:** medium
- **Do model:** opus
- **Size budget:** small: one walk, one core page check, docs, one new test file. Under 30 KB.
- **Scope:** `high_water_marks` walks `inode:` in bounded `scan_page` pages instead of one
  `scan`. It keeps #652's totality rules: key before value, damaged rows attributed and skipped,
  a store fault propagates. The page sanity check is written once, in core, with the custodian's
  `checked_page` (`crates/custodian/src/gc.rs:2255-2292`) as the model. The function's doc
  (`ops.rs:666-693`) states why a key missed by paging is now harmless, citing child-3's
  allocator. Update the recovery sentence of
  `docs/design/architecture/m4-first-deployment-blueprint.md` (`:219-223`).
  / out of scope: moving the custodian onto the core check, or the other ad-hoc page loops
  (`resolve.rs:240`, `multipart/complete.rs:1253`, `staged_publication.rs:1131`); the allocator;
  everything #652 shipped.
  **STOP rule:** no new persisted key namespace or record kind, and no reordering of the write
  phases. If the invariant cannot be met without either, stop, say so in `build-notes.md`, and
  return to Plan.
- **Repro instruction:** on `origin/main` (`41ef9cf`), wrap a redb store so `scan` answers
  `ScanCapExceeded`, and call `Gateway::recover()`: it returns that error.
- **External dependencies:** `typos`, `docs-renderer`
- **Test file:** `crates/server/tests/recovery_pages_past_scan_cap.rs` (new)
- **Citations expected:** cite `path:line` on the target branch for every change. Peer
  callsites: `checked_page` (`gc.rs:2261`); the paging loop in `resolve.rs:240`.
- **Prior-art check (triage cycles):** see the parent brief. #652 v5–v7 paged this walk before
  the allocator was safe, and that is why they were rejected. Round 1's leg 6 and its paged walk
  (`iteration-v1/patch.diff`, `ops.rs`) drew no finding of their own.
- **Disposition hint:** likely-fix
- **Depends on:** child-3
<!-- pdca:end child-4 -->
