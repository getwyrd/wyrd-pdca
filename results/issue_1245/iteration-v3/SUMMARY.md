# Result — issue 1245 / cli-chunk-ids-leave-the-inode

## 1. Spec (from brief.md)              ← Check verifies against THIS
- Defect: a CLI write handed a reused inode id destroys another object's bytes. Both CLI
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
- Success criterion: the NEW file `crates/server/tests/cli_chunk_ids_leave_the_inode.rs`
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
- Repo + branch target: getwyrd/wyrd @ main
- Scope: both CLI `put` paths (`put_get.rs:107-108`, `store.rs:395-396`) mint through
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

## 2. Disposition claimed               ← sign-off confirms or overrides
- Outcome: likely-fix
- Confidence: medium
- Recommendation: (set by Do)

## 3. Correctness (Check — chain)
- C1 Spec: none — brief.md
- C2 Reproduction (red pre-fix): none — (no gate configured)
- C3 Change: none — patch.diff
- C4 Wyrd gate: cargo xtask ci (fmt/clippy/build/test/deny/conformance): pass — xtask ci: all checks passed
- C4 per-fix red->green: this patch's test red pre-fix, green post-fix: pass — run-verify.sh: PASS — red without the fix, green with it (5 test(s) ran red).
- C4 diff coverage: changed lines executed by the patch's tests: pass — diff coverage 83.3% — 5 of 6 instrumentable changed lines executed (floor 80%); 6 of 26 changed lines were instrumentabl
- C5 surviving mutants on the bundle diff (cargo mutants --in-diff): pending — deferred to the settled round (rounds = "settled")

## 4. Conformance (Check — stack)
- T1 Structure: none — (no gate configured)
- T2 Shape: none — (no gate configured)
- T3 Runtime: none — (no gate configured)
- T4 batched multi-pass rubric review (3x codex, union, triaged): pass — review-branch: 0 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_1245/review-
- T4 contribution artifacts complete (user-impact opener + tracker id in both): deferred — pr-description.md not drafted yet — the substantive T4 audit of the contribution artifacts runs at publish
- T4 tikv feature compiles (crate + server selection arms): pass —     Finished `dev` profile [unoptimized + debuginfo] target(s) in 14.52s
- T5 Judgment: none — reviewer + human sign-off
- T5 judgment: → see §5.

## 5. Advisory review (artifact-only, decorrelated)
Reviewer ran without build-notes.md. Summary:

Review #1245: prevent reused CLI inode IDs from corrupting object fragments — no implementation defect found; fitness-to-purpose sign-off remains human.

| Item | Verdict | Basis |
|------|---------|-------|
| C1 Spec | PASS | Byte preservation under absent, stale, deleted and concurrently reused IDs is falsifiable; allocator repair and collision-proof IDs are explicitly outside this child (brief.md:18; brief.md:59). |
| C2 Reproduction (red pre-fix) | PASS | With the tracked fix stashed and the regression file retained, all five tests compiled and failed on assertions against the pre-fix snapshot labeled `41ef9cf`, reproducing corrupted bytes and reused chunk IDs (reviewer-facts.log:6; reviewer-rerun.log:279; reviewer-rerun.log:313). |
| C3 Change | PASS | Both shipping CLI compositions remove inode-dependent chunk allocation, and the obsolete minter has no remaining tracked reference; the prior test-model mismatch is corrected (target/crates/server/src/cli/put_get.rs:108; target/crates/server/src/cli/store.rs:375; target/crates/server/tests/s3_bucket_delete.rs:908; reviewer-facts.log:10). |
| C4 Verification (red→green) | PASS | Restoring the patch makes all five regressions pass; full-CI confirmation uses the frozen green log because the independent full rerun encounters the snapshot's missing advisory gitlink, not a patch defect (reviewer-rerun.log:356; reviewer-ci.log:5242; gate-logs/C4-ci.log:5897). |
| C5 Causal adequacy | PASS | Fresh per-write epochs remove deterministic fragment/lease aliasing even while inode reuse remains; no capability probe or symptom guard is added, and the required winning-writer outcome is enforced (target/crates/server/src/lib.rs:502; target/crates/server/tests/cli_chunk_ids_leave_the_inode.rs:181). |
| T1 Structure | PASS | The existing crate-private minter serves both compositions without widening a trait or visibility boundary, adding persisted records, or reordering write phases (target/crates/server/src/lib.rs:495; target/crates/server/src/lib.rs:516; target/crates/core/src/write.rs:398). |
| T2 Shape | PASS | The 24,912-byte patch satisfies the under-25-KB review budget; its additional test-model and documentation corrections address the recorded carry-forward findings (reviewer-facts.log:1; brief.md:121). |
| T3 Runtime | PASS | Per-write minter ownership adds no global state, clock source or external wait; default compilation, seeded simulation and TiKV/server feature checks ran successfully (target/crates/server/src/lib.rs:502; reviewer-ci.log:5162; reviewer-features.log:222; reviewer-features.log:407). |
| T4 Contribution | N/A | Commit/PR artifacts are intentionally absent at Check; their substantive audit must rerun at publish. Affected-path merged history and closed/rejected work were independently checked (gate-logs/T4-contribution.log:10; reviewer-prior-art.md:3). |
| T5 Judgment | PASS | The race cannot pass through two losing writers, and the local regression reaches the private composition through the public CLI entry point; no unresolved scope or implementation concern was found (target/crates/server/tests/cli_chunk_ids_leave_the_inode.rs:184; target/crates/server/tests/cli_chunk_ids_leave_the_inode.rs:206). |
| Validation — fitness-to-purpose | NEEDS-HUMAN | Accept byte preservation as sufficient for this child while allocator repair remains #1247, and accept the frozen full-CI evidence for the snapshot-only advisory-pin failure — these are the limits of this sign-off (brief.md:59; brief.md:71; reviewer-ci.log:4556; gate-logs/C4-ci.log:5184). |

