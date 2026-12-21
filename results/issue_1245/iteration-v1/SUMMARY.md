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
- C4 per-fix red->green: this patch's test red pre-fix, green post-fix: pass — run-verify.sh: PASS — red without the fix, green with it (4 test(s) ran red).
- C4 diff coverage: changed lines executed by the patch's tests: fail — diff coverage 25.0% — 2 of 8 instrumentable changed lines executed (below the 80% floor); 8 of 122 changed lines were in
- C5 surviving mutants on the bundle diff (cargo mutants --in-diff): pending — deferred to the settled round (rounds = "settled")

## 4. Conformance (Check — stack)
- T1 Structure: none — (no gate configured)
- T2 Shape: none — (no gate configured)
- T3 Runtime: none — (no gate configured)
- T4 batched multi-pass rubric review (3x codex, union, triaged): pass — review-branch: 0 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_1245/review-
- T4 contribution artifacts complete (user-impact opener + tracker id in both): deferred — pr-description.md not drafted yet — the substantive T4 audit of the contribution artifacts runs at publish
- T4 tikv feature compiles (crate + server selection arms): pass —     Finished `dev` profile [unoptimized + debuginfo] target(s) in 14.59s
- T5 Judgment: none — reviewer + human sign-off
- T5 judgment: → see §5.

## 5. Advisory review (artifact-only, decorrelated)
Reviewer ran without build-notes.md. Summary:

#1245’s fix for CLI byte corruption after inode reuse passes implementation review; the patch-size exception and fitness-to-purpose remain human decisions.

| Item | Verdict | Basis |
|------|---------|-------|
| C1 Spec | PASS | The acceptance cases distinguish protecting acknowledged bytes from repairing allocation, and explicitly retain probabilistic epoch uniqueness; brief.md:21, brief.md:58, brief.md:88. |
| C2 Reproduction (red pre-fix) | PASS | Independently stashing the tracked patch at base 41ef9cf produced four assertion failures: three wrong-byte reads and reuse of all three deleted-object chunk IDs; reviewer-red.log:272, reviewer-red.log:298; target/crates/server/tests/cli_chunk_ids_leave_the_inode.rs:138, target/crates/server/tests/cli_chunk_ids_leave_the_inode.rs:222. |
| C3 Change | PASS | Both CLI paths remove inode dependence without changing write-phase order, allocator behavior, or persisted schema; target/crates/server/src/cli/put_get.rs:113, target/crates/server/src/cli/store.rs:388, target/crates/core/src/write.rs:398. |
| C4 Verification (red→green) | PASS | Independent four-red→four-green execution and the local-path unit test pass; fresh instrumentation reaches both changed paths, resolving the frozen coverage concern without claiming its failed metric passed; reviewer-green.log:13, reviewer-local.log:8, reviewer-coverage-summary.txt:3. |
| C5 Causal adequacy | PASS | Removing deterministic chunk-ID reuse eliminates the demonstrated overwrite/orphan collision cause; no capability probe or symptom guard was added, and collision-proof allocation is explicitly outside this slice; target/crates/server/src/lib.rs:486, target/crates/server/src/lib.rs:505, brief.md:65. |
| T1 Structure | PASS | The existing private minter remains the shared seam; no new dependency, global mutable state, clock source, or public API is introduced; target/crates/server/src/lib.rs:500, target/crates/server/src/cli/put_get.rs:104, target/crates/server/src/cli/store.rs:388. |
| T2 Shape | NEEDS-HUMAN | Approve the 37,999-byte patch against the explicit under-25-KB budget, or request trimming — the promised review-size bound is exceeded even though functional scope stays within child 1; brief.md:78, reviewer-checks.log:21. |
| T3 Runtime | PASS | Real on-disk redb and filesystem chunks reproduce and then prevent the failure, including two writers sharing an ID during fragment publication; target/crates/server/tests/cli_chunk_ids_leave_the_inode.rs:62, target/crates/server/tests/cli_chunk_ids_leave_the_inode.rs:323, reviewer-green.log:8. |
| T4 Contribution | PASS | Prior art was checked by all nine affected paths and against actual file lists of all 25 closed-unmerged PRs; no rejected version of this minter fix surfaced, while contribution-artifact auditing is N/A until publish; reviewer-prior-art.json:3, reviewer-prior-art.json:629, gate-logs/T4-contribution.log:10. |
| T5 Judgment | PASS | The concurrency regression cannot pass with both writers losing: it requires W1 committed with its own bytes, W2 conflict, and only W1 bound to the shared inode; target/crates/server/tests/cli_chunk_ids_leave_the_inode.rs:352, target/crates/server/tests/cli_chunk_ids_leave_the_inode.rs:368, target/crates/server/tests/cli_chunk_ids_leave_the_inode.rs:390. |
| Validation — fitness-to-purpose | NEEDS-HUMAN | Confirm this child’s protection of existing bytes is sufficient to land independently while allocator repair remains #1247 and epoch uniqueness remains probabilistic — the tests establish that narrower outcome, not completion of parent #687; brief.md:18, brief.md:62, brief.md:88. |

