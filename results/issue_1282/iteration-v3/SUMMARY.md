# Result — issue 1282 / metadata-read-value-ceiling

## 1. Spec (from brief.md)              ← Check verifies against THIS
- Defect: a `MetadataStore` read hands its caller a value of any size. FoundationDB refuses
  values over 100,000 bytes on write, but redb has no limit and TiKV's is far higher, so one corrupt
  or hostile row is copied whole into every reader's heap. No caller can prevent it: a length check
  can only run after the copy.
- Success criterion: (a) on redb, a value of 100,001 bytes is refused by `get`, by `scan` over
  its prefix and by `scan_page` over its prefix, each with the typed error naming the key, while a
  value of exactly 100,000 bytes round-trips byte-identically. RED on this child's base, GREEN with
  the change. (b) The two new conformance clauses (Design §3), one in `run_all` and one in
  `run_all_cap_scoped`, pass on every implementation those drive in `cargo xtask ci`: redb plain, and
  redb, sim-TiKV and sim-FDB under madsim. sim-TiKV passes by refusing on **read**. (c) The
  plain-redb legs of `crates/core/tests/oversized_value_readers.rs` and
  `crates/custodian/tests/oversized_value_readers.rs` (from child-1 and child-2) still pass, now that
  redb really refuses. (d) `cargo xtask ci` is green. (e) The real TiKV and FDB stores compile and
  lint with their features on. `cargo xtask ci` skips those bodies, so run these four and quote each
  result in `build-notes.md`: `cargo clippy --tests` with `-p wyrd-metadata-tikv --features tikv`,
  `-p wyrd-server --features tikv,etcd`, `-p wyrd-metadata-fdb --features fdb` and
  `-p wyrd-server --features fdb,etcd` (`xtask/src/lib.rs:81-137`).
- Repo + branch target: getwyrd/wyrd @ main
- Scope: the contract clause, its implementation in every backend and simulated store, and the
  shared conformance clause (Design §1-§4). / out of scope: reader changes (child-1 and child-2; a
  reader they missed is a finding to report, not to patch quietly); a byte budget on `scan_page`
  (follow-up issue); any write-side change to a shipped store (the simulated FDB store gains the
  write limit the real one has, Design §2); changing return types; redb's own transient page read;
  the coordination stores.

## 2. Disposition claimed               ← sign-off confirms or overrides
- Outcome: new-feature
- Confidence: medium
- Recommendation: (set by Do)

## 3. Correctness (Check — chain)
- C1 Spec: none — brief.md
- C2 Reproduction (red pre-fix): none — (no gate configured)
- C3 Change: none — patch.diff
- C4 Wyrd gate: cargo xtask ci (fmt/clippy/build/test/deny/conformance): pass — xtask ci: all checks passed
- C4 per-fix red->green: this patch's test red pre-fix, green post-fix: pass — run-verify.sh: PASS — red without the fix, green with it (5 test(s) ran, 4 red without the fix).
- C4 diff coverage: changed lines executed by the patch's tests: pass — diff coverage 98.4% — 372 of 378 instrumentable changed lines executed (floor 80%); 378 of 840 changed lines were instru
- C5 surviving mutants on the bundle diff (cargo mutants --in-diff): pending — deferred to the settled round (rounds = "settled")

## 4. Conformance (Check — stack)
- T1 Structure: none — (no gate configured)
- T2 Shape: none — (no gate configured)
- T3 Runtime: none — (no gate configured)
- T4 batched multi-pass rubric review (3x codex, union, triaged): fail — review-branch: 1 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_1282/review-
- T4 contribution artifacts complete (user-impact opener + tracker id in both): deferred — pr-description.md not drafted yet — the substantive T4 audit of the contribution artifacts runs at publish
- T4 tikv feature compiles (crate + server selection arms): pass —     Finished `dev` profile [unoptimized + debuginfo] target(s) in 14.65s
- T5 Judgment: none — reviewer + human sign-off
- T5 judgment: → see §5.

## 5. Advisory review (artifact-only, decorrelated)
Reviewer ran without build-notes.md. Summary:

