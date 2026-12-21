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
- C5 surviving mutants on the bundle diff (cargo mutants --in-diff): pass — 2 mutants tested in 3m: 1 caught, 1 unviable

## 4. Conformance (Check — stack)
- T1 Structure: none — (no gate configured)
- T2 Shape: none — (no gate configured)
- T3 Runtime: none — (no gate configured)
- T4 batched multi-pass rubric review (3x codex, union, triaged): pass — review-branch: 0 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_1245/review-
- T4 contribution artifacts complete (user-impact opener + tracker id in both): deferred — pr-description.md not drafted yet — the substantive T4 audit of the contribution artifacts runs at publish
- T4 tikv feature compiles (crate + server selection arms): pass —     Finished `dev` profile [unoptimized + debuginfo] target(s) in 14.51s
- T5 Judgment: none — reviewer + human sign-off
- T5 judgment: → see §5.

## 5. Advisory review (artifact-only, decorrelated)
Reviewer ran without build-notes.md. Summary:

Review #1245: prevent CLI writes given reused inode IDs from corrupting committed bytes or reusing orphaned chunk IDs; no implementation defect found.

| Item | Verdict | Basis |
|------|---------|-------|
| C1 Spec | PASS | The acceptance criteria isolate deterministic chunk reuse, require preservation of acknowledged bytes, and explicitly retain ADR-0019's probabilistic uniqueness boundary; `brief.md:21`, `brief.md:58`.
| C2 Reproduction (red pre-fix) | PASS | Independently compiled pre-fix production with the new regression retained: all five tests failed on assertions, including repeated deleted identity and W1's acknowledged bytes; `reviewer-red.log:273`, `reviewer-red.log:284`, `reviewer-red.log:307`.
| C3 Change | PASS | Both CLI paths now satisfy the approved identity-independence invariant without changing allocation, write phases, public visibility, or persisted schema; `target/crates/server/src/cli/put_get.rs:108`, `target/crates/server/src/cli/store.rs:375`, `reviewer-checks.log:4`.
| C4 Verification (red→green) | PASS | Restoring the identical patch turned all five failures green; independent clippy, scanners and 31 neighboring tests also passed, consistent with the frozen full-CI evidence; `reviewer-reproduction.log:27`, `reviewer-green.log:14`, `reviewer-validation.log:225`, `reviewer-scanners.log:1`, `gate-logs/C4-ci.log:5897`.
| C5 Causal adequacy | PASS | The fragment-address aliasing cause is removed without a capability probe or symptom guard; tests cover identical key/payload reuse and require W1 to commit while W2 conflicts; `target/crates/server/src/lib.rs:502`, `target/crates/server/tests/cli_chunk_ids_leave_the_inode.rs:102`, `target/crates/server/tests/cli_chunk_ids_leave_the_inode.rs:185`.
| T1 Structure | PASS | Reusing the existing private minter preserves dependency direction and keeps correctness state per minter; no new clock or shared mutable global is introduced; `target/crates/server/src/lib.rs:495`, `target/crates/server/src/lib.rs:516`, `reviewer-scanners.log:14`.
| T2 Shape | PASS | The 24,984-byte, 11-file patch satisfies the explicit under-25-KB bound and contains the fix, regression coverage, and associated documentation/model corrections; `reviewer-checks.log:1`, `brief.md:78`.
| T3 Runtime | PASS | Real redb/FsChunkStore regressions, the loopback-gRPC round trip, and the 30 bucket-delete tests pass; the held-writer case verifies acknowledged bytes and exclusive binding; `reviewer-green.log:14`, `reviewer-validation.log:234`, `reviewer-validation.log:270`, `target/crates/server/tests/cli_chunk_ids_leave_the_inode.rs:189`.
| T4 Contribution | N/A | Contribution artifacts are intentionally absent at Check; their substantive audit must run at publish, so this deferred row is neither verified green nor a human blocker; `gate-logs/T4-contribution.log:10`.
| T5 Judgment | PASS | Path-based merged-history and closed/rejected-work checks found no conflicting minter design; the prior-round same-key regression and production-model mismatch are addressed within scope; `reviewer-prior-art.log:1`, `reviewer-prior-art.log:17`, `target/crates/server/tests/cli_chunk_ids_leave_the_inode.rs:104`, `target/crates/server/tests/s3_bucket_delete.rs:908`.
| Validation — fitness-to-purpose | NEEDS-HUMAN | Accept child 1's byte-preservation guarantee under the existing probabilistic epoch model — it removes deterministic chunk reuse, while allocator, name-binding and recovery fixes remain separate siblings; `brief.md:58`, `brief.md:69`, `brief.md:88`.

