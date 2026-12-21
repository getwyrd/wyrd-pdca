# Result — issue 687 / inode-allocator-never-mints-a-live-id

## 1. Spec (from brief.md)              ← Check verifies against THIS
- Defect: three faults. The first makes the third safe to fix, and the second is what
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
- Success criterion: the new test target `crates/server/tests/inode_allocator_safety.rs`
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
- Repo + branch target: getwyrd/wyrd @ main
- Scope: remove the causes, in this order, and discharge every marker that defers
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

## 2. Disposition claimed               ← sign-off confirms or overrides
- Outcome: likely-fix
- Confidence: medium
- Recommendation: (set by Do)

## 3. Correctness (Check — chain)
- C1 Spec: none — brief.md
- C2 Reproduction (red pre-fix): none — (no gate configured)
- C3 Change: none — patch.diff
- C4 Wyrd gate: cargo xtask ci (fmt/clippy/build/test/deny/conformance): unverifiable — gate exceeded its 7200s timeout
- C4 per-fix red->green: this patch's test red pre-fix, green post-fix: pass — run-verify.sh: PASS — red without the fix, green with it (10 test(s) ran red).
- C4 diff coverage: changed lines executed by the patch's tests: pass — diff coverage 84.2% — 310 of 368 instrumentable changed lines executed (floor 80%); 368 of 1055 changed lines were instr
- C5 surviving mutants on the bundle diff (cargo mutants --in-diff): pending — deferred to the settled round (rounds = "settled")

## 4. Conformance (Check — stack)
- T1 Structure: none — (no gate configured)
- T2 Shape: none — (no gate configured)
- T3 Runtime: none — (no gate configured)
- T4 batched multi-pass rubric review (3x codex, union, triaged): fail — review-branch: 10 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_687/review-
- T4 contribution artifacts complete (user-impact opener + tracker id in both): deferred — pr-description.md not drafted yet — the substantive T4 audit of the contribution artifacts runs at publish
- T4 tikv feature compiles (crate + server selection arms): pass —     Finished `dev` profile [unoptimized + debuginfo] target(s) in 14.61s
- T5 Judgment: none — reviewer + human sign-off
- T5 judgment: → see §5.

## 5. Advisory review (artifact-only, decorrelated)
Reviewer ran without build-notes.md. Summary:

Issue #687’s fix for unsafe inode reuse and recovery past the scan cap needs another implementation pass.

| Item | Verdict | Basis |
|------|---------|-------|
| C1 Spec | NEEDS-HUMAN | Confirm the widened name-lookup scope and changed acceptance of shared in-flight IDs — a losing PUT may return a spurious Conflict instead of holding a reservation; brief.md:171, brief.md:217. |
| C2 Reproduction (red pre-fix) | PASS | Independently stashing the tracked fix leaves all ten tests failing at runtime, including corruption, overflow and bounded-recovery assertions; pdca-reviewer-687-checks/red.log:96. |
| C3 Change | PASS | The submitted changes stay within the stated allocator/minter/binding/paging surfaces, preserve the server entry points and add no persisted namespace; target/crates/server/src/cli/store.rs:87, target/crates/core/src/metadata/inode.rs:272, brief.md:286. |
| C4 Verification (red→green) | NEEDS-HUMAN | Obtain a completed full-CI verdict and resolve its timeout — independent regression and selected DST runs pass, but the frozen full gate never finished; gate-logs/C4-ci.log:7, pdca-reviewer-687-checks/green-restored.log:274, pdca-reviewer-687-checks/dst.log:253. |
| C5 Causal adequacy | NEEDS-HUMAN [impl] | Close the remaining identity, audit and test-oracle gaps before claiming safe reuse — segmented lookup can escape its name check, retirement identities still collide, and ambiguous commits are incompletely accounted for; target/crates/core/src/read.rs:545, target/crates/core/src/inode_alloc.rs:258, target/crates/dst/tests/concurrency.rs:510. |
| T1 Structure | PASS | The shared allocator retains the narrow metadata seam and takes its clock/wait from the caller, preserving executor independence and one clock per allocation; target/crates/core/src/inode_alloc.rs:95, target/crates/server/src/cli/store.rs:112. |
| T2 Shape | PASS | Existing persisted record shapes remain unchanged, the overwrite pin joins the existing atomic batch, and recovery retains bounded page validation; target/crates/core/src/metadata/ops.rs:550, target/crates/core/src/metadata/ops.rs:800. |
| T3 Runtime | NEEDS-HUMAN | Decide whether two seconds is a strict call deadline or a retry budget — a metadata commit starts after expiry, and real slow-backend timing was not exercised; target/crates/core/src/inode_alloc.rs:202, target/crates/metadata-fdb/src/lib.rs:388. |
| T4 Contribution | NEEDS-HUMAN | Confirm affected-path merged/rejected prior art and record dispositions for the batch findings — the supplied history is one synthetic commit, while the review gate remains red; brief.md:365, pdca-reviewer-687-checks/provenance.log:4, gate-logs/T4-batch-review.log:13. |
| T5 Judgment | NEEDS-HUMAN | Decide whether closing the resolver/retirement gaps requires Plan re-entry — the brief excludes segmented resolution and GC changes, so an implementation iteration must not silently expand those boundaries; brief.md:286, brief.md:297. |
| Validation — fitness-to-purpose | NEEDS-HUMAN | Accept the resulting recovery and failed-PUT behavior only after the remaining identity gaps are resolved — the passing small-object cases do not establish safe reuse across every named read/write lifecycle; brief.md:165, target/crates/core/src/read.rs:722. |

The regression improvement is independently confirmed, but the broader safety claim is incomplete. The remaining concerns fall into identity lifetime, audit accuracy and test fidelity. Full-CI completion and the brief’s explicit scope/acceptance decisions remain separate sign-off obligations. This report is advisory; it does not override deterministic gates.

