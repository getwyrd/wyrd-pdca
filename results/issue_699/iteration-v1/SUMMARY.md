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
- T4 tikv feature compiles (crate + server selection arms): pass —     Finished `dev` profile [unoptimized + debuginfo] target(s) in 14.94s
- T5 Judgment: none — reviewer + human sign-off
- T5 judgment: → see §5.

## 5. Advisory review (artifact-only, decorrelated)
Reviewer ran without build-notes.md. Summary:

Review #699: add seeded coverage for repair/drain writes after a restarted chunk-map resolve; no implementation defect found, with mutation-red evidence and fitness-to-purpose still requiring human confirmation.

| Item | Verdict | Basis |
|------|---------|-------|
| C1 Spec | PASS | The coverage obligation is falsifiable: both writing passes must preserve the resolved version, demonstrate restart reachability, and reject the specified mutants; production changes are excluded (`brief.md:27`, `brief.md:45`, `brief.md:49`, `brief.md:84`). |
| C2 Reproduction (red pre-fix) | N/A | This is new coverage of existing behavior, so reverting the tests cannot demonstrate a behavioral fix; failure sensitivity belongs to P3 (`brief.md:54`, `brief.md:87`). |
| C3 Change | PASS | The patch stays within the authorized test-and-comment scope; production edits contain only comments, and existing property assertions are preserved (`patch.diff:1`, `patch.diff:88`, `reviewer-checks.log:12`, `reviewer-checks.log:15`). |
| C4 Verification (red→green) | PASS | Frozen evidence establishes the declared green-only verification: CI passes, both new properties execute, and regression replay passes; this does not establish mutation-red results (`gate-logs/C4-ci.log:6452`, `gate-logs/C4-ci.log:6502`, `gate-logs/C4-ci.log:6601`, `gate-logs/C4-verify.log:323`). |
| C5 Causal adequacy | NEEDS-HUMAN | Confirm both required P3 mutants fail, with seed and assertion output — available logs contain only green runs, while the stale target prevents an independent mutation rerun; oracle sensitivity therefore remains unconfirmed (`brief.md:49`, `gate-logs/C4-verify.log:323`, `reviewer-checks.log:7`). |
| T1 Structure | PASS | Instance-owned recording state preserves the simulated store's asynchronous seam, and both passes enter through production reconciliation without adding production dependencies (`patch.diff:342`, `patch.diff:390`, `patch.diff:431`). |
| T2 Shape | PASS | The existing test file, campaign registration, and committed-seed replay match repository practice; all four exact patched files pass an independent Rust 1.96 / edition-2021 formatting check (`patch.diff:833`, `patch.diff:852`, `reviewer-checks.log:11`, `reviewer-checks.log:19`). |
| T3 Runtime | PASS | The logged run exercises both passes across restart, loss, and earlier-move outcomes; assertions also check exact placements, second-pass progress, and fragment integrity, with one shared manual clock (`patch.diff:540`, `patch.diff:697`, `patch.diff:717`, `patch.diff:745`, `patch.diff:793`, `gate-logs/C4-ci.log:6503`). |
| T4 Contribution | N/A | Commit/PR artifacts are intentionally undrafted; their substantive contribution audit must rerun at publish, so this deferred check needs no human clearance (`gate-logs/T4-contribution.log:10`). |
| T5 Judgment | PASS | No scope expansion, capability guard, or conflicting rejected approach was found; merged history and all 28 closed/unmerged PR file lists were checked against every affected path (`brief.md:78`, `prior-art.log:43`). |
| Validation — fitness-to-purpose | NEEDS-HUMAN | Accept the documented maintenance rule as the answer for all passes and decide whether this seeded coverage suffices to close #699 — automated assertions cannot make that product/scope decision (`brief.md:106`). |

The mutation-evidence gap is the remaining technical decision. The property checks exact root preconditions and full placement contents, and its landing sweep requires every outcome for each repair/drain, successor-shape, and deletion combination (`patch.diff:502`, `patch.diff:682`, `patch.diff:793`). No implementation defect was identified, so C5 is not tagged `[impl]`. The builder's notes were deliberately withheld and were not read; their absence does not establish that the builder omitted P3. To discharge C5 on the matching base, independently change each pass's prior record to the scanned record, run `RUSTFLAGS='--cfg madsim' MADSIM_TEST_NUM=50 cargo test -p wyrd-dst --test custodian a_move_ -- --nocapture`, capture each mutation's failing seed/assertion, restore it, and confirm the same command passes.

