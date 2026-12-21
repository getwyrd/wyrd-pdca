# Brief — issue 687 / inode-allocator-never-mints-a-live-id

> The Plan artifact (docs 02 §PLAN). Do reads ONLY this file. The field labels below are
> parsed by the driver — keep the `- **Label:** value` shape.
>
> Plan round 1. Carved out of #652 at its v7 re-plan (2026-08-04) after #652 spent seven Do
> rounds on an allocator guard no brief had specified. This brief is that missing spec.
> Plan decisions taken with the maintainer in this session (2026-12-16): normal brief, not a
> design proposal, because the fix stays inside the current data model and inside ADR-0019;
> one bundle, part A before part B; every `deferred: getwyrd/wyrd#687` marker on main is
> in scope; the allocator moves to `wyrd-core` so seeded Tier-0 DST can reach it; a writer
> that never reads the counter (a pre-#477 binary) is out of scope (ADR-0050's writer fence
> owns it).
> Revised the same day after the antagonistic plan review (`plan-advisory-plan-reviewer.md`,
> four findings, all upheld). The revision adds part A(5) (a name's binding is pinned
> wherever a resolved id is read or overwritten), legs 7-9, a self-repairing allocator for an
> unparseable counter, and a DST fault that actually damages the counter. It also restates
> the tracker's "id held through the commit" acceptance in terms of harm. Two of these widen
> what the maintainer agreed earlier and are flagged for confirmation at sign-off: the
> read-lookup change (A5), and the restated acceptance wording (see Invariant (i)).

