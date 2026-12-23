# Result — issue 557 / gc-expired-lease-reclaim-races-publish

## 1. Spec (from brief.md)              ← Check verifies against THIS
- Defect: a GC pass that reclaims expired-lease garbage (`ExpiredPendingPolicy::Reclaim`) can
  delete the bytes of an object whose lease-conditional commit succeeds during that pass. The
  object is then published over missing fragments. In `gc::reconcile`
  (`crates/custodian/src/gc.rs:493`) the pass:
  1. reads the committed reference set (`referenced_fragments`, called at `:527`, scan `:1388`);
  2. then reads which leases have expired (`expired_pending_chunks`, `:553-556`, `:2001-2021`);
  3. deletes the bytes of an unreferenced chunk with an expired lease (`:883`);
  4. only at the end deletes that chunk's `pending:` entry (`:613-617`).
  The writer's commit pins the exact bytes of each `pending:` entry (`live_lease_guards`,
  `crates/core/src/metadata/pending.rs:264-285`; `create_leased`, `metadata/ops.rs:48-77`). GC does
  not change those bytes until step 4, so nothing GC does in steps 1–3 can make the commit fail. A
  lease renewal (`renew_pending`, `pending.rs:221-248`) pins the same bytes and has the same hole.
  The deployed role defaults to `Defer` and does not run this input; `--gc-expired-pending` arms it.
- Success criterion: `crates/custodian/tests/gc_expired_lease_race.rs` passes, RED on the base
  and GREEN with the change. It drives `reconcile_step` with `ExpiredPendingPolicy::Reclaim` over
  test-local stores that let a writer act at a chosen point inside the pass. The writer's clock reads
  one millisecond before its lease's expiry; the pass runs at the expiry. The rule each leg asserts:
  **if the writer's batch answered `Committed`, every fragment of that chunk is still on disk after
  the pass; if the bytes are gone, the writer was answered `Conflict`.** Legs:
  (a) `create_leased` lands right after the pass's `inode:` scan;
  (b) `create_leased` lands right after the pass's `pending:` scan;
  (c) `create_leased` is tried once the pass has deleted the chunk's first fragment;
  (d) `renew_pending` lands right after the pass's `pending:` scan;
  (e) `renew_pending` is tried once the pass has deleted the chunk's first fragment.
  Three more legs guard what the fix must not break (green before and after):
  (f) **no evidence lost:** with several fragments of one chunk, a store fault on the second delete
  ends the pass; every fragment still on disk is still named by the ledger, and a later pass with no
  fault reclaims all of them and then removes the entry;
  (g) **one loser costs only itself:** when one chunk's writer wins, the other expired chunks of the
  same pass are still reclaimed;
  (h) **`Defer` is unchanged:** the pass writes nothing to any `pending:` entry.
  A seeded property in `crates/dst/tests/custodian.rs` races a commit and a renewal against a pass at
  the expiry boundary, asserts the same rule, and shows its seeds reach both outcomes (writer wins,
  GC wins). `cargo xtask ci` is green.
- Repo + branch target: getwyrd/wyrd @ main
- Scope: remove the race between GC's expired-lease reclaim and every batch that pins a lease, in
  `crates/custodian/src/gc.rs`. Also in scope, because the change makes them false:
  the arm's comment (`gc.rs:874-877`) and module doc; `InFlightLeases`' reason
  (`crates/core/src/write.rs:669-670`, comment only); the stale citation at
  `crates/core/src/metadata/pending.rs:261` (comment only); and
  `docs/design/architecture/06-runtime-view.md:22`, which says "GC retires the pending entry only
  after the fragments, the renewal's preconditions still hold" (`AGENTS.md`, "Docs currency").
  Ledger writes stay in bounded commits (`CLEANUP_BATCH`, `CONDITIONAL_BATCH`), and a commit whose
  result is unknown licenses no delete. The order the module doc sets for the staged class, the
  reference set, the `retire:bytes:` read and the window must still hold; argue it in
  `build-notes.md` for any read that moves. /
  out of scope: changing the default from `Defer`, or the `--gc-expired-pending` flag; the
  streaming PUT's missing clock re-check (#1276; leave its "yet" wording); a fragment write that
  lands after its chunk was reclaimed (known gap, stated in `06-runtime-view.md:22`);
  `write::sweep_expired_leases`, which deletes no bytes; the `orphan:` path; any change to what the
  writers commit or pin.