Source citations beginning `target/` refer to the supplied `$PDCA_TARGET`, not another checkout. Its synthetic base identifies `41ef9cf`, and the restored patch passes `git apply --reverse --check`; there is no stale-target caveat. The patch is restored and no stash remains (`pdca-reviewer-687-checks/provenance.log:2`).

1. **NEEDS-HUMAN [impl] — segmented reads can still serve a different object’s generation.** The new binding check protects the initial inode snapshot, but `read_committed` passes only its inode key into the map resolver (`target/crates/core/src/read.rs:545`). The resolver rechecks the root even when all segments were present (`target/crates/core/src/metadata/resolve.rs:378`), treats a different generation as supersession, and restarts by inode key without the name (`target/crates/core/src/metadata/resolve.rs:466`, `target/crates/core/src/metadata/resolve.rs:610`). Consequently the record ultimately served need not be the record whose name binding was validated. Streaming and ranged GET use the same unbound restart (`target/crates/server/src/lib.rs:689`, `target/crates/server/src/lib.rs:782`). Preserve name ownership through resolution and cover the segmented case. This is a source-grounded residual of the stated identity invariant, not a claim that the flat regression tests fail; the three batch-review reports on this path are one concern.

2. **NEEDS-HUMAN [impl] — a deleted inode can retain a durable retirement identity.** Absence of `inode:<id>` is insufficient to establish that its lifecycle has ended (`target/crates/core/src/inode_alloc.rs:258`). A new object starts again at version 1 (`target/crates/core/src/write.rs:289`), while retirement obligations are keyed by inode and version (`target/crates/core/src/metadata/retirement.rs:413`). An outstanding obligation for the previous object can therefore collide with the replacement’s obligation: routed retirement requires that key absent (`target/crates/core/src/metadata/retirement.rs:518`), as does multipart Complete (`target/crates/core/src/multipart/complete.rs:1933`, `target/crates/core/src/multipart/complete.rs:2003`). The consequence shown by these paths is failed removal/overwrite until the old obligation drains, not proven fragment loss. The module’s claim that nothing durable derives from the inode is false (`target/crates/core/src/inode_alloc.rs:36`). Account for outstanding generation identity within the approved scope, or return that design decision to Plan. The two batch reports describe this same gap.

3. **NEEDS-HUMAN [impl] — an ambiguous allocation repair can erase evidence without an audit event.** The new allocator replaces unreadable counter bytes, but `meta.commit(batch).await?` exits before `witness.resolved` when the commit lands and returns `CommitUnknownResult` (`target/crates/core/src/inode_alloc.rs:284`). No audit is emitted for that replacement, contrary to the required attribution (`brief.md:223`). Preserve an honest unknown-outcome attribution on this new repair path; do not turn an ambiguous outcome into a claimed definite replacement. This concern is about the new allocator repair, rather than reopening the prior recovery implementation.

4. **NEEDS-HUMAN [impl] — the final conflict does not establish that damage remains.** `DamageWitness::finish` reports `left-in-place-under-contention` without observing the counter after the final failed CAS (`target/crates/core/src/inode_alloc.rs:458`). Another writer may have repaired it during that last attempt. Both allocation exhaustion and the newly bounded seed can consequently emit a misleading repair outcome (`target/crates/core/src/inode_alloc.rs:228`, `target/crates/core/src/inode_alloc.rs:347`). Report only the observed outcome, or obtain evidence before asserting the damaged bytes remain. This is distinct from the missing event on an ambiguous commit.

5. **NEEDS-HUMAN [impl] — the DST live-ID assertion excludes commits that land ambiguously.** `Recorded::commit` adds creates to `ledger.created` only when the reply is `Committed` (`target/crates/dst/tests/concurrency.rs:510`); the allocation-safety assertion examines only that ledger (`target/crates/dst/tests/concurrency.rs:847`). Final readback does check an ambiguously created object’s integrity, but cannot detect an intervening invalid allocation whose later create correctly conflicted (`target/crates/dst/tests/concurrency.rs:925`). Record committed state independently of acknowledgement and assert the live-ID property against that state. The seeded suite passes as written; that does not discharge this oracle gap. The two batch reports are duplicates.

6. **NEEDS-HUMAN — the strict two-second runtime claim needs a contract decision.** The allocation advertises completion within its budget (`target/crates/core/src/inode_alloc.rs:30`), yet its out-of-time branch starts another commit (`target/crates/core/src/inode_alloc.rs:202`). The metadata contract delegates operation deadlines to backends (`target/crates/traits/src/lib.rs:1334`), and FDB’s default is ten seconds (`target/crates/metadata-fdb/src/lib.rs:388`). The DST assertion allows only 100 ms of tail latency on its fast model (`target/crates/dst/tests/concurrency.rs:322`). This establishes a mismatch with the strict timing claim, not an unbounded production hang. Choose and document the intended bound, then validate it with delayed metadata operations; the real slow-backend timing was not exercised here.

**Verification evidence supports the tested improvement, not a complete CI pass.**