The supplied target is stale, not a failing patch. `$PDCA_TARGET` is a clean shared worktree at `c3ef83fc02f2293c83def7502d4111428f38cec5`, rather than the described disposable copy with the patch applied. It lacks `MetadataStore::get_many` and the property-26 replay context already present in this patch's baseline. The read-only applicability check consequently fails on that replay hunk. No stash, patch, build, or mutation was performed there. The exact four baseline blobs were available through the target's object database: applying the patch to them in cwd scratch reproduced every advertised post-patch blob hash and passed formatting. These checks do not substitute for compilation or mutation execution (`reviewer-checks.log:2`, `reviewer-checks.log:7`, `reviewer-checks.log:10`). Affected source citations therefore use `patch.diff`.

The frozen gates support green execution, with explicit limits. CI records 76 passing custodian DST tests and one pre-existing ignored test (`gate-logs/C4-ci.log:6509`); the verification wrapper explicitly ran with `--cfg madsim` and `MADSIM_TEST_NUM=50` and reports green-only (`gate-logs/C4-verify.log:10`, `gate-logs/C4-verify.log:323`). Diff coverage is **N/A for the changed production comments**: the tool reports an unmeasured result for 20 non-executable comment lines, not measured execution coverage (`gate-logs/C4-diff-cov.log:1469`; comment-only scope independently checked). The mutation scanner is pending the settled round, not a completed mutation test (`check-gates.json:70`). The batch-review log records three clean reviews, and the TiKV-feature log records successful compilation checks (`gate-logs/T4-batch-review.log:10`, `gate-logs/host-tikv.log:213`). These are log-based adjudications; the instance-scoped wrappers were not rerun from the stale target.

Prior-art review found no conflicting rejection. Of all closed/unmerged PRs, only #647 and #336 touch the affected paths. [#647 was closed because the broad feature needed splitting](https://github.com/getwyrd/wyrd/pull/647#issuecomment-5137104571); this patch is limited to coverage and comments. [#336 was withdrawn as duplicate ADR-0035 work](https://github.com/getwyrd/wyrd/pull/336#issuecomment-4826535816); this patch uses the existing campaign macro and instance state. The merged repair/drain slices are present in target history (`prior-art.log:43`). The brief lists no external dependencies, and the logged compilation and simulation exercise the requested model; no real-service result is claimed (`brief.md:89`, `brief.md:91`).

<!-- pdca:leaf-complete -->

### Advisory — adversary

# Adversarial review: issue 699

Not refuted on its main claim: P3 reproduces for both passes, and no seed failed spuriously. Two
defects found, both fixable by iterating.

Line numbers are for the patched tree: `patch.diff` applied to `e343dac`, the brief's base. See the
last note about `$PDCA_TARGET`.

## Findings

- NEEDS-HUMAN [impl] — **The property cannot tell which version the chunks were planned from.**
  `crates/dst/tests/custodian.rs:8280-8283` builds both versions from the same `chunk`, behind the
  same one-byte sibling (`:7948-7953`). Their chunk lists are therefore identical, offset included.
  The property catches "old root required, new chunks", which is P3. It does not catch the reverse,
  "new root required, old chunks", although the brief's invariant and the header at `:7839-7841` say
  the two always come from the same version.
  **Failing case, run:** I changed `resolve_chunk_map` (`crates/core/src/metadata/resolve.rs:488`) so
  that a complete read of the old `seg:` records is returned with the live root's record. All three
  new or extended legs stayed green over 50 seeds, and so did `segmented_map_repoint` and
  `segmented_map_evacuate`. Only core's `segmented_map_resolution` went red.
  **Fix, also run:** give the new version a different chunk offset. I used `len: version - 1` for the
  sibling at `:7951`. Both new legs then go red under that mutation and stay green on the real code.
  The brief's "same chunk on the same servers" still holds.