Review of #1282’s 100,000-byte metadata read ceiling: the read contract is enforced, while successful publication of unreadable flat objects requires a scope/ordering decision.

| Item | Verdict | Basis |
|------|---------|-------|
| C1 Spec | PASS | The inclusive boundary, mixed-row preservation, cap precedence and backend obligations are falsifiable and explicitly scoped (`brief.md:7`, `brief.md:67`, `target/crates/traits/src/lib.rs:1502`). |
| C2 Reproduction (red pre-fix) | PASS | Stashing the tracked fix while retaining its new test produces four assertion failures and one passing exact-boundary case; the defect is reproduced without a compilation failure (`reviewer-red.log:70`, `reviewer-red.log:107`). |
| C3 Change | PASS | The store boundary rejects oversized values before redb copies them, and all adapters preserve admissible neighbours and cursor accounting; fixture byte-preservation checks remain substantive (`target/crates/metadata-redb/src/lib.rs:213`, `target/crates/traits/src/lib.rs:720`, `target/crates/metadata-redb/tests/redb_v4_compat.rs:272`). |
| C4 Verification (red→green) | PASS | Restoration gives five passing regression tests, shared conformance passes on all three simulated drivers, and all four native feature/lint commands pass; the local aggregate CI caveats below are harness faults, with full original CI evidenced by its frozen log (`reviewer-restored-green.log:16`, `reviewer-ci.log:5382`, `gate-logs/C4-ci.log:6525`). |
| C5 Causal adequacy | NEEDS-HUMAN | Review the pending settled-round mutation assessment before treating mutation resistance as established — C5-mutants has no supplied log and its instance wrapper is unavailable here; direct boundary and counter-store tests establish the read fix, not a surviving-mutant verdict (`check-gates.json:69`, `target/crates/traits/src/lib.rs:2533`, `reviewer-ci.log:3027`). |
| T1 Structure | PASS | One traits-layer admission/row accumulator supplies the rule without reversing backend dependencies; simulated FDB refuses before resolver/nemesis randomness, preserving model fidelity (`target/crates/traits/src/lib.rs:686`, `target/crates/traits/src/lib.rs:712`, `target/crates/dst/tests/support/mod.rs:834`). |
| T2 Shape | PASS | The trait and living architecture describe the same error/cursor semantics and transient-allocation limitation; tests now accept legal short pages and unordered successful scans (`target/crates/traits/src/lib.rs:1514`, `target/docs/design/architecture/05-building-block-view.md:268`, `target/crates/metadata-conformance/tests/demonstrated_red.rs:849`). |
| T3 Runtime | NEEDS-HUMAN | Decide whether simulation plus native compilation sufficiently covers retained TiKV — no live endpoint was configured, so actual receipt and internal-chunk refusal remain unexercised; live FDB conformance passed (`reviewer-environment.log:2`, `target/crates/metadata-tikv/tests/scan.rs:283`, `reviewer-fdb-live.log:43`). |
| T4 Contribution | FAIL | The frozen batch review’s publication incompatibility is independently confirmed: an ordinary CLI PUT reports success, then GET refuses the inode; this outstanding review finding needs disposition, while contribution-artifact auditing is separately N/A until publish (`gate-logs/T4-batch-review.log:13`, `reviewer-cli.log:2`, `reviewer-cli.log:5`). |
| T5 Judgment | NEEDS-HUMAN | Choose whether publication-size enforcement must precede this slice — existing writers can acknowledge an object that the new read ceiling makes unreadable and undeletable; changing publication requires a scope/ordering decision beyond the agreed store-read/conformance slice (`brief.md:36`, `target/crates/core/src/metadata/ops.rs:58`, `reviewer-publication.log:10`). |
| Validation — fitness-to-purpose | NEEDS-HUMAN | Ratify the availability tradeoff and the remaining whole-page memory exposure, and assign the byte-budget follow-up before sign-off; INTEGRATION.md §4 was not supplied, so any additional human-only checklist remains unassessed (`brief.md:162`, `brief.md:167`, `target/crates/traits/src/lib.rs:1526`, `reviewer-harness.log:8`). |