- **PASS, independently rerun:** `cargo test -p wyrd-server --test inode_allocator_safety`, with production changes stashed and the added test retained, produced ten runtime failures; restoring the patch produced ten passes. The initial green/red used installed Rust 1.96.1; the restored green also passed with the repository’s pinned 1.96.0. See `pdca-reviewer-687-checks/red.log:96`, `pdca-reviewer-687-checks/green-restored.log:274`, and the matching frozen `gate-logs/C4-verify.log:109`.
- **PASS, independently rerun:** `RUSTFLAGS='--cfg madsim' MADSIM_TEST_NUM=50 cargo +1.96.0 test -p wyrd-dst --test concurrency` passed all six tests, including the new allocator leg (`pdca-reviewer-687-checks/dst.log:250`). This was the concurrency suite, not the entire `cargo xtask dst` sweep. No independent mutation/negation result is claimed.
- **PASS, independently rerun:** formatting, typos, docs lint and whitespace checks (`pdca-reviewer-687-checks/validation-status.log:6`). The statics scanner found no DST-reachable mutable global state, and conformance passed 5 valid plus 6 invalid vectors (`pdca-reviewer-687-checks/statics.log:14`, `pdca-reviewer-687-checks/conformance.log:3`). The stalled request-capacity suite also passed all seven tests in isolation in 0.21 seconds (`pdca-reviewer-687-checks/request-capacity.log:14`). This does not reproduce or explain the full-run timeout.
- **NEEDS-HUMAN, incomplete gate:** C4-ci stopped after 7200 seconds while five request-capacity tests remained running (`gate-logs/C4-ci.log:7`, `gate-logs/C4-ci.log:3751`). Its output confirms clippy/build and preceding tests, but does not show completion of the later CI stages. Obtain a completed `cargo xtask ci` run; the timeout alone is not attributed to this patch.
- **PASS from frozen evidence:** diff coverage is 310/368 instrumentable changed lines, 84.2%; 687 changed lines are unscored (`gate-logs/C4-diff-cov.log:1272`). The TiKV/server feature compilation commands completed successfully (`gate-logs/host-tikv.log:2`, `gate-logs/host-tikv.log:213`); this is compilation evidence, not a live-service test. The instance-scoped wrappers were not treated as missing target files.
- **External dependencies discharged in the supplied run:** `typos` ran, and the docs renderer generated 100 pages and passed its link audit (`gate-logs/C4-ci.log:11`, `gate-logs/C4-ci.log:18`). Neither dependency named in `brief.md:309` is being inferred from a shim or code-read.
- **FAIL, batch-review status retained:** its ten reports reduce to the six concerns adjudicated above, with duplicate read, retirement and DST reports consolidated (`gate-logs/T4-batch-review.log:13`). No recorded rejection or tracked-issue settlement for these concerns was supplied. Existing unrelated deferrals are left settled.
- **N/A, T4 contribution artifacts:** intentionally deferred until publish because `pr-description.md` is not drafted; the substantive audit must rerun at publish (`gate-logs/T4-contribution.log:10`). This creates no missing-artifact finding. The mutation row is separately scheduled for a settled round and provides no present result (`check-gates.json`, rule `C5-mutants`).