## 2. Disposition claimed               ← sign-off confirms or overrides
- Outcome: likely-fix
- Confidence: medium
- Recommendation: (set by Do)

## 3. Correctness (Check — chain)
- C1 Spec: none — brief.md
- C2 Reproduction (red pre-fix): none — (no gate configured)
- C3 Change: none — patch.diff
- C4 Wyrd gate: cargo xtask ci (fmt/clippy/build/test/deny/conformance): fail — xtask: cargo test -p wyrd-dst (--cfg madsim): exited with exit status: 101
- C4 per-fix red->green: this patch's test red pre-fix, green post-fix: pass — run-verify.sh: PASS — red without the fix, green with it (14 test(s) ran red).
- C4 diff coverage: changed lines executed by the patch's tests: unverifiable — the shipped test did not pass under llvm-cov, so diff coverage was not measured
- C5 surviving mutants on the bundle diff (cargo mutants --in-diff): pending — deferred to the settled round (rounds = "settled")

## 4. Conformance (Check — stack)
- T1 Structure: none — (no gate configured)
- T2 Shape: none — (no gate configured)
- T3 Runtime: none — (no gate configured)
- T4 batched multi-pass rubric review (3x codex, union, triaged): pass — review-branch: 0 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_557/review-b
- T4 contribution artifacts complete (user-impact opener + tracker id in both): deferred — pr-description.md not drafted yet — the substantive T4 audit of the contribution artifacts runs at publish
- T4 tikv feature compiles (crate + server selection arms): pass —     Finished `dev` profile [unoptimized + debuginfo] target(s) in 14.70s
- T5 Judgment: none — reviewer + human sign-off
- T5 judgment: → see §5.

## 5. Advisory review (artifact-only, decorrelated)
Reviewer ran without build-notes.md. Summary:

Issue #557: prevent expired-lease GC from deleting fragments a lease-pinning writer successfully publishes; the fix passes independent red→green, but required CI remains red on an existing DST reachability expectation that contradicts the restored invariant.

| Item | Verdict | Basis |
|------|---------|-------|
| C1 Spec | PASS | The data-loss contract is falsifiable across publication, renewal, interrupted reclamation, independent progress, and `Defer`; the existing-test constraint requires the separate T5 decision (`brief.md:21`, `brief.md:46`, `brief.md:70`). |
| C2 Reproduction (red pre-fix) | PASS | With tracked changes stashed and the added test retained, 10 tests fail and four pass; the original publication race explicitly commits over deleted fragments (`review-red.log:57`, `review-red.log:99`; `target/crates/custodian/tests/gc_expired_lease_race.rs:669`). |
| C3 Change | PASS | The change stays within the authorized GC race repair, accompanying regression/DST coverage, and explanatory documentation; the living architecture describes the persisted revocation semantics (`patch.diff:49`, `target/docs/design/architecture/06-runtime-view.md:22`). |
| C4 Verification (red→green) | FAIL | The restored fix passes all 14 regressions, but required CI fails the existing post-delete renewal reachability assertion; this is a demonstrated test-contract conflict, not evidence that the data-loss race survives (`review-green-restored.log:22`, `review-ci.log:5282`, `target/crates/dst/tests/network.rs:2122`). |
| C5 Causal adequacy | PASS | Publication authority ends before references are read, and reclamation evidence survives partial deletion; expiry zero also rejects the CLI's fixed-zero clock. This removes the ordering cause without an optional-capability probe (`target/crates/custodian/src/gc.rs:402`, `target/crates/custodian/src/gc.rs:542`, `target/crates/custodian/src/gc.rs:646`). |
| T1 Structure | PASS | The repair uses the existing metadata trait and bounded intent-commit pattern, preserving dependency direction and the staged/reference/retirement/window ordering (`target/crates/custodian/src/gc.rs:554`, `target/crates/custodian/src/gc.rs:975`, `target/crates/custodian/src/gc.rs:2117`). |
| T2 Shape | PASS | Exact stored bytes remain the CAS identity; malformed or noncanonical lease entries are surfaced and excluded, and the new test root forbids unsafe code (`target/crates/custodian/src/gc.rs:2059`, `target/crates/custodian/src/gc.rs:2098`, `target/crates/custodian/tests/gc_expired_lease_race.rs:34`). |
| T3 Runtime | PASS | Unknown commit results authorize no deletion, conflicts isolate the losing chunk, and both new seeded race/reachability checks pass independently (`target/crates/custodian/src/gc.rs:2121`, `target/crates/custodian/tests/gc_expired_lease_race.rs:843`, `review-ci.log:5167`, `review-ci.log:5218`). |
| T4 Contribution | PASS | Path-based merged-history and closed/unmerged searches found no overlapping rejected fix; the frozen three-pass review ran. Contribution-artifact auditing is separately N/A until publish (`review-prior-art.log:2`, `review-prior-art.log:38`, `gate-logs/T4-batch-review.log:10`, `gate-logs/T4-contribution.log:10`). |
| T5 Judgment | NEEDS-HUMAN | Approve a narrow scope exception to revise the existing brink reachability oracle while preserving late-before-GC coverage—requiring a successful renewal after deletion contradicts #557, but the brief prohibits editing existing tests (`target/crates/dst/tests/network.rs:2094`, `target/crates/dst/tests/network.rs:2122`, `brief.md:70`). |
| Validation — fitness-to-purpose | NEEDS-HUMAN | Decide whether this race repair meets operational needs with the deployed `Defer` policy and the separately scoped streaming/late-fragment gaps retained; passing simulations do not decide deployment fitness (`target/crates/custodian/src/gc.rs:438`, `target/docs/design/architecture/06-runtime-view.md:22`). |