- NEEDS-HUMAN [impl] — **The rule is stated wrongly in the comment that answers the issue.**
  `crates/custodian/src/rebalance.rs:349-351` says a lost CAS means "the pass does not certify, and
  the next one plans on the newer generation. That is the rule for every maintenance pass that writes
  a chunk map (#699)". Backfill writes a chunk map and does certify after losing its CAS:
  `crates/custodian/src/backfill.rs:293` only emits the conflict, and the pass can then answer
  `Satisfied` (`:310`). `crates/custodian/tests/backfill.rs:298-303` pins that answer, and
  `backfill.rs:280-286` explains it as deliberate. The brief's rule covers only what the write is
  conditioned on, as the patch's own wording at `backfill.rs:119-122` does. Limit "does not certify"
  to the drain and repair, and apply "every maintenance pass" to the precondition alone.

## Smaller points (no decision needed; fold in if the file is reopened)

- `crates/dst/tests/custodian.rs:8467` says "However the race went, a placement names server 3 by
  now". That is false when the move landed on the old version and the writer then deleted that `seg:`
  record (`MovedOld` with `reclaimed: Some(1)`): `expected` removes the only record naming server 3
  for the chunk (`:8410-8412`). The assertion itself is sound; the comment and its failure message
  are not.
- The committed replay seeds never restart a repair. All four of their restarts are drains, and
  `committed_regression_seeds_stay_green` stays green under the repair mutation. The walk covers that
  case on every run, so this is not a coverage hole.
- The `C4-verify` "red->green" pass is green-only, as its log and the brief both say. The red
  evidence is P3, repeated below.

## Attempted and could not refute

- **P3, both mutations.** With repair's `Object::prior` or the drain's `EvacObject::prior` taken from
  the scanned `record`, the seeded leg and the walk both fail at `:8372` ("the resolve answered from
  the new version, so the move lands on it in this pass; the pass answered Blocked (restarted:
  true ...)").
- **P2, reachability.** In the one walk I logged, each of the eight pass/shape/deletion combinations
  had 4 to 6 landings that restarted and moved, and 16 or 17 that lost. The walk's own assertion
  fails if any of the four outcomes is missing.
- **Flakiness.** 10,000 seeds of the seeded leg and 600 seeds of the walk, no failure.
- **Production path.** Both passes run through the real `reconcile_step`, over
  `SimTikvMetadataStore`, against a separate writer task. Outcomes are judged from the store's
  recorded answers.
- **Scope.** The edits in `crates/custodian/src` are comments only, and no `deferred: #699` remains.

## Note on grounding

- `$PDCA_TARGET` is checked out at `c3ef83f`, not the brief's `e343dac`, and `patch.diff` does not
  apply there (`crates/dst/tests/custodian.rs:15100`). I used a scratch clone of the target at
  `e343dac`, where it applies cleanly. The gate logs show the gates ran in a different worktree,
  `wyrd.pdca-wt-l0`. This is a harness setup point, not a defect in the patch.

<!-- pdca:leaf-complete -->

### Advisory — code-review

No findings on either advisory lens: no introduced correctness bugs or actionable reuse, simplification, or efficiency issues identified in the supplied diff.

Reviewed the additions against the read-only `$PDCA_TARGET` dependencies and frozen gate evidence. `gate-logs/C4-ci.log` records both new campaign tests and the regression replay passing; `C4-verify` is green-only. The target checkout does not contain the new property, so its additions were reviewed from `patch.diff`; no tests were re-run.

<!-- pdca:leaf-complete -->

### Advisory — security-review

Assets/boundaries: metadata and chunk-map integrity, commit authority, stored fragments and custodian fencing; custodian ↔ zonal metadata/coordination and D-server boundaries (§14.1–§14.2), exercised through comments and tests only.

- No security findings; this diff has no production security effect. The comment changes at `crates/custodian/src/backfill.rs:113` and `crates/custodian/src/rebalance.rs:346` describe the existing version-conditioned maintenance rule. The helper extraction at `crates/dst/tests/custodian.rs:242` preserves the placement-write predicate exactly. Added race coverage asserts exact root-byte preconditions, placement contents, blocked outcomes after conflicts, intact destination fragments, and witnessed restarts for both repair and drain. These strengthen evidence for §14.5 “Torn write / half-commit observable” and “Silent bit rot / fragment corruption,” consistent with §14.6–§14.7; no mitigation or trust boundary changes require a threat-model update.
- Existing abuse-case assertions remain intact, including stale-leader rejection at `crates/dst/tests/custodian.rs:1156` and refusal to reclaim on incomplete references at `crates/dst/tests/custodian.rs:2024` (§14.5 “Split-brain custodian” and “Premature GC”; §14.7). No diff-introduced missing abuse-case test identified.

Reading review only; no builds or tests run. Source citations identify existing target anchors; additions were reviewed in `patch.diff`. Frozen gate evidence records passing CI, green-only madsim verification, both added tests and regression replay. Line-level diff coverage was not measured.
<!-- pdca:leaf-complete -->

### Finding triage — shadow mode, does not route (docs/finding-triage.md)

**Would:** rebuild — 2 IMPL P0-P2 finding\(s\).  
**Today's rule (auto-iterate, as `pdca flow` applies it) decides:** rebuild.  
**Success criterion met (model's view):** yes.

| Type | Prio | Finding | Where | Source |
|---|---|---|---|---|
| IMPL | P2 | Property 27 builds the old and new versions from identical chunk lists, so it cannot detect a write that requires the new root while using the old version's chunks. | crates/dst/tests/custodian.rs:8280-8283 | advisory adversary |
| IMPL | P2 | The #699 comment in rebalance.rs says every maintenance pass that writes a chunk map does not certify after a lost CAS, but backfill deliberately certifies after losing its CAS. | crates/custodian/src/rebalance.rs:349-351 | advisory adversary |
| IMPL | P3 | The C4 diff-coverage gate could not measure anything because no changed line carries an lcov record. | — | C4-diff-cov |
| IMPL | P3 | A comment and its failure message say a placement names server 3 'however the race went', which is false for MovedOld when the writer deleted that seg: record. | crates/dst/tests/custodian.rs:8467 | advisory adversary |
| IMPL | P3 | Two comments still defer a seeded property for these moves to #682, although property 27 now covers part of it. | crates/custodian/src/reconstruction.rs:1379 | build-notes |
| IMPL | P3 | After 'move first', a repair can leave the new version one fragment short with nothing queued, because the writer published the pre-move placement. | — | build-notes |

Proposed follow-up issues (IMPL P3):

* run-diff-cov: report N/A instead of unverifiable for comment-only production diffs
* Fix property 27 comment/message about server 3 in the MovedOld reclaimed case
* Update remaining deferred: #682 comments in reconstruction.rs and rebalance.rs to point at properties 19/27
* Investigate whether a writer republishing a pre-move placement can leave a repaired chunk under-replicated with no obligation queued

Notes: The reviewer's C5 NEEDS-HUMAN row \(P3 mutants unconfirmed\) is left out because the evidence exists. build-notes.md records both mutations turning P1 red, with seeds and panic output, and the adversary independently reproduced both reds at :8372. The reviewer did not read the build notes and only had a stale target. The open-items HUMAN row about item 3's seeded-coverage requirement is also left out: it cites an earlier close-only version of the brief, and the current brief and patch add exactly that seeded property. The human may still wish to tick both rows at sign-off. $PDCA\_TARGET was at c3ef83f rather than e343dac, so reviewers could not rerun anything there; this is a harness setup issue to fix separately. Accepting also accepts the rule as the answer to #699 for all passes, so the rebalance.rs comment wording matters before sign-off.

## 6. NEEDS-HUMAN — items the human must clear before sign-off
- [ ] C5 Causal adequacy — Confirm both required P3 mutants fail, with seed and assertion output — available logs contain only green runs, while the stale target prevents an independent mutation rerun; oracle sensitivity therefore remains unconfirmed (`brief.md:49`, `gate-logs/C4-verify.log:323`, `reviewer-checks.log:7`).
- [ ] Validation — fitness-to-purpose — Accept the documented maintenance rule as the answer for all passes and decide whether this seeded coverage suffices to close #699 — automated assertions cannot make that product/scope decision (`brief.md:106`).
- [ ] **The property cannot tell which version the chunks were planned from.** `crates/dst/tests/custodian.rs:8280-8283` builds both versions from the same `chunk`, behind the same one-byte sibling (`:7948-7953`). Their chunk lists are therefore identical, offset included. The property catches "old root required, new chunks", which is P3. It does not catch the reverse, "new root required, old chunks", although the brief's invariant and the header at `:7839-7841` say the two always come from the same version. **Failing case, run:** I changed `resolve_chunk_map` (`crates/core/src/metadata/resolve.rs:488`) so that a complete read of the old `seg:` records is returned with the live root's record. All three new or extended legs stayed green over 50 seeds, and so did `segmented_map_repoint` and `segmented_map_evacuate`. Only core's `segmented_map_resolution` went red. **Fix, also run:** give the new version a different chunk offset. I used `len: version - 1` for the sibling at `:7951`. Both new legs then go red under that mutation and stay green on the real code. The brief's "same chunk on the same servers" still holds.
- [ ] **The rule is stated wrongly in the comment that answers the issue.** `crates/custodian/src/rebalance.rs:349-351` says a lost CAS means "the pass does not certify, and the next one plans on the newer generation. That is the rule for every maintenance pass that writes a chunk map (#699)". Backfill writes a chunk map and does certify after losing its CAS: `crates/custodian/src/backfill.rs:293` only emits the conflict, and the pass can then answer `Satisfied` (`:310`). `crates/custodian/tests/backfill.rs:298-303` pins that answer, and `backfill.rs:280-286` explains it as deliberate. The brief's rule covers only what the write is conditioned on, as the patch's own wording at `backfill.rs:119-122` does. Limit "does not certify" to the drain and repair, and apply "every maintenance pass" to the precondition alone.
- [ ] C4 diff coverage: changed lines executed by the patch's tests unverifiable — no changed line carries an lcov record, so diff coverage was not measured
- [ ] C5 surviving mutants on the bundle diff (cargo mutants --in-diff) NEVER RAN — deferred to the settled round, which did not run on this patch; `pdca run <id>` runs it
- [ ] **The closure leaves the thread's explicit concurrency-coverage requirement unanswered.** `brief.md:7-18,27-30` treats the implemented rule and #682's closure as sufficient, with human agreement as the sole success criterion. But `notes.json`, body, “What this issue is asking for,” item 3 says: “If (2) lands as a rule, it is a **concurrent** path and the repo rubric asks it for seeded Tier-0 DST coverage.” At target `e343dac`, restart-to-write behavior is verifiable: `crates/custodian/tests/segmented_map_repoint.rs:1090-1130` and `crates/custodian/tests/segmented_map_evacuate.rs:952-986` assert that the successor is repaired/moved and the retired records remain untouched. These are scripted `#[tokio::test]` cases; the former explicitly distinguishes its interleavings from seeded coverage at lines 24-31. Seeded drain coverage does exist, but `crates/dst/tests/custodian.rs:7152-7163` expressly limits that property to a race inside the move's commit, after its reads; it does not exercise choosing the successor after a restarted resolve. Revise the brief to account for item 3: identify matching seeded coverage and its command, explain why the existing coverage discharges the requirement, or name the remaining follow-up and explicit human disposition. Agreement on the rule alone leaves this requested closure evidence unresolved.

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
- Iteration delta (if iterating): Auto-iterate (round 1): rebuilding for the implementation-level findings — **The property cannot tell which version the chunks were planned from.** `crates/dst/tests/custodian.rs:8280-8283` builds both versions from the same `chunk`, behind the same one-byte sibling (`:7948-7953`). Their chunk lists are therefore identical, offset included. The property catches "old root required, new chunks", which is P3. It does not catch the reverse, "new root required, old chunks", although the brief's invariant and the header at `:7839-7841` say the two always come from the same version. **Failing case, run:** I changed `resolve_chunk_map` (`crates/core/src/metadata/resolve.rs:488`) so that a complete read of the old `seg:` records is returned with the live root's record. All three new or extended legs stayed green over 50 seeds, and so did `segmented_map_repoint` and `segmented_map_evacuate`. Only core's `segmented_map_resolution` went red. **Fix, also run:** give the new version a different chunk offset. I used `len: version - 1` for the sibling at `:7951`. Both new legs then go red under that mutation and stay green on the real code. The brief's "same chunk on the same servers" still holds.; **The rule is stated wrongly in the comment that answers the issue.** `crates/custodian/src/rebalance.rs:349-351` says a lost CAS means "the pass does not certify, and the next one plans on the newer generation. That is the rule for every maintenance pass that writes a chunk map (#699)". Backfill writes a chunk map and does certify after losing its CAS: `crates/custodian/src/backfill.rs:293` only emits the conflict, and the pass can then answer `Satisfied` (`:310`). `crates/custodian/tests/backfill.rs:298-303` pins that answer, and `backfill.rs:280-286` explains it as deliberate. The brief's rule covers only what the write is conditioned on, as the patch's own wording at `backfill.rs:119-122` does. Limit "does not certify" to the drain and repair, and apply "every maintenance pass" to the precondition alone.. Deferred, not addressed here: 2 finding(s) that need human judgment, held in deferred-findings.json for the human at handover — not build work
- By / date: auto-iterate / 2026-12-27

## 10. Act candidates (hints for the next Act review)
- Plan advisory: 1 finding(s); brief revised: yes (plan-advisory-*.md)
- (empty is the common case)
