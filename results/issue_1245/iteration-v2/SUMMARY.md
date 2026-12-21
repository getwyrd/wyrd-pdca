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
- C4 diff coverage: changed lines executed by the patch's tests: fail — diff coverage 71.4% — 5 of 7 instrumentable changed lines executed (below the 80% floor); 7 of 27 changed lines were ins
- C5 surviving mutants on the bundle diff (cargo mutants --in-diff): pending — deferred to the settled round (rounds = "settled")

## 4. Conformance (Check — stack)
- T1 Structure: none — (no gate configured)
- T2 Shape: none — (no gate configured)
- T3 Runtime: none — (no gate configured)
- T4 batched multi-pass rubric review (3x codex, union, triaged): pass — review-branch: 0 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_1245/review-
- T4 contribution artifacts complete (user-impact opener + tracker id in both): deferred — pr-description.md not drafted yet — the substantive T4 audit of the contribution artifacts runs at publish
- T4 tikv feature compiles (crate + server selection arms): pass —     Finished `dev` profile [unoptimized + debuginfo] target(s) in 14.54s
- T5 Judgment: none — reviewer + human sign-off
- T5 judgment: → see §5.

## 5. Advisory review (artifact-only, decorrelated)
Reviewer ran without build-notes.md. Summary:

Review of #1245, protecting CLI-written bytes when inode IDs are reused: functional checks pass; patch size and fitness-to-purpose require human sign-off.

| Item | Verdict | Basis |
|------|---------|-------|
| C1 Spec | PASS | Byte preservation is falsifiable for absent/stale counters, deleted IDs and overlapping writers; the probabilistic uniqueness assumption and allocator follow-up are explicit, keeping this child bounded (`brief.md:21`, `brief.md:58`, `brief.md:88`). |
| C2 Reproduction (red pre-fix) | PASS | Independently stashing the tracked patch while retaining the new test produces five assertion failures on base `41ef9cf`, including corrupted acknowledged bytes and reused orphan IDs; this is a runtime reproduction (`reviewer-rerun.log:8`, `reviewer-rerun.log:286`, `reviewer-rerun.log:320`). |
| C3 Change | PASS | Both CLI writers remove inode-dependent fragment addressing within the agreed scope; persisted record shapes and write ordering remain intact (`crates/server/src/cli/put_get.rs:108`, `crates/server/src/cli/store.rs:377`, `crates/core/src/write.rs:398`). |
| C4 Verification (red→green) | PASS | Independent restoration gives 5/5 passing regressions, with 31 related tests and server Clippy also passing; the frozen coverage misses resolve to documentation lines (`reviewer-rerun.log:362`, `reviewer-related-tests.log:8`, `reviewer-related-tests.log:44`, `crates/core/src/metadata/segmented_shape_invariants.rs:744`). |
| C5 Causal adequacy | PASS | Independent chunk addressing removes deterministic corruption before the fragment-write window; the race test requires an actual committed winner and preserved bytes, and no capability probe or symptom guard was added (`crates/core/src/write.rs:401`, `crates/server/tests/cli_chunk_ids_leave_the_inode.rs:232`, `crates/server/tests/cli_chunk_ids_leave_the_inode.rs:237`). |
| T1 Structure | PASS | Existing backend seams remain intact, and exposing the local composition lets the bucket-delete test exercise the production writer, resolving its prior fidelity defect (`crates/server/src/cli.rs:62`, `crates/server/tests/s3_bucket_delete.rs:898`). |
| T2 Shape | NEEDS-HUMAN | Approve the 31,648-byte patch above the explicit under-25-KB budget, or require further trimming — the promised review-size bound remains exceeded (`brief.md:78`, `reviewer-checks.log:2`). |
| T3 Runtime | PASS | The reused minter adds constant setup per write and constant work per chunk without new production waits or global mutable state; the concurrent regression completes with the required winner/loser outcomes (`crates/server/src/lib.rs:502`, `crates/server/src/lib.rs:510`, `crates/server/tests/cli_chunk_ids_leave_the_inode.rs:232`). |
| T4 Contribution | N/A | Contribution artifacts are intentionally drafted after Check; their substantive audit must rerun at publish, so there is no missing artifact for a human to clear now (`gate-logs/T4-contribution.log:10`). |
| T5 Judgment | PASS | The earlier fixture/doc defects are resolved, and merged history plus all 26 closed-unmerged PR file lists reveal no rejected chunk-ID design being reintroduced (`crates/server/tests/s3_bucket_delete.rs:898`, `crates/server/tests/gateway_cluster.rs:22`, `reviewer-prior-art.log:136`). |
| Validation — fitness-to-purpose | NEEDS-HUMAN | Accept byte preservation as sufficient for this child while allocator availability remains assigned to #1247 — the tests pass, but a subsequent put can still conflict and this is not the whole parent fix (`brief.md:18`, `brief.md:25`, `brief.md:88`). |

