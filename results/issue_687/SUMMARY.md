# Result — issue 687 / inode-allocator-never-mints-a-live-id

## 1. Spec (from brief.md)              ← Check verifies against THIS
- Defect: three faults, all reachable today whenever `meta:next_inode` is absent, damaged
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
- Success criterion: each child's own Success criterion passes at its Check; this parent
  completes when all four children are accepted. The children's binding tests, together, cover:
  a reused id never damages another object's fragments (child 1); a name-addressed read or
  overwrite never reaches a record its name did not bind when the record was read, including
  across a segmented-resolve restart (child 2); the allocator never hands out an occupied id or
  0, never wraps, never fails for good on a damaged counter or a stray `inode:u64::MAX`, and
  every allocation and seed finishes in bounded time (child 3); recovery starts on a store past
  the scan cap (child 4).
- Repo + branch target: getwyrd/wyrd @ main
- Scope: four children, each one logical fix.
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

## 2. Disposition claimed               ← sign-off confirms or overrides
- Outcome: likely-fix
- Confidence: medium
- Recommendation: (set by Do)

## 3. Correctness (Check — chain)
- C1 Spec: none — brief.md
- C2 Reproduction (red pre-fix): none — N/A — close disposition (no patch to verify)
- C3 Change: none — patch.diff
- C4 Verification (red→green): none — N/A — close disposition (no patch to verify)
- C5 Causal adequacy: none — reviewer + human sign-off

## 4. Conformance (Check — stack)
- T1 Structure: none — N/A — close disposition (no patch to verify)
- T2 Shape: none — N/A — close disposition (no patch to verify)
- T3 Runtime: none — N/A — close disposition (no patch to verify)
- T4 Contribution: none — N/A — close disposition (no patch to verify)
- T5 Judgment: none — reviewer + human sign-off
- T5 judgment: → see §5.

## 5. Advisory review (artifact-only, decorrelated)
Reviewer ran without build-notes.md. Summary:

# Advisory review — SKIPPED (close disposition)

The reviewer leaf was skipped: this bundle's Plan concluded a close / no-fix disposition (split), so there is no patch to review.

- NEEDS-HUMAN — Confirm the close disposition 'split' (no patch was built). Override to a fix path (iterate-to-Do) if the close is wrong.


### Finding triage — shadow mode, does not route (docs/finding-triage.md)

Triage unavailable this round: ModuleNotFoundError: No module named 'anthropic'

## 6. NEEDS-HUMAN — items the human must clear before sign-off
- [x] Confirm the close disposition 'split' (no patch was built). Override to a fix path (iterate-to-Do) if the close is wrong.

## 7. Proven / not proven
- Proven by which oracle: gates overall = pass (stub oracles).
- Unproven / needs manual run: anything flagged in §6.

## 8. Ready-to-ship attachments
- patch.diff
- tracker-comment.md     (ALWAYS, every tracker item)
- build-notes.md         (builder rationale — for the human, not the reviewer)

## 9. Check sign-off                     ← human completes Check here
- Disposition confirmed / overridden:
- Outcome: merged-wider
- Iteration delta (if iterating):
- By / date: Eduard Ralph / 2026-12-16

## 10. Act candidates (hints for the next Act review)
- (empty is the common case)