The evidence supports the scoped fix; the independent full gate was **not wholly green**. Source citations above resolve inside the supplied `$PDCA_TARGET`, whose patch matches `patch.diff` and was restored after the red run. No implementation was edited.

- **The failure is reproduced through real storage.** The five tests use disk-backed redb and `FsChunkStore`, including three-chunk payloads. Before the fix, A/B/L return another writer's bytes, C reuses all three chunk IDs, and D loses W1's bytes. After the fix, all five pass. D identifies create commits by their dirent contents, observes both holds, requires W1 `Committed`, W2 `Conflict`, intact W1 bytes, no W2 dirent and exactly one binding to the shared inode. This fixture demonstrably exhibits the forbidden failure (target/crates/server/tests/cli_chunk_ids_leave_the_inode.rs:27; target/crates/server/tests/cli_chunk_ids_leave_the_inode.rs:144; reviewer-rerun.log:268; reviewer-rerun.log:349).
- **The full-rerun exception is target metadata, not changed code.** `cargo xtask ci` finished with two failures: the unchanged advisory-pin repository test and dependency-audit setup both require `.github/advisory-db` to be a gitlink. It is absent from both this synthetic base and its index; none of those inputs is changed by the patch (reviewer-facts.log:30; target/xtask/tests/advisory_db.rs:65; reviewer-ci.log:5242). The frozen gate actually fetched the pinned database, passed its audits and completed full CI (gate-logs/C4-ci.log:5184; gate-logs/C4-ci.log:5207; gate-logs/C4-ci.log:5897). This caveat is included in the human validation decision above.
- **The available scanners and feature checks were exercised.** Independent `typos`, formatting, documentation lint and whitespace checks passed; the brief's named external dependency, `typos`, was present and ran (reviewer-scanners.log:1). Both feature-check commands passed (reviewer-features.log:222; reviewer-features.log:407). The frozen coverage wrapper reports 83.3%, five of six scored changed lines, with twenty other changed lines unscored; that measurement was read from its captured log, not independently recomputed (gate-logs/C4-diff-cov.log:986). The frozen batch review records three clean passes (gate-logs/T4-batch-review.log:10).
- **Mutation and prior-art limits are explicit.** The frozen mutation row remains scheduled for the settled round (check-gates.json:69). An independent `cargo mutants --in-diff` run found two candidates: with lint capping enabled, the local-put mutation was caught by leg L, while the cluster-put mutation was unviable because `CommitOutcome` lacks `Default`; this is one caught mutation, not two test kills (reviewer-mutants-capped.log:4; reviewer-mutant-local.log:1177; reviewer-mutant-cluster.log:317). Merged history was searched for all eleven affected paths, including predecessor `cli.rs`; all 26 closed/unmerged PR file lists were checked. The only overlapping rejected PR was the unrelated segmented-map change #647, whose closing decision requested a smaller change (reviewer-prior-art.md:7; reviewer-prior-art.md:27). Existing tracked deferrals were not reopened.

<!-- pdca:leaf-complete -->

### Advisory — adversary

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

### Advisory — code-review

- No introduced correctness bugs found. Both CLI paths use one owned `ChunkIds` minter per write (`crates/server/src/cli/put_get.rs:108`, `crates/server/src/cli/store.rs:375`, `crates/server/src/lib.rs:516`). The concurrent regression checks both holds, ordered commit outcomes, exact surviving bytes, and the sole name binding (`crates/server/tests/cli_chunk_ids_leave_the_inode.rs:177`).
- No actionable reuse, simplification, or efficiency findings. The inode-derived production minter is removed; both callers share the existing implementation. The updated local-put test model uses the same random-epoch scheme (`crates/server/tests/s3_bucket_delete.rs:908`).