No new implementation defect was found. The two human decisions above concern the delivery budget and release fitness. Repository citations refer to the patched source in `$PDCA_TARGET`; evidence citations refer to this review bundle. The target is a self-contained snapshot of base `41ef9cf12734018c5144e8cab2eaa8813e52ebb4`, with no observed stale-target caveat.

The independent reproduction exercised real redb files and `FsChunkStore` under Rust 1.96.0. Running `cargo test --locked --offline -p wyrd-server --test cli_chunk_ids_leave_the_inode` after `git stash push` produced five failures: A, B, D and L failed byte equality, and C re-minted the deleted object's three chunk IDs. After `git stash pop`, all five passed. The patched files were restored byte-for-byte (`reviewer-rerun.log:347`). The wrapper identifies held creates by dirent content, reports each inode, and releases W1 before W2; its assertions cover W1 committed, W2 conflict, W1's original bytes, no W2 dirent, and the sole binding to that inode (`crates/server/tests/cli_chunk_ids_leave_the_inode.rs:177`, `crates/server/tests/cli_chunk_ids_leave_the_inode.rs:218`, `crates/server/tests/cli_chunk_ids_leave_the_inode.rs:230`). The local regression drives the real CLI entry point (`crates/server/tests/cli_chunk_ids_leave_the_inode.rs:254`).

Independent checks also passed for `s3_bucket_delete` (30 tests), `gateway_cluster` (one test), server Clippy with warnings denied, formatting, spelling, docs lint, and patch whitespace. The declared external dependency, `typos`, was present and exercised. The final reverse-application check succeeds, and searches for `chunk_id_minter` and current `inode-derived` descriptions under `crates` return no matches (`reviewer-checks.log:3`, `reviewer-checks.log:7`, `reviewer-checks.log:14`).

The frozen gates support the remaining verification scope. Whole-workspace CI, conformance and madsim evidence ends in `xtask ci: all checks passed` (`gate-logs/C4-ci.log:5230`, `gate-logs/C4-ci.log:5897`); both TiKV feature Clippy commands completed (`gate-logs/host-tikv.log:114`, `gate-logs/host-tikv.log:213`); the three-pass review reports no findings (`gate-logs/T4-batch-review.log:10`). These are log-backed results, not claims that this reviewer reran those complete workflows. The frozen per-fix result agrees with the independent reproduction (`gate-logs/C4-verify.log:65`).

The advisory diff-coverage result remains 71.4% (5/7), but its two reported misses are the `///` comment lines at `crates/core/src/metadata/segmented_shape_invariants.rs:744` and `:745` (`gate-logs/C4-diff-cov.log:985`). Those comments correct the old minter description; they are not executable statements. This measurement therefore supplies no uncovered executable change on which to base a C4 failure.

The configured mutation row is pending for the settled round. Independently running the diff-limited mutation scanner with lint capping found two candidates: the local writer replacement was caught; the cluster writer replacement was unviable because `CommitOutcome` does not implement `Default` (`reviewer-mutants-capped.log:3`, `reviewer-scratch/mutants-capped/mutants.out/log/crates__server__src__cli__store.rs_line_376_col_5.log:319`). This supplies one killed mutation, not two; causal confidence also rests on the five real pre-fix assertion failures.

Prior art was checked by all 11 affected paths against merged history at the base, then by intersecting those paths with the complete changed-file lists of all 26 closed-unmerged PRs returned by the repository search. The only overlap was #647 in `crates/server/src/lib.rs`; its patch concerns segmented GET/range/HEAD resolution, and its closure requested a smaller change. It does not reject this minter design (`reviewer-prior-art.log:154`, `reviewer-prior-art.log:164`). The relevant merged precedent is #487's random-epoch gateway minter, followed by #652's removal of the unused chunk floor (`reviewer-prior-art.log:166`). The documented clock and allocator deferrals remain settled and are not raised again.