- **Slug:** inode-allocator-never-mints-a-live-id
- **Track:** alpha
- **Defect:** three faults. The first makes the third safe to fix, and the second is what
  makes reuse of a *deleted* id unsafe even after the first is fixed.
  **(A) A write can be handed an identity that already addresses another object's bytes.**
  `alloc_inode` (`crates/server/src/cli/store.rs:86-119`) returns whatever `meta:next_inode`
  says, with no check against what the store holds: an absent counter answers `1`
  (`store.rs:93`), a stale or recovery-repaired counter answers an id below a live or
  recently deleted object, unparseable bytes fail the allocation outright (`store.rs:92`,
  `?` on the parse), and at `u64::MAX` the `id + 1` (`store.rs:99`) panics in a debug
  build and wraps to `0` (the ROOT inode) in release, which has no overflow checks. The
  harm is set by how chunk ids are made. Both CLI `put` paths derive them from the inode,
  `(inode_id << 64) | seq` (`chunk_id_minter`, `store.rs:301-308`, called at
  `cli/put_get.rs:107-108` and `cli/store.rs:395-396`), and `write_new_object` writes
  fragments **before** the create commit (`crates/core/src/write.rs:401-402`). So a reused
  id writes over the live object's fragment files (the FS store publishes by
  `fs::rename`, which replaces, `crates/chunkstore-fs/src/lib.rs:389`); the create then
  loses on `require_absent(inode_key(id))` (`crates/core/src/metadata/ops.rs:63`) and the
  acknowledged object reads back wrong. The same happens between two writers both in
  flight: one has written fragments and not yet committed while the other is handed the
  same id. A reused id whose object was *deleted* re-mints that object's chunk ids, which
  `unlink` has just handed to GC as orphans (`ops.rs:162`, doc `:142-151`), so GC later
  reclaims the new object's fragments. The S3 gateway and multipart Complete
  (`crates/server/src/lib.rs:382`, `crates/server/src/multipart.rs:508`) mint chunk ids
  from ADR-0019's random epoch (`lib.rs:475-513`), so there a reused *live* id costs only a
  false `Conflict`. A reused *deleted* id costs more, through (A').
  **(A') A name is resolved to an id in one read and the id is used in later reads, with no
  check that the name still binds it.** The gateway's flat overwrite resolves the name
  (`lib.rs:368`), then reads the inode record (`lib.rs:370-372`), then commits requiring
  only that record's exact bytes and the bucket (`write::commit_overwrite`,
  `crates/core/src/write.rs:333-341` → `metadata::commit_chunk_map_superseding_leased`,
  `ops.rs:532-535`). The dirent is not in the batch. Reads have the same gap: `read_path`
  (`crates/core/src/read.rs:625-634`) and `committed_inode` (`read.rs:578-593`, behind the
  streamed GET, the ranged GET and HEAD at `lib.rs:647`, `:743`, `:855`) resolve and then
  read the record separately. If, between those two reads, the name is deleted and its id
  re-issued to a new object (possible whenever the counter sits at or below a deleted id),
  an outstanding overwrite commits over the new object (its exact-byte CAS matches the
  record it just read) and an outstanding GET or HEAD returns the new object's bytes or
  metadata under the old name. Distinct chunk ids do not prevent either. The staged
  publication path already closes this: its supersede flip requires the dirent's exact
  binding as well as the prior record (`crates/core/src/staged_publication.rs:1062-1064`).
  The flat overwrite and the two read lookups do not.
  **(B) Recovery cannot start on a store merely too large to scan.**
  `metadata::high_water_marks` walks `inode:` with one `MetadataStore::scan`
  (`ops.rs:695`), which is complete-or-fail-loud at `SCAN_CAP = 2^20`
  (`crates/traits/src/lib.rs:286`, `:1352-1356`). A store past the cap stops
  `Gateway::recover` (`lib.rs:221-229`, called before serving at
  `cli/s3_role.rs:458`), so the gateway never starts. `scan_page` exists to escape exactly
  that cap (`traits/src/lib.rs:1358-1400`), but its clause 4 gives no snapshot: a key
  inserted behind the cursor may be missed (`:1390-1398`), so a paged floor can land
  below a live id. That is harmless only once (A) and (A') hold, which is why they come
  first.
- **Success criterion:** the new test target `crates/server/tests/inode_allocator_safety.rs`
  passes, red on `origin/main` and green with the fix, driving only API that already exists
  and is public on main (`wyrd_server::cli::{alloc_inode, cluster_store_put,
  cluster_store_get, seed_next_inode_floor}`, `wyrd_server::Gateway::{new, recover,
  put_object, get_object}`, the gateway's `head_object` from its `ObjectGateway` impl,
  `wyrd_core::metadata::{unlink, inode_key, dirent_key}`, `wyrd_core::read::resolve`,
  `RedbMetadataStore` incl. `with_scan_cap`, `FsChunkStore`, `MemCoordination`), with these
  legs:
  1. **Absent counter.** Object A is stored through `cluster_store_put` (redb +
     `FsChunkStore`); `meta:next_inode` is then deleted; object B (different key, different
     bytes) is stored the same way. B's PUT commits, and **A and B both read back
     byte-identical** through `cluster_store_get`.
  2. **Stale counter.** Same as leg 1, with `meta:next_inode` set to A's inode id instead
     of deleted: same assertions.
  3. **Deleted id.** A is stored, its chunk ids captured from its committed inode record,
     A is removed with `metadata::unlink` (which writes A's fragments into the GC orphan
     ledger), `meta:next_inode` is set back to A's former inode id, and B is stored. **No
     chunk id in B's committed chunk map equals any chunk id A had.** (This leg is what a
     check on the inode key alone cannot pass: A's inode key is gone, so the id is "free",
     yet its chunk ids are still owned by the orphan ledger.)
  4. **Exhausted id space.** With `meta:next_inode` at `u64::MAX`, `alloc_inode` returns
     `Err` (no panic, no `Ok(0)`), and the stored counter is unchanged afterwards. And over
     a store holding a raw `inode:18446744073709551615` record, `Gateway::recover` still
     returns `Ok(())` and the next `alloc_inode` returns `Err`, not an id.
  5. **Bounded seed, then the store still writes.** Over a `MetadataStore` wrapper (around a
     real redb store) whose every `commit` answers `Conflict` while a test switch is on, and
     whose `meta:next_inode` bytes do not parse (e.g. `not-a-number`), `Gateway::recover`
     returns `Ok(())` within a fixed test timeout (mirror the `within` helper,
     `crates/server/tests/gateway_recover_totality.rs:179-213`). The test then turns the
     switch off and, through the same wrapper, a new-key `cluster_store_put` commits, the
     object reads back byte-identical, and `meta:next_inode` afterwards parses as a number
     above every committed inode id. (On main recover loops forever, so the first assertion
     is red. An implementation whose seed gives up and leaves the bad bytes for an allocator
     that rejects them fails the second half: that is the write-dead store
     `store.rs:182-185` already rules out.)
  6. **Recovery past the scan cap (part B).** Over a redb store opened with
     `with_scan_cap(k)` and holding more than `k` committed `inode:` records (so `scan`
     answers `ScanCapExceeded` while `scan_page` works), and with `meta:next_inode`
     **deleted before recovery** (otherwise a counter already above the records would make
     the floor check vacuous), `Gateway::recover` returns `Ok(())` and the next
     `alloc_inode` returns exactly (highest stored inode id + 1), the same floor an
     uncapped store seeds. Use inode ids whose decimal order differs from their byte order
     (e.g. 2 and 10), since pages arrive in byte order.
  7. **Two writers share an id across the fragment-write window.** Writer W1
     (`cluster_store_put`, key `w1`, bytes `P`) is stopped after it has written its
     fragments and before its create commit. While it is stopped, `meta:next_inode` is set
     to W1's inode id and writer W2 (key `w2`, bytes `Q`) runs up to the same point and is
     stopped. W1's commit then runs, then W2's. Drive the stops with `MetadataStore`
     wrappers that hold a writer at its create commit. Find that commit by its content, not
     its position: it is the batch whose public `puts` (`WriteBatch::puts`,
     `crates/traits/src/lib.rs:1516`) include `dirent_key(ROOT, <key>)`, and the `inode:` key
     it puts gives W1's id. The allocator commits through the same store, so counting
     commits would stop at the wrong one. The test asserts both stops were reached, else it
     fails. Use an object with more than
     one fragment. Every PUT that returned `Committed` reads back byte-identical, at most one
     of `w1`/`w2` is bound to that inode id, and a writer that did not commit left no
     dirent. (This is the tracker's "id held from allocation through the metadata commit"
     case, tested by its harm: see Invariant (i).)
  8. **An overwrite in flight across delete-and-reuse.** A gateway (`Gateway::new` over a
     `MetadataStore` wrapper around redb, `FsChunkStore`, `MemCoordination`; mirror
     `open_gateway`, `gateway_recover_totality.rs:133-139`) stores `k` = bytes `A` (keys `k` and `j` have no `/`, so no bucket is pinned). A
     one-shot hook in the wrapper is armed to fire on the first `get` of `inode_key(A's id)`
     that follows a `get` of `dirent_key(ROOT, "k")`. When it fires, the hook (on the inner
     store, before answering) unlinks `k`, sets `meta:next_inode` to A's former id, and
     stores `j` = bytes `B` through `cluster_store_put`, so `j` takes A's former id. Then
     `put_object("k", C)` runs through the wrapper. The test asserts the hook fired, then:
     **`j` reads back `B`**. `k`'s PUT either returns an error or commits, and if it commits,
     `k` reads back `C`.
  9. **A read in flight across delete-and-reuse.** The same setup and hook as leg 8, driven
     by `get_object("k")`, and again, re-armed, by `head_object("k")`. Neither ever answers
     with `j`'s bytes, size or ETag. Each answers `None` or an error, or (only if the
     implementation retries onto a later binding of `k`) `k`'s current object. Assert that
     the hook fired in both runs.
  Supplementary, not demonstrable by the per-fix gate (see Verification posture): the
  seeded DST leg appended to `crates/dst/tests/concurrency.rs` passes under
  `cargo xtask dst` inside the gating `cargo xtask ci`.