**Prior art remains a provenance decision.** The brief explicitly records affected-path searches of merged work (#427, #487, #689) and rejected #652 iterations (`brief.md:365`). An independent history query over all 24 changed paths found only the synthetic base and no remote (`pdca-reviewer-687-checks/provenance.log:3`). Thus the declaration is present, but merged and closed/rejected history cannot be independently corroborated from this artifact-only bundle. Confirm that record at sign-off. No `INTEGRATION.md` was present in the supplied target or inputs, so no additional human-only checklist is asserted from an unseen file.

The capability-probe smell test does not trigger: the added checks enforce counter and name/record consistency; they do not mask an eager load-time optional-capability dependency. The two CLI paths use the same minter (`target/crates/server/src/cli/put_get.rs:110`, `target/crates/server/src/cli/store.rs:252`), although the private local CLI path was confirmed by source inspection rather than a direct CLI execution.

<!-- pdca:leaf-complete -->

### Advisory — adversary

# Adversarial review — issue #687 (inode allocator never mints a live id)

Lens: refute the red→green evidence and the verdict. Paths are on `$PDCA_TARGET` (patched tree).

## What I tried and could not break

- **Red→green evidence holds.** `gate-logs/C4-verify.log`: all 10 legs go red on the base tree, each for the reason the brief predicts. Overflow panic at `store.rs:99`, `ScanCapExceeded`, re-minted `(1<<64)|seq` chunk ids, `Conflict` for B, j's bytes served under `k`, the overwrite landing on `j`, W1 reading back `Q`, and both seed legs timing out. They pass with the fix. The legs drive production entry points (`cluster_store_put`, `Gateway::put_object/get_object/head_object/recover`), not copies.
- **The claim's atomic check is pinned.** I built and ran the new DST leg myself (`--cfg madsim`, `MADSIM_TEST_NUM=50`): green. Then I removed `require_absent(inode_key(id))` from the claim batch (`crates/core/src/inode_alloc.rs:281`). The leg went red at seed `1797409611669901934` ("alloc-w2-r2 was handed inode 3 at seq 59, but that id's record was committed at seq 58"). So the leg is not vacuous for the allocator.
- **Overwrite pin, overflow, paged walk, seed bound.** `NamePin` in `commit_written` (`crates/server/src/lib.rs:384-397`) closes leg 8's case. `first_free` stops at `SPENT` before `id + 1` can overflow (`inode_alloc.rs:255`). `checked_inode_page` rejects pages that are too long or don't advance. The seed is capped at 8 attempts. I found no input that breaks these.

## Findings

- NEEDS-HUMAN [human] — **The C4-ci red is an environment fault, not the patch. The gating verdict is provisional until it is re-run.** `gate-logs/C4-ci.log` timed out at 7200 s inside `crates/server/tests/request_capacity_planes.rs`. Several of the hung tests use `FaultyGateway` (`request_capacity_planes.rs:607`, `:645`), which never touches patched code. I re-ran that file on the patched tree: 7/7 pass in 0.25 s. The CI step that runs the DST suite (`cargo xtask dst`) never ran under C4-ci. My 50-seed run above is the only full-sweep evidence for the DST leg. Re-run C4-ci before accepting.
- NEEDS-HUMAN [human] — **One stray `inode:18446744073709551615` key leaves the store permanently unable to create objects, and the brief requires this (leg 4).** `Gateway::recover` seeds `max_inode.saturating_add(1)` = `u64::MAX` (`crates/server/src/lib.rs:237`). From then on, `first_free` starts at `SPENT` and answers `Exhausted` on every call (`crates/core/src/inode_alloc.rs:187`, `:255`). Nothing ever walks back to look for free low ids. Concrete case: a store with objects 1..10 plus one damaged or restored row at `inode:u64::MAX`. After a restart, every new-key PUT fails for good, with ~2^64 ids still free. The error text says "every id below 18446744073709551615 is spent" (`inode_alloc.rs:133`), which is false. This contradicts the module's own rule that "the counter is a hint, not a fact" (`inode_alloc.rs:11`): unreadable bytes trigger a repair walk, but a number at the end of the space is trusted completely. It also conflicts with C-1 (no permanent failure states). Now that chunk ids no longer derive from the inode and the claim requires the record absent, looking for a free id below the counter is as safe as the deleted-id reuse the design already accepts. Which behaviour is right is for the maintainer to decide.
- NEEDS-HUMAN [human] — **Invariant (vi) is still broken for segmented objects, and the brief's own scope rules out the fix.** `bound_inode` checks the binding. But `read_committed` → `resolve_chunk_map` restarts by inode key alone when a generation is retired mid-resolve (`crates/core/src/metadata/resolve.rs:466`, `Resolution::Superseded => resolve_current_chunk_map(store, root_key)`). Concrete case: GET `k` (segmented, id 5) passes the binding check. Then `k` is deleted, its generation retired, and id 5 re-issued to `j`. The resolver then restarts onto `j`'s record, and GET `k` streams `j`'s bytes. T4 flagged this as blocking (`read.rs:545`/`:722`). Out-of-scope item (4) excludes "segmented resolution", so the builder cannot fix it without breaking scope. A human must either widen A(5) or narrow invariant (vi) and file it.
- NEEDS-HUMAN [human] — **ListObjects has the same name-to-record gap as A', and the patch leaves it open.** `list_container` reads each dirent's id from a `scan`, then reads `inode:<id>` with no re-check (`crates/server/src/lib.rs:1176`). Concrete case: a list of bucket `b` reads `b/k → 5`. Meanwhile `b/k` is deleted, the counter is lost, and the allocator gives the free id 5 to `other/secret`. The listing then reports `b/k` with `other/secret`'s size, ETag and Last-Modified. After counter loss, the new allocator gives out free low ids, including deleted ones, by design (`inode_alloc.rs:187`). That makes this reachable whenever the counter is damaged. Invariant (vi) is stated for any name-to-record read, but the brief's path list leaves out LIST. A scope decision is needed: extend the check to LIST, or decline it with a tracking issue.
- NEEDS-HUMAN [impl] — **The fourth read in `bound_inode`, which defends against "deleted and re-issued more than once", is never run by any test.** Diff coverage marks `crates/core/src/read.rs:668` (the `continue` after the second record read at `:667`) and `:672-678` (`BindingUnsettled`) as MISS, across the server test, core's tests and the DST leg. Leg 9 fires its hook once (`crates/server/tests/inode_allocator_safety.rs:885`, `:914`), so the second dirent read alone sends it to `None`. A three-read version with `:667-669` deleted passes every test. The brief requires the check to hold "even if the id was deleted and re-issued more than once inside one lookup" (Scope A(5)). Suggested fix: a hook that, between the first record read and the second dirent read, deletes `j` and re-creates `k` under the same id. The leg should then assert GET/HEAD never answer with `j`'s bytes, size or ETag. Also add one test that drives the retry budget out to `BindingUnsettled`.
- NEEDS-HUMAN [impl] — **The claim that the DST leg tests the fragment-overwrite harm is unwarranted.** The leg mints chunk ids with its own `object_minter` (`crates/dst/tests/concurrency.rs:602`, used at `:675`, `:741`), not the production `ChunkIds` / `chunk_id_minter`. Assertion (d) therefore cannot fail through the fix's main mechanism. The brief's suggested negation ("make the CLI minter inode-derived again", Verification posture) cannot turn this leg red. Invariant (i) says the harm is tested by "legs 7 and the DST leg". Only leg 7 (production path) really tests it. Fix: correct the claim in build notes and the PR text, or record that the DST leg covers the allocator only.
- **Note (trade-off, not a defect):** `bound_inode` also restarts when the same name is legitimately overwritten in place between the two record reads (`read.rs:667`). Its first record was a valid answer at that moment. Four such overwrites in a row now fail GET/HEAD with a `TransientFault`, which main never did (it served the old or the new version). This only shows up on a hot key with many concurrent overwriters. Worth knowing before sign-off.

T4 already lists the other gaps I found (version-1 collision on `retire:bytes:g:<id>:1`, an unaudited repair after `CommitUnknownResult`, the commit past the FDB budget, and the DST ledger skipping in-doubt creates). I confirmed the resolver one above and don't repeat the rest.

<!-- pdca:leaf-complete -->

### Advisory — code-review

- NEEDS-HUMAN [impl] — `crates/core/src/read.rs:545`: **Name validation does not survive chunk-map retries.** The new `read_path` passes its validated record into a resolver that can replace it with a fresh inode-only lookup (`crates/core/src/metadata/resolve.rs:466`, `crates/core/src/metadata/resolve.rs:610`). With deleted-inode reuse now supported, a segmented read can consequently serve a replacement object's bytes under the original name. Streaming and ranged GET use the same pattern. Preserve or revalidate the name-to-record binding for the record actually returned by resolution; the new tests exercise only flat maps.

- NEEDS-HUMAN [impl] — `crates/core/src/inode_alloc.rs:258`: **An absent inode can still have an occupied generation identity.** Reissuing a deleted inode starts the replacement at version 1, but `retire:bytes:g:<inode>:<version>` obligations can outlive deletion. The replacement's multipart overwrite or obligation-routed removal then collides with the earlier object's retirement key and repeatedly returns `Conflict` until that obligation drains (`crates/core/src/multipart/complete.rs:1933`, `crates/core/src/metadata/retirement.rs:518`). Independent chunk IDs do not prevent this collision. Account for outstanding generation identities when permitting reuse and cover reuse while retirement remains pending.

- NEEDS-HUMAN [impl] — `crates/core/src/inode_alloc.rs:202`: **The exhausted-budget branch starts another metadata transaction.** Once probing has consumed the advertised 2,000 ms allocation budget, `advance` can wait for an additional backend deadline: 10 seconds by default for FoundationDB (`crates/metadata-fdb/src/lib.rs:388`), or 50 seconds for TiKV (`crates/metadata-tikv/src/lib.rs:181`). This newly added progress write is outside the budget, and its error can replace the intended contention result. Budget the progress commit and enforce the remaining time through the runtime seam; the simulator's 100 ms slack does not cover production latency.

- NEEDS-HUMAN [impl] — `crates/core/src/inode_alloc.rs:284`: **An ambiguous allocator repair loses the damage audit.** If replacement of an unreadable counter lands but returns `CommitUnknownResult`, `?` exits before `witness.resolved`; the original damaged bytes can disappear without any attribution. This affects the newly introduced allocator-side repair. Record the observed bytes and an explicitly unknown outcome before propagating ambiguity, preserving the original error and avoiding a blind retry.

- NEEDS-HUMAN [impl] — `crates/core/src/inode_alloc.rs:460`: **The final conflict is reported as evidence that damage remains.** A concurrent writer can repair the counter during the seed's last attempt. The resulting `Conflict` leaves a pending witness, and `finish` emits `left-in-place-under-contention` without observing the counter again (`crates/core/src/inode_alloc.rs:347`). That reports an outstanding repair which may already be complete. Use a bounded confirming read or an outcome that accurately states that the final counter state is unknown.

- NEEDS-HUMAN [impl] — `crates/dst/tests/concurrency.rs:510`: **The live-inode assertion omits ambiguous creates that actually committed.** `ledger.created` records only acknowledged commits, although the simulator also applies creates before returning an unknown result (`crates/dst/tests/support/mod.rs:838`). The ordering assertion at `crates/dst/tests/concurrency.rs:846` therefore cannot detect a later allocation incorrectly returning one of those occupied IDs. Final readback does not catch that allocation defect when the later create correctly conflicts. Record actual application order in the simulation, including delayed ambiguous landings, and check allocations against that history.

<!-- pdca:leaf-complete -->

### Advisory — security-review

Assets: bulk fragments, metadata/namespace, commit integrity, and audit evidence; boundaries: gateway ↔ metadata authority, namespace isolation, and fragment publication/GC ownership.

- NEEDS-HUMAN [impl] — **Name validation does not survive a segmented-map refresh.** `crates/core/src/read.rs:722` passes the newly validated record into `read_committed`, but `crates/core/src/read.rs:545` resolves by inode key alone. If that inode is deleted and reused after validation, the resolver treats the replacement as a superseding generation (`crates/core/src/metadata/resolve.rs:146`, `crates/core/src/metadata/resolve.rs:466`) and returns its bytes under the original name. Streamed and ranged GET have the same continuation (`crates/server/src/lib.rs:689`, `crates/server/src/lib.rs:782`). This defeats the name-binding defence on which the patch's permissive counter repair/reuse relies; the new repair also permits reuse where an unreadable counter previously refused allocation. Preserve or revalidate the name-to-record binding across refreshes. The added test at `crates/server/tests/inode_allocator_safety.rs:876` covers a flat object and reuse before validation; add a segmented-read regression that changes ownership after validation and asserts that no replacement object's bytes or metadata are returned. **Threat model:** §14.2 gateway/namespace boundaries; §14.5 Cross-tenant read / traversal (the demonstrated failure is cross-object disclosure); §14.6–14.7 isolation abuse cases; ADR-0020/ADR-0022.

- NEEDS-HUMAN [impl] — **The new allocator repair can destroy evidence without audit attribution.** At `crates/core/src/inode_alloc.rs:284`, a repair commit that lands but returns `CommitUnknownResult` exits before `witness.resolved` records the unreadable counter. The old bytes are gone, and later allocations see only the repaired number. Unlike the previous allocator, this path now overwrites malformed counters, so it introduces an unattributed destructive repair. Preserve a bounded, escaped observation with an explicitly unknown outcome on this error path, while retaining the refusal to hand out an ID. Add an audit assertion for a repair that persists but loses its acknowledgement; the damaged bytes must remain attributable without falsely claiming a confirmed replacement. **Threat model:** §14.1 audit/event-log asset; §14.4 core Repudiation; §14.8 operator trust bounded by audit; ADR-0011 decision 1.

- **Threat-model update:** `docs/design/architecture/14-threat-model.md:107` and `docs/design/architecture/14-threat-model.md:140` do not describe the identity-reuse defence or map its new regressions. The changed allocator description at `docs/design/architecture/m4-first-deployment-blueprint.md:231` is not that mapping. Extend §14.5 and §14.7 to cover damaged-counter aliasing, independent chunk IDs, live-inode allocation guards, and name-to-record validation, including their relationship to §14.5 Premature GC and namespace isolation.

Reading review only; no build or tests run. Frozen evidence reports ten per-fix tests red before the patch and green after it. C4-ci timed out; the supplied log does not confirm the new seeded DST test. These findings are advisory, not an acceptance decision.
<!-- pdca:leaf-complete -->

### Finding triage — shadow mode, does not route (docs/finding-triage.md)

Triage unavailable this round: ModuleNotFoundError: No module named 'anthropic'

## 6. NEEDS-HUMAN — items the human must clear before sign-off
- [ ] C1 Spec — Confirm the widened name-lookup scope and changed acceptance of shared in-flight IDs — a losing PUT may return a spurious Conflict instead of holding a reservation; brief.md:171, brief.md:217.
- [ ] C4 Verification (red→green) — Obtain a completed full-CI verdict and resolve its timeout — independent regression and selected DST runs pass, but the frozen full gate never finished; gate-logs/C4-ci.log:7, pdca-reviewer-687-checks/green-restored.log:274, pdca-reviewer-687-checks/dst.log:253.
- [ ] C5 Causal adequacy — Close the remaining identity, audit and test-oracle gaps before claiming safe reuse — segmented lookup can escape its name check, retirement identities still collide, and ambiguous commits are incompletely accounted for; target/crates/core/src/read.rs:545, target/crates/core/src/inode_alloc.rs:258, target/crates/dst/tests/concurrency.rs:510.
- [ ] T3 Runtime — Decide whether two seconds is a strict call deadline or a retry budget — a metadata commit starts after expiry, and real slow-backend timing was not exercised; target/crates/core/src/inode_alloc.rs:202, target/crates/metadata-fdb/src/lib.rs:388.
- [ ] T4 Contribution — Confirm affected-path merged/rejected prior art and record dispositions for the batch findings — the supplied history is one synthetic commit, while the review gate remains red; brief.md:365, pdca-reviewer-687-checks/provenance.log:4, gate-logs/T4-batch-review.log:13.
- [ ] T5 Judgment — Decide whether closing the resolver/retirement gaps requires Plan re-entry — the brief excludes segmented resolution and GC changes, so an implementation iteration must not silently expand those boundaries; brief.md:286, brief.md:297.
- [ ] Validation — fitness-to-purpose — Accept the resulting recovery and failed-PUT behavior only after the remaining identity gaps are resolved — the passing small-object cases do not establish safe reuse across every named read/write lifecycle; brief.md:165, target/crates/core/src/read.rs:722.
- [ ] **The C4-ci red is an environment fault, not the patch. The gating verdict is provisional until it is re-run.** `gate-logs/C4-ci.log` timed out at 7200 s inside `crates/server/tests/request_capacity_planes.rs`. Several of the hung tests use `FaultyGateway` (`request_capacity_planes.rs:607`, `:645`), which never touches patched code. I re-ran that file on the patched tree: 7/7 pass in 0.25 s. The CI step that runs the DST suite (`cargo xtask dst`) never ran under C4-ci. My 50-seed run above is the only full-sweep evidence for the DST leg. Re-run C4-ci before accepting.
- [ ] **One stray `inode:18446744073709551615` key leaves the store permanently unable to create objects, and the brief requires this (leg 4).** `Gateway::recover` seeds `max_inode.saturating_add(1)` = `u64::MAX` (`crates/server/src/lib.rs:237`). From then on, `first_free` starts at `SPENT` and answers `Exhausted` on every call (`crates/core/src/inode_alloc.rs:187`, `:255`). Nothing ever walks back to look for free low ids. Concrete case: a store with objects 1..10 plus one damaged or restored row at `inode:u64::MAX`. After a restart, every new-key PUT fails for good, with ~2^64 ids still free. The error text says "every id below 18446744073709551615 is spent" (`inode_alloc.rs:133`), which is false. This contradicts the module's own rule that "the counter is a hint, not a fact" (`inode_alloc.rs:11`): unreadable bytes trigger a repair walk, but a number at the end of the space is trusted completely. It also conflicts with C-1 (no permanent failure states). Now that chunk ids no longer derive from the inode and the claim requires the record absent, looking for a free id below the counter is as safe as the deleted-id reuse the design already accepts. Which behaviour is right is for the maintainer to decide.
- [ ] **Invariant (vi) is still broken for segmented objects, and the brief's own scope rules out the fix.** `bound_inode` checks the binding. But `read_committed` → `resolve_chunk_map` restarts by inode key alone when a generation is retired mid-resolve (`crates/core/src/metadata/resolve.rs:466`, `Resolution::Superseded => resolve_current_chunk_map(store, root_key)`). Concrete case: GET `k` (segmented, id 5) passes the binding check. Then `k` is deleted, its generation retired, and id 5 re-issued to `j`. The resolver then restarts onto `j`'s record, and GET `k` streams `j`'s bytes. T4 flagged this as blocking (`read.rs:545`/`:722`). Out-of-scope item (4) excludes "segmented resolution", so the builder cannot fix it without breaking scope. A human must either widen A(5) or narrow invariant (vi) and file it.
- [ ] **ListObjects has the same name-to-record gap as A', and the patch leaves it open.** `list_container` reads each dirent's id from a `scan`, then reads `inode:<id>` with no re-check (`crates/server/src/lib.rs:1176`). Concrete case: a list of bucket `b` reads `b/k → 5`. Meanwhile `b/k` is deleted, the counter is lost, and the allocator gives the free id 5 to `other/secret`. The listing then reports `b/k` with `other/secret`'s size, ETag and Last-Modified. After counter loss, the new allocator gives out free low ids, including deleted ones, by design (`inode_alloc.rs:187`). That makes this reachable whenever the counter is damaged. Invariant (vi) is stated for any name-to-record read, but the brief's path list leaves out LIST. A scope decision is needed: extend the check to LIST, or decline it with a tracking issue.
- [ ] **The fourth read in `bound_inode`, which defends against "deleted and re-issued more than once", is never run by any test.** Diff coverage marks `crates/core/src/read.rs:668` (the `continue` after the second record read at `:667`) and `:672-678` (`BindingUnsettled`) as MISS, across the server test, core's tests and the DST leg. Leg 9 fires its hook once (`crates/server/tests/inode_allocator_safety.rs:885`, `:914`), so the second dirent read alone sends it to `None`. A three-read version with `:667-669` deleted passes every test. The brief requires the check to hold "even if the id was deleted and re-issued more than once inside one lookup" (Scope A(5)). Suggested fix: a hook that, between the first record read and the second dirent read, deletes `j` and re-creates `k` under the same id. The leg should then assert GET/HEAD never answer with `j`'s bytes, size or ETag. Also add one test that drives the retry budget out to `BindingUnsettled`.
- [ ] **The claim that the DST leg tests the fragment-overwrite harm is unwarranted.** The leg mints chunk ids with its own `object_minter` (`crates/dst/tests/concurrency.rs:602`, used at `:675`, `:741`), not the production `ChunkIds` / `chunk_id_minter`. Assertion (d) therefore cannot fail through the fix's main mechanism. The brief's suggested negation ("make the CLI minter inode-derived again", Verification posture) cannot turn this leg red. Invariant (i) says the harm is tested by "legs 7 and the DST leg". Only leg 7 (production path) really tests it. Fix: correct the claim in build notes and the PR text, or record that the DST leg covers the allocator only.
- [ ] `crates/core/src/read.rs:545`: **Name validation does not survive chunk-map retries.** The new `read_path` passes its validated record into a resolver that can replace it with a fresh inode-only lookup (`crates/core/src/metadata/resolve.rs:466`, `crates/core/src/metadata/resolve.rs:610`). With deleted-inode reuse now supported, a segmented read can consequently serve a replacement object's bytes under the original name. Streaming and ranged GET use the same pattern. Preserve or revalidate the name-to-record binding for the record actually returned by resolution; the new tests exercise only flat maps.
- [ ] `crates/core/src/inode_alloc.rs:258`: **An absent inode can still have an occupied generation identity.** Reissuing a deleted inode starts the replacement at version 1, but `retire:bytes:g:<inode>:<version>` obligations can outlive deletion. The replacement's multipart overwrite or obligation-routed removal then collides with the earlier object's retirement key and repeatedly returns `Conflict` until that obligation drains (`crates/core/src/multipart/complete.rs:1933`, `crates/core/src/metadata/retirement.rs:518`). Independent chunk IDs do not prevent this collision. Account for outstanding generation identities when permitting reuse and cover reuse while retirement remains pending.
- [ ] `crates/core/src/inode_alloc.rs:202`: **The exhausted-budget branch starts another metadata transaction.** Once probing has consumed the advertised 2,000 ms allocation budget, `advance` can wait for an additional backend deadline: 10 seconds by default for FoundationDB (`crates/metadata-fdb/src/lib.rs:388`), or 50 seconds for TiKV (`crates/metadata-tikv/src/lib.rs:181`). This newly added progress write is outside the budget, and its error can replace the intended contention result. Budget the progress commit and enforce the remaining time through the runtime seam; the simulator's 100 ms slack does not cover production latency.
- [ ] `crates/core/src/inode_alloc.rs:284`: **An ambiguous allocator repair loses the damage audit.** If replacement of an unreadable counter lands but returns `CommitUnknownResult`, `?` exits before `witness.resolved`; the original damaged bytes can disappear without any attribution. This affects the newly introduced allocator-side repair. Record the observed bytes and an explicitly unknown outcome before propagating ambiguity, preserving the original error and avoiding a blind retry.
- [ ] `crates/core/src/inode_alloc.rs:460`: **The final conflict is reported as evidence that damage remains.** A concurrent writer can repair the counter during the seed's last attempt. The resulting `Conflict` leaves a pending witness, and `finish` emits `left-in-place-under-contention` without observing the counter again (`crates/core/src/inode_alloc.rs:347`). That reports an outstanding repair which may already be complete. Use a bounded confirming read or an outcome that accurately states that the final counter state is unknown.
- [ ] `crates/dst/tests/concurrency.rs:510`: **The live-inode assertion omits ambiguous creates that actually committed.** `ledger.created` records only acknowledged commits, although the simulator also applies creates before returning an unknown result (`crates/dst/tests/support/mod.rs:838`). The ordering assertion at `crates/dst/tests/concurrency.rs:846` therefore cannot detect a later allocation incorrectly returning one of those occupied IDs. Final readback does not catch that allocation defect when the later create correctly conflicts. Record actual application order in the simulation, including delayed ambiguous landings, and check allocations against that history.
- [ ] **Name validation does not survive a segmented-map refresh.** `crates/core/src/read.rs:722` passes the newly validated record into `read_committed`, but `crates/core/src/read.rs:545` resolves by inode key alone. If that inode is deleted and reused after validation, the resolver treats the replacement as a superseding generation (`crates/core/src/metadata/resolve.rs:146`, `crates/core/src/metadata/resolve.rs:466`) and returns its bytes under the original name. Streamed and ranged GET have the same continuation (`crates/server/src/lib.rs:689`, `crates/server/src/lib.rs:782`). This defeats the name-binding defence on which the patch's permissive counter repair/reuse relies; the new repair also permits reuse where an unreadable counter previously refused allocation. Preserve or revalidate the name-to-record binding across refreshes. The added test at `crates/server/tests/inode_allocator_safety.rs:876` covers a flat object and reuse before validation; add a segmented-read regression that changes ownership after validation and asserts that no replacement object's bytes or metadata are returned. **Threat model:** §14.2 gateway/namespace boundaries; §14.5 Cross-tenant read / traversal (the demonstrated failure is cross-object disclosure); §14.6–14.7 isolation abuse cases; ADR-0020/ADR-0022.
- [ ] **The new allocator repair can destroy evidence without audit attribution.** At `crates/core/src/inode_alloc.rs:284`, a repair commit that lands but returns `CommitUnknownResult` exits before `witness.resolved` records the unreadable counter. The old bytes are gone, and later allocations see only the repaired number. Unlike the previous allocator, this path now overwrites malformed counters, so it introduces an unattributed destructive repair. Preserve a bounded, escaped observation with an explicitly unknown outcome on this error path, while retaining the refusal to hand out an ID. Add an audit assertion for a repair that persists but loses its acknowledgement; the damaged bytes must remain attributable without falsely claiming a confirmed replacement. **Threat model:** §14.1 audit/event-log asset; §14.4 core Repudiation; §14.8 operator trust bounded by audit; ADR-0011 decision 1.
- [ ] C4 Wyrd gate: cargo xtask ci (fmt/clippy/build/test/deny/conformance) unverifiable — gate exceeded its 7200s timeout
- [ ] C5 surviving mutants on the bundle diff (cargo mutants --in-diff) NEVER RAN — deferred to the settled round, which did not run on this patch; `pdca run <id>` runs it
- [ ] T4 batched multi-pass rubric review (3x codex, union, triaged) FAILED (gating) — review-branch: 10 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_687/review-
- [ ] **Fresh chunk IDs do not make deleted-inode reuse safe.** `brief.md:34-36` says gateway reuse costs only a false `Conflict`, and the deleted-id criterion (`brief.md:58-63`) checks only chunk-ID disjointness. But `crates/server/src/lib.rs:368-374` resolves a name and then separately reads its inode; the overwrite CAS checks that subsequently read record, without pinning the name binding (`crates/core/src/metadata/ops.rs:532-535`). If deletion and inode reuse intervene between those reads, an outstanding overwrite can modify the replacement object's record: its exact-byte CAS can succeed. Likewise, `crates/core/src/read.rs:631-632` resolves the name separately from the inode read at `:515`, allowing a GET to return the replacement object's bytes. This survives independent chunk IDs and the proposed occupied-inode check. Add acceptance for outstanding reads/overwrites during deleted-ID reuse, and revise the safety contract or design before declaring read-path work out of scope (`brief.md:168-170`).
- [ ] **The brief weakens an explicit tracker acceptance condition.** `notes.json` body requires “the id is held from allocation through the metadata commit, not merely across the counter bump.” `brief.md:96-97` instead requires absence only “when the allocation commits,” and its DST assertion repeats that narrower instant (`brief.md:154-156`). The interval remains real: CLI allocation precedes the write (`crates/server/src/cli/store.rs:395-397`), and inode publication follows fragment writes (`crates/core/src/write.rs:400-410`). Two allocations separated by counter loss/repair can therefore pass the proposed check while the first writer has not published an inode. Independent chunk IDs protect fragments but do not reserve the inode through publication. Explicitly obtain/record a change to the tracker acceptance, or restore that requirement and reconcile it with the no-new-record/no-phase-reordering STOP rule (`brief.md:159-162`).
- [ ] **The specified DST rewind does not exercise a rewind.** `brief.md:152-154` calls for “a counter rewind (a seed over a stale floor).” The target seed is monotone: a readable counter already above the supplied floor returns immediately (`crates/server/src/cli/store.rs:198-209`), and its write is guarded against the exact bytes read (`:211-216`). Seeding a lower floor during ordinary allocations therefore cannot generate the advertised fault. Specify actual counter deletion/corruption or lowering at a controlled point while a writer is in flight, then require evidence that the damaged/reused-candidate state was reached. Otherwise the seeded suite can pass without exploring the failure that motivated the issue's concurrency coverage.
- [ ] **A bounded seed can leave recovery successful but new-key writes permanently failing.** `brief.md:137-138` requires giving up with the counter unchanged and recovery returning `Ok`; criterion 5 explicitly starts with unparseable counter bytes (`brief.md:68-71`). The target allocator rejects those bytes before attempting any write (`crates/server/src/cli/store.rs:90-93`). Thus an implementation can satisfy the new criterion yet leave every later allocation failing even after transient conflicts end. This is precisely the outcome the existing recovery contract rejects (`crates/server/src/cli/store.rs:182-185`); its regression requires a readable counter and a subsequent successful PUT (`crates/server/tests/gateway_recover_totality.rs:418-431`). Specify who repairs the counter after seed-budget exhaustion, and add a finite-conflict scenario followed by a successful new-key PUT, or explicitly acknowledge the changed recovery guarantee instead of claiming #652's behavior is preserved.
- [ ] size backstop — this slice is behaving oversized: patch touches 15 production file(s), 9 test file(s) (threshold 15 production files). Recommend answering `iterate-plan` at sign-off and authoring the split in the re-plan (`pdca split`), rather than `iterate-do`: a slice that is too big yields implementation-shaped findings every round, and splitting authors briefs, which is Plan's beat.

## 7. Proven / not proven
- Proven by which oracle: gates overall = fail (stub oracles).
- Unproven / needs manual run: anything flagged in §6.

## 8. Ready-to-ship attachments
- patch.diff
- tracker-comment.md     (ALWAYS, every tracker item)
- build-notes.md         (builder rationale — for the human, not the reviewer)

## 9. Check sign-off                     ← human completes Check here
- Disposition confirmed / overridden:
- Outcome: iterated-to-Plan
- Iteration delta (if iterating): Slice is oversized (15 production files, 180 KB; sizing.json: oversized, high confidence, 4 independent outcomes). Split it in re-plan with `pdca split` along the sizing seams: (1) CLI chunk ids onto the ADR-0019 minter, (2) name-binding pin for overwrite and reads, which can ship alone (legs 8-9 go green without the allocator change), (3) allocator and seed hardening in core plus the DST leg, (4) paged high_water_marks, landing after 1-3. Main open bug needs a scope change only Plan can make: after the name check, segmented reads can still serve another object's bytes, because resolve_chunk_map restarts by inode key alone (resolve.rs:466/:610), and the brief put segmented resolution out of scope. The re-plan must decide whether the name-binding slice covers segmented resolution, and whether ListObjects (lib.rs:1176, same gap) is in scope or becomes a follow-up issue. Decisions still open for re-plan (not settled at sign-off): whether a stray inode:u64::MAX record should make the store refuse every new object for good (brief leg 4 currently requires this; reviewer suggests letting the allocator look for free lower ids); whether the 2 s allocation budget is a strict deadline (today a commit starts after it expires: 10 s FDB, 50 s TiKV). Carry into the allocator slice: version-1 collision with pending retire:bytes:g:<id>:<v> obligations on a reused id; audit lost when a counter repair returns CommitUnknownResult (inode_alloc.rs:284); "left in place" reported without re-reading the counter (:460); DST ledger skips creates with unknown result (concurrency.rs:510); DST leg uses its own minter, so do not claim it tests the fragment-overwrite harm; the "reused twice within one lookup" re-read in bound_inode is never executed by any test. Full CI timed out in request_capacity_planes.rs (passes alone in 0.25 s, untouched by the patch): looks like the environment, rerun it on the next build.
- By / date: Eduard Ralph / 2026-12-16

## 10. Act candidates (hints for the next Act review)
- Plan advisory: 4 finding(s); brief revised: yes (plan-advisory-*.md)
- (empty is the common case)