<!-- pdca:leaf-complete -->

### Advisory — adversary

# Adversarial review — #1245 (cli: chunk ids leave the inode)

**Verdict: could not refute the fix.** I re-ran the red→green proof myself, tried partial-fix variants, and looked for any write path that still mints from the inode. Nothing broke. The one open item is the size budget, which needs a human decision.

## Refutation attempts (none landed)

- **Red→green re-run (both sides reproduced).** I built a scratch copy of `$PDCA_TARGET` and ran `cargo test -p wyrd-server --test cli_chunk_ids_leave_the_inode`. With the fix, all 5 legs pass. With every tracked file reset to base `41ef9cf` (only the new test kept), all 5 fail as assertions, not build errors: (A), (B), (D) and (L) fail at `crates/server/tests/cli_chunk_ids_leave_the_inode.rs:78` (read-back mismatch), and (C) fails at `:136` (shared ids `1<<64|0..2`). So the test uses only API that was public on the base, as the brief requires. This matches `gate-logs/C4-verify.log`.
- **Does each leg guard its own production path? Yes.** I applied the patch but kept inode-derived ids in `local_store_put` only (`crates/server/src/cli/put_get.rs:108`, `:126`). Result: (A)–(D) stay green and **only leg L goes red**. Leg L reaches `local_store_put` through `cli::run` (argv → `cmd_put`), which is the real production path, not a copy. Legs (A)–(D) call the public `cluster_store_put` (`crates/server/src/cli/store.rs:377`, `:395`). A fix to only one of the two paths fails the suite.
- **Weaker "fixes" the test would still pass? None found.** An epoch that is constant, or built from the inode (`1<<63 | inode`), or a per-process epoch whose sequence restarts at 0 for each write would all mint the same ids for `a` and `b` in one process. Leg (A) catches every one of these. I reasoned these through; I did not build them.
- **Any other minter still tied to the inode? None.** All chunk-id mint sites go through `ChunkIds`: `crates/server/src/lib.rs:183`/`:476` (gateway), `crates/server/src/multipart.rs:1352`, `put_get.rs:108`, `store.rs:377`. `git grep chunk_id_minter` is empty. No code reads an inode back out of a chunk id (`>> 64` appears only in `chunkstore-grpc/src/conv.rs:17`, the wire split). No architecture doc still describes inode-derived ids. `docs/design/architecture/m4-first-deployment-blueprint.md:735-740` already said "not derived from the inode", and the patch makes that true for the CLI.
- **Leg (D) passing for the wrong reason? No.** The hold matches by content (the batch that puts `dirent_key(ROOT, key)`, test `:177-183`), not by commit position. The order W1-commit-then-W2 is enforced (`:230-235`). Both holds must be reached (`expect` under a timeout). W1 must be `Committed`, W2 must be `Conflict`, and only `w1` may be bound to the id, so an outcome where both writers get `Conflict` fails. The `Gated` wrapper forwards all four `MetadataStore` methods (`get`/`scan`/`scan_page`/`commit`; trait at `crates/traits/src/lib.rs:1350-1453`), so it hides no semantics the trait defines.
- **Round-1 mirror finding: fixed.** `crates/server/tests/s3_bucket_delete.rs:898` now calls the production `local_store_put`. Before, it ran a copy that minted ids from the inode. `Ok(SUCCESS) ⇔ Committed` matches `put_get.rs:132-147`, and CI ran all 30 `s3_bucket_delete` tests green (`gate-logs/C4-ci.log:3794`).
- **The C4 diff-coverage FAIL is a tool artifact, not a reach gap.** The two MISS lines, `crates/core/src/metadata/segmented_shape_invariants.rs:744-745`, are `///` doc-comment text on a `#[test]` fn. Nothing in them executes. The production lines that do execute (`put_get.rs:108/126`, `store.rs:377/395`) are covered.

## Findings

- NEEDS-HUMAN [human] — The patch is still over the brief's size budget. `patch.diff` is 31,648 bytes; `brief.md:78-79` says "small … Under 25 KB". The bulk: the new test file is 11.7 KB, the doc rewrite in `crates/server/src/cli/store.rs:160-170` is 5.4 KB, and `crates/server/tests/s3_bucket_delete.rs` is 4.6 KB (the last was asked for by the round-1 review). The functional scope stays inside child 1. A human should approve the overage or ask for trimming (for example, a shorter store.rs doc). Another rebuild round cannot settle this.