Validation: reviewed target source and frozen gate evidence without modifying the target or rerunning builds. `C4-verify.log` records all five regression tests assertion-red before the fix and green afterward; `C4-ci.log` records all checks passing, including the updated bucket-delete suite. Diff coverage is 83.3% (5/6 instrumentable changed lines).

<!-- pdca:leaf-complete -->

### Advisory — security-review

Assets: fragment integrity, metadata/chunk maps, commit point and leases; boundaries: CLI/admin composition → metadata authority and fragment storage, with custodian GC interaction (§14.1–§14.2).

No security findings. This diff strengthens existing defences against inode reuse.

- `crates/server/src/cli/put_get.rs:108` and `crates/server/src/cli/store.rs:375` use the existing `ChunkIds` minter, removing deterministic fragment/lease identity reuse when an inode is reissued. The write-phase ordering and atomic publication guards remain intact (`crates/core/src/write.rs:398`, `crates/core/src/metadata/ops.rs:59`). This supports §14.5 **Torn write / half-commit observable** and **Premature GC**, under ADR-0019's existing probabilistic uniqueness assumption.
- `crates/server/tests/cli_chunk_ids_leave_the_inode.rs:72`, `:93`, `:166` and `:198` assert byte preservation after absent/stale counters, disjoint chunk IDs after deletion, and preservation of the winning concurrent writer's bytes with the loser unpublished. These cover the changed surface under §14.6–§14.7 **Torn write / atomicity** and **Premature GC**. Frozen `gate-logs/C4-verify.log` records all five cases failing without the fix and passing with it.
- `crates/server/tests/s3_bucket_delete.rs:908` updates the local-writer model's ID scheme; the refusal and unchanged-state assertions at `:1834` and `:1940` remain intact. Frozen `gate-logs/C4-ci.log` records all 30 bucket-deletion tests passing, preserving §14.5/§14.7 **A write racing a bucket's deletion** (ADR-0046).

Read-only source review and frozen gate evidence only; no builds or tests were run. No new dependency, unsafe code, disclosure, or fail-open path was identified.
<!-- pdca:leaf-complete -->

### Finding triage — shadow mode, does not route (docs/finding-triage.md)

Triage unavailable this round: ModuleNotFoundError: No module named 'anthropic'