- **Falsifiability:** every leg goes red in-process on the C4-verify worktree (redb on
  disk, `FsChunkStore`, Tokio test, no network, no external service), on `origin/main`:
  legs 1-2 because B is handed A's inode id and overwrites A's fragment files, so A no
  longer reads back; leg 3 because B's chunk ids are `(A_id << 64) | seq`, A's exact ids;
  leg 4 because `id + 1` overflows (the test profile has overflow checks, so it panics);
  leg 5 because `seed_next_inode_floor`'s retry loop has no bound (`store.rs:187-249`), so
  the timeout fires; leg 6 because `high_water_marks`'s single `scan` returns
  `ScanCapExceeded` and `recover` propagates it; leg 7 because both writers mint the same
  chunk ids, so W2's fragments replace W1's files and W1, which commits, reads back `Q` or
  fails its checksum; leg 8 because the overwrite's commit requires only the record it read
  (`j`'s), so it commits and `j` reads back `C`; leg 9 because `read_path` and
  `committed_inode` serve the record they read, which is `j`'s. Legs 7-9 assert their hook
  fired, so a stop that is never reached fails the leg instead of letting it pass vacuously.
  The DST leg's red cannot be shown by the per-fix gate (it calls allocator API this slice
  adds to core). Do demonstrates it with a temporary negation (see Verification posture).