The required scope decision concerns the existing test oracle, not weakening revocation. `the_brink_leg_reaches_every_outcome_of_the_race` counts successful late renewals and requires at least one after a fragment was reclaimed. The base passes this check (`review-network-base.log:256`); the independent full-CI rerun and both frozen CI attempts fail its final assertion after the fix (`review-ci.log:5281`, `gate-logs/C4-ci.log:6077`, `gate-logs/C4-ci.log:11159`). The metadata observer excludes GC's own writes from renewal events and records a renewal only after its commit succeeds (`target/crates/dst/tests/network.rs:1386`, `target/crates/dst/tests/network.rs:1426`, `target/crates/dst/tests/network.rs:1444`). Thus this is a real contradiction with the required no-successful-pinned-batch-after-reclaim invariant. Preserve the existing in-time and late-before-GC outcomes, and require a refused renewal when GC wins; changing that expectation needs the brief's human scope decision, so T5 is deliberately not tagged `[impl]`.

Independent execution confirms the regression is causal. In the disposable target I ran `cargo test --offline -p wyrd-custodian --test gc_expired_lease_race`, stashed the tracked fix while retaining its new test, ran the same command red, then restored the stash and ran it green again. The result was 14 passing → 10 failing/four passing → 14 passing. The original create and renewal legs report `Committed` with zero surviving fragments on the base. Both stale in-flight reads and fresh reads are exercised at clocks 99 and zero, and interrupted deletion, unknown outcomes, batching, and `Defer` have assertions (`target/crates/custodian/tests/gc_expired_lease_race.rs:196`, `target/crates/custodian/tests/gc_expired_lease_race.rs:760`, `target/crates/custodian/tests/gc_expired_lease_race.rs:843`). The target's tracked diff was identical before and after the stash cycle; reverse application of `patch.diff` passes its check (`review-method.log:3`). No implementation edits were made.

Independent `cargo xtask ci` finished with the network assertion failure and two snapshot-related failures (`review-ci.log:5295`). The custodian DST suite passed 66 tests with one pre-existing ignored test; formatting, docs, clippy, build, conformance, statics, and the orchestrator guard passed (`review-ci.log:5234`, `review-ci.log:4858`, `review-ci.log:4861`, `review-ci.log:4864`). The separate target-state caveat is that this harness snapshot omits the `.github/advisory-db` gitlink. `git ls-tree HEAD .github/advisory-db` returned nothing, and the local index assertion and advisory-pin preparation therefore fail (`review-ci.log:4839`, `review-ci.log:4857`; `target/xtask/tests/advisory_db.rs:65`). These failures are not patch defects. The frozen run contains the real pinned dependency audit, including successful default and all-feature checks (`gate-logs/C4-ci.log:10903`, `gate-logs/C4-ci.log:10926`, `gate-logs/C4-ci.log:10945`, `gate-logs/C4-ci.log:10948`).

The remaining gate evidence is accounted for as follows:

- **C4-verify: PASS.** Its log independently matches the rerun: 14 green, then 10 failures/four passes on the base (`gate-logs/C4-verify.log:14`, `gate-logs/C4-verify.log:108`).
- **C4-diff-cov: no coverage verdict.** The added regression passes under instrumentation; the subsequent existing DST network test fails, so the wrapper produces no usable coverage report. Its summary must not be read as a failure of the 14 new regression tests (`gate-logs/C4-diff-cov.log:44`, `gate-logs/C4-diff-cov.log:1216`, `gate-logs/C4-diff-cov.log:1228`).
- **C5-mutants: pending.** Configuration schedules this non-gating audit for the settled round; no mutation result is claimed. C5 above is the causal code-and-regression judgment (`check-gates.json:73`).
- **T4-batch-review: PASS on frozen evidence.** All three captured reviews completed with no findings (`gate-logs/T4-batch-review.log:10`).
- **T4-contribution: N/A.** The PR description is absent by design at Check; the substantive artifact audit must rerun at publish. This creates no human-clearance item (`gate-logs/T4-contribution.log:10`).
- **host-tikv: PASS independently.** Both feature-aware clippy invocations completed in this target, matching the frozen gate: metadata-tikv with `tikv`, and server with `tikv,etcd`. This demonstrates compilation, not a live-service runtime test (`review-tikv.log:105`, `review-tikv.log:204`; gate command at `gate-logs/host-tikv.log:2`).

