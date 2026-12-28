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
- C5 surviving mutants on the bundle diff (cargo mutants --in-diff): pass —  WARN No mutants were viable: perhaps there is a problem with building in a scratch directory. Look in mutants.out/log/*

## 4. Conformance (Check — stack)
- T1 Structure: none — (no gate configured)
- T2 Shape: none — (no gate configured)
- T3 Runtime: none — (no gate configured)
- T4 batched multi-pass rubric review (3x codex, union, triaged): pass — review-branch: 0 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_699/review-b
- T4 contribution artifacts complete (user-impact opener + tracker id in both): deferred — pr-description.md not drafted yet — the substantive T4 audit of the contribution artifacts runs at publish
- T4 tikv feature compiles (crate + server selection arms): pass —     Finished `dev` profile [unoptimized + debuginfo] target(s) in 14.98s
- T5 Judgment: none — reviewer + human sign-off
- T5 judgment: → see §5.

## 5. Advisory review (artifact-only, decorrelated)
Reviewer ran without build-notes.md. Summary:

No implementation findings: #699 adds seeded repair/drain coverage for resolution restarting onto a newer object version and documents the existing generation rule.

| Item | Verdict | Basis |
|------|---------|-------|
| C1 Spec | PASS | The contract distinguishes all three writer landing orders, requires actual restart reachability and mutation failures, and excludes production changes (brief.md:27; brief.md:78). |
| C2 Reproduction (red pre-fix) | N/A | This is new coverage of existing behavior; removing the patch removes the new tests, so falsifiability comes from the specified P3 mutations (brief.md:49; brief.md:54). |
| C3 Change | PASS | The target matches patch.diff exactly; production executable lines are unchanged and the existing placement predicate keeps its meaning (crates/custodian/src/backfill.rs:119; crates/custodian/src/rebalance.rs:346; crates/dst/tests/custodian.rs:250). |
| C4 Verification (red→green) | PASS | Both required mutations caused assertion failures, then the restored custodian/DST run passed with 50 seeds: 1,065 tests passed, zero failed; the frozen full CI log is also green (review-mutation-repair.log:18; review-mutation-drain.log:18; review-restored.log:1347; gate-logs/C4-ci.log:6601). |
| C5 Causal adequacy | PASS | Incorrect scanned-version planning is detected for both passes; byte-level placement assertions and mandatory restart/win/loss outcomes prevent a vacuous race test, without adding a production guard (crates/dst/tests/custodian.rs:8233; crates/dst/tests/custodian.rs:8387; crates/dst/tests/custodian.rs:8549). |
| T1 Structure | PASS | The production reconciliation seam remains intact; observation forwards to the existing simulated TiKV store and stores evidence per instance, preserving dependency direction and DST isolation (crates/dst/tests/custodian.rs:8072; crates/dst/tests/custodian.rs:8123; crates/dst/tests/custodian.rs:8185). |
| T2 Shape | PASS | Campaign registration and committed-seed replay follow the existing harness; formatting, clippy and spelling checks independently pass (crates/dst/tests/custodian.rs:15508; crates/dst/tests/custodian.rs:15848; review-clippy.log:211). |
| T3 Runtime | PASS | The test uses one manual clock for maintenance writes and D-server deadlines, finite writer retries, and a bounded schedule sweep; both new tests pass over 50 seeds in 38.13 seconds (crates/dst/tests/custodian.rs:8272; crates/dst/tests/custodian.rs:8335; crates/dst/tests/custodian.rs:8533; review-green.log:259). |
| T4 Contribution | N/A | The contribution-artifact audit is deferred because the PR description is drafted after Check; its substantive verdict is owed at publish, not to a human waiver here (gate-logs/T4-contribution.log:10). |
| T5 Judgment | PASS | The earlier findings are addressed: version offsets differ, the mutation explanation correctly describes failure before commit preparation, and the universal rule no longer implies backfill must block after a lost CAS (crates/dst/tests/custodian.rs:7859; crates/dst/tests/custodian.rs:7875; crates/custodian/src/rebalance.rs:346; crates/custodian/src/backfill.rs:280). |
| Validation — fitness-to-purpose | NEEDS-HUMAN | Accept the documented generation rule and this coverage as sufficient to close #699 for all maintenance passes — repair/drain are exercised, while closure also endorses the read-only and backfill policy (brief.md:106; crates/custodian/src/rebalance.rs:349; crates/custodian/src/backfill.rs:119). |

Source citations resolve against `$PDCA_TARGET` (`target/` in this sandbox). Its base is the supplied e343dac snapshot, its final diff is byte-identical to `patch.diff`, and there is no stale-target caveat. All temporary production mutations were restored.

The required negative evidence is independently reproduced, and the restored implementation is green:

- Repair: replacing `Object::prior` with the scanned record makes the random campaign fail at seed 6, with a restarted resolve answering the new version but the pass returning `Blocked`; the schedule sweep also fails at seed 1 (review-mutation-repair.log:18; review-mutation-repair.log:26).
- Drain: replacing `EvacObject::prior` with the scanned record makes both legs fail at seed 1 for the same violated assertion (review-mutation-drain.log:18; review-mutation-drain.log:26). The now-unused resolved-record binding was renamed `_prior` solely for this temporary mutation, so a denied-unused warning did not substitute for a runtime failure.
- Restored command: `RUSTFLAGS='--cfg madsim' MADSIM_TEST_SEED=1 MADSIM_TEST_NUM=50 cargo test --offline --locked -p wyrd-custodian -p wyrd-dst`, run in the target with build and temporary directories inside this sandbox. It exited 0: 1,065 passed, zero failed, three existing ignored tests. Both new properties and the committed replay pass (review-restored.log:1288; review-restored.log:1340; review-restored.log:1341).
- Independent validators also passed: `cargo fmt --all -- --check`, madsim `cargo clippy --offline --locked -p wyrd-dst --test custodian`, `typos`, documentation lint, `xtask statics`, and conformance's five valid/six invalid vectors (review-clippy.log:211; review-doclint.log:1; review-statics.log:3; review-conformance.log:1).

The frozen gates support their recorded outcomes, with these evidence limits:

- **C4-ci — PASS:** captured output includes formatting, clippy/build/tests, dependency checks, conformance, statics and the DST campaign, ending in success (gate-logs/C4-ci.log:30; gate-logs/C4-ci.log:5875; gate-logs/C4-ci.log:6509; gate-logs/C4-ci.log:6601). The instance-scoped wrapper was adjudicated from this log; the independent checks above are additional evidence.
- **C4-verify — PASS, green-only:** the log explicitly enables madsim/50 seeds and explicitly disclaims an isolated pre-fix red. It does not prove a revert-based red→green; the independently reproduced P3 mutations supply the negative evidence appropriate to this brief (gate-logs/C4-verify.log:10; gate-logs/C4-verify.log:323).
- **C4-diff-cov — N/A for executable production coverage:** the logged measurement is unverifiable, not a coverage percentage. All 22 unscored production additions are comments, confirmed against the target; the log separately shows the new DST tests running (gate-logs/C4-diff-cov.log:1329; gate-logs/C4-diff-cov.log:1475).
- **C5-mutants — pending in the bundle:** no settled-round result is claimed (check-gates.json:69). Independent `cargo mutants --in-diff` found one candidate, replacing backfill with `Ok(Default::default())`. It is unviable because `Reconciled` does not implement `Default`, even with lints capped; this supplies no killed-mutant evidence and is not a patch defect (review-mutants-capped.log:2; pdca-reviewer-699-mutants-capped/mutants.out/log/crates__custodian__src__backfill.rs_line_124_col_5.log:556). The two required, compilable P3 mutations were caught as documented above.
- **T4 review / TiKV compilation — PASS from logs:** all three review passes report no findings, and both requested feature builds finish successfully (gate-logs/T4-batch-review.log:10; gate-logs/host-tikv.log:114; gate-logs/host-tikv.log:213). **T4 contribution — N/A:** publish must perform the deferred audit (gate-logs/T4-contribution.log:10).

Prior art was checked by all four affected paths against merged history through the base and closed/unmerged PR text. The histories contain 56, 7, 22 and 7 commits respectively; the rejected-work searches found only #647, whose maintainer closed the broad production change for size. The relevant merged work is #850's scripted repair coverage and #884's commit-race DST coverage, so this patch fills a distinct restart window (review-prior-art.log:4; review-prior-art.log:66; review-prior-art.log:79; review-prior-art.log:107; review-prior-art.log:120). The rejected PR's disposition is recorded at https://github.com/getwyrd/wyrd/pull/647#issuecomment-5137104571. Indexed-text searches are not an exhaustive changed-file index; no conflicting rejected restart-coverage approach was found.

No external service is required by the brief, and the specified simulator exercised the forbidden failures rather than excluding them by fixture construction. This test/comment-only change does not warrant a new Tier-1 disk-fault or Tier-2 kill/reconstruct campaign. The remaining decision is the fitness-to-purpose acceptance stated in the table; this review is advisory and does not gate acceptance.

<!-- pdca:leaf-complete -->

### Advisory — adversary

# Adversarial review: issue 699, restarted-resolve-seeded-coverage (round 3)

**Verdict: I tried to refute the property and could not.** One low-severity stale comment needs a scope decision (first bullet).
I ran everything below in a scratch copy of `$PDCA_TARGET`, under `--cfg madsim`. Each source mutation was applied alone and then undone.

## Needs a decision

- NEEDS-HUMAN [human] — **The patch adds the property that a production comment still says is missing.** `crates/custodian/src/reconstruction.rs:1379-1381` says "deferred: #682 — the seeded Tier-0 DST property for this move (repoint versus supersede); until it lands, its interleavings are scripted". Property 27 (`crates/dst/tests/custodian.rs:7835`) is that property for the repair move, so the comment becomes false when this merges. The brief also says #682 is closed, so nothing would prompt anyone to clear it. The drain's twin at `crates/custodian/src/rebalance.rs:725-727` goes stale in part (its "and a supersede"). The patch corrects the same claim in `crates/custodian/tests/segmented_map_repoint.rs:30-33`. This is tagged `[human]` because the brief's Scope lists the comments to edit and names neither of these two. Either allow a comment-only edit to both, or accept them as they are. No behaviour is affected, and I would not hold the patch for it.

## Refutation attempts that failed

- **P3, repair.** With `Object::prior` taken from the scanned `record` (`crates/custodian/src/reconstruction.rs:849`), both new legs go red at `crates/dst/tests/custodian.rs:8387`: the campaign at seed 6, the walk at seed 1.
- **P3, drain.** With `EvacObject::prior` taken from the scanned `record` (`crates/custodian/src/rebalance.rs:491`), both legs go red at `:8387`, at seed 1.
- **Round 1's gap (new root, old chunks) is closed.** I changed `resolve_chunk_map` (`crates/core/src/metadata/resolve.rs`) to return the old version's chunks beside the live root. Both legs and `committed_regression_seeds_stay_green` go red.
- **Round 2's wording fix is accurate.** The header at `crates/dst/tests/custodian.rs:7859-7866` says the mis-planned move "prepares no commit". Under all three mutations above, the failure is the "move lands" assertion at `:8387`, not the root-pin assertion at `:8242`. The pin assertion runs first and would have fired if a commit requiring the wrong root had been sent.
- **Other defects the property should catch, and does.** Each of these turned both legs red:
  - removing the root pin from `repoint_chunk` (`crates/core/src/metadata/resolve.rs:1212`), caught at `:8242`;
  - letting the drain certify after a lost move (`crates/custodian/src/rebalance.rs:563`), caught at `:8444`;
  - letting repair certify after a lost move (`crates/custodian/src/reconstruction.rs:501`), caught at `:8444`;
  - removing the resolver's final root re-read in `read_segments`, caught at `:8218`.
- **P2 is not met by luck.** I printed the outcome of every step for 60 seeds. Every walk had 3 to 6 landings where the resolve restarted and the move landed, and at least 16 where the move lost. The outcomes at the boundaries vary by seed, so the ties described at `:7884-7889` do occur.
- **I found no flaky seed.** On the unmodified patch, 40,000 further campaign seeds and 360 further walk seeds all passed. That exercises the writer's retry limit (`:7892`) and the "lost only to a lock" assertion (`:8373`).
- **No production behaviour changes.** Every changed line under `crates/custodian` is a comment. The `rewrites_placement` refactor (`crates/dst/tests/custodian.rs:250`) is equivalent. The new property runs last for each regression seed, so existing properties draw the same values as before.
- **The rule in the comments matches the code.** I checked `crates/custodian/src/backfill.rs:119-122` and `crates/custodian/src/rebalance.rs:346-354` against each custodian pass that calls `resolve_chunk_map`. "Does not certify" is now limited to the drain, as round 1 asked.

## Reading the gates

- **`C4-verify` is not evidence of a red.** Its row is titled "red pre-fix, green post-fix", but its log says `PASS (green-only)`. The brief predicted this. The red evidence is P3, which I reproduced above.
- **`C4-diff-cov` "unverifiable" is harmless here.** The only production lines changed are comments, so there was nothing to measure.
- **`C5-mutants` is still pending.** I did not run a sweep, because the diff has no production code to mutate.

<!-- pdca:leaf-complete -->

### Advisory — code-review

- Correctness: no introduced defects found. The race oracle checks observed resolution, exact root preconditions, placement contents, retry behavior, and fragment integrity (`crates/dst/tests/custodian.rs:8210`, `crates/dst/tests/custodian.rs:8233`, `crates/dst/tests/custodian.rs:8378`). The revised comments match the implementation (`crates/custodian/src/rebalance.rs:346`).
- Reuse, simplification, and efficiency: no actionable findings. The placement-key predicate is shared without changing existing behavior (`crates/dst/tests/custodian.rs:250`); the recording wrapper preserves the simulated store's calls and scheduling (`crates/dst/tests/custodian.rs:8123`).

Validation relied on the frozen gate evidence: C4-ci and green-only C4-verify passed, including both new DST tests. No local builds or mutation tests were run. Diff coverage was unmeasured; the production changes are comments.

<!-- pdca:leaf-complete -->

### Advisory — security-review

Assets: metadata/chunk maps, commit point, bulk fragments, and coordination/fencing state (§14.1); boundaries: custodian ↔ zonal metadata/coordination and D servers (§14.2), exercised through tests and comments only.

No security findings. This diff has no production security effect and requires no threat-model update.

- `crates/custodian/src/backfill.rs:119`, `crates/custodian/src/rebalance.rs:346`, and `crates/custodian/tests/segmented_map_repoint.rs:30`: comment-only changes describe existing generation-conditioned writes and point to additional coverage. They change no commit, reclamation, fencing, validation, or logging behavior (§14.5 Torn write / half-commit observable; Premature GC; Split-brain custodian).
- `crates/dst/tests/custodian.rs:250` preserves the existing placement-write predicate. The added assertions require the resolved root and exact placement record (`:8233`), reject a stale move landing after replacement (`:8394`), require a losing pass to remain blocked (`:8440`), and verify destination-fragment integrity (`:8489`). The schedule sweep requires actual restart and conflict outcomes for both passes (`:8533`); existing abuse-case assertions remain intact (§14.5 Torn write / half-commit observable; Silent bit rot / fragment corruption; §14.6–§14.7).

Read-only review; no builds or tests run. Frozen C4-ci evidence records both new campaigns and committed regression seeds passing. C4-verify is green-only; diff coverage is unmeasured. No dependencies, features, build scripts, or CI workflows change.
<!-- pdca:leaf-complete -->

### Finding triage — shadow mode, does not route (docs/finding-triage.md)

**Would:** ready-for-accept — only follow-up issues remain.  
**Today's rule (auto-iterate, as `pdca flow` applies it) decides:** stop-for-human.  
**Success criterion met (model's view):** yes.

| Type | Prio | Finding | Where | Source |
|---|---|---|---|---|
| IMPL | P3 | Two production comments still defer the seeded property for the repoint/supersede move to #682, which this patch's property 27 now partly supplies, so they go stale on merge. | crates/custodian/src/reconstruction.rs:1379-1381 | check-advisory-adversary |
| IMPL | P3 | The C4 diff-coverage gate could not run: no changed line carries an lcov record, so diff coverage was not measured. | — | C4-diff-cov |

Proposed follow-up issues (IMPL P3):

* Update stale 'deferred: #682' comments in reconstruction.rs:1379 and rebalance.rs:725 to cite DST property 27
* Make C4-diff-cov report N/A instead of unverifiable when the only production changes are comments

Notes: Gating gates are green: C4-ci, T4 batch review with three clean passes, and the TiKV build. Two §6 rows carried from earlier rounds now look answered by this patch, but the human still has to tick them. \(1\) The 'concurrency-coverage requirement unanswered' row was raised against the close-only brief, and property 27 is now exactly the seeded Tier-0 coverage it asked for. \(2\) The C5 row deferred in an earlier round asked for P3 mutant evidence. The reviewer and the adversary each reproduced both mutations red against a non-stale target, with seeds and assertion output, and the reviewer recorded no stale-target caveat. C5-mutants found no viable mutant, which is expected because the diff has no executable production code. C4-verify is green-only by design. Sign-off also accepts the rule for all passes, including read-only passes and backfill, as the brief states. Build-notes flag something worth a look: after 'move first', a repair can leave the new version short a fragment with nothing queued. That follows from the fixture the brief asks for, but nobody has checked whether a real writer can cause it.

## 6. NEEDS-HUMAN — items the human must clear before sign-off
- [x] Validation — fitness-to-purpose — Accept the documented generation rule and this coverage as sufficient to close #699 for all maintenance passes — repair/drain are exercised, while closure also endorses the read-only and backfill policy (brief.md:106; crates/custodian/src/rebalance.rs:349; crates/custodian/src/backfill.rs:119).
- [x] **The patch adds the property that a production comment still says is missing.** `crates/custodian/src/reconstruction.rs:1379-1381` says "deferred: #682 — the seeded Tier-0 DST property for this move (repoint versus supersede); until it lands, its interleavings are scripted". Property 27 (`crates/dst/tests/custodian.rs:7835`) is that property for the repair move, so the comment becomes false when this merges. The brief also says #682 is closed, so nothing would prompt anyone to clear it. The drain's twin at `crates/custodian/src/rebalance.rs:725-727` goes stale in part (its "and a supersede"). The patch corrects the same claim in `crates/custodian/tests/segmented_map_repoint.rs:30-33`. This is tagged `[human]` because the brief's Scope lists the comments to edit and names neither of these two. Either allow a comment-only edit to both, or accept them as they are. No behaviour is affected, and I would not hold the patch for it.
- [x] C4 diff coverage: changed lines executed by the patch's tests unverifiable — no changed line carries an lcov record, so diff coverage was not measured
- [x] **The closure leaves the thread's explicit concurrency-coverage requirement unanswered.** `brief.md:7-18,27-30` treats the implemented rule and #682's closure as sufficient, with human agreement as the sole success criterion. But `notes.json`, body, “What this issue is asking for,” item 3 says: “If (2) lands as a rule, it is a **concurrent** path and the repo rubric asks it for seeded Tier-0 DST coverage.” At target `e343dac`, restart-to-write behavior is verifiable: `crates/custodian/tests/segmented_map_repoint.rs:1090-1130` and `crates/custodian/tests/segmented_map_evacuate.rs:952-986` assert that the successor is repaired/moved and the retired records remain untouched. These are scripted `#[tokio::test]` cases; the former explicitly distinguishes its interleavings from seeded coverage at lines 24-31. Seeded drain coverage does exist, but `crates/dst/tests/custodian.rs:7152-7163` expressly limits that property to a race inside the move's commit, after its reads; it does not exercise choosing the successor after a restarted resolve. Revise the brief to account for item 3: identify matching seeded coverage and its command, explain why the existing coverage discharges the requirement, or name the remaining follow-up and explicit human disposition. Agreement on the rule alone leaves this requested closure evidence unresolved.
- [x] C5 Causal adequacy — Confirm both required P3 mutants fail, with seed and assertion output — available logs contain only green runs, while the stale target prevents an independent mutation rerun; oracle sensitivity therefore remains unconfirmed (`brief.md:49`, `gate-logs/C4-verify.log:323`, `reviewer-checks.log:7`).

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
- By / date: Eduard Ralph / 2026-12-27

## 10. Act candidates (hints for the next Act review)
- Plan advisory: 1 finding(s); brief revised: yes (plan-advisory-*.md)
- (empty is the common case)
- Follow-up (comments): `crates/custodian/src/reconstruction.rs:1379` and `crates/custodian/src/rebalance.rs:725` still defer the seeded move property to closed #682; point them at DST properties 19 and 27. The `0016:2452-2471` line references across `crates/` are also out of date (decision 7(h) is now at `:2637`).