## 6. NEEDS-HUMAN — items the human must clear before sign-off
- [ ] Validation — fitness-to-purpose — Accept byte preservation as sufficient for this child while allocator repair remains #1247, and accept the frozen full-CI evidence for the snapshot-only advisory-pin failure — these are the limits of this sign-off (brief.md:59; brief.md:71; reviewer-ci.log:4556; gate-logs/C4-ci.log:5184).
- [ ] `crates/server/tests/cli_chunk_ids_leave_the_inode.rs:103` (leg C) and `:78`, `:180`, `:214` (A/B, D, L): every leg gives the reused inode id to a **different key** (`c`, `b`, `w2`). So the suite never pins the brief's invariant that "the inode id a write is given plays no part in the chunk ids it mints". Concrete case: I replaced both call sites (`put_get.rs:108`, `store.rs:375`) with a deterministic minter, `epoch = DefaultHasher((inode_id, key)) | 1<<63`, which still derives ids from the inode. **All 5 legs passed.** Under that minter, the real hazard happens: put `a`, unlink it, set `meta:next_inode` to `a`'s id, put `a` again. The new object re-mints exactly the ids that `unlink` queued as orphans (`[80903a464d365419_0000000000000000 … _02]`), so GC reclaims the live object's fragments. A one-leg variant of C that re-puts key **`a`** instead of `c` fails on that minter and passes on the real fix (`ChunkIds`, 3/3 runs). Fix: in leg C use the same key for the second put (`"c"` → `"a"`). That costs no bytes against the 25 KB budget (the patch is at 24,912). Severity is low. The shipped fix is correct. This only stops a future "make it deterministic again" change from passing the suite. Rubric class: *Absent or unsupported entries*, an assertion that can pass while the property fails.
- [ ] C5 surviving mutants on the bundle diff (cargo mutants --in-diff) NEVER RAN — deferred to the settled round, which did not run on this patch; `pdca run <id>` runs it
- [ ] **The invariant exceeds the prescribed fix.** `brief.md:54-56` promises that no minted chunk ID equals any ID still named by committed metadata, pending leases, or orphans; `brief.md:65-77` mandates the existing `ChunkIds` scheme and stopping if the invariant cannot be met within scope. On the target, `crates/server/src/lib.rs:501-511` initializes each minter's sequence to zero and combines it with a random epoch; `lib.rs:525-526` fixes the epoch's top bit, leaving 63 random bits. There is no collision check against another minter or persisted IDs. Two equal epochs therefore repeat IDs. Revise the invariant to eliminating deterministic inode-derived reuse under the existing scheme's probabilistic uniqueness assumption, so Do is not asked to prove an absolute guarantee that its mandated implementation cannot supply.
- [ ] **Test D permits a vacuous green.** `brief.md:40-42` requires both holds, correct reads for every writer returning `Committed`, at most one binding, and no losing writer's dirent. Both writers returning `Conflict` satisfies every stated assertion without preserving any acknowledged bytes. The intended schedule can require W1 to succeed: the target's `crates/core/src/metadata/ops.rs:59-73` guards the create on live leases and absent inode/name, and the brief releases W1 first. Require W1's result to be `Committed` and `get w1` to equal `P` explicitly, alongside the existing assertions. That makes the promised regression in `brief.md:49-51` mandatory to exercise.
- [ ] **The prior-review claim has no supplied record to check.** `brief.md:3` says Do reads only this file, but `brief.md:86-89` sends it to the parent brief and `iteration-v1/patch.diff`, asserting the earlier minter change “drew no review finding.” This sandbox supplies neither those materials nor `notes.json`, `sources/`, or `dependency-state.json`. Consequently the parent thread's constraints, failed attempts, and sibling ordering claims (`brief.md:58-59`, `:91`) cannot be verified. Inline the load-bearing parent decisions and their tracker evidence, and identify the sibling issues behind the ordering statements; otherwise label these claims unverified. The repository and base themselves resolve correctly: origin is `getwyrd/wyrd`, and HEAD, local `main`, and `origin/main` all resolve to `41ef9cf12734018c5144e8cab2eaa8813e52ebb4`.
- [ ] The patch is still over the brief's size budget. `patch.diff` is 31,648 bytes; `brief.md:78-79` says "small … Under 25 KB". The bulk: the new test file is 11.7 KB, the doc rewrite in `crates/server/src/cli/store.rs:160-170` is 5.4 KB, and `crates/server/tests/s3_bucket_delete.rs` is 4.6 KB (the last was asked for by the round-1 review). The functional scope stays inside child 1. A human should approve the overage or ask for trimming (for example, a shorter store.rs doc). Another rebuild round cannot settle this.

## 7. Proven / not proven
- Proven by which oracle: gates overall = pass (stub oracles).
- Unproven / needs manual run: anything flagged in §6.

## 8. Ready-to-ship attachments
- patch.diff
- tracker-comment.md     (ALWAYS, every tracker item)
- build-notes.md         (builder rationale — for the human, not the reviewer)

## 9. Check sign-off                     ← human completes Check here
- Disposition confirmed / overridden:
- Outcome: iterated-to-Do
- Iteration delta (if iterating): Auto-iterate (round 3): rebuilding for the implementation-level findings — `crates/server/tests/cli_chunk_ids_leave_the_inode.rs:103` (leg C) and `:78`, `:180`, `:214` (A/B, D, L): every leg gives the reused inode id to a **different key** (`c`, `b`, `w2`). So the suite never pins the brief's invariant that "the inode id a write is given plays no part in the chunk ids it mints". Concrete case: I replaced both call sites (`put_get.rs:108`, `store.rs:375`) with a deterministic minter, `epoch = DefaultHasher((inode_id, key)) | 1<<63`, which still derives ids from the inode. **All 5 legs passed.** Under that minter, the real hazard happens: put `a`, unlink it, set `meta:next_inode` to `a`'s id, put `a` again. The new object re-mints exactly the ids that `unlink` queued as orphans (`[80903a464d365419_0000000000000000 … _02]`), so GC reclaims the live object's fragments. A one-leg variant of C that re-puts key **`a`** instead of `c` fails on that minter and passes on the real fix (`ChunkIds`, 3/3 runs). Fix: in leg C use the same key for the second put (`"c"` → `"a"`). That costs no bytes against the 25 KB budget (the patch is at 24,912). Severity is low. The shipped fix is correct. This only stops a future "make it deterministic again" change from passing the suite. Rubric class: *Absent or unsupported entries*, an assertion that can pass while the property fails.. Deferred, not addressed here: 3 finding(s) that need human judgment, held in deferred-findings.json for the human at handover — not build work
- By / date: auto-iterate / 2026-12-16

## 10. Act candidates (hints for the next Act review)
- Plan advisory: 3 finding(s); brief revised: yes (plan-advisory-*.md)
- (empty is the common case)