- **Invariant to restore:** **an identity handed to a writer, or obtained by a reader or
  writer by resolving a name, never addresses durable state that caller does not own,
  however stale, low, absent or damaged the persisted `meta:next_inode` counter is.**
  Concretely, over every write path that allocates an inode (CLI local, CLI cluster, S3
  gateway, multipart Complete) and every path that acts on a resolved id (flat overwrite,
  staged supersede, GET, ranged GET, streamed GET, HEAD, DELETE):
  (i) **an id is held from allocation through the metadata commit**, meaning that until the
  commit, no other writer handed the same id can damage this writer's fragments or commit
  an object that this writer's commit then overwrites. At most one of them commits; the
  other answers `Conflict`, and nothing another object owns is changed. No allocation
  returns an id whose inode record exists when the allocation commits. The tracker
  phrases this acceptance as "the id is held … not merely across the counter bump", and
  suggests a reserving record or reordered phases may be needed. This brief meets the
  harm that sentence names (fragment overwrite in the window, legs 7 and the DST leg)
  without either, because chunk ids no longer derive from the inode. What remains after
  counter damage is that one of two writers can get a spurious `Conflict`, so its PUT fails
  and is not acknowledged. Nothing acknowledged is lost. The tracker's suggested
  mechanism is not adopted. **This is a recorded change to the issue's acceptance wording,
  for the maintainer to confirm at sign-off.**
  (ii) no chunk id a write mints can equal a chunk id that a committed chunk map, a
  `pending:` lease or the orphan ledger still names, whatever inode id the write was given.
  (iii) the id space fails closed at its end, so it never wraps and never yields ROOT (0).
  (iv) every allocation and every counter seed finishes in bounded time, and a seed that
  gives up never leaves the store unable to allocate once contention ends.
  (vi) a record is served, or overwritten, for name N only if N was bound to that record's
  id at the time the record was read. An id re-issued after N was deleted therefore never
  reaches N's readers or overwriters.
  Once (i)-(iv) and (vi) hold, the floor recovery derives is a starting point, not a safety
  property, and (v) recovery reads the `inode:` namespace in bounded pages.
  **Source:** `docs/principles.md` §5 **C-1** (wyrd-pdca; authoritative maintainer rule
  2026-07-25: "failure scenarios that are permanent or lead to loss of data are never an
  option in Wyrd"); a reused id loses an acknowledged write, which is the `sev:critical`
  definition the issue is triaged under, and serving another object's bytes under a name is
  the "data … leak" half of the same label. Corroborated by ADR-0019 decision 2
  (`docs/design/adr/0019-chunk-format-layout.md:37-42`, Accepted: chunk ids are generated
  "without central coordination"), by the multi-writer invariant of #477/#487
  (`crates/server/src/lib.rs:515-522`), and by proposal 0016's flip, which pins "the dirent
  and inode … on both branches" (`staged_publication.rs:1037-1038`). SELF-TEST: no single
  module can satisfy this. The allocator alone cannot (legs 3, 8, 9). The minter alone
  cannot (legs 1, 2 and 4 still hand out a live inode id or wrap). The read lookup alone
  cannot (legs 1-7).
- **Repo + branch target:** getwyrd/wyrd @ main
- **Depends on:** none   (#652 shipped as PR #689, merged; this builds on it)
- **Ordering note:** single bundle; nothing in flight touches these files (no open PR on
  `cli/store.rs`, `cli/put_get.rs`, `metadata/ops.rs`, `core/src/read.rs`,
  `core/src/write.rs`, `staged_publication.rs`, `server/src/lib.rs` or
  `dst/tests/concurrency.rs`, re-checked 2026-12-16 at the plan-review revision). Briefed
  with the alpha track at 0/6 after the 2026-12-16 cleanup of six stale bundles; no cap
  override.
- **Surfaces:** data
- **Difficulty:** high
- **Do model:** opus
- **Size budget:** accepted — maintainer decision 2026-12-16 to keep A and B as one bundle: B (paging the recovery walk) is only safe once A holds, so a B-only child would either ship the #652 hazard or wait on A anyway, and B itself is one function plus one test leg. The STOP rule in Scope caps the growth that sank #652. The plan-review revision adds A(5): one dirent `require` in the flat overwrite commit (a peer already does it) and one binding check in the two core read lookups. A(5) is what makes the deleted-id reuse that A allows safe, so it cannot ship separately from A either. It widens the earlier "read path out of scope" decision, and that widening is for the maintainer to confirm at sign-off.
- **Scope:** remove the causes, in this order, and discharge every marker that defers
  to this issue.
  **A.** (1) The allocator stops trusting the counter: it never hands out an id whose inode
  record exists, it fails closed at the end of the id space, and once an allocation has
  passed an occupied id no later allocation re-examines it (a stale counter is repaired by
  use, not re-walked on every PUT). An **unparseable** counter is treated like an absent
  one, as information it cannot trust: the allocator replaces it through a compare-and-set
  on the exact bytes it read, and attributes the replacement on the audit seam the way the
  seed does (`attribute_unreadable_next_inode`, `crates/server/src/cli/store.rs:281`,
  called at `:221-229`). It never fails every allocation on those bytes.
  (2) No write path's chunk ids derive from its inode id:
  the two CLI `put` paths (`put_get.rs:107-108`, `store.rs:395-396`) come under ADR-0019's
  coordination-free scheme that the gateway already uses, and `chunk_id_minter`'s unit test
  (`crates/server/src/cli/tests.rs:459-472`) goes with the scheme it pins. (3) Both writers
  of `meta:next_inode`, the allocator and the startup seed, live in `wyrd-core` (reachable
  from `crates/dst`; core has no async runtime, so waiting and the clock come from the
  caller, as multipart Create does). `wyrd_server::cli::alloc_inode` and
  `wyrd_server::cli::seed_next_inode_floor` keep their current signatures and delegate, so
  existing callers and tests (`crates/server/tests/backend_selection.rs:81-131`,
  `gateway_multi_writer.rs:282`, `s3_bucket_delete.rs:904`,
  `gateway_recover_totality.rs:386-448`) compile and pass unchanged. (4) The seed's retry is
  bounded. Giving up leaves the counter as it was and recovery returns `Ok`. That is safe
  only because of (1): the allocator neither trusts nor chokes on what the seed left, so
  the first allocation after contention ends repairs it (leg 5). #652's guarantee, that a
  recovered gateway is never left permanently unable to write, still holds. What changes is
  who carries out the repair when the seed gives up. Record that reasoning where the current
  `deferred` comment sits, and update `store.rs:182-185`, which today names the seed as the
  only repairer. (5) Wherever an id obtained by resolving a name is acted on, the name's
  binding is held for as long as it is used. The flat overwrite's commit requires the
  dirent's exact binding as well as the prior record. Mirror the staged supersede flip
  (`staged_publication.rs:1062-1064`), so `commit_written` (`lib.rs:368-374`) loses with
  `Conflict` when the name no longer binds the id it read. The core read lookups
  (`read::read_path` / `read_object`, `read.rs:625-634`, and `read::committed_inode`,
  `read.rs:578-593`) never return a record unless the name was bound to that record's id at
  the time the record was read. That must hold even if the id was deleted and re-issued
  more than once inside one lookup, so a check that only compares the dirent's bytes, which
  carry nothing but the id, is not enough on its own. A lookup that finds the binding moved
  resolves again (bounded) or answers as if the name were unbound; it never answers with
  the record it read. DELETE (`metadata::unlink`) already pins both and is not changed.
  **B.** `metadata::high_water_marks` reads `inode:` in bounded pages instead of one `scan`,
  keeping #652's totality rules unchanged (key read before value, damaged rows attributed
  and skipped, a store fault still propagates). Its doc states that the paged floor can
  miss a key inserted behind the cursor and why that is now harmless (part A).
  **Markers and docs.** Every `deferred: getwyrd/wyrd#687` on main is discharged, i.e. the
  deferred work is done and the comment is rewritten to say how, not deleted silently:
  `crates/core/src/metadata/ops.rs:676`, `crates/server/src/cli/store.rs:180`,
  `crates/server/src/cli/store.rs:248`, `crates/server/src/lib.rs:228`. Doc comments that
  describe the inode-derived chunk ids are corrected (`ops.rs:678-692`, `lib.rs:485-488`,
  `lib.rs:520-522`, `crates/core/src/metadata/segmented_shape_invariants.rs:738-749`,
  `store.rs:310-325`), as is any doc on the changed overwrite and read lookups that states
  what they require.
  **Tests.** The new `crates/server/tests/inode_allocator_safety.rs` (Success criterion),
  plus a seeded Tier-0 DST leg **appended to the existing**
  `crates/dst/tests/concurrency.rs`: concurrent allocate-then-create writers over the
  core allocator, with commit ambiguity armed on the simulated store, and with the counter
  **damaged directly**. Calling the seed is not damage: the seed only ever raises the
  counter (`store.rs:198-209`). So the leg must, at a seed-chosen point while at least one
  writer is between allocation and its create commit, delete `meta:next_inode`, or write it
  to a value at or below an id already handed out, or write unparseable bytes to it. Every
  seed must force at least one such event while a writer is in flight. Within that seed the
  leg must also assert that a later allocation was offered an id that was already handed
  out or is committed (the reuse candidate state was reached). A seed that never reaches it
  fails. Across seeds it asserts that (a) no two writers both commit under one inode id,
  and no allocation returns an id whose inode record was committed before that allocation
  committed; (b) no allocation returns 0 or wraps; (c) every allocation returns within its
  budget; and (d) every acknowledged object reads back intact, and a writer that lost left
  no dirent. **Do not add a new file under `crates/dst/tests/`** (see Verification posture
  for why).
  **STOP rule.** This slice adds **no new persisted key namespace or record kind** and does
  **not reorder the write phases** (intent → fragments → commit). A(5) needs neither: it
  adds a `require` of an existing key to an existing batch, and a re-read of existing keys.
  If the invariant cannot be met without either, stop, say so in `build-notes.md`, and let
  it return to Plan: that is the point where an ADR or design proposal is needed, and a Do
  round must not invent one.
  / out of scope: (1) a writer that never reads `meta:next_inode` (a pre-#477 binary in a
  rolling upgrade); fencing stale writers is ADR-0050 decision 2 (Proposed, #1134), and no
  such writer exists in the tree. (2) Changing ADR-0019's chunk-id scheme itself (settled,
  #487); this slice only brings the two CLI paths under it. (3) Everything #652 shipped:
  totality over damaged `inode:` rows and the deleted chunk-id floor; do not redo or
  revisit them. (4) Read-path changes other than the name-to-record lookup of A(5): chunk
  reading, segmented resolution and streaming stay as they are. GC, rebalance and backfill
  are out too. The custodian's inode-keyed commits already compare exact record bytes
  (`crates/custodian/src/backfill.rs:250-252`), so a reused id there conflicts rather than
  overwrites. (5) Seeded DST for the bucket paths (#1226). (6) A reserving record or a
  reordered commit for the inode id (the tracker's suggested mechanism): the STOP rule
  forbids both, and Invariant (i) states why the harm is closed without them.
- **Repro instruction:** on `origin/main` (`41ef9cf`), any leg of the Success criterion.
  Shortest: open a redb store and an `FsChunkStore` in a tempdir, `cluster_store_put` key
  `a` with bytes `A`, delete the `meta:next_inode` key, `cluster_store_put` key `b` with
  bytes `B` (answers `Conflict`), then `cluster_store_get` key `a`: it no longer returns
  `A`.
- **External dependencies:** `typos`, `docs-renderer`
- **Test file:** `crates/server/tests/inode_allocator_safety.rs` (NEW). It must be the
  patch's **only** new test file. The per-fix gate runs every added test in one
  `cargo test` invocation and adds `--cfg madsim` when any added test needs it;
  `wyrd-server` does not compile under `--cfg madsim` (checked at Plan: 4 tonic type errors
  in `wyrd-server` lib), so a second, new DST file would leave both legs with no test run.
  The DST leg therefore goes into the existing `crates/dst/tests/concurrency.rs`. Dry-run of
  the gate's classifier on the expected file set: `ADDED_TEST
  crates/server/tests/inode_allocator_safety.rs`, `CRATE crates/core`, `CRATE
  crates/server`.
- **Verification posture:** DEFAULT for the binding test: in-process, red on `origin/main`,
  green with the fix, at Check (C4-verify). The red leg reverts production code and keeps the
  test, so the test calls only API public on main (listed in the Success criterion); calling
  new core API from it would make the red leg fail to compile and report UNVERIFIABLE. The
  **DST leg is net-new coverage**: it calls the core allocator API this slice adds, so it has
  no pre-fix red to flip, and C4-verify does not run it. Its green is confirmed at Check by
  the gating C4-ci (`cargo xtask ci` runs `cargo xtask dst`, `xtask/src/main.rs:1749`,
  `:1785-1822`, 50 seeds). Do demonstrates its red with a temporary negation (for example,
  drop the occupied-id refusal or the end-of-space refusal from the core allocator, or make
  the CLI minter inode-derived again), runs `cargo xtask dst` to see it fail, restores it,
  and records the failing seed and assertion in `build-notes.md`. What is built and
  exercised at Check: the core allocator, the seed, the paged walk, the CLI minter change,
  the overwrite binding pin and the read-lookup binding check, all driven by the binding
  test; the DST leg is built and run by C4-ci.
- **Production reach:** the binding test drives the production functions
  (`cluster_store_put` / `alloc_inode` / `seed_next_inode_floor` / `Gateway::recover` /
  `Gateway::put_object` / `get_object` / `head_object`), so the live path is exercised. Two
  exceptions, declared: the CLI **local** path (`local_store_put`, `cli/put_get.rs:99`) is
  private and not driven by the test. It must use the same chunk-id minter as the cluster
  path, so it is covered by construction; Do cites both call sites. The streamed and ranged
  GET (`lib.rs:643`, `:736`) are not driven either. They reach the binding check only
  through `read::committed_inode`, which leg 9 drives through `head_object`.
- **Citations expected:** cite `path:line` on `origin/main` for every change. Peer callsites
  Do MAY open:
  coordination-free chunk ids: the gateway's minter, `ChunkIds::new` / `mint` and
  `random_chunk_epoch`, `crates/server/src/lib.rs:479-527` (same crate as the CLI paths);
  a commit that pins a name's binding with its record: the supersede flip,
  `crates/core/src/staged_publication.rs:1039-1064` (`RootTarget::Supersede` requires the
  dirent and the prior record), and `metadata::unlink`, `crates/core/src/metadata/ops.rs:181-188`;
  a counter replacement attributed on the audit seam: `attribute_unreadable_next_inode`,
  `crates/server/src/cli/store.rs:281`, and its call at `:221-229`;
  core code that needs a wait and a clock but has no runtime: `CreateRuntime`,
  `crates/core/src/multipart/create.rs:72-87`, its production impl `GatewayRuntime`,
  `crates/server/src/multipart.rs:1252`, and its simulator impl `SimRuntime`,
  `crates/dst/tests/multipart_admission.rs:199`;
  a paged walk in core: `read_group_range`, `crates/core/src/metadata/resolve.rs:225-260`
  (cursor loop over `scan_page`), and the page sanity check the custodian applies to every
  paged walk, `checked_page`, `crates/custodian/src/gc.rs:2255-2292` (mirror it, since core
  cannot call it);
  a recover test with a timeout, audit capture and a gateway over the real backends:
  `within` / `recover_within`, `crates/server/tests/gateway_recover_totality.rs:179-213`,
  and `open_gateway`, `:133-139`; the unparseable-counter recover test whose assertions
  leg 5 extends, `:386-448`;
  a bounded allocator test over a perpetual-conflict store:
  `crates/server/tests/backend_selection.rs:128-131`;
  seeded DST with commit ambiguity: `crates/dst/tests/multipart_admission.rs:1-60`.
- **Prior-art check (triage cycles):** searched by path (`crates/server/src/cli/store.rs`,
  `cli/put_get.rs`, `crates/core/src/metadata/ops.rs`, `crates/server/src/lib.rs`,
  `crates/core/src/read.rs`) and by keyword (`alloc_inode`, `high_water_marks`, `687`).
  Merged: #427 (allocator made generic, wall-clock budget), #487 / `fdd34f1` (gateway chunk
  ids moved to the random epoch, CLI scheme left as it was and not discussed), #689 (#652:
  recovery total over damage, chunk-id floor deleted, four markers deferring here).
  Rejected: #652 iterations v5-v7 (`wyrd-pdca/results/issue_652/iteration-v5..v7`), an
  `alloc_inode` guard (`require_absent(inode_key(id))`, conflict-disambiguation reads,
  counter stepping) added to cover a paged floor. Review found it cannot hold the id across
  the fragment-write window (fragments are written before the commit), skipped the
  absent-counter branch, and was defending against fragment overwrite with a metadata
  check. This brief closes those holes at the cause (chunk ids no longer derive from the
  inode, and a resolved id is used only while its name still binds it) instead of widening
  the guard. Open PRs on these paths: none.
- **Disposition hint:** likely-fix

Plan-review response: all four findings upheld and addressed in place. (1) Deleted-id reuse
with an outstanding read or overwrite: confirmed at `lib.rs:368-374`, `ops.rs:532-535`,
`read.rs:578-593` and `:625-634`. Added Defect (A'), Invariant (vi), Scope A(5) (mirrors
`staged_publication.rs:1062-1064`) and legs 8-9, and narrowed out-of-scope (4). (2) Tracker
acceptance "held through the commit": Invariant (i) now states it, tested by its harm in
leg 7 and in the DST leg, and records that the tracker's reservation mechanism is not
adopted. This is a change to the acceptance wording and needs the maintainer's
confirmation at sign-off. (3) The DST "rewind" did nothing: confirmed at `store.rs:198-216`.
The leg now damages the counter directly while a writer is in flight, and each seed must
reach the reuse candidate state or fail. (4) A seed giving up over unparseable bytes would
leave the store write-dead: confirmed at `store.rs:90-93`. The allocator now repairs an
unparseable counter itself (Scope A(1), A(4)), and leg 5 requires a new-key PUT to succeed
after contention ends.

## STOP discipline

Draft only until Check sign-off. Pushing to a feature/draft branch and opening a draft PR
MAY happen during the cycle (useful for CI feedback). The PR MUST NOT be marked ready before
sign-off accepts.

## Iteration 1 — carry-forward (from the previous attempt)
- Sign-off rationale: Slice is oversized (15 production files, 180 KB; sizing.json: oversized, high confidence, 4 independent outcomes). Split it in re-plan with `pdca split` along the sizing seams: (1) CLI chunk ids onto the ADR-0019 minter, (2) name-binding pin for overwrite and reads, which can ship alone (legs 8-9 go green without the allocator change), (3) allocator and seed hardening in core plus the DST leg, (4) paged high_water_marks, landing after 1-3. Main open bug needs a scope change only Plan can make: after the name check, segmented reads can still serve another object's bytes, because resolve_chunk_map restarts by inode key alone (resolve.rs:466/:610), and the brief put segmented resolution out of scope. The re-plan must decide whether the name-binding slice covers segmented resolution, and whether ListObjects (lib.rs:1176, same gap) is in scope or becomes a follow-up issue. Decisions still open for re-plan (not settled at sign-off): whether a stray inode:u64::MAX record should make the store refuse every new object for good (brief leg 4 currently requires this; reviewer suggests letting the allocator look for free lower ids); whether the 2 s allocation budget is a strict deadline (today a commit starts after it expires: 10 s FDB, 50 s TiKV). Carry into the allocator slice: version-1 collision with pending retire:bytes:g:<id>:<v> obligations on a reused id; audit lost when a counter repair returns CommitUnknownResult (inode_alloc.rs:284); "left in place" reported without re-reading the counter (:460); DST ledger skips creates with unknown result (concurrency.rs:510); DST leg uses its own minter, so do not claim it tests the fragment-overwrite harm; the "reused twice within one lookup" re-read in bound_inode is never executed by any test. Full CI timed out in request_capacity_planes.rs (passes alone in 0.25 s, untouched by the patch): looks like the environment, rerun it on the next build.
- Sign-off session carry-forward (captured live, before §9 flattened it):
  Slice is oversized (15 production files, 180 KB; sizing.json: oversized, high confidence, 4 independent outcomes). Split it in re-plan with `pdca split` along the sizing seams: (1) CLI chunk ids onto the ADR-0019 minter, (2) name-binding pin for overwrite and reads, which can ship alone (legs 8-9 go green without the allocator change), (3) allocator and seed hardening in core plus the DST leg, (4) paged high_water_marks, landing after 1-3.
  Main open bug needs a scope change only Plan can make: after the name check, segmented reads can still serve another object's bytes, because resolve_chunk_map restarts by inode key alone (resolve.rs:466/:610), and the brief put segmented resolution out of scope. The re-plan must decide whether the name-binding slice covers segmented resolution, and whether ListObjects (lib.rs:1176, same gap) is in scope or becomes a follow-up issue.
  Decisions still open for re-plan (not settled at sign-off): whether a stray inode:u64::MAX record should make the store refuse every new object for good (brief leg 4 currently requires this; reviewer suggests letting the allocator look for free lower ids); whether the 2 s allocation budget is a strict deadline (today a commit starts after it expires: 10 s FDB, 50 s TiKV).
  Carry into the allocator slice: version-1 collision with pending retire:bytes:g:<id>:<v> obligations on a reused id; audit lost when a counter repair returns CommitUnknownResult (inode_alloc.rs:284); "left in place" reported without re-reading the counter (:460); DST ledger skips creates with unknown result (concurrency.rs:510); DST leg uses its own minter, so do not claim it tests the fragment-overwrite harm; the "reused twice within one lookup" re-read in bound_inode is never executed by any test.
  Full CI timed out in request_capacity_planes.rs (passes alone in 0.25 s, untouched by the patch): looks like the environment, rerun it on the next build.
- Failing gate: T4 batched multi-pass rubric review (3x codex, union, triaged) — review-branch: 10 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_687/review-
- Full previous attempt preserved in `iteration-v1/` (patch.diff, build-notes.md, SUMMARY.md, check-*).
- Address the above; do NOT re-attempt the rejected approach unchanged. Satisfy the brief's Success criterion (the end result).