## Notes (low value; not worth a round on their own)

- `crates/server/src/lib.rs:485` says "an id never repeats within a process" because of `next_seq`. That holds for the gateway's single minter. The CLI now makes one minter per write (`put_get.rs:108`, `store.rs:377`), so two CLI puts in one process (as in these tests, or any library caller of the now-`pub` `cluster_store_put`/`local_store_put`) are kept apart only by different random epochs. That separation is probabilistic, as the brief accepts. Separately, `store.rs:365` "Persisting the ids" is now true only of inode ids. Both are wording issues, and correctness does not change.
- `local_store_put` is now `pub` and re-exported (`crates/server/src/cli.rs:62`, `put_get.rs:99`), where the brief suggested `pub(super)`. The widening exists so the integration test `s3_bucket_delete` can call production code, which is the remedy round 1 suggested. It follows the module's existing pattern (`cluster_store_put` and `alloc_inode` are already `pub` for tests). It is not a port, API operation or RPC, so the docs-currency rule does not apply.

<!-- pdca:leaf-complete -->

### Advisory — code-review

- No introduced correctness bugs or actionable reuse, simplification, or efficiency findings. Both CLI write paths reuse `ChunkIds` (`crates/server/src/cli/put_get.rs:108`, `crates/server/src/cli/store.rs:377`), and the bucket-delete regression now calls the production local-write helper (`crates/server/tests/s3_bucket_delete.rs:898`).
- Validation supports the regression tests: the concurrent leg checks the shared inode, commits W1 before releasing W2, requires Committed/Conflict respectively, and verifies W1's bytes and sole binding (`crates/server/tests/cli_chunk_ids_leave_the_inode.rs:228`, `crates/server/tests/cli_chunk_ids_leave_the_inode.rs:230`, `crates/server/tests/cli_chunk_ids_leave_the_inode.rs:237`). Frozen `C4-verify` evidence records all five tests failing assertions with production reverted and passing with the fix; `C4-ci` also passes. No tests were rerun in this read-only review.
- Coverage adjudication: the frozen 71.4% result names only `crates/core/src/metadata/segmented_shape_invariants.rs:744` and `crates/core/src/metadata/segmented_shape_invariants.rs:745` as misses. Both are documentation comments on the target source, so these misses do not establish an executable-code coverage gap in this patch.

<!-- pdca:leaf-complete -->

### Advisory — security-review

Assets: chunk fragments, inode/chunk-map metadata, pending/orphan records and commit integrity; boundaries: CLI/admin writers → storage tier and metadata authority, with custodian reclamation affected through chunk identity (§14.1–§14.2).

No security findings. The patch strengthens existing integrity protections; no weakened defence or new abuse-case test gap was identified.