The independent execution supports the implementation verdict. In the harness-provided disposable target, `git stash` retained the new integration test while restoring the pre-fix production tree; `cargo test --offline --locked -p wyrd-server --test cli_chunk_ids_leave_the_inode` compiled and failed all four assertions. After `git stash pop`, the same command passed all four. The local-path command, `cargo test --offline --locked -p wyrd-server --lib cli::tests::local_store_put_chunk_ids_leave_the_inode -- --exact`, passed its one test. The tracked diff was restored byte-for-byte, and the new test blob matches the patch (reviewer-checks.log:19). No source fix was made during review.

The frozen coverage failure is a measurement-selection problem, not an uncovered implementation case. Its command selected only the integration target (gate-logs/C4-diff-cov.log:14), omitting the local unit test that full CI actually ran (gate-logs/C4-ci.log:3306). Three other reported misses are documentation comments in the inspected target, not executable changes (target/crates/core/src/metadata/segmented_shape_invariants.rs:743). An independent `cargo llvm-cov test --offline --locked --no-report -p wyrd-server --lib --test cli_chunk_ids_leave_the_inode` passed 88 library tests and four integration tests (reviewer-coverage.log:354, reviewer-coverage.log:364). Its exported regions show two local minter constructions and six local mint calls, plus eight cluster constructions and 24 cluster mint calls (reviewer-coverage-summary.txt:4). The frozen 25% result remains recorded as FAIL; this review does not relabel or replace that gate output.

The remaining gate evidence is accounted for:

- **C4-ci — PASS from frozen evidence, with scoped independent checks.** The log includes real compilation, workspace tests, dependency checks, conformance, and DST, ending successfully at gate-logs/C4-ci.log:5897. Independently, server Clippy with warnings denied passed (reviewer-clippy.log:223), as did formatting, `typos`, docs lint, and patch consistency checks (reviewer-checks.log:1). A complete CI replay was not claimed: the synthetic target lacks the advisory-db gitlink required by target/xtask/src/main.rs:2012; this is target metadata, not a patch defect.
- **C4-verify — PASS, independently reproduced.** The frozen four-test assertion-red and green results agree with the reviewer’s runs (gate-logs/C4-verify.log:14, gate-logs/C4-verify.log:53).
- **C5-mutants — N/A this round.** Its status is pending for the settled round, with no mutation result supplied; no mutation-adequacy claim is made (check-gates.json:69).
- **T4-batch-review — PASS from frozen evidence.** All three passes reported no findings; the log supports that result, not a separate claim about test execution (gate-logs/T4-batch-review.log:10).
- **T4-contribution — N/A.** The PR description is absent by design; the substantive artifact audit must rerun at publish (gate-logs/T4-contribution.log:10).
- **host-tikv — PASS from frozen evidence.** Both backend and server feature-enabled Clippy invocations finished successfully; this establishes compilation, not a live TiKV integration test (gate-logs/host-tikv.log:114, gate-logs/host-tikv.log:213).

The named external dependency is discharged: `typos` ran successfully both independently and in the frozen CI log (brief.md:97; reviewer-checks.log:13; gate-logs/C4-ci.log:11). The regression uses actual redb and filesystem adapters, and its pre-fix failures establish that the controlled writer schedule can expose the forbidden outcome. Existing clock and allocator deferrals remain settled under the standing rubric; no additional visual/manual requirement was identified.