The evidence supports this bounded fix. Human sign-off remains responsible for fitness-to-purpose; there is no builder-fixable concern to return to Do.

- **Independent reproduction establishes the causal result.** The disposable target identifies its base as `41ef9cf12734018c5144e8cab2eaa8813e52ebb4`. I stashed the tracked patch, retained the new integration test, and ran `cargo test --offline --locked -p wyrd-server --test cli_chunk_ids_leave_the_inode`. All five tests compiled and failed on assertions: A/B/L read the wrong bytes, C reused the deleted object's chunk IDs, and D corrupted W1's bytes. Stash-pop restored a byte-identical tracked diff and unchanged regression file; the same command then passed 5/5. The final target accepts a reverse-check of the complete patch and has no remaining stash (`reviewer-reproduction.log:1`, `reviewer-red.log:271`, `reviewer-green.log:7`, `reviewer-checks.log:5`). The target is current enough to ground this review; no stale-target caveat applies.

- **Independent checks and frozen gates agree, within their actual scope.** Clippy with warnings denied, formatting, real `typos`, docs lint, conformance, statics and the black-box dependency guard passed; the brief's named external dependency was exercised (`reviewer-validation.log:1`, `reviewer-scanners.log:3`). The instance-scoped gate wrappers are not supplied here, so their broader results are adjudicated from the frozen logs: full CI completed successfully; diff coverage reports 5/6 instrumentable changed lines, 20 unscored lines and 740 tests; the batched review reports three clean passes; and both TiKV feature compilations finished successfully (`gate-logs/C4-ci.log:5897`, `gate-logs/C4-diff-cov.log:972`, `gate-logs/C4-diff-cov.log:986`, `gate-logs/T4-batch-review.log:10`, `gate-logs/host-tikv.log:114`, `gate-logs/host-tikv.log:213`). These are recorded gate results, not a claim that I independently repeated the entire CI or exercised a live TiKV service.

- **Mutation evidence is limited and reported as such.** The harness mutation row is still pending for the settled round (`check-gates.json:69`). My independent diff-filtered run generated two mutants. Initially both were unviable; one hit generated unused-argument warnings and the other required a nonexistent `CommitOutcome: Default`. Repeating with the mutation tool's lint cap enabled made the local-put no-op compile and the regression caught it; the cluster-put mutant remained unviable. Thus the result is one caught and one unviable, not two behaviorally tested mutants (`reviewer-mutation-run.log:4`, `reviewer-mutation-capped.log:5`). Ordinary clippy and the red/green runs used normal lint settings.