- `crates/server/src/cli/put_get.rs:108` and `crates/server/src/cli/store.rs:377` use the existing `ChunkIds` minter independently of inode allocation. This removes deterministic fragment and pending/orphan identity reuse while preserving write phases and commit guards (§14.5 Torn write / half-commit observable; §14.5 Premature GC; ADR-0019 decision 2). The existing probabilistic uniqueness assumption remains.
- `crates/server/tests/cli_chunk_ids_leave_the_inode.rs:93`, `:136`, `:232` and `:280` assert byte preservation, separation from orphaned chunk IDs, and a committed first writer with a conflicting second writer (§14.6–§14.7 atomicity and premature-GC protections). Frozen `C4-verify` evidence records all five tests failing without the fix and passing with it.
- `crates/server/tests/s3_bucket_delete.rs:898` now exercises the real local CLI helper. The refusal and unchanged-metadata assertions at `:1825`, `:1950` and `:2923` remain intact (§14.5 and §14.7 A write racing a bucket's deletion; ADR-0046 decisions 2 and 5). Frozen `C4-ci` evidence records all 30 bucket-deletion tests passing.

Reading review only; no build or tests run. The advisory coverage misses identify comment-only lines at `crates/core/src/metadata/segmented_shape_invariants.rs:744` and `:745`, not a missing security assertion. No dependency, build-script or CI-action expansion appears in the diff.
<!-- pdca:leaf-complete -->

### Finding triage — shadow mode, does not route (docs/finding-triage.md)

Triage unavailable this round: ModuleNotFoundError: No module named 'anthropic'

## 6. NEEDS-HUMAN — items the human must clear before sign-off
- [ ] T2 Shape — Approve the 31,648-byte patch above the explicit under-25-KB budget, or require further trimming — the promised review-size bound remains exceeded (`brief.md:78`, `reviewer-checks.log:2`).
- [ ] Validation — fitness-to-purpose — Accept byte preservation as sufficient for this child while allocator availability remains assigned to #1247 — the tests pass, but a subsequent put can still conflict and this is not the whole parent fix (`brief.md:18`, `brief.md:25`, `brief.md:88`).
- [ ] The patch is still over the brief's size budget. `patch.diff` is 31,648 bytes; `brief.md:78-79` says "small … Under 25 KB". The bulk: the new test file is 11.7 KB, the doc rewrite in `crates/server/src/cli/store.rs:160-170` is 5.4 KB, and `crates/server/tests/s3_bucket_delete.rs` is 4.6 KB (the last was asked for by the round-1 review). The functional scope stays inside child 1. A human should approve the overage or ask for trimming (for example, a shorter store.rs doc). Another rebuild round cannot settle this.
- [ ] C5 surviving mutants on the bundle diff (cargo mutants --in-diff) NEVER RAN — deferred to the settled round, which did not run on this patch; `pdca run <id>` runs it
- [ ] **The invariant exceeds the prescribed fix.** `brief.md:54-56` promises that no minted chunk ID equals any ID still named by committed metadata, pending leases, or orphans; `brief.md:65-77` mandates the existing `ChunkIds` scheme and stopping if the invariant cannot be met within scope. On the target, `crates/server/src/lib.rs:501-511` initializes each minter's sequence to zero and combines it with a random epoch; `lib.rs:525-526` fixes the epoch's top bit, leaving 63 random bits. There is no collision check against another minter or persisted IDs. Two equal epochs therefore repeat IDs. Revise the invariant to eliminating deterministic inode-derived reuse under the existing scheme's probabilistic uniqueness assumption, so Do is not asked to prove an absolute guarantee that its mandated implementation cannot supply.
- [ ] **Test D permits a vacuous green.** `brief.md:40-42` requires both holds, correct reads for every writer returning `Committed`, at most one binding, and no losing writer's dirent. Both writers returning `Conflict` satisfies every stated assertion without preserving any acknowledged bytes. The intended schedule can require W1 to succeed: the target's `crates/core/src/metadata/ops.rs:59-73` guards the create on live leases and absent inode/name, and the brief releases W1 first. Require W1's result to be `Committed` and `get w1` to equal `P` explicitly, alongside the existing assertions. That makes the promised regression in `brief.md:49-51` mandatory to exercise.
- [ ] **The prior-review claim has no supplied record to check.** `brief.md:3` says Do reads only this file, but `brief.md:86-89` sends it to the parent brief and `iteration-v1/patch.diff`, asserting the earlier minter change “drew no review finding.” This sandbox supplies neither those materials nor `notes.json`, `sources/`, or `dependency-state.json`. Consequently the parent thread's constraints, failed attempts, and sibling ordering claims (`brief.md:58-59`, `:91`) cannot be verified. Inline the load-bearing parent decisions and their tracker evidence, and identify the sibling issues behind the ordering statements; otherwise label these claims unverified. The repository and base themselves resolve correctly: origin is `getwyrd/wyrd`, and HEAD, local `main`, and `origin/main` all resolve to `41ef9cf12734018c5144e8cab2eaa8813e52ebb4`.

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
- Iteration delta (if iterating): Auto-iterate (round 2): rebuilding for the implementation-level findings — T2 Shape — Approve the 31,648-byte patch above the explicit under-25-KB budget, or require further trimming — the promised review-size bound remains exceeded (`brief.md:78`, `reviewer-checks.log:2`).. Deferred, not addressed here: 4 finding(s) that need human judgment, held in deferred-findings.json for the human at handover — not build work
- By / date: auto-iterate / 2026-12-16

## 10. Act candidates (hints for the next Act review)
- Plan advisory: 3 finding(s); brief revised: yes (plan-advisory-*.md)
- (empty is the common case)