The prior-art investigation found relevant merged history and no competing rejected minter fix. Path-filtered history at the exact base includes the gateway allocation change [#487](https://github.com/getwyrd/wyrd/commit/fdd34f19bcb694fd280943eee9f6ce9ff043231e), recovery repair [#652](https://github.com/getwyrd/wyrd/commit/b083ec414de357a76650c46f3e9e4b721d0ec6d9), and the CLI module split. Across 536 closed PRs, all 25 unmerged PRs had their changed-file lists checked against the nine affected paths. Only [#647](https://github.com/getwyrd/wyrd/pull/647) overlapped, in `lib.rs`; its patch concerns segmented reads and tests, and its [closure requested a smaller change](https://github.com/getwyrd/wyrd/pull/647#issuecomment-5137104571). The parent-cycle precedent supplied in brief.md:101 was also considered. Results are retained in reviewer-prior-art.json.

<!-- pdca:leaf-complete -->

### Advisory — adversary

# Adversarial review — #1245 (cli: chunk ids leave the inode)

The fix holds up. I found no input that breaks it. What I did find is a test-side copy of the
deleted minter, and a stale test doc, that the patch left behind. Both are small and the builder
can fix them.

## Findings

- NEEDS-HUMAN [impl] — `crates/server/tests/s3_bucket_delete.rs:900-913` keeps a byte-for-byte copy of the deleted `chunk_id_minter` (`(u128::from(inode_id) << 64) | seq`, :908-913) as its model of the CLI's local put. The comment at :902-903 still says this is "`local_store_put`'s composition (`put_get.rs:99-120`) … chunk ids minted from it". After this patch that is false: production `local_store_put` mints through `crate::ChunkIds` (`crates/server/src/cli/put_get.rs:113`, `:131`). So the `Writer::LocalPut` arm now drives a write path production no longer has. The brief asks for "one chunk-id minter" and an empty `git grep chunk_id_minter`. Only the name was removed; the scheme lives on under a different spelling. That falls under the rubric's *Test fidelity* class (a model must mirror the production adapter). It does not make `s3_bucket_delete` fail: the mirror's ids are < 2^127 and `ChunkIds`' ids are ≥ 2^127, so they cannot collide. Fix: mint the mirror's ids the way production does (a random-epoch closure, since `ChunkIds` is crate-private), or expose `local_store_put` to integration tests and call it; then correct the comment and its stale `put_get.rs:99-120` cite.
- NEEDS-HUMAN [impl] — `crates/server/tests/gateway_cluster.rs:20-23`: the module doc still says objects survive across compositions because of "the persisted `meta:next_inode` allocator (and inode-derived chunk ids), exactly as the local-disk path does". After this patch the CLI cluster path has no inode-derived chunk ids; it keeps the objects apart by random epoch. The brief says "Correct every doc that describes inode-derived ids". Its list missed this file, and so did the patch (`grep -rn "inode-derived" crates` finds only this line plus the patch's own past-tense mentions). This is a one-line comment fix.

## Evidence re-checked (no refutation)

- **Integration legs (A)–(D), red→green.** `gate-logs/C4-verify.log` shows all 4 tests in `crates/server/tests/cli_chunk_ids_leave_the_inode.rs` red with production reverted, each for the right reason: (A), (B) and (D) read back the *other* write's bytes, and (C) printed the shared ids `0x1_0000_0000_0000_000{0,1,2}`. All 4 go green with the fix. I re-ran green in a scratch copy, then ran the test binary 40 times at `--test-threads=8`: 40/40 passed, no flakes in the held-writer leg (D).
- **The unit leg's red was not covered by any gate; I proved it by hand.** C4-verify ran only the integration file. So the replacement for the deleted minter test, `crates/server/src/cli/tests.rs:471` (`local_store_put_chunk_ids_leave_the_inode`), had no recorded red. I swapped only the minter at `put_get.rs:113`/`:131` back to `(inode_id << 64) | seq`, keeping the `pub(super)` visibility, and the test failed at `tests.rs:497` with "read gave b's bytes". With the fix restored it passes. The red→green claim for `local_store_put` holds.
- **The tests run the production path, not a copy.** The legs call `wyrd_server::cli::cluster_store_put` / `cluster_store_get` and the real private `local_store_put`. The `Gated` wrapper (test file :610-683) only delays the commit whose puts include `dirent_key(ROOT, key)` and then forwards it to redb unchanged. It cannot hide the defect.
- **The tests catch more than "not the inode".** A fix that drew a *constant* epoch (for example, a broken `random_u64` returning 0) would make put `b` mint `a`'s ids again. Legs (A), (B) and (D) would go red on that too, so they pin "independent per write" and not just "not inode-shaped".
- **C4-diff-cov "fail" (25%) is a gap in what the gate measured, not untested code.** The MISS lines `put_get.rs:104/113/131` are run by the unit test above, which the gate's measured command (`--test cli_chunk_ids_leave_the_inode`) does not include. The MISS lines `segmented_shape_invariants.rs:743-745` are doc-comment lines. The gate is non-gating, and I would not treat it as evidence against the fix.

## Refutation attempts that failed

- **Another write path still minting from the inode:** every chunk-id producer in `crates/server/src` goes through `ChunkIds`: `lib.rs:299`, `:614` (gateway PUT), `multipart.rs:1351-1352`, `put_get.rs:131` and `store.rs:406`. No production `<< 64` derivation is left (the only remaining one is the test mirror above). The CLI has no overwrite path; `wyrd put` on an existing key answers `Conflict`.
- **A reused inode reaching another object's bytes some other way:** orphan keys carry no inode (`crates/core/src/metadata.rs:447-453`, `orphan:<dserver>:<chunk>:<index>`). Lease guards are per chunk (`ops.rs:59`). `create_leased` carries `require_absent(inode_key(id))` (`ops.rs:63`), so the new claim at `store.rs:166-170` ("costs that one write, never another object's bytes") is accurate.
- **Anything decoding meaning from the old CLI id range:** no code tests `>> 64` or `<< 127` against a chunk id outside the gRPC wire conversion (`chunkstore-grpc/src/conv.rs:17`). Nothing told CLI ids apart from gateway ids by range.
- **Docs currency:** `docs/design/architecture/m4-first-deployment-blueprint.md:735-740` already said chunk ids are "not derived from the inode". The patch makes that doc true. No living architecture doc needed an edit.
- **Rubric surfaces:** the patch adds no clock read, no new static, no new await, no new destructive or concurrent path, and no persisted field. The random-epoch collision chance is ADR-0019's own assumption, and the brief and plan review explicitly put it out of scope, so I did not raise it.

<!-- pdca:leaf-complete -->

### Advisory — code-review

No findings on either lens: no introduced correctness bugs or actionable reuse, simplification, or efficiency issues found.

- Both CLI paths reuse the existing `ChunkIds` implementation, retaining one minter for the entire write (`crates/server/src/cli/put_get.rs:113`, `crates/server/src/cli/store.rs:388`). The inode no longer determines chunk ids.
- The concurrency regression identifies create commits by batch content, holds both writers after their fragment writes, and explicitly checks W1's successful commit and byte-for-byte readback, W2's conflict, and the surviving name binding (`crates/server/tests/cli_chunk_ids_leave_the_inode.rs:293`, `crates/server/tests/cli_chunk_ids_leave_the_inode.rs:368`). No test-fidelity defect found.
- Frozen evidence: `C4-verify.log` records all four integration cases assertion-red without the fix and green with it; `C4-ci.log` also records the new local-path unit test passing (`crates/server/src/cli/tests.rs:471`). The non-gating 25% diff-coverage result remains a measurement limitation here: its server command selects only the integration test, omitting that unit test, and its three core misses point to comments (`crates/core/src/metadata/segmented_shape_invariants.rs:743`). Tests were not rerun during this read-only review.

<!-- pdca:leaf-complete -->

### Advisory — security-review

Assets: bulk fragments, metadata/chunk maps, and pending-lease/orphan identities; boundaries: CLI writes into metadata and D-server storage, with downstream custodian reclamation (§14.1–§14.2).

No security findings or weakened defences identified. The patch strengthens fragment identity isolation within the existing ADR-0019 scheme.

- `crates/server/src/cli/put_get.rs:113` and `crates/server/src/cli/store.rs:388` use the existing `ChunkIds` minter independently of the allocated inode. This removes deterministic fragment and ledger identity reuse, supporting §14.5 Torn write / half-commit observable and Premature GC. The write-phase ordering and atomic lease/inode guards remain intact. Cross-minter uniqueness retains the explicitly documented probabilistic assumption (`crates/server/src/lib.rs:487`).
- The abuse-case assertions remain substantive (§14.6–§14.7): absent/stale counters preserve committed bytes (`crates/server/tests/cli_chunk_ids_leave_the_inode.rs:148`, `:163`); deleted-inode reuse produces no overlap with orphaned chunk IDs (`:222`); concurrent writers require W1 to commit its own bytes and W2 to conflict without a dirent (`:368`). The local CLI path separately asserts byte preservation (`crates/server/src/cli/tests.rs:497`). Frozen `C4-verify.log` records all four integration cases red before the fix and green afterward; `C4-ci.log` also records the local unit test passing.

The advisory 25% diff-coverage result measures the server integration target without the local unit test and also reports three comment lines as misses. It does not establish a missing security regression. No new boundary, dependency, disclosure, or model contradiction was identified. Review used target source and frozen evidence only; no build or tests were run.
<!-- pdca:leaf-complete -->

### Finding triage — shadow mode, does not route (docs/finding-triage.md)

Triage unavailable this round: ModuleNotFoundError: No module named 'anthropic'

## 6. NEEDS-HUMAN — items the human must clear before sign-off
- [ ] T2 Shape — Approve the 37,999-byte patch against the explicit under-25-KB budget, or request trimming — the promised review-size bound is exceeded even though functional scope stays within child 1; brief.md:78, reviewer-checks.log:21.
- [ ] Validation — fitness-to-purpose — Confirm this child’s protection of existing bytes is sufficient to land independently while allocator repair remains #1247 and epoch uniqueness remains probabilistic — the tests establish that narrower outcome, not completion of parent #687; brief.md:18, brief.md:62, brief.md:88.
- [ ] `crates/server/tests/s3_bucket_delete.rs:900-913` keeps a byte-for-byte copy of the deleted `chunk_id_minter` (`(u128::from(inode_id) << 64) | seq`, :908-913) as its model of the CLI's local put. The comment at :902-903 still says this is "`local_store_put`'s composition (`put_get.rs:99-120`) … chunk ids minted from it". After this patch that is false: production `local_store_put` mints through `crate::ChunkIds` (`crates/server/src/cli/put_get.rs:113`, `:131`). So the `Writer::LocalPut` arm now drives a write path production no longer has. The brief asks for "one chunk-id minter" and an empty `git grep chunk_id_minter`. Only the name was removed; the scheme lives on under a different spelling. That falls under the rubric's *Test fidelity* class (a model must mirror the production adapter). It does not make `s3_bucket_delete` fail: the mirror's ids are < 2^127 and `ChunkIds`' ids are ≥ 2^127, so they cannot collide. Fix: mint the mirror's ids the way production does (a random-epoch closure, since `ChunkIds` is crate-private), or expose `local_store_put` to integration tests and call it; then correct the comment and its stale `put_get.rs:99-120` cite.
- [ ] `crates/server/tests/gateway_cluster.rs:20-23`: the module doc still says objects survive across compositions because of "the persisted `meta:next_inode` allocator (and inode-derived chunk ids), exactly as the local-disk path does". After this patch the CLI cluster path has no inode-derived chunk ids; it keeps the objects apart by random epoch. The brief says "Correct every doc that describes inode-derived ids". Its list missed this file, and so did the patch (`grep -rn "inode-derived" crates` finds only this line plus the patch's own past-tense mentions). This is a one-line comment fix.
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
- Iteration delta (if iterating): Auto-iterate (round 1): rebuilding for the implementation-level findings — T2 Shape — Approve the 37,999-byte patch against the explicit under-25-KB budget, or request trimming — the promised review-size bound is exceeded even though functional scope stays within child 1; brief.md:78, reviewer-checks.log:21.; `crates/server/tests/s3_bucket_delete.rs:900-913` keeps a byte-for-byte copy of the deleted `chunk_id_minter` (`(u128::from(inode_id) << 64) | seq`, :908-913) as its model of the CLI's local put. The comment at :902-903 still says this is "`local_store_put`'s composition (`put_get.rs:99-120`) … chunk ids minted from it". After this patch that is false: production `local_store_put` mints through `crate::ChunkIds` (`crates/server/src/cli/put_get.rs:113`, `:131`). So the `Writer::LocalPut` arm now drives a write path production no longer has. The brief asks for "one chunk-id minter" and an empty `git grep chunk_id_minter`. Only the name was removed; the scheme lives on under a different spelling. That falls under the rubric's *Test fidelity* class (a model must mirror the production adapter). It does not make `s3_bucket_delete` fail: the mirror's ids are < 2^127 and `ChunkIds`' ids are ≥ 2^127, so they cannot collide. Fix: mint the mirror's ids the way production does (a random-epoch closure, since `ChunkIds` is crate-private), or expose `local_store_put` to integration tests and call it; then correct the comment and its stale `put_get.rs:99-120` cite.; `crates/server/tests/gateway_cluster.rs:20-23`: the module doc still says objects survive across compositions because of "the persisted `meta:next_inode` allocator (and inode-derived chunk ids), exactly as the local-disk path does". After this patch the CLI cluster path has no inode-derived chunk ids; it keeps the objects apart by random epoch. The brief says "Correct every doc that describes inode-derived ids". Its list missed this file, and so did the patch (`grep -rn "inode-derived" crates` finds only this line plus the patch's own past-tense mentions). This is a one-line comment fix.. Deferred, not addressed here: 3 finding(s) that need human judgment, held in deferred-findings.json for the human at handover — not build work
- By / date: auto-iterate / 2026-12-16

## 10. Act candidates (hints for the next Act review)
- Plan advisory: 3 finding(s); brief revised: yes (plan-advisory-*.md)
- (empty is the common case)