- **The standing rubric and prior art do not identify an unresolved defect.** All eleven affected paths were checked against history at the base SHA and closed PR searches, including the former monolithic CLI path. Relevant precedents are the [gateway minter in #487](https://github.com/getwyrd/wyrd/pull/487), recovery cleanup in #689 and the CLI split in #1145. The returned unmerged [#647 was closed for excessive scope](https://github.com/getwyrd/wyrd/pull/647#issuecomment-5137104571); its segmented-map proposal is not reintroduced here (`reviewer-prior-art.log:4`). Search results and their bounds are preserved in `reviewer-prior-art.json` and `reviewer-prior-art.log:18`. The living architecture already specifies inode-independent chunk IDs (`target/docs/design/architecture/m4-first-deployment-blueprint.md:736`). No wire/schema/clock change or new destructive production path is introduced. Existing tracked clock deferrals remain settled (`target/crates/server/src/cli/put_get.rs:118`). `INTEGRATION.md` is absent from the supplied inputs and target; the supplied standing rubric was applied (`reviewer-checks.log:13`).

<!-- pdca:leaf-complete -->

### Advisory — adversary

# Adversarial review: #1245, CLI chunk ids leave the inode

**Verdict: could not refute.** I tried to break the evidence, the fix and the verdict. Every attempt failed. Nothing here needs a human decision.

## Evidence: re-ran red→green myself

- `crates/server/tests/cli_chunk_ids_leave_the_inode.rs:83-218`: I copied the target into a scratch dir, built it and ran `cargo test -p wyrd-server --test cli_chunk_ids_leave_the_inode`. **Green: 5/5 pass.** Then I reverted only the production files (`crates/server/src`, `crates/core/src`, `.cargo`) and kept the new test. **Red: 5/5 fail**, with the same messages as `gate-logs/C4-verify.log`. Leg C fails at `:108` with `c re-minted a's chunk ids [10000000000000000, …01, …02]`, which is `(1<<64)|seq`. Legs A, B, D and L fail at `:68` because `a`/`w1` read 3000 bytes that are not their own. So the tests fail for the right reason (another object's fragments really replace the bytes), not because of a build error or a vacuous assertion. Not refuted.
- Production path, not a copy: legs A–D call the public `cluster_store_put`/`cluster_store_get` directly. Leg L goes through argv `run(…)` (`:207`), and the red stdout `put ok: key=a inode=1 chunks=3 …` is `local_store_put`'s own `println!` (`crates/server/src/cli/put_get.rs:133-137`). The test's `open_cluster_meta` and the local put's `open_local_meta_redb` open the same `meta.redb` (`crates/server/src/cli/store.rs:13-14`, `:356`), so leg L's counter edit hits the store the CLI writes to. The brief asked for a unit test inside the module (`brief.md:48-51`). The integration test runs the same function with less test-only plumbing, so I count this as a deviation in form, not a defect.

## Fix: tried to find an input that breaks it

- **A mutant that still derives the epoch from the inode.** I replaced both call sites (`put_get.rs:108`, `store.rs:375`) with `epoch = inode_id | 1<<63`. That keeps every id ≥ 2^127 (so it looks like ADR-0019) but brings back the inode dependence. **All 5 legs go red**, and leg C reports `80000000000000010000000000000000…`. Leg C now re-puts the same key and bytes under the reused id (`:103-104`) and asserts that it got `a`'s id. That closes iteration 3's gap: a minter keyed on (inode, key) or (inode, key, data) would also fail it. Not refuted.
- **Other minters that still derive from the inode.** The only production `next_id` sources are `ChunkIds` (`crates/server/src/lib.rs:510-518`, used by the gateway at `:299`/`:614` and the CLI at `put_get.rs:108`/`store.rs:375`). `write_new_object_placed` and `stream_write_data` have no other production callers with their own minter. Nothing decodes an inode from a chunk id: the only `>> 64` is the gRPC wire split (`crates/chunkstore-grpc/src/conv.rs:17`). Not refuted.
- **Ids already on disk.** CLI objects written before the patch hold ids in `[2^64, 2^127)`. Every new id is ≥ 2^127 (`crates/server/src/lib.rs:532`, top bit set), so a new write can never re-mint an old live or orphaned id. Not refuted.
- **One epoch per write instead of one per process.** Each CLI invocation calls `local_store_put`/`cluster_store_put` exactly once (`put_get.rs:79-89`, `:230-240`), so the number of epochs drawn per process is the same as ADR-0019's per-process model. The cross-minter residual (~2⁻⁶³ per pair) is the scheme's own. The brief puts it out of scope (`brief.md:62-67`), and it is a tracked deferral (#478, `docs/design/architecture/m4-first-deployment-blueprint.md:231-232`), so I don't raise it.
- **Leg D's timing and its both-`Conflict` escape.** The hold matches the create commit by its dirent put (`:378-389`), not by position. Each hold is bounded by `timeout(WAIT, …)`, and the std `Mutex` guard is dropped before any await. The leg asserts W1 `Committed` (`:185`), W2 `Conflict` (`:187`), `get w1 = P`, and an exact list of dirents bound to the id (`:194`), not a count. A both-`Conflict` outcome fails it. Not refuted.
- **Feature builds.** `cli.rs` no longer imports `ChunkId`. No remaining code in `cli.rs` or `cli/` names it, including the `#[cfg(feature = "fdb")]` arms that no gate compiles. The tikv/etcd arms pass in `gate-logs/host-tikv.log`. Not refuted.

## Verdict: where the reviewer might have rationalized

- `check-gates.json` reports C4-ci pass (the new file runs at `gate-logs/C4-ci.log:3344-3351`), C4-verify red→green 5/5 (reproduced above), and T4 review with 0 findings. I found no claim the evidence doesn't support. Two things I left alone because they are older than this patch: the `lib.rs:482-484`/`:523-525` docs still call cross-gateway id ranges "disjoint" (a probabilistic property, deferred to #478), and `segmented_shape_invariants.rs:744` has a stale `lib.rs:246-258` reference on a line this patch didn't change. Both are outside this diff's scope.
- I found no stale description of inode-derived ids anywhere in the tree (`git grep` for `chunk_id_minter`, `inode << 64`, "inode-derived" and related wording returns nothing outside the patch's own past-tense notes). `.cargo/mutants.toml` no longer lists the `chunk_id_minter` exclusion.

Summary: I attacked the red→green proof, an inode-derived mutant, other minters, ids already on disk, per-write epoch draws, leg D's ordering and its escape case, and feature-gated builds. None of them broke the fix.

<!-- pdca:leaf-complete -->

### Advisory — code-review

No findings on either advisory lens: no introduced correctness defects or actionable reuse, simplification, or efficiency issues found.

- Both CLI paths reuse `ChunkIds` (`crates/server/src/cli/put_get.rs:108`, `crates/server/src/cli/store.rs:375`); the closure owns its minter (`crates/server/src/lib.rs:516`).
- The regressions cover deleted-ID reuse with the same key and payload (`crates/server/tests/cli_chunk_ids_leave_the_inode.rs:104`) and explicitly ordered concurrent commits, byte preservation, and exclusive name binding (`crates/server/tests/cli_chunk_ids_leave_the_inode.rs:178`).

Validation assessed from frozen gate evidence; no builds rerun. `C4-verify` records five assertion failures with production reverted and five passes with the patch. CI and TiKV checks pass.

<!-- pdca:leaf-complete -->

### Advisory — security-review

Assets: bulk fragments, metadata/chunk maps, commit integrity and pending/orphan records; boundaries: CLI/admin write composition → metadata and D-server storage, with custodian GC implications (§14.1–§14.2).

No security findings. The diff strengthens protection against deterministic chunk-ID reuse; no weakened defence was identified.

- `crates/server/src/cli/put_get.rs:108` and `crates/server/src/cli/store.rs:375` use the existing `ChunkIds` scheme, independent of the allocated inode (ADR-0019 decision 2). The intent → fragments → commit ordering and lease/namespace preconditions remain intact (`crates/core/src/write.rs:398`, `crates/core/src/metadata/ops.rs:59`). This supports §14.5 Torn write / half-commit and Premature GC without changing the existing probabilistic uniqueness assumption.
- `crates/server/tests/cli_chunk_ids_leave_the_inode.rs:72`, `:93`, `:167` and `:199` cover absent/stale counters, reuse after deletion with the same key and bytes, overlapping writers, and the local CLI. Assertions require distinct retired/new chunk IDs, preservation of acknowledged bytes, and the losing writer's rejection (§14.6–§14.7). Frozen `gate-logs/C4-verify.log` records all five tests failing before the fix and passing afterward.
- The updated local-writer fixture retains the bucket-fence refusal assertions at `crates/server/tests/s3_bucket_delete.rs:1853` and `:1978` (§14.5 A write racing a bucket's deletion; §14.7). Frozen `gate-logs/C4-ci.log` records all 30 bucket-deletion tests passing. No dependency, build-script, CI-action, authentication or input-validation surface is added.

Read-only review of the target and frozen evidence; no builds or tests were run.
<!-- pdca:leaf-complete -->

### Finding triage — shadow mode, does not route (docs/finding-triage.md)

Triage unavailable this round: ModuleNotFoundError: No module named 'anthropic'

## 6. NEEDS-HUMAN — items the human must clear before sign-off
- [x] Validation — fitness-to-purpose — Accept child 1's byte-preservation guarantee under the existing probabilistic epoch model — it removes deterministic chunk reuse, while allocator, name-binding and recovery fixes remain separate siblings; `brief.md:58`, `brief.md:69`, `brief.md:88`.
- [x] **The invariant exceeds the prescribed fix.** `brief.md:54-56` promises that no minted chunk ID equals any ID still named by committed metadata, pending leases, or orphans; `brief.md:65-77` mandates the existing `ChunkIds` scheme and stopping if the invariant cannot be met within scope. On the target, `crates/server/src/lib.rs:501-511` initializes each minter's sequence to zero and combines it with a random epoch; `lib.rs:525-526` fixes the epoch's top bit, leaving 63 random bits. There is no collision check against another minter or persisted IDs. Two equal epochs therefore repeat IDs. Revise the invariant to eliminating deterministic inode-derived reuse under the existing scheme's probabilistic uniqueness assumption, so Do is not asked to prove an absolute guarantee that its mandated implementation cannot supply.
- [x] **Test D permits a vacuous green.** `brief.md:40-42` requires both holds, correct reads for every writer returning `Committed`, at most one binding, and no losing writer's dirent. Both writers returning `Conflict` satisfies every stated assertion without preserving any acknowledged bytes. The intended schedule can require W1 to succeed: the target's `crates/core/src/metadata/ops.rs:59-73` guards the create on live leases and absent inode/name, and the brief releases W1 first. Require W1's result to be `Committed` and `get w1` to equal `P` explicitly, alongside the existing assertions. That makes the promised regression in `brief.md:49-51` mandatory to exercise.
- [x] **The prior-review claim has no supplied record to check.** `brief.md:3` says Do reads only this file, but `brief.md:86-89` sends it to the parent brief and `iteration-v1/patch.diff`, asserting the earlier minter change “drew no review finding.” This sandbox supplies neither those materials nor `notes.json`, `sources/`, or `dependency-state.json`. Consequently the parent thread's constraints, failed attempts, and sibling ordering claims (`brief.md:58-59`, `:91`) cannot be verified. Inline the load-bearing parent decisions and their tracker evidence, and identify the sibling issues behind the ordering statements; otherwise label these claims unverified. The repository and base themselves resolve correctly: origin is `getwyrd/wyrd`, and HEAD, local `main`, and `origin/main` all resolve to `41ef9cf12734018c5144e8cab2eaa8813e52ebb4`.
- [x] The patch is still over the brief's size budget. `patch.diff` is 31,648 bytes; `brief.md:78-79` says "small … Under 25 KB". The bulk: the new test file is 11.7 KB, the doc rewrite in `crates/server/src/cli/store.rs:160-170` is 5.4 KB, and `crates/server/tests/s3_bucket_delete.rs` is 4.6 KB (the last was asked for by the round-1 review). The functional scope stays inside child 1. A human should approve the overage or ask for trimming (for example, a shorter store.rs doc). Another rebuild round cannot settle this.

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
- Plan advisory: 3 finding(s); brief revised: yes (plan-advisory-*.md)
- (empty is the common case)
