# Brief — issue 687 / inode-allocator-never-mints-a-live-id

> The Plan artifact (docs 02 §PLAN). Do reads ONLY this file. The field labels below are
> parsed by the driver — keep the `- **Label:** value` shape.
>
> **Plan round 2 (2026-12-17). This brief is the parent of a four-way split and is not built
> as one slice.** Round 1 (`iteration-v1/`) built everything as one patch: 15 production
> files, 180 KB, 4 independent outcomes. The T4 review blocked it with 10 findings, and the
> maintainer answered `iterate-plan` with "split along the sizing seams". This brief records
> the decisions the round-1 sign-off left to re-plan, taken with the maintainer in this
> session, and the child plan the splitter turns into child briefs:
> (1) **segmented resolution is in scope** for the name-binding child;
> (2) **ListObjects is out**, filed as getwyrd/wyrd#1244, with a `// deferred: #1244` marker;
> (3) **a stray `inode:u64::MAX` must not stop new writes for good**: with no successor the
> allocator starts again from 1 and hands out the first free id;
> (4) **the 2 s allocation budget is a retry budget**, not a strict deadline: no commit starts
> once it is spent, and a commit in flight runs to the backend's own deadline;
> (5) **code structure**: one place in core turns a name into a served generation; the
> allocator and seed move out of the CLI module into core; one chunk-id minter; the page
> sanity check is written once, in core.

- **Slug:** inode-allocator-never-mints-a-live-id
- **Track:** alpha
- **Defect:** three faults, all reachable today whenever `meta:next_inode` is absent, damaged
  or seeded below a deleted id. On `origin/main` `41ef9cf`:
  **(A) A write can be handed an identity that already addresses another object's bytes.**
  `alloc_inode` (`crates/server/src/cli/store.rs:86-119`) returns whatever `meta:next_inode`
  says: an absent counter answers `1` (`store.rs:93`), a stale one answers an id below a live
  or deleted object, unparseable bytes fail every allocation (`store.rs:92`), and at
  `u64::MAX` the `id + 1` (`store.rs:99`) panics in debug and wraps to `0` (ROOT) in release.
  Both CLI `put` paths derive chunk ids from the inode, `(inode_id << 64) | seq`
  (`chunk_id_minter`, `store.rs:301-308`, used at `cli/put_get.rs:107-108` and
  `store.rs:395-396`), and `write_new_object` writes fragments before the create commit
  (`crates/core/src/write.rs:401-402`). A reused id therefore writes over a live object's
  fragment files and loses the acknowledged object; a reused *deleted* id re-mints chunk ids
  that `unlink` just handed to GC as orphans (`crates/core/src/metadata/ops.rs:162`). The
  gateway and multipart mint chunk ids from ADR-0019's random epoch (`ChunkIds`,
  `crates/server/src/lib.rs:494-513`), so there a reused live id costs a false `Conflict`.
  A reused id also restarts at version 1 and can collide with an outstanding
  `retire:bytes:g:<id>:<version>` obligation of the deleted object (round-1 review).
  **(A') A name is resolved to an id in one read and the id is used in later reads with no
  check that the name still binds it.** Flat overwrite: `lib.rs:368-374` resolves, reads the
  record, and commits requiring only that record's bytes (`write::commit_overwrite` →
  `ops.rs:532-535`); the dirent is not in the batch. Reads: `read::read_path`
  (`crates/core/src/read.rs:625-634`, behind the gateway's whole-object GET at `lib.rs:471` and
  `cluster_store_get` at `cli/store.rs:428`) and `read::committed_inode` (`read.rs:578-593`,
  behind the streamed GET, ranged GET and HEAD at `lib.rs:647`, `:743`, `:855`). The gateway then
  calls the chunk-map resolver itself with `inode_key(inode_id)` (`lib.rs:660`, `:753`), and the
  resolver, when a generation is retired mid-resolve, restarts by inode key alone
  (`crates/core/src/metadata/resolve.rs:466`, `resolve_current_chunk_map` `:605-640`). If the
  name is deleted and its id re-issued at any point in that sequence, an overwrite commits over
  the new object and a GET or HEAD serves the new object's bytes or metadata under the old
  name. The staged supersede flip already pins the dirent with the record
  (`crates/core/src/staged_publication.rs:1062-1064`). ListObjects has the same gap
  (`lib.rs:1145`), filed as getwyrd/wyrd#1244.
  **(B) Recovery cannot start on a store merely too large to scan.**
  `metadata::high_water_marks` walks `inode:` with one `scan` (`ops.rs:695`), which fails with
  `ScanCapExceeded` past `SCAN_CAP = 2^20` (`crates/traits/src/lib.rs:286`), so
  `Gateway::recover` (`lib.rs:222-230`) fails and the gateway never starts. `scan_page`
  escapes the cap but gives no snapshot, so a paged floor can land below a live id. That is
  harmless only once (A) and (A') hold.
- **Success criterion:** each child's own Success criterion passes at its Check; this parent
  completes when all four children are accepted. The children's binding tests, together, cover:
  a reused id never damages another object's fragments (child 1); a name-addressed read or
  overwrite never reaches a record its name did not bind when the record was read, including
  across a segmented-resolve restart (child 2); the allocator never hands out an occupied id or
  0, never wraps, never fails for good on a damaged counter or a stray `inode:u64::MAX`, and
  every allocation and seed finishes in bounded time (child 3); recovery starts on a store past
  the scan cap (child 4).
- **Falsifiability:** every child's binding test is in-process (redb on disk or in memory,
  `FsChunkStore`, `MemCoordination`, Tokio test, no network, no external service) and red on
  `origin/main` `41ef9cf`: see each child.