The confirmed compatibility problem concerns newly published objects, so the brief’s “no stores in the field” premise does not remove it. With the patched binary, a 2,500-byte file and the supported `--chunk-size 1 --durability none` options produce `put ok` and exit 0. Immediate GET exits 1 because the resulting inode is 217,559 bytes (`reviewer-cli.log:1`). A separate in-process check uses a real write plan and live pending leases: `commit_create` commits a 128,952-byte valid flat inode, then both `get` and `unlink` return `ValueCeilingExceeded`, leaving its dirent present (`reviewer-publication.log`, `reviewer-scratch/pdca-reviewer-1282-counterchecks/main.rs:11`). The path is grounded at `target/crates/core/src/write.rs:311`, `target/crates/core/src/metadata/inode.rs:208`, `target/crates/core/src/metadata/ops.rs:65`, and the changed refusal at `target/crates/metadata-redb/src/lib.rs:213`. The CLI reports that commit as success at `target/crates/server/src/cli/put_get.rs:131`.

Treat that finding as a [#1282 scope/ordering decision](https://github.com/getwyrd/wyrd/issues/1282), rather than silently broadening this slice into production write changes. T5 is intentionally plain NEEDS-HUMAN because that scope decision is owed first. The batch review’s additional blanket migration demand is not independently established: the brief explicitly states there are no deployed stores (`brief.md:165`). No migration requirement is invented here.

Verification supports the requested read invariant. The independent stash/pop run restored the tracked diff exactly. The plain-redb consumer suites, the 34-test demonstrated-red suite, the byte-preserving redb compatibility checks and the simulated backend conformance runs passed. The old short-page/unordered-scan findings are resolved (`reviewer-ci.log:3022`, `reviewer-ci.log:5382`). The ceiling check removes the oversized-copy cause; it is not a capability probe around a load-time side effect (`target/crates/traits/src/lib.rs:667`). The four feature builds all completed: `reviewer-fdb-clippy.log:95`, `reviewer-fdb-server-clippy.log:251`, `reviewer-tikv-clippy.log:85`, and `reviewer-tikv-server-clippy.log:77`. All three real FDB tests passed, including shared conformance and the production connection probe (`reviewer-fdb-live.log:58`).

The independent aggregate CI invocation finished with five failed steps, all attributable to the following toolchain/export limitations; the DST campaign itself passed (`reviewer-suite-results.log`). Launching it from the harness directory selected the default `stable` toolchain, which lacks fmt/clippy; rerunning those checks from the target with its pinned toolchain passed (`reviewer-fmt.log`, `reviewer-clippy.log:123`, `reviewer-dst-clippy.log:252`). The disposable one-commit export also lacks the `.github/advisory-db` gitlink, causing the index test and advisory-pin step to fail (`reviewer-ci.log:5051`, `reviewer-harness.log:1`). These are host/export caveats, not C4 patch defects. The frozen original CI log demonstrates the actual pinned advisory audit passing (`gate-logs/C4-ci.log:5765`, `gate-logs/C4-ci.log:5788`, `gate-logs/C4-ci.log:5807`). Independent typos, documentation lint/render, dependency, static-state and deployment-direction scanners ran successfully. The instance-only diff-coverage wrapper was adjudicated from its log: 372/378 instrumentable changed lines, 98.4%, with 462 changed production lines unscored; that percentage is not a claim about all changed code (`gate-logs/C4-diff-cov.log:2919`, `gate-logs/C4-diff-cov.log:2938`).

Prior-art checks ran by all 26 affected paths against main’s merged history and closed/unmerged PR searches (`reviewer-prior-art.json`, `reviewer-prior-art.log:1`). They found the earlier shared paging/conformance work and rejected [PR #647](https://github.com/getwyrd/wyrd/pull/647); its [closure comment](https://github.com/getwyrd/wyrd/pull/647#issuecomment-5137104571) requires smaller slices. This patch does not resurrect that all-at-once segmented-publication change. The searches cover exact-path mentions and recent merged history, not an exhaustive enumeration of every historical PR file list. All six named prerequisites are closed as completed (`reviewer-dependencies.json`). The unreadable-drain reporting question is already addressed by #1303 and the deployed `drain_records` path, so it is not re-raised (`target/crates/custodian/src/desired_state.rs:165`, `target/docs/design/architecture/06-runtime-view.md:45`).

T4-contribution is **N/A**: its result is `deferred`, because `pr-description.md` is drafted after Check and the substantive audit reruns at publish (`gate-logs/T4-contribution.log:10`). It is neither missing evidence nor a human-clearance item. C5-mutants is separately `pending`, non-gating and scheduled for the settled round; no mutation result is claimed, and C5’s evidence question is not an implementation-defect referral.

<!-- pdca:leaf-complete -->

### Advisory — adversary

# Adversarial review: issue 1282, metadata read value ceiling

The read-side fix holds: I could not break it. What it breaks is outside the stores. Writers can still commit a record that no read will return.

- NEEDS-HUMAN [human] — **One S3 PUT with a 100 KB `Content-Type` header now stops a bucket's listing and all garbage collection, on redb.** The gateway stores the header without a length check (`crates/gateway-s3/src/object.rs:701`). No inode publication weighs its record before committing (`crates/core/src/metadata/ops.rs:20`, `:65`, `:317`, `:646`). redb accepts the record and then refuses every read of it (`crates/metadata-redb/src/lib.rs:213`).

  I ran the same requests on the patched tree, and again with only `crates/metadata-redb/src/lib.rs` put back to base:

  | Step | Base redb | Patched redb |
  |---|---|---|
  | PUT an 8-byte object with a 100,100-byte `Content-Type` | 200 | 200 |
  | GET or HEAD that object | 200 | 500 |
  | LIST the bucket, which also holds a healthy object | 200 | 500 (`crates/server/src/lib.rs:1310`) |
  | Overwrite that object | 200 | 500 |
  | DELETE that object | 204 | 500 |
  | LIST again | 200 | 500 |
  | GC pass with a reclaimable orphan elsewhere (same record, created directly through core) | `Changed`, orphan reclaimed | `Blocked`, orphan kept |

  The object cannot be overwritten or deleted over S3, so a client cannot undo this. GC stays blocked while the record is there.

  No hostile client is needed. `wyrd put --chunk-size 1000` of a 900,000-byte file printed `put ok`, and `wyrd get` then failed on the 116,161-byte inode record. On base it round-trips. At the default 1 MiB chunk I calculate that this starts at a file of roughly 760 MiB (not run). `wyrd put` does not apply the gateway's 158-chunk limit (`crates/server/src/cli/put_get.rs:109`).

  T4's blocking finding is therefore correct, and it understates the reach. TiKV has the same shape by reading; I did not run it. FoundationDB refuses the write, so production is not exposed this way.

  **Decision:** the brief's scope covers the stores, not core's writers, so a guard needs your approval. Options:
  - Add the guard here, or in a child that merges first. The check already exists (`flat_value_ceiling_crossed`, `crates/core/src/metadata.rs:650`), and multipart create already refuses this case (`crates/core/src/multipart/create.rs:352`). I recommend this one.
  - Accept the risk for 0.1 on redb and TiKV. Then file an issue and correct two texts. `docs/design/architecture/14-threat-model.md:114` says a reader treats such a row as one damaged record, which LIST and GC do not. `crates/core/src/metadata.rs:614` mentions only that the object cannot be read back.

- **Low priority, no action required: the shared clauses do not pin "names every oversized row".** The contract says so at `crates/traits/src/lib.rs:1503` and `:1508`, and `:1529` says the two clauses pin it. Both clauses plant a single oversized row (`crates/metadata-conformance/src/lib.rs:1563`). I changed the test store in `demonstrated_red.rs` to name only the first refused row and silently drop the rest, and it passed the whole suite. The shipped stores are not affected: all three use `ReadRows`, and `crates/metadata-redb/tests/redb_v4_compat.rs` checks several oversized rows on redb. The brief specified one row, so this is a gap for a future hand-written backend.

## Attempted and could not refute

- **Red to green.** Re-run: `value_ceiling.rs` fails 4 of 5 with redb at base and passes 5 of 5 with the fix. It drives `RedbMetadataStore` itself, not a copy. The fifth test is the exact-ceiling round trip, which should pass on both.
- **Conformance.** The metadata-conformance and redb suites pass. The stores that use a contract freedom (short pages, unordered scans, refusal on write) are accepted, so the round-1 defects are fixed. `gate-logs/C4-ci.log` shows the three simulation conformance tests passing.
- **Readers from the earlier children.** Both `oversized_value_readers.rs` suites pass against the refusing redb (72 and 123 tests).
- **Updated tests.** The helpers that used to read an oversized value back now compare its exact bytes with a commit precondition. I found no weakened assertion.
- **Paging and cap edges.** By reading, the cursor on an oversized last row, the merged `limit` count, the cap taking precedence and the no-retry rule are right in all three stores.
- **FoundationDB build.** No gate row compiles it. I ran both FDB clippy commands from the brief and both finished without errors.
- **Not exercised:** no live TiKV or FoundationDB run. The TiKV test for refusals across chunks (`crates/metadata-tikv/tests/scan.rs:282`) skips without a cluster, so that path is checked by reading only. The C5 mutants row is still pending.

<!-- pdca:leaf-complete -->

### Advisory — code-review

- NEEDS-HUMAN [impl] — `crates/metadata-redb/src/lib.rs:213` (also `crates/metadata-tikv/src/lib.rs:1168`): **Successful object publication can now leave an unreadable object.** `commit_create` builds a flat chunk map (`crates/core/src/write.rs:311`), and `create_leased` persists its encoding without checking its size (`crates/core/src/metadata/ops.rs:65`); publication validation checks shape only (`crates/core/src/metadata/inode.rs:212`). A valid large flat map can therefore commit successfully on redb/TiKV, while subsequent GET and DELETE fail at the newly introduced read ceiling. Guard the encoded inode before publication, reusing `flat_value_ceiling_crossed` (`crates/core/src/metadata.rs:650`), and cover successful publication followed by reading at the boundary. This confirms the frozen T4 finding; the brief's statement that no stores are deployed does not remove the failure for newly created objects.

No additional correctness or reuse/simplification/efficiency findings. Reviewed the supplied diff, target source and frozen gate evidence; no tests were rerun.

<!-- pdca:leaf-complete -->

### Advisory — security-review

Assets: metadata/namespace and stored-fragment integrity (§14.1); boundaries: L4 metadata reads into core consumers and the custodian's maintenance/delete authority (§14.2).

- No security findings. The diff strengthens §14.5's oversized-metadata defence: values are checked before copying into returned rows (`crates/traits/src/lib.rs:667`, `crates/metadata-redb/src/lib.rs:213`). Oversized rows still count toward scan/page bounds and continuation cursors (`crates/traits/src/lib.rs:729`, `crates/traits/src/lib.rs:749`), preserving complete enumeration. Error formatting excludes stored values (`crates/traits/src/lib.rs:375`; §14.4 Information disclosure).
- The abuse-case assertions remain meaningful (§14.6–§14.7 Oversized metadata value / Premature GC): shared conformance checks refusal and complete continuation (`crates/metadata-conformance/src/lib.rs:1782`); custodian tests retain the fleet-wide fail-closed assertion (`crates/custodian/tests/oversized_value_readers.rs:1197`) and full reader-grace assertion (`crates/custodian/tests/vacated_mark_settlement.rs:689`). Updated fixture inspection still compares refused records byte-for-byte (`crates/custodian/tests/vacated_mark_settlement.rs:666`).

The threat model records the new mitigation, its transient-read/page-byte exclusions, and its test map (`docs/design/architecture/14-threat-model.md:114`, `docs/design/architecture/14-threat-model.md:153`). No threat-model update is missing for this change.

Read-only review; no builds or tests run. Frozen C4-ci and C4-verify evidence supports the conformance, GC and redb regression checks. Native TiKV compilation is not treated as live-backend runtime evidence.
<!-- pdca:leaf-complete -->

### Finding triage — shadow mode, does not route (docs/finding-triage.md)

**Would:** rebuild — 0 IMPL P0-P2 finding\(s\); gating gate red: T4 batched multi-pass rubric review \(3x codex, union, triaged\); 1 HUMAN finding\(s\) held for the handover.  
**Today's rule (auto-iterate, as `pdca flow` applies it) decides:** rebuild.  
**Success criterion met (model's view):** yes.

| Type | Prio | Finding | Where | Source |
|---|---|---|---|---|
| HUMAN | P1 | On redb and TiKV, a write can succeed and then never be readable again: core publication \(\`create\_leased\`, overwrite commit\) and the S3 gateway persist records over the new 100,000-byte read ceiling without checking their size. | crates/metadata-redb/src/lib.rs:213 | T4 batched multi-pass rubric review \(gating, red\); reviewer T4/T5; advisory code-review; advisory adversary; deferred earlier-round HUMAN rows |
| IMPL | P3 | The TiKV read refusal and its cross-chunk counting have no reviewer-verified live run; the reviewer had no endpoint, and the builder's self-reported live TiKV 8.5.1 run was not independently reproduced. | crates/metadata-tikv/tests/scan.rs:283 | reviewer T3 Runtime |
| IMPL | P3 | The shared conformance clauses plant only one oversized row, so a store that names only the first refused row and silently drops the rest passes the whole suite. | crates/metadata-conformance/src/lib.rs:1563 | advisory adversary |

Proposed follow-up issues (IMPL P3):

* Run live TiKV conformance \(incl. cross-chunk oversized-row test\) in CI for the read ceiling
* Add multi-oversized-row case to shared value-ceiling conformance clauses and demonstrated\_red

Notes: All five parts of the success criterion hold on gate and reviewer evidence: redb red→green, both clauses on all drivers, the readers' plain-redb legs, xtask ci green, and all four feature clippy commands quoted and independently rerun. The gating T4 batch-review row stays red until the human decides the publication-size finding: either add a writer guard, or record-reject the finding in review-rejected.md and accept the risk; a plain rebuild cannot clear it. If the risk is accepted, the adversary notes that \`14-threat-model.md:114\` and \`crates/core/src/metadata.rs:614\` understate the effect, since LIST and GC block rather than skipping one damaged record. The builder added a test-only file to the TiKV crate despite the brief's 'add nothing more there'; the build notes flag it as droppable. The C5 NEEDS-HUMAN row rests only on the pending settled-round mutants gate, so it is not listed; round 2's sweep had 3 survivors that the builder explained. The plan-stage brief findings \(commit-unknown evidence, feature-build gate, cap-precedence falsifier, sim-TiKV write option\) are already resolved in the current brief text. At sign-off, file the scan\_page byte-budget follow-up as the brief asks.

## 6. NEEDS-HUMAN — items the human must clear before sign-off
- [ ] C5 Causal adequacy — Review the pending settled-round mutation assessment before treating mutation resistance as established — C5-mutants has no supplied log and its instance wrapper is unavailable here; direct boundary and counter-store tests establish the read fix, not a surviving-mutant verdict (`check-gates.json:69`, `target/crates/traits/src/lib.rs:2533`, `reviewer-ci.log:3027`).
- [ ] T3 Runtime — Decide whether simulation plus native compilation sufficiently covers retained TiKV — no live endpoint was configured, so actual receipt and internal-chunk refusal remain unexercised; live FDB conformance passed (`reviewer-environment.log:2`, `target/crates/metadata-tikv/tests/scan.rs:283`, `reviewer-fdb-live.log:43`).
- [ ] T5 Judgment — Choose whether publication-size enforcement must precede this slice — existing writers can acknowledge an object that the new read ceiling makes unreadable and undeletable; changing publication requires a scope/ordering decision beyond the agreed store-read/conformance slice (`brief.md:36`, `target/crates/core/src/metadata/ops.rs:58`, `reviewer-publication.log:10`).
- [ ] Validation — fitness-to-purpose — Ratify the availability tradeoff and the remaining whole-page memory exposure, and assign the byte-budget follow-up before sign-off; INTEGRATION.md §4 was not supplied, so any additional human-only checklist remains unassessed (`brief.md:162`, `brief.md:167`, `target/crates/traits/src/lib.rs:1526`, `reviewer-harness.log:8`).
- [ ] **One S3 PUT with a 100 KB `Content-Type` header now stops a bucket's listing and all garbage collection, on redb.** The gateway stores the header without a length check (`crates/gateway-s3/src/object.rs:701`). No inode publication weighs its record before committing (`crates/core/src/metadata/ops.rs:20`, `:65`, `:317`, `:646`). redb accepts the record and then refuses every read of it (`crates/metadata-redb/src/lib.rs:213`).
- [ ] `crates/metadata-redb/src/lib.rs:213` (also `crates/metadata-tikv/src/lib.rs:1168`): **Successful object publication can now leave an unreadable object.** `commit_create` builds a flat chunk map (`crates/core/src/write.rs:311`), and `create_leased` persists its encoding without checking its size (`crates/core/src/metadata/ops.rs:65`); publication validation checks shape only (`crates/core/src/metadata/inode.rs:212`). A valid large flat map can therefore commit successfully on redb/TiKV, while subsequent GET and DELETE fail at the newly introduced read ceiling. Guard the encoded inode before publication, reusing `flat_value_ceiling_crossed` (`crates/core/src/metadata.rs:650`), and cover successful publication followed by reading at the boundary. This confirms the frozen T4 finding; the brief's statement that no stores are deployed does not remove the failure for newly created objects.
- [ ] C5 surviving mutants on the bundle diff (cargo mutants --in-diff) NEVER RAN — deferred to the settled round, which did not run on this patch; `pdca run <id>` runs it
- [ ] T4 batched multi-pass rubric review (3x codex, union, triaged) FAILED (gating) — review-branch: 1 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_1282/review-
- [ ] **Repeated commit errors do not establish the promised definite refusal.** `brief.md:90-92` permits two `Err` results plus reads showing K absent to satisfy the write-refusal branch. But `crates/traits/src/lib.rs:240-246` explicitly says absence cannot settle `CommitUnknownResult { may_still_commit: true }`; the simulated FDB model actually retains such in-flight batches (`crates/dst/tests/support/mod.rs:861-868`). Both attempts can remain unresolved while those reads pass. Revise §3 to reject unresolved commit outcomes as evidence of write refusal and require an identifiable definite size rejection for that branch; include this distinction in the demonstrated-red case.
- [ ] **The named gate does not ensure the real adapters compile.** `brief.md:18-20` says FDB/TiKV code is built here, but success only requires `cargo xtask ci` (`brief.md:14`). The default command skips their implementation bodies: `xtask/src/main.rs:1698-1708` enables feature checks only through separate `WYRD_TIKV_TOOLCHAIN` and `WYRD_FDB_TOOLCHAIN` flags, and `xtask/src/lib.rs:43-47` explicitly warns that type errors in those bodies pass the default gate. Specify the feature-enabled checks and their execution environment as acceptance evidence, or explicitly leave their compilation unverified; cluster-gated runtime tests and simulator runs do not establish this.
- [ ] **The new scan-cap precedence rule lacks a planned falsifier.** `brief.md:59` requires oversized rows to count toward the cap and `ScanCapExceeded` to outrank the value error, but §3 (`brief.md:81-93`) uses four keys through ordinary `run_all`, without lowering the cap. A store that counts only admissible rows can pass that scenario. Existing cap coverage uses small values (`crates/metadata-conformance/src/lib.rs:1273-1276`); lowered-cap cases have their own runner (`:1548-1569`). Add a mixed-size, lowered-cap acceptance case that distinguishes exactly-at-cap from over-cap and asserts the error precedence, using the existing cap-scoped runner where applicable.
- [ ] **The simulator option introduces an excluded write change and can evade TiKV read coverage.** Scope excludes “any write-side change” (`brief.md:31`), yet §2 allows either simulator to refuse on write (`brief.md:78-79`). Both currently apply values without a size check (`crates/dst/tests/support/mod.rs:214-221`, `:351`, `:836-838`). Choosing write refusal for sim-TiKV also bypasses the mixed-read assertions in §3, although the brief expressly says real TiKV accepts these values (`brief.md:71-74`); that conflicts with the model-fidelity requirement (`AGENTS.md:203`). Require sim-TiKV to exercise read refusal, and explicitly decide whether a new sim-FDB write limit belongs in this scope.
- [ ] **`wyrd put` can now acknowledge an object that can never be read back.** The change is at `crates/metadata-redb/src/lib.rs:211`; the unbounded writer is at `crates/server/src/cli/put_get.rs:44-49`.
- [ ] C5 Causal adequacy — Decide whether to accept this round before the settled-round mutation assessment — `C5-mutants` is pending with no log, so surviving mutants remain unassessed; direct red→green and the copy-before-admission regression support the causal fix (`check-gates.json:69`; `crates/traits/src/lib.rs:667`; `crates/traits/src/lib.rs:2530`).
- [ ] C5-mutants — Pending for the settled round; no `log` key or captured mutation result supplied, and no absence-of-survivors claim is made (`check-gates.json:69`).
- [ ] **Acknowledged writes on redb can become permanently unreadable.** redb now refuses values over 100,000 bytes on read (`crates/metadata-redb/src/lib.rs:213`, `:241`, `:305`), but nothing stops core from writing one. `create_leased` puts `encode(record)` without weighing it (`crates/core/src/metadata/ops.rs:65`), and so does the overwrite commit (`ops.rs:646`). I ran both cases below on the patched tree and again with only `crates/metadata-redb/src/lib.rs` reverted. Every call that fails here succeeds on the reverted build.

## 7. Proven / not proven
- Proven by which oracle: gates overall = fail (stub oracles).
- Unproven / needs manual run: anything flagged in §6.

## 8. Ready-to-ship attachments
- patch.diff
- tracker-comment.md     (ALWAYS, every tracker item)
- build-notes.md         (builder rationale — for the human, not the reviewer)

## 9. Check sign-off                     ← human completes Check here
- Disposition confirmed / overridden:
- Outcome: iterated-to-Do
- Iteration delta (if iterating): Auto-iterate (round 3): rebuilding for the implementation-level findings — T3 Runtime — Decide whether simulation plus native compilation sufficiently covers retained TiKV — no live endpoint was configured, so actual receipt and internal-chunk refusal remain unexercised; live FDB conformance passed (`reviewer-environment.log:2`, `target/crates/metadata-tikv/tests/scan.rs:283`, `reviewer-fdb-live.log:43`).; `crates/metadata-redb/src/lib.rs:213` (also `crates/metadata-tikv/src/lib.rs:1168`): **Successful object publication can now leave an unreadable object.** `commit_create` builds a flat chunk map (`crates/core/src/write.rs:311`), and `create_leased` persists its encoding without checking its size (`crates/core/src/metadata/ops.rs:65`); publication validation checks shape only (`crates/core/src/metadata/inode.rs:212`). A valid large flat map can therefore commit successfully on redb/TiKV, while subsequent GET and DELETE fail at the newly introduced read ceiling. Guard the encoded inode before publication, reusing `flat_value_ceiling_crossed` (`crates/core/src/metadata.rs:650`), and cover successful publication followed by reading at the boundary. This confirms the frozen T4 finding; the brief's statement that no stores are deployed does not remove the failure for newly created objects.; T4 batched multi-pass rubric review (3x codex, union, triaged) FAILED (gating) — review-branch: 1 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_1282/review-. Deferred, not addressed here: 7 finding(s) that need human judgment, held in deferred-findings.json for the human at handover — not build work
- By / date: auto-iterate / 2026-12-26

## 10. Act candidates (hints for the next Act review)
- Plan advisory: 4 finding(s); brief revised: yes (plan-advisory-*.md)
- (empty is the common case)