Prior-art queries used affected file paths against merged commit history and closed/unmerged PRs, and confirmed the changed-file list of the sole GC-path closed candidate, [PR #647](https://github.com/getwyrd/wyrd/pull/647). It concerns segmented maps, not this lease race. The transcript includes the relevant lease-liveness and buffered-renewal predecessors (`review-prior-art.log:38`, `review-prior-art.log:48`). No undischarged build/service dependency underlies the race evidence: the brief declares none, the real Rust code compiled, and the test environment demonstrably exhibits the forbidden failure before the fix. Tier-1 disk-fault and Tier-2 kill/reconstruct observation is warranted as a non-gating durability follow-up under `target/AGENTS.md:78`.

<!-- pdca:leaf-complete -->

### Advisory — adversary

# Adversarial review: issue 557

**Result:** I could not refute the production fix. I did refute the assumption that C4's red can be fixed by rebuilding. An existing test requires the interleaving this fix has to make impossible, and the brief forbids editing existing tests.

## Needs a human

- NEEDS-HUMAN [human] — **The gating C4 failure is a contradiction in the brief, not a build defect; another Do round cannot clear it.** `crates/dst/tests/network.rs:2122-2125` (existing, not touched by the patch) fails unless some seed has GC delete a fragment *before* a late renewal lands.
  - **Why no correct fix can pass it:** a renewal pins every lease the PUT holds (`crates/core/src/write.rs:726-728`). A renewal that lands after a delete is therefore exactly what the brief's invariant and leg (e) forbid (`crates/custodian/tests/gc_expired_lease_race.rs:714`).
  - **Measured**, with separate build directories for base and fix, over the test's own 64 fixed seeds:

    | Outcome of the PUT | Base | Fix |
    |---|---|---|
    | Committed | 11 | 11 |
    | Refused; renewal landed late, nothing deleted before it | 33 | 25 |
    | Refused; renewal landed late, after a GC delete (**what the test requires**) | 20 | **0** |
    | Refused; GC deleted fragments, no late renewal landed | 0 | 17 |
    | Refused; no late renewal, nothing deleted | 0 | 11 |

  - The seeds are fixed, so this is deterministic, not a flake. It is the only failing step in both attempts in `gate-logs/C4-ci.log`. The other 11 tests in the file pass with the fix.
  - **The plan missed it:** the brief says a rough version passed "all other `wyrd-custodian` tests". This test is in `wyrd-dst`. The brief also says a test that seems to need editing is a NEEDS-HUMAN item, which is this one.
  - **Decision needed:** allow an edit to this one test. The table suggests asserting `reclaimed_first == 0`, plus a new reach check for "GC deleted fragments and the renewal was refused" (17 seeds with the fix, 0 on base). The comments at `:1694-1696` and `:2097-2098` describe the old behaviour and would change too.

## Gate claims that say more than they show

- `C4-diff-cov` reports that "the shipped test did not pass under llvm-cov". That is wrong: the test that failed there is the same existing one, `crates/dst/tests/network.rs:2122`, not a test this patch ships. Coverage is unmeasured for the reason above, and the row says nothing against the patch.
- `C4-verify` reports "14 test(s) ran red". In fact 10 failed and 4 passed on base. The four are (f), (g), (h) and `a_pass_that_finishes_a_chunk_only_deletes_its_entry`, which the test file's header declares green on both sides. The red-to-green result itself holds.

## Attempts to refute the fix that failed

- **Red-to-green evidence:** reproduced. `gc_expired_lease_race.rs` gives 10 failed / 4 passed on base and 14 / 14 with the fix, through the production `reconcile_step`, `create_leased`, both leased overwrites and `renew_pending`. Both new DST tests also fail on base and pass with the fix. In my one base run, the reach test failed on the rule itself (`crates/dst/tests/custodian.rs:8701`: answered `Committed`, bytes deleted). The seeded one failed earlier, on its "GC pass failed" assertion (`:8680`), so that run does not show it going red on the rule.
- **Weak tests:** I broke `crates/custodian/src/gc.rs` five ways, and the new test file caught each one:
  - revoked expiry of 1 instead of 0 (`:402`), which addresses the round 3 finding about the CLI's zero clock;
  - a lost swap counted as revoked;
  - a swap with no precondition;
  - no per-lease retry after a batch conflict;
  - revocation moved after the reference-set read (`:543` / `:569`).
- **A schedule that breaks the race:** none found. The seeded property (`crates/dst/tests/custodian.rs:8729`) held over 20,000 seeds and the reach test (`:8745`) over 2,000. CI runs 50.
- **Unknown commit result, late-landing revocation, two GC passes at once (by reading):** an error ends the pass before any delete (`gc.rs:2117` onward). A revocation that lands late either loses its swap or revokes an entry whose object the next pass sees as referenced.
- **Moving the `pending:` read earlier (by reading):** the order of reference set, then `retire:bytes:`, then window is unchanged, so the #1085 argument still holds. All `wyrd-custodian` tests pass with no existing test edited.

## Minor, no action required this round

- Two server comments still say the swept writer "commits a chunk map over missing bytes": `crates/server/src/cli/custodian_role.rs:178` and `crates/server/src/custodian.rs:649`. The fix makes that false, and the patch corrected the same sentence in `gc.rs`. The brief's scope list does not name these files. The advice they support (keep `Defer` while writers run) is still right, because a healthy write is still lost.

<!-- pdca:leaf-complete -->

### Advisory — code-review

No findings on either advisory lens: no introduced correctness bug or actionable reuse, simplification, or efficiency issue found in this diff.

Reviewed exact-value lease revocation, bounded batches and conflict fallback, unknown commit results, reference-read ordering, partial-deletion recovery, and the new regression/DST tests against the target source.

Validation uses the frozen gate evidence: all 14 new regression tests and both new DST properties pass. CI and diff coverage remain unsuccessful because `crates/dst/tests/network.rs:2122` requires a late renewal to land after fragment deletion, a schedule the new revocation prevents. This existing gate failure is not an additional advisory finding or an acceptance verdict.

<!-- pdca:leaf-complete -->

### Advisory — security-review

Assets: bulk fragments, metadata/chunk maps, pending leases and commit authority; boundaries: the fenced custodian, authoritative metadata store and D-server deletion surface (§14.1–§14.2).

- No security findings: the diff strengthens §14.5 “Premature GC” and “Torn write / half-commit observable.” Lease revocation precedes the staged and committed reference reads (`crates/custodian/src/gc.rs:542`), compares the exact stored bytes (`crates/custodian/src/gc.rs:2059`), and propagates an unknown commit outcome before deletion (`crates/custodian/src/gc.rs:2121`). Zero expiry prevents renewal even by a writer clock fixed at zero. Existing reference protection, reader-safe grace, retirement holds and the deployed `Defer` policy remain intact. No new disclosure, unchecked trust-boundary crossing, supply-chain expansion or threat-model contradiction was identified.
- No missing abuse-case test identified for the changed defence (§14.6–§14.7, premature GC and lease expiry). The added tests assert that successful publication or renewal retains every fragment, cover both leased overwrites and zero-clock writers (`crates/custodian/tests/gc_expired_lease_race.rs:647`), retain evidence after interrupted deletion, and prohibit deletion on an unknown commit outcome (`crates/custodian/tests/gc_expired_lease_race.rs:843`). Seeded DST asserts preservation and reaches both winners (`crates/dst/tests/custodian.rs:8700`, `crates/dst/tests/custodian.rs:8745`).

Validation was read-only. Frozen gate evidence reports all 14 added regression tests and both new DST checks passing. Overall CI remains failed: `crates/dst/tests/network.rs:2122` requires a late renewal to land after fragment deletion, an ordering the new revocation prevents. This is a gate/test-expectation conflict, not evidence of a weakened defence; this advisory does not override the failed gate. No build or tests were run for this review.
<!-- pdca:leaf-complete -->

### Finding triage — shadow mode, does not route (docs/finding-triage.md)

**Would:** stop-for-human — 1 DESIGN P0/P1 finding\(s\) for the human.  
**Today's rule (auto-iterate, as `pdca flow` applies it) decides:** stop-for-human \(auto-iterate budget spent, 5/5\).  
**Success criterion met (model's view):** no.

| Type | Prio | Finding | Where | Source |
|---|---|---|---|---|
| DESIGN | P0 | The brief contradicts itself: the existing test the\_brink\_leg\_reaches\_every\_outcome\_of\_the\_race requires the race this fix must remove, and no existing test may be edited, so C4-ci stays red for any correct fix. | crates/dst/tests/network.rs:2122 | C4 Wyrd gate \(C4-ci, gating, fail\); check-review T5 NEEDS-HUMAN; check-advisory-adversary; deferred §6 items from rounds 1-5 |
| HUMAN | P2 | On TiKV, a PUT whose object is published and whole can now be answered with an error, because GC revokes the lease of a just-committed object and the writer's later release can then fail. | crates/custodian/src/gc.rs:538 | deferred §6 item \(earlier-round reviewer\); build-notes 'Behaviour to weigh' |
| IMPL | P3 | C4 diff coverage is unverifiable: llvm-cov stopped on the same existing network.rs failure, so diff coverage was not measured. | crates/dst/tests/network.rs:2122 | C4-diff-cov gate |
| IMPL | P3 | Gate messages overstate their evidence: C4-verify says 14 tests ran red when 10 failed and 4 guards passed, and C4-diff-cov blames the shipped test instead of an existing one. | — | check-advisory-adversary |
| IMPL | P3 | Two server comments still say a swept writer commits a chunk map over missing bytes under Reclaim, which the fix makes false. | crates/server/src/cli/custodian\_role.rs:178 | check-advisory-adversary |
| IMPL | P3 | The reviewer recommends Tier-1 disk-fault and Tier-2 kill/reconstruct observation as a non-gating durability follow-up. | target/AGENTS.md:78 | check-review |

Proposed follow-up issues (IMPL P3):

* Re-run C4 diff coverage after the network.rs reach-oracle decision
* Make C4-verify and C4-diff-cov messages report actual red counts and which test failed
* Update stale 'commits over missing bytes' comments in crates/server after #557
* Tier-1/Tier-2 durability observation for expired-lease GC revocation

Notes: The production fix looks sound. Red-to-green was reproduced independently \(10 fail / 4 pass on base, 14/14 with the fix\), the adversary's five mutations of gc.rs were each caught, and the code and security advisories found nothing. However, cargo xtask ci, part of the success criterion, is red on one existing DST assertion that requires the defect. This is the sixth round on the same failure, and another rebuild cannot clear it. build-notes.md has an appendix edit to network.rs that inverts the assertion and adds a reach check for refused renewals. The builder reports the patch plus that edit gives xtask ci exit 0, and the unfixed base plus the edit goes red. The human should decide whether to authorize it. Also worth weighing, from build-notes and not raised by reviewers: write::sweep\_expired\_leases would delete a revoked \(expiry 0\) entry on any clock, which could strand fragments of a half-reclaimed chunk; that function is out of scope. Leases are revoked even when their chunk is not reclaimed that pass. The reviewer's extra CI failures \(advisory-db gitlink missing from the snapshot\) are an environment artifact, not a patch defect.

## 6. NEEDS-HUMAN — items the human must clear before sign-off
- [x] T5 Judgment — Approve a narrow scope exception to revise the existing brink reachability oracle while preserving late-before-GC coverage—requiring a successful renewal after deletion contradicts #557, but the brief prohibits editing existing tests (`target/crates/dst/tests/network.rs:2094`, `target/crates/dst/tests/network.rs:2122`, `brief.md:70`).
- [ ] Validation — fitness-to-purpose — Decide whether this race repair meets operational needs with the deployed `Defer` policy and the separately scoped streaming/late-fragment gaps retained; passing simulations do not decide deployment fitness (`target/crates/custodian/src/gc.rs:438`, `target/docs/design/architecture/06-runtime-view.md:22`).
- [x] **The gating C4 failure is a contradiction in the brief, not a build defect; another Do round cannot clear it.** `crates/dst/tests/network.rs:2122-2125` (existing, not touched by the patch) fails unless some seed has GC delete a fragment *before* a late renewal lands.
- [ ] C4 diff coverage: changed lines executed by the patch's tests unverifiable — the shipped test did not pass under llvm-cov, so diff coverage was not measured
- [ ] C5 surviving mutants on the bundle diff (cargo mutants --in-diff) NEVER RAN — deferred to the settled round, which did not run on this patch; `pdca run <id>` runs it
- [x] C4 Wyrd gate: cargo xtask ci (fmt/clippy/build/test/deny/conformance) FAILED (gating) — xtask: cargo test -p wyrd-dst (--cfg madsim): exited with exit status: 101
- [x] T5 Judgment — Authorize a narrow exception to the prohibition on editing existing tests — the old DST reachability requirement demands the very renewal-after-deletion outcome this fix forbids, preventing the required green CI; decide how to preserve older-custodian compatibility coverage (`brief.md:70`, `crates/dst/tests/network.rs:2091`, `crates/dst/tests/network.rs:2122`, `docs/design/architecture/06-runtime-view.md:22`).
- [x] **The gating CI failure is caused by the fix, and no change to `gc.rs` that keeps the brief's invariant can clear it.** `the_brink_leg_reaches_every_outcome_of_the_race` fails at `crates/dst/tests/network.rs:2122` ("no seed's GC deleted a fragment before a late renewal landed").
- [x] **New failure on TiKV: a PUT whose object is published and whole can now be answered with an error.** GC now writes to the `pending:` entry of every expired lease before it reads the reference set (`crates/custodian/src/gc.rs:538`, `:2090`). That includes the lease of an object that has just committed and is about to release it. The base never wrote those keys, because a referenced chunk is never reclaimed.
- [x] `crates/custodian/src/gc.rs:539`, `crates/dst/tests/network.rs:2122`: Revoking leases before deleting fragments makes the existing `the_brink_leg_reaches_every_outcome_of_the_race` expectation incompatible with this fix. It requires a renewal to commit after GC has deleted a fragment, but the deleted chunk's revoked lease now makes that renewal conflict; consequently `reclaimed_before_late_renewal` cannot reach the required outcome. Both frozen C4-ci attempts and C4-diff-cov fail at this exact assertion (`gate-logs/C4-ci.log`, `gate-logs/C4-diff-cov.log`). This needs a scope decision because the brief explicitly prohibits editing existing tests to pass. Authorize replacing the obsolete reach expectation with coverage of renewal rejection after GC wins, while retaining coverage of late renewals and the writer's post-renewal deadline check. More seeds cannot restore an outcome the fix deliberately excludes.
- [x] T5 Judgment — Authorize a narrow exception to the ban on existing-test edits: requiring a renewal to commit after reclamation contradicts the restored invariant, so preserving that assertion prevents green CI (`brief.md:70`, `crates/dst/tests/network.rs:2122`).
- [x] `crates/dst/tests/network.rs:2122-2125`: **an existing test requires the defect this patch removes, so three of the brief's terms cannot all hold.** `the_brink_leg_reaches_every_outcome_of_the_race` asserts that in some seed GC deleted one of the object's fragments and a late renewal pinning its leases then still *applied*. Leg (e) of the brief forbids exactly that.
- [x] `crates/custodian/src/gc.rs:539` makes the existing reachability requirement at `crates/dst/tests/network.rs:2122` impossible: that assertion requires a successful late renewal after GC deletes a fragment, whereas the new revocation prevents that renewal from committing. Both frozen C4-ci attempts fail there, and C4-diff-cov stops on the same assertion. The brief explicitly prohibits editing existing tests, so a scope decision is needed to update this expectation while preserving the checks that late renewals fail the write closed.
- [x] T5 Judgment — Authorize a Plan exception to revise the existing DST reachability expectation while preserving its safety checks — requiring a successful renewal after deletion conflicts with this fix, and the brief forbids editing existing tests without human review (`target/crates/dst/tests/network.rs:2122`, `brief.md:70`).
- [x] **The red `C4-ci` gate needs a decision, not another rebuild.** `crates/dst/tests/network.rs:2122` (`the_brink_leg_reaches_every_outcome_of_the_race`) requires that in at least one seed GC deletes a fragment of the object *before* a late renewal of that object's leases applies. That is the interleaving this fix exists to forbid, and the brief's leg (e) requires that such a renewal be refused.
- [x] `crates/custodian/src/gc.rs:543`, `crates/custodian/src/gc.rs:2059`, `crates/dst/tests/network.rs:2122`: The new revocation-before-reclaim ordering makes the existing DST reachability assertion obsolete: it requires GC to delete a fragment before a late renewal successfully commits, whereas revocation now makes that renewal conflict. The frozen `gate-logs/C4-ci.log` and `gate-logs/C4-diff-cov.log` both fail at this assertion. The brief explicitly prohibits changing existing tests without human adjudication; approve a narrow exception to update this reachability expectation while preserving the deadline and publication safety assertions. This explains the existing gate failure; it is not an additional production defect.
- [x] T5 Judgment — Authorize a narrow exception to the ban on editing existing tests so the legacy reachability expectation can be updated while retaining successful-renewal and fail-closed coverage — it currently requires the unsafe ordering this fix must eliminate (`brief.md:70`, `crates/dst/tests/network.rs:2094`, `crates/dst/tests/network.rs:2122`).
- [x] **The brief's criteria contradict each other, so C4-ci stays red for any correct fix.** `crates/dst/tests/network.rs:2122-2125` (`the_brink_leg_reaches_every_outcome_of_the_race`) asserts `reclaimed_first >= 1`: in some seed, GC must have deleted a fragment of the object *before* a late renewal of its leases commits. That is the #557 defect.
- [x] `crates/custodian/src/gc.rs:543` revokes expired leases before reclamation, making the existing reach assertion at `crates/dst/tests/network.rs:2122` incompatible with the fix: it requires a successful late renewal after GC has already deleted a fragment. The frozen `C4-ci` log shows this assertion failing on both attempts, and `C4-diff-cov` stops there too. The brief forbids changing existing tests, so updating this assertion needs an explicit scope decision. Preserve the late-renewal coverage before revocation, and check that renewals after revocation are refused; do not weaken the reclamation ordering to recover the old schedule.
- [x] T5 Judgment — Authorize a narrow revision of the obsolete network reach oracle, or revise the acceptance contract — it demands a renewal commit after reclamation, which this fix must prevent, while the brief forbids editing existing tests (`target/crates/dst/tests/network.rs:2122`, `brief.md:70`).
- [x] **The brief cannot be satisfied as written: an existing test requires the bug to be reachable.** `crates/dst/tests/network.rs:2122-2125` (`the_brink_leg_reaches_every_outcome_of_the_race`) asserts `reclaimed_first >= 1`. That means some seed must have GC delete a fragment before a renewal pinning the same leases lands. The brief's invariant forbids exactly that ("once GC may delete any byte of a chunk, no batch that pins that chunk's lease can commit any more"). A renewal pins every lease the PUT holds in one batch (`crates/core/src/write.rs:726-736`), so any correct fix drives this count to zero.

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
- Iteration delta (if iterating): The production fix is sound: keep it as it is. The only blocker is the existing test `the_brink_leg_reaches_every_outcome_of_the_race` (`crates/dst/tests/network.rs:2122`), which requires the bug to be reachable. **The human authorizes an exception to the brief's "no existing test may be edited", for `crates/dst/tests/network.rs` only.** Every other existing test stays unedited. What to change next: - Put the `network.rs` edit from the appendix of the previous attempt's `build-notes.md` (archived in `iteration-v6/`) into `patch.diff`. It does three things: asserts at every seed that no renewal lands once GC has deleted a fragment of the object; replaces the `reclaimed_first >= 1` reach check with one that some seed's renewal is refused because GC revoked a lease first; and corrects the comments that describe the old order. Keep the `committed` and `late_refused` reach checks and the publication safety assertions. - Change nothing else. The brief's scope is otherwise unchanged. Checked at sign-off, in scratch clones of `3e2b556`: patch + that edit gives `cargo xtask ci` exit 0, all checks passed; the unfixed base + that edit fails 2 tests in `network.rs` ("a renewal landed after GC had deleted a fragment of the object"). Settled by the human, do not address here: the possible false error on TiKV when a lease release meets GC's revocation, and the outdated comments in `crates/server`. Both are follow-ups.
- By / date: Eduard Ralph / 2026-12-22

## 10. Act candidates (hints for the next Act review)
- Plan advisory: 0 finding(s); brief revised: no (plan-advisory-*.md)
- (empty is the common case)
- File an issue: on TiKV, a failed lease release after a successful commit should not fail the upload (#557).
- Update the comments in crates/server that say a writer can commit over missing bytes (#557).