- **Invariant to restore:** **an identity handed to a writer, or obtained by resolving a name,
  never addresses durable state the caller does not own, however stale, low, absent or damaged
  `meta:next_inode` is; and the id space never wraps, never yields ROOT, and is never closed
  for good while free ids remain.** Concretely: (i) no chunk id a write mints equals one that a
  committed map, a `pending:` lease or the orphan ledger still names, whatever inode id the
  write was given; (ii) an id is handed out only when nothing durable is keyed by it — no inode
  record and no outstanding `retire:bytes:g:<id>:` obligation — at the moment the allocation
  commits; two writers handed the same id cannot both commit, and the loser changes nothing
  another object owns; (iii) a record is served or overwritten for name N only if N was bound
  to that record's id when the record was read, on every path including a resolver restart;
  (iv) every allocation and every counter seed finishes in bounded time, and a seed that gives
  up never leaves the store unable to allocate once contention ends; (v) recovery reads
  `inode:` in bounded pages, and the floor it derives is a starting point, not a safety
  property.
  **Structure (maintainer decision 2026-12-17):** exactly one place in core turns a name into a
  served generation and holds the binding over everything it returns, restarts included; every
  name-addressed read in the gateway gets its record from there, and the inode-keyed resolver
  stays for the custodian, which addresses by inode on purpose (`gc.rs:1425`,
  `backfill.rs:156`, `rebalance.rs:372`, `reconstruction.rs:702`, `restore.rs:1418`,
  `orphan_identity.rs:1388`). One core module owns every write of `meta:next_inode`; the
  gateway and multipart stop reaching into `crate::cli` for it (`lib.rs:229`, `:382`,
  `multipart.rs:508`). Every write path mints chunk ids one way (ADR-0019).
  **Source:** `docs/principles.md` §5 **C-1** (maintainer's rule 2026-07-25: "failure scenarios
  that are permanent or lead to loss of data are never an option in Wyrd") — a reused id loses
  an acknowledged write, serving another object's bytes under a name is a data leak, and a
  store that refuses every new object because of one stray record is a permanent failure.
  Corroborated by ADR-0019 decision 2 (`docs/design/adr/0019-chunk-format-layout.md:37-42`) and
  the multi-writer invariant of #477/#487 (`lib.rs:515-522`). SELF-TEST: no single module can
  satisfy this — the allocator alone cannot (deleted-id reuse reaches readers), the minter
  alone cannot (live ids still handed out), the read lookup alone cannot (fragments
  overwritten).
- **Repo + branch target:** getwyrd/wyrd @ main
- **Depends on:** none   (#652 shipped as PR #689, merged)
- **Ordering note:** parent of the split; the children carry the ordering. Child 1 (minter)
  and child 2 (name binding) are independent; child 3 (allocator) depends on both because its
  repair of a damaged counter re-issues deleted ids, which main refuses today and which is safe
  only once 1 and 2 hold; child 4 (paged walk) depends on 3. Children 1 and 2 both edit
  `crates/server/src/lib.rs` (1: the `ChunkIds` docs, `:480-522`; 2: the GET/HEAD and overwrite
  paths and the ListObjects marker) and may both edit `crates/core/src/metadata/ops.rs`, so they
  are `Conflicts with` each other and run in different waves. Alpha track at 0/6 on
  2026-12-17 (`scripts/plan-cap --track alpha --need 4`: room for 6); no cap override.
- **Surfaces:** data
- **Difficulty:** high
- **Do model:** opus
- **Size budget:** split — round 1 built this as one slice (15 production files, 180 KB,
  `iteration-v1/size-signal.json`) and the maintainer chose `iterate-plan` to split it; see
  Scope.
- **Scope:** four children, each one logical fix.
  **Child 1 — CLI chunk ids leave the inode.** Both CLI `put` paths (`put_get.rs:107-108`,
  `store.rs:395-396`) mint chunk ids under ADR-0019's coordination-free scheme, the one the
  gateway uses (`ChunkIds`, `lib.rs:494-513`; the CLI is a child module of the crate root and
  can reach it). `chunk_id_minter` and its unit test (`crates/server/src/cli/tests.rs:459-472`)
  are deleted, not kept as a second scheme. Docs that describe inode-derived ids are corrected
  (`lib.rs:488`, `:522`, `ops.rs:684-687`, `store.rs:310-325`,
  `crates/core/src/metadata/segmented_shape_invariants.rs:738-749`). Out: the allocator, the
  name binding, recovery.
  **Child 2 — a resolved id is used only while its name binds it.** Removes (A') for the flat
  overwrite, `read_path`/`read_object`, `committed_inode`, HEAD, and the streamed and ranged
  GET, **including the resolver's restart after a mid-resolve retirement**. Holds the
  structure invariant: one place in core produces the served generation for a name. The check
  must hold even if the id is deleted and re-issued more than once inside one lookup (a dirent
  byte compare alone carries only the id). The ListObjects site (`lib.rs:1145`) gets
  `// deferred: #1244`. Out: the allocator, the minter, ListObjects itself, the custodian's
  inode-keyed resolves, chunk reading and streaming.
  **Child 3 — the allocator stops trusting the counter.** `alloc_inode` and
  `seed_next_inode_floor` move into one `wyrd-core` module (reachable from `crates/dst`; core
  has no runtime, so the wait and clock come from the caller, as multipart Create does); the
  `wyrd_server::cli` names stay as delegates with unchanged signatures; the gateway and
  multipart call core directly. The allocator never hands out an id that has an inode record
  or an outstanding `retire:bytes:g:<id>:` obligation; once it has passed an occupied id, no
  later allocation re-examines it; with no successor (`u64::MAX`) it starts again from 1 and
  takes the first free id, failing only when none is found within the budget, never returning
  0 and never wrapping; an unparseable counter is replaced by compare-and-set on the exact bytes
  read and attributed on the audit seam (`attribute_unreadable_next_inode`, `store.rs:281`),
  including when that replacement lands but answers `CommitUnknownResult`. The budget is a
  retry budget: no commit (including a progress write) starts once it is spent; documented as
  such. The seed's retry is bounded, giving up leaves the counter as it was and recovery
  returns `Ok`, and its audit outcome never claims "left in place" without having observed it.
  Discharges `deferred: getwyrd/wyrd#687` at `store.rs:180`, `store.rs:248`, `lib.rs:228`,
  `ops.rs:676`. Adds the seeded Tier-0 DST leg (concurrent allocate-then-create writers,
  commit ambiguity armed, the counter damaged directly while a writer is in flight, the ledger
  counting creates that landed with an unknown result). Out: the minter, the name binding,
  paging.
  **Child 4 — recovery reads `inode:` in pages.** `high_water_marks` walks `inode:` in bounded
  pages instead of one `scan`, keeping #652's totality rules (key before value, damaged rows
  attributed and skipped, a store fault propagates). The page sanity check is written once, in
  core (the custodian's `checked_page`, `crates/custodian/src/gc.rs:2255-2292`, is the model;
  moving the custodian onto it is not in this split). Its doc states why a missed key is now
  harmless. Out: everything else.
  **STOP rule (every child).** No new persisted key namespace or record kind, no reordering of
  the write phases (intent → fragments → commit). If an invariant cannot be met without either,
  stop, say so in `build-notes.md`, and return to Plan.
  / out of scope: a writer that never reads `meta:next_inode` (pre-#477 binary; ADR-0050
  decision 2, #1134); changing ADR-0019's scheme itself; everything #652 shipped; ListObjects
  (#1244); seeded DST for the bucket paths (#1226); a reserving record or reordered commit for
  the inode id.
- **Repro instruction:** on `origin/main` (`41ef9cf`): open a redb store and an `FsChunkStore`
  in a tempdir, `cluster_store_put` key `a` with bytes `A`, delete `meta:next_inode`,
  `cluster_store_put` key `b` with bytes `B` (answers `Conflict`), then `cluster_store_get` key
  `a`: it no longer returns `A`.
- **External dependencies:** `typos`, `docs-renderer`
- **Test file:** per child (each adds exactly one new test file; see the split proposal).
- **Citations expected:** cite `path:line` on `origin/main` for every change; peer callsites
  are named per child.
- **Prior-art check (triage cycles):** by path (`crates/server/src/cli/store.rs`,
  `cli/put_get.rs`, `crates/core/src/metadata/ops.rs`, `crates/core/src/metadata/resolve.rs`,
  `crates/core/src/read.rs`, `crates/server/src/lib.rs`) and keyword (`alloc_inode`,
  `high_water_marks`, `687`). Merged: #427, #487 / `fdd34f1`, #689 (#652). Rejected: #652
  iterations v5-v7 (an `alloc_inode` guard over a paged floor); #687 round 1
  (`iteration-v1/`, one oversized patch; its findings are carried into the children). Open PRs
  on these paths: none (re-checked 2026-12-17).
- **Disposition hint:** likely-fix

## Round-1 findings carried into the children

- Child 2: the segmented restart escape (`resolve.rs:466`, `:610`); the "re-issued more than
  once inside one lookup" path must be driven by a test, not just written.
- Child 3: version-1 collision with an outstanding `retire:bytes:g:<id>:<v>`; audit lost when a
  counter repair answers `CommitUnknownResult`; "left in place" reported without re-reading the
  counter; the DST ledger skipped creates with unknown result; the DST leg mints with its own
  minter, so it covers the allocator only and must not claim the fragment-overwrite harm; a
  commit started after the budget was spent.
- All: round 1's C4-ci timed out in `crates/server/tests/request_capacity_planes.rs`, which the
  patch did not touch (passes alone in 0.25 s) — environment, re-run.

## STOP discipline

Draft only until Check sign-off. Pushing to a feature/draft branch and opening a draft PR MAY
happen during the cycle (useful for CI feedback). The PR MUST NOT be marked ready before
sign-off accepts.
