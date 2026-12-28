# Result — issue 699 / restarted-resolve-seeded-coverage

## 1. Spec (from brief.md)              ← Check verifies against THIS
- Defect: the issue asks what a maintenance pass owes when resolving a chunk map **restarts** onto a
  newer version of the object than the one it scanned. The code already follows a rule, but no seeded
  simulation test covers it, and AGENTS.md § *Test fidelity* requires one for a concurrent path (the
  issue's third point). The rule:
  - **A pass that writes** conditions the write on the version the resolve **answered from**. Repair does
    (`Object::prior` is `resolved.record`, `crates/custodian/src/reconstruction.rs:849`), and so does
    the drain (`EvacObject::prior`, `crates/custodian/src/rebalance.rs:487`, from the resolved map's
    `record`). So the chunks and the write's precondition always come from the same version. Backfill
    writes only from a flat scanned record, which never restarts
    (`crates/custodian/src/backfill.rs:105-115`).
  - **A pass that only reads** (GC, restore) records nothing about it. A newer version's chunks are the
    live ones, and the next pass reads again.

  What is tested today: the whole path only by two scripted tests,
  `a_repair_planned_over_a_restarted_resolve_pins_the_root_it_answered_from`
  (`crates/custodian/tests/segmented_map_repoint.rs:1097`) and
  `a_root_superseded_mid_resolve_is_moved_on_the_successor`
  (`crates/custodian/tests/segmented_map_evacuate.rs:960`). In `crates/dst/tests/custodian.rs`,
  property 9 (`:1858`) restarts a **reader**, and property 19 (`:7134-7163`) races only the move's
  commit and says so. No seeded run has a pass write after its resolve restarted.
- Success criterion: `crates/dst/tests/custodian.rs` gains one seeded property, registered with
  `dst_campaign_test!` and added to `committed_regression_seeds_stay_green`, that runs the production
  `reconcile_step` while a concurrent writer replaces a segmented object with a new version. The seed
  picks the pass (repair, or drain), whether the new version is flat or segmented, whether the writer
  also deletes one of the old version's `seg:` records, and when it lands. The new version names the
  same chunk on the same servers, as both scripted tests do, so there is a move to make on it.
  - **(P1) On every seed**, judged from what the store recorded and not from the intended timing:
    - *the writer landed before or during the resolve* (the resolve answered from the new version): the
      move lands on the **new** version in this pass. Its placement names the new server, and the
      rebuilt or copied fragment is there and intact;
    - *it landed after the resolve and before the move's commit:* the move loses. Neither version's
      placement is changed by the pass, and the pass does not certify. One more pass completes the move
      on the new version;
    - *it landed after the move:* the move stands on the old version, and the writer's own commit
      behaves as its precondition says.
    - In all of them: a commit of the pass that rewrites a placement requires exactly the root bytes
      the resolve answered from; the old version's root is never written back; and once it is
      replaced, no `seg:` record of the old version is rewritten.
  - **(P2) The restart is shown to be reached.** One leg walks the landing time across the whole pass and
    **fails** unless, for **each** of repair and drain, at least one run had the resolve restart (the
    pass scanned the old root, read an old `seg:` page, then met the new root) **and** its move land,
    and at least one had the move lose. A property that never reaches the restart proves nothing.
  - **(P3) Shown to be able to fail**, recorded in `build-notes.md`. On the builder's machine, one at a
    time: make repair's `Object::prior` the scanned `record` instead of `resolved.record`; make the
    drain's `EvacObject::prior` the scanned `record`. Each must turn P1 red. Paste the seed and the
    failure for each, then undo it. Neither change ships.
  - **(L)** `cargo xtask ci` is green and every existing property asserts what it did before.
- Repo + branch target: getwyrd/wyrd @ main
- Scope: the seeded property above, and the comments that point at this issue. Included:
  - The four `deferred: #699` comments state the rule instead of deferring it:
    `crates/custodian/src/backfill.rs:117-119`, `:285-289`, `:369-373`, `crates/custodian/src/rebalance.rs:350`.
    Comments only: no code line in `crates/custodian/src` changes.
  - `crates/custodian/tests/segmented_map_repoint.rs:30-31` still says the seeded property is
    `deferred: #682`. Point it at property 19 and the new one. /
  **out of scope:** any production change. If the property finds a real defect, stop, record the seed and
  the failure in `build-notes.md`, and report it. Also out: a separate "changed under scan" count or log
  line; GC and restore; the resolver itself; `Ok(None)` (#702).

## 2. Disposition claimed               ← sign-off confirms or overrides
- Outcome: likely-fix
- Confidence: medium
- Recommendation: (set by Do)

## 3. Correctness (Check — chain)
- C1 Spec: none — brief.md
- C2 Reproduction (red pre-fix): none — (no gate configured)
- C3 Change: none — patch.diff
- C4 Wyrd gate: cargo xtask ci (fmt/clippy/build/test/deny/conformance): pass — xtask ci: all checks passed
- C4 per-fix red->green: this patch's test red pre-fix, green post-fix: pass —                as its own file to earn the full red->green.
- C4 diff coverage: changed lines executed by the patch's tests: unverifiable — no changed line carries an lcov record, so diff coverage was not measured
- C5 surviving mutants on the bundle diff (cargo mutants --in-diff): pending — deferred to the settled round (rounds = "settled")

## 4. Conformance (Check — stack)
- T1 Structure: none — (no gate configured)
- T2 Shape: none — (no gate configured)
- T3 Runtime: none — (no gate configured)
- T4 batched multi-pass rubric review (3x codex, union, triaged): pass — review-branch: 0 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_699/review-b
- T4 contribution artifacts complete (user-impact opener + tracker id in both): deferred — pr-description.md not drafted yet — the substantive T4 audit of the contribution artifacts runs at publish
- T4 tikv feature compiles (crate + server selection arms): pass —     Finished `dev` profile [unoptimized + debuginfo] target(s) in 14.89s
- T5 Judgment: none — reviewer + human sign-off
- T5 judgment: → see §5.

## 5. Advisory review (artifact-only, decorrelated)
Reviewer ran without build-notes.md. Summary:

Issue #699's seeded repair/drain coverage for restarted chunk-map resolves has no remaining implementation finding; accepting the rule for all maintenance passes remains a human decision.

| Item | Verdict | Basis |
|------|---------|-------|
| C1 Spec | PASS | The coverage-only scope has falsifiable success, lost-race, and restart-reachability requirements for both passes; the campaign and mandatory landing sweep address them (`brief.md:27`; `crates/dst/tests/custodian.rs:8532`). |
| C2 Reproduction (red pre-fix) | N/A | Production already follows the rule, and reverting this patch removes the new oracles rather than exposing a historical failure; mutation sensitivity is the applicable red evidence (`brief.md:54`; `reviewer-source-checks.log:4`). |
| C3 Change | PASS | The change stays within the authorized tests and comments; both production files have identical non-comment lines to the base (`reviewer-source-checks.log:2`; `crates/custodian/src/backfill.rs:119`; `crates/custodian/src/rebalance.rs:346`). |
| C4 Verification (red→green) | PASS | Three deliberate generation mismatches failed assertions, then the restored custodian simulation suite passed all 76 active tests; the frozen full CI passed, while the local rerun lacked the snapshot's advisory-database gitlink (`reviewer-mutations.log:4`; `reviewer-ci.log:5793`; `gate-logs/C4-ci.log:6601`). |
| C5 Causal adequacy | PASS | The tests distinguish both wrong-root and wrong-chunk plans, require actual restarted successes and losses, and check subsequent progress; no production capability probe or symptom guard was added (`crates/dst/tests/custodian.rs:7874`; `crates/dst/tests/custodian.rs:8241`; `crates/dst/tests/custodian.rs:8454`; `crates/dst/tests/custodian.rs:8548`). |
| T1 Structure | PASS | The existing simulated metadata seam retains its await boundaries, observation state is instance-local, and the pass and fragment servers share the manual clock (`crates/dst/tests/custodian.rs:8071`; `crates/dst/tests/custodian.rs:8122`; `crates/dst/tests/custodian.rs:8271`). |
| T2 Shape | PASS | One shared fixture and oracle cover repair and drain without weakening existing properties; both campaign registration and fixed-seed replay are present (`crates/dst/tests/custodian.rs:8270`; `crates/dst/tests/custodian.rs:15507`; `crates/dst/tests/custodian.rs:15847`). |
| T3 Runtime | PASS | The writer has eight attempts and each sweep has 31 landing points; the two new legs completed over 50 seeds in 38.42 seconds, with production execution unchanged (`crates/dst/tests/custodian.rs:7888`; `reviewer-green.log:259`). |
| T4 Contribution | PASS | Prior art was checked by all four affected paths and every closed, unmerged PR's changed-file list; merged predecessors and rejected work do not duplicate this coverage (`reviewer-prior-art.log:2`; `crates/custodian/tests/segmented_map_repoint.rs:30`); contribution-artifact auditing is N/A until publish. |
| T5 Judgment | PASS | Both carry-forward defects are settled: different chunk offsets expose mixed-version plans, and the drain's certification statement no longer applies to backfill's deliberately different CAS outcome (`crates/dst/tests/custodian.rs:7874`; `crates/custodian/src/rebalance.rs:353`; `crates/custodian/src/backfill.rs:280`). |
| Validation — fitness-to-purpose | NEEDS-HUMAN | Accept generation-pinned writes and no restart bookkeeping for read-only passes as the answer to #699 — closing the issue adopts that maintenance policy beyond the repair/drain cases proved here (`crates/custodian/src/rebalance.rs:346`; `crates/custodian/src/backfill.rs:119`; `brief.md:106`). |

No builder-fixable defect remains. The evidence supports the requested coverage, both previous implementation findings are resolved, and the local full-CI discrepancy is attributable to the supplied snapshot. Source citations above are relative to `$PDCA_TARGET`; evidence paths are relative to this review directory. No builder notes were consulted.

The mutation checks establish that the new coverage can fail for the intended reasons. I ran `RUSTFLAGS='--cfg madsim' MADSIM_TEST_NUM=50 cargo test --offline -p wyrd-dst --test custodian a_move_ -- --nocapture`: both tests passed. With the starting seed fixed at zero, each temporary mutation then failed both tests:

- Repair using the scanned root: campaign seed **6**, landing-sweep seed **0** (`reviewer-repair-scanned-root.log:13`).
- Drain using the scanned root: campaign seed **1**, landing-sweep seed **0** (`reviewer-drain-scanned-root.log:13`). The unused resolved binding was renamed for this negative control so the red was an assertion, not a compiler warning.
- Resolver pairing a complete old chunk list with the live root: campaign seed **1**, landing-sweep seed **0** (`reviewer-resolver-mixed-version.log:14`). This directly retests the previous missed case.

All three failures report a restarted resolve answering from the new generation while the pass incorrectly returns `Blocked`. After restoration, `cargo xtask ci` ran the complete 50-seed DST tier successfully, including both new tests and the committed replay (`reviewer-ci.log:5735`, `reviewer-ci.log:5786`, `reviewer-ci.log:5793`). Exact placement-record comparisons, next-pass completion, and intact destination-fragment assertions are present at `crates/dst/tests/custodian.rs:8434`, `:8454`, and `:8488`. The final target diff matches `patch.diff` byte for byte (`reviewer-source-checks.log:7`).

The independent full CI returned failure because the disposable snapshot omits `.github/advisory-db` from both its base commit and index. Its unchanged gitlink test and advisory-pin preparation therefore fail (`reviewer-ci.log:5386`, `reviewer-ci.log:5885`; `xtask/tests/advisory_db.rs:65`). Direct inspection confirmed the omission, while the declared upstream base contains the submodule at `40f5be6fb12ed93fc591bf4ab23b7d793b3f2239` (`reviewer-target-caveat.log:1`, `reviewer-target-caveat.log:13`). This is a target-state caveat, not a patch defect or an independently green full-CI claim. The frozen log passes that same test and finishes the full gate (`gate-logs/C4-ci.log:5388`, `gate-logs/C4-ci.log:6601`). Local spelling, formatting, docs, workspace/DST Clippy, build, conformance, statics, dependency-usage, and deployment-boundary checks passed. The snapshot omission prevented an independent advisory-wall verdict; the frozen gate supplies that evidence.

The remaining gate evidence is accounted for without upgrading its claims:

- **C4-verify — PASS, green-only:** the frozen log explicitly identifies its posture and records passing suites (`gate-logs/C4-verify.log:10`, `gate-logs/C4-verify.log:277`, `gate-logs/C4-verify.log:323`). The independent mutation runs supply sensitivity evidence, not a claimed historical pre-fix red.
- **C4-diff-cov — N/A for this production diff:** the 22 unscored production lines are comments, confirmed against the target; no numerical coverage claim is justified (`gate-logs/C4-diff-cov.log:1730`; `reviewer-source-checks.log:2`).
- **C5-mutants — no viable automatic mutant:** the supplied row awaits the settled round. Independently, `cargo mutants --in-place --in-diff ../patch.diff --timeout 120 --output .. --caught -- --test backfill` passed its baseline and selected one whole-function backfill mutant, which could not compile because `Reconciled` lacks `Default` (`reviewer-mutants-run.log:1`; `mutants.out/log/crates__custodian__src__backfill.rs_line_124_col_5.log:391`). That is not a killed mutant or a mutation-score claim; the three compiled negative controls above support C5.
- **T4-batch-review — PASS from frozen evidence:** all three review passes report no findings (`gate-logs/T4-batch-review.log:10`).
- **T4-contribution — N/A:** the PR description is absent by design; the substantive artifact audit must rerun at publish (`gate-logs/T4-contribution.log:10`).
- **host-tikv — PASS from frozen evidence:** both requested feature-check commands completed successfully (`gate-logs/host-tikv.log:114`, `gate-logs/host-tikv.log:213`). This is compile evidence, not a real-cluster test.

Prior-art inspection covered merged history for all four paths and the full changed-file lists of all 28 closed, unmerged PRs. The only rejected overlaps were [#647, closed for excessive scope](https://github.com/getwyrd/wyrd/pull/647#issuecomment-5137104571), and [#336, withdrawn as a duplicate ADR](https://github.com/getwyrd/wyrd/pull/336#issuecomment-4826535816). The existing repair, drain, and backfill predecessors are merged; this patch adds the missing seeded restart coverage (`reviewer-prior-art.log:6`; `reviewer-prior-art.json`). Existing tracked deferrals were not reopened. No additional Tier-1/Tier-2 exercise is warranted by this tests-and-comments-only scope; the requested concurrency proof ran on the specified simulated TiKV store, not a synchronous substitute.
<!-- pdca:leaf-complete -->

### Advisory — adversary

# Adversarial review: issue 699 / restarted-resolve-seeded-coverage (round 2)

**Result:** I could not refute the property. One sentence in its header comment is wrong. I re-ran the
patch in a scratch clone (`--cfg madsim`, `wyrd-dst --test custodian`); `target/` was only read.

## Finding

- NEEDS-HUMAN [impl] — **The header gives the wrong reason why the two P3 mutations fail.**
  `crates/dst/tests/custodian.rs:7859-7862` says that taking either pass's `prior` from the scanned
  record means "the move requires a root the store no longer holds". No such commit is ever sent.
  This round's fix starts the chunk at a different offset in each version, so the move is planned at
  the new offset and looked up in the old version. `chunk_at` finds nothing there
  (`crates/core/src/metadata/resolve.rs:1269`, `:1325`), and `repoint_chunk` answers `Conflict` before
  it builds a batch (`crates/custodian/src/reconstruction.rs:1411`,
  `crates/custodian/src/rebalance.rs:705`). **Run:** I counted the pass's placement-rewriting commits
  at the point of failure. It was 0 in every failing run, for both mutations (repair: seeds 6 and 1;
  drain: seed 1). **Fix:** say that the old version does not hold the chunk at the planned offset, so
  the move is never prepared. This is low severity: the test code is right, and only that sentence
  needs to change.

## Attempted, could not refute

- **P3, both mutations.** Repair's `prior` as the scanned record fails both new legs at
  `crates/dst/tests/custodian.rs:8386` (campaign seed 6, walk seed 1). The drain's does the same
  (seed 1 in both legs).
- **Last round's hole is closed.** With `resolve_chunk_map` answering the old `seg:` chunks beside the
  live root, both new legs and the committed-seed replay fail at `:8386`.
- **The root-pin assertion works.** With the root pin dropped from the segmented arm of
  `repoint_chunk`, both new legs fail at `:8241`, "a move requires exactly the root its resolve
  answered from".
- **The other mutants I tried are caught too.** A resolver that skips the settling re-read of the root
  fails at `:8217`. A repair that certifies after losing its race fails at `:8443`.
- **No false red found.** The campaign leg passed on 23,000 seeds. The walk leg reported no failure in
  three sweeps, each cut off at 280 s (about 370 seeds each, estimated from 0.75 s per seed).
- **P2 is reached by the campaign too.** Over 20,000 seeds, 1,455 repairs and 1,746 drains restarted
  and then landed their move, and 5,104 repairs and 5,287 drains lost it.
- **Log order matches store order.** `SimTikvMetadataStore` takes no await between reading or applying
  and returning (`crates/dst/tests/support/mod.rs:367-386`), so the wrapper logs each answer at the
  instant it happened.
- **Existing properties are unchanged.** The only edit to existing test code splits a helper out of
  `rewrites_placement` (`crates/dst/tests/custodian.rs:250-257`), and the new property is appended last
  to the replay list, so it shifts no earlier draw.
- **The corrected rule comments match the code.** `crates/custodian/src/rebalance.rs:346-354` now
  limits "does not certify" to this pass, and `crates/custodian/src/backfill.rs:119-122` claims only
  the precondition.

## Limits of the evidence (no action needed)

- **The committed seeds do not cover a restarted repair.** Of the 8 in `REGRESSION_SEEDS`
  (`crates/dst/tests/custodian.rs:15800`), 4 draw a restarted drain and none a restarted repair, so the
  replay stays green under the repair mutation. The walk leg covers that case on every seed.
- **The C4-verify row's title overstates it.** The row reads "red pre-fix, green post-fix", but
  `gate-logs/C4-verify.log` says `PASS (green-only)`. The brief says to expect this. The evidence that
  the property can fail is P3, which I repeated above.
- **C4-diff-cov is `unverifiable`.** The changed lines under `crates/custodian/src` are all comments,
  so there was nothing to measure.

<!-- pdca:leaf-complete -->

### Advisory — code-review

- No findings on either advisory lens: no introduced correctness bugs or actionable reuse, simplification, or efficiency issues identified. Reviewed the race oracle and write assertions (`crates/dst/tests/custodian.rs:8209`, `crates/dst/tests/custodian.rs:8232`), outcome coverage (`crates/dst/tests/custodian.rs:8532`), and revised maintenance-rule comments (`crates/custodian/src/backfill.rs:119`, `crates/custodian/src/rebalance.rs:346`).

Validation used the frozen gate evidence: C4-ci passed, both new properties passed, and C4-verify passed under madsim with 50 seeds. No independent test or mutation rerun was performed.

<!-- pdca:leaf-complete -->

### Advisory — security-review

Assets: metadata/chunk maps, commit authority, and stored fragments; boundaries: custodian (L4) ↔ metadata and D servers (§14.1–14.2), exercised through tests and comments only.

- **No security findings; no runtime security effect.** Production changes are comments (`crates/custodian/src/backfill.rs:119`, `:288`, `:372`; `crates/custodian/src/rebalance.rs:346`). They preserve the version-conditional maintenance rule. The existing test helper retains the same placement-key predicate (`crates/dst/tests/custodian.rs:250`), and the scripted-test edit only updates coverage references (`crates/custodian/tests/segmented_map_repoint.rs:30`). No mitigation, trust boundary, dependency, or production input/logging path changes; no threat-model update is needed (§14.5 Torn write / half-commit observable, Premature GC, Split-brain custodian, Supply-chain compromise).
- **Abuse-case coverage is strengthened, not weakened.** The added property requires the exact resolved root and placement record (`crates/dst/tests/custodian.rs:8241`), rejects an old-version move landing after replacement (`:8393`), checks unchanged placements and a blocked result on loss (`:8434`), and verifies the destination fragment's integrity (`:8488`). The schedule sweep requires actual restarted resolutions and losing moves for both repair and drain (`:8532`); campaign and regression registration are present (`:15507`, `:15847`). These support §14.5 Torn write / half-commit observable and fragment integrity, and §14.6–14.7 abuse-case testing.

Read-only review against the target's threat model, SECURITY.md, and relevant ADRs. Frozen gate logs report both new properties and existing GC, fencing, atomicity, and corruption tests passing. C4 verification is green-only; diff coverage is unmeasured for the production comment edits. No builds, tests, or mutations were run during this review.
<!-- pdca:leaf-complete -->

### Finding triage — shadow mode, does not route (docs/finding-triage.md)

**Would:** ready-for-accept — only follow-up issues remain.  
**Today's rule (auto-iterate, as `pdca flow` applies it) decides:** rebuild.  
**Success criterion met (model's view):** yes.

| Type | Prio | Finding | Where | Source |
|---|---|---|---|---|
| IMPL | P3 | The property header says the two P3 mutations fail because the move requires a root the store no longer holds, but no such commit is ever sent. | crates/dst/tests/custodian.rs:7859-7862 | check-advisory-adversary |
| IMPL | P3 | The C4 diff-coverage gate is unverifiable because no changed line carries an lcov record. | crates/custodian/src/backfill.rs:119 | C4-diff-cov |

Proposed follow-up issues (IMPL P3):

* Correct the property 27 header: P3 mutations fail because the old version lacks the chunk at the planned offset
* Have run-diff-cov.sh report N/A instead of unverifiable for comment-only production diffs

Notes: Two §6 rows carried from earlier rounds look superseded, and the human can tick them with evidence. \(1\) The 'concurrency-coverage requirement unanswered' row targeted the earlier close-only brief; this brief now adds the seeded property, which the patch delivers. \(2\) The deferred C5 row asked for P3 mutant reds with seeds; the builder, the reviewer and the adversary each reproduced them independently \(repair seed 6/1, drain seed 1, at :8386\), plus the resolver mixed-version mutant. The reviewer's NEEDS-HUMAN validation row only restates the brief's own sign-off note: accepting adopts the rule for all passes and closes #699. Worth a look from the builder's notes: after 'move first', a repair can leave the new version a fragment short with nothing queued; this is a fixture artifact the builder did not check against real writers. Two '#682' deferral comments in reconstruction.rs and rebalance.rs were left out of scope. The committed regression seeds do not cover a restarted repair, but the reach leg does on every seed. The reviewer's independent full CI failed only because the snapshot omitted the advisory-db submodule; the frozen C4-ci is green.

## 6. NEEDS-HUMAN — items the human must clear before sign-off
- [ ] Validation — fitness-to-purpose — Accept generation-pinned writes and no restart bookkeeping for read-only passes as the answer to #699 — closing the issue adopts that maintenance policy beyond the repair/drain cases proved here (`crates/custodian/src/rebalance.rs:346`; `crates/custodian/src/backfill.rs:119`; `brief.md:106`).
- [ ] **The header gives the wrong reason why the two P3 mutations fail.** `crates/dst/tests/custodian.rs:7859-7862` says that taking either pass's `prior` from the scanned record means "the move requires a root the store no longer holds". No such commit is ever sent. This round's fix starts the chunk at a different offset in each version, so the move is planned at the new offset and looked up in the old version. `chunk_at` finds nothing there (`crates/core/src/metadata/resolve.rs:1269`, `:1325`), and `repoint_chunk` answers `Conflict` before it builds a batch (`crates/custodian/src/reconstruction.rs:1411`, `crates/custodian/src/rebalance.rs:705`). **Run:** I counted the pass's placement-rewriting commits at the point of failure. It was 0 in every failing run, for both mutations (repair: seeds 6 and 1; drain: seed 1). **Fix:** say that the old version does not hold the chunk at the planned offset, so the move is never prepared. This is low severity: the test code is right, and only that sentence needs to change.
- [ ] C4 diff coverage: changed lines executed by the patch's tests unverifiable — no changed line carries an lcov record, so diff coverage was not measured
- [ ] C5 surviving mutants on the bundle diff (cargo mutants --in-diff) NEVER RAN — deferred to the settled round, which did not run on this patch; `pdca run <id>` runs it
- [ ] **The closure leaves the thread's explicit concurrency-coverage requirement unanswered.** `brief.md:7-18,27-30` treats the implemented rule and #682's closure as sufficient, with human agreement as the sole success criterion. But `notes.json`, body, “What this issue is asking for,” item 3 says: “If (2) lands as a rule, it is a **concurrent** path and the repo rubric asks it for seeded Tier-0 DST coverage.” At target `e343dac`, restart-to-write behavior is verifiable: `crates/custodian/tests/segmented_map_repoint.rs:1090-1130` and `crates/custodian/tests/segmented_map_evacuate.rs:952-986` assert that the successor is repaired/moved and the retired records remain untouched. These are scripted `#[tokio::test]` cases; the former explicitly distinguishes its interleavings from seeded coverage at lines 24-31. Seeded drain coverage does exist, but `crates/dst/tests/custodian.rs:7152-7163` expressly limits that property to a race inside the move's commit, after its reads; it does not exercise choosing the successor after a restarted resolve. Revise the brief to account for item 3: identify matching seeded coverage and its command, explain why the existing coverage discharges the requirement, or name the remaining follow-up and explicit human disposition. Agreement on the rule alone leaves this requested closure evidence unresolved.
- [ ] C5 Causal adequacy — Confirm both required P3 mutants fail, with seed and assertion output — available logs contain only green runs, while the stale target prevents an independent mutation rerun; oracle sensitivity therefore remains unconfirmed (`brief.md:49`, `gate-logs/C4-verify.log:323`, `reviewer-checks.log:7`).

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
- Iteration delta (if iterating): Auto-iterate (round 2): rebuilding for the implementation-level findings — **The header gives the wrong reason why the two P3 mutations fail.** `crates/dst/tests/custodian.rs:7859-7862` says that taking either pass's `prior` from the scanned record means "the move requires a root the store no longer holds". No such commit is ever sent. This round's fix starts the chunk at a different offset in each version, so the move is planned at the new offset and looked up in the old version. `chunk_at` finds nothing there (`crates/core/src/metadata/resolve.rs:1269`, `:1325`), and `repoint_chunk` answers `Conflict` before it builds a batch (`crates/custodian/src/reconstruction.rs:1411`, `crates/custodian/src/rebalance.rs:705`). **Run:** I counted the pass's placement-rewriting commits at the point of failure. It was 0 in every failing run, for both mutations (repair: seeds 6 and 1; drain: seed 1). **Fix:** say that the old version does not hold the chunk at the planned offset, so the move is never prepared. This is low severity: the test code is right, and only that sentence needs to change.. Deferred, not addressed here: 1 finding(s) that need human judgment, held in deferred-findings.json for the human at handover — not build work
- By / date: auto-iterate / 2026-12-27

## 10. Act candidates (hints for the next Act review)
- Plan advisory: 1 finding(s); brief revised: yes (plan-advisory-*.md)
- (empty is the common case)
