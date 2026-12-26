# Result — issue 1311 / vacated-mark-settlement-survives-a-crash

## 1. Spec (from brief.md)              ← Check verifies against THIS
- Defect: when a repair or evacuation moves a fragment, its commit also marks the position it
  vacates, so GC keeps the old bytes for a grace period. If the store refuses to return the mark that
  is already there, the move lands without marking the position (`crates/custodian/src/premark.rs:607`)
  and settles the mark in a second commit (`settle`, `:655`). Nothing durable says the second commit
  is still owed. So the vacated fragment can lose its grace, or never be reclaimed, when:
  - the refused mark was replaced or cleared before the move landed, and the pass stops between the
    two commits;
  - a GC pass overlaps the two commits, after the mark was replaced by an old one;
  - the mark is **still refused** when `settle` reads it (`:676`), and an operator later clears it or
    writes an old one. This needs no crash and no race: it is the ordinary repair of a damaged mark.
- Success criterion: however a move ends, the fragment it vacates keeps its whole grace, counted
  from the move, and is reclaimed after it. `crates/custodian/tests/vacated_mark_settlement.rs`
  passes, RED on the base and GREEN with the change. It drives `reconcile_step` over a wrapper on
  in-memory redb that refuses values over 100,000 bytes, for both movers (a reconstruction and a
  rebalance):
  (a) **the pass stops between the commits:** another writer replaces the refused mark with one whose
  grace is long over, or clears it, just before the move lands. Every store call after the move's
  commit then fails, until the pass has ended. The same with the move's commit landing but answering
  `CommitUnknownResult`. Later passes run on a healthy store: one millisecond before the grace ends
  the fragment is still there, and after it the fragment and its mark are gone;
  (b) **the operator repairs the mark after the pass:** the mark is still refused when the pass ends,
  and is later cleared, or replaced by an old one. Same guarantee;
  (c) **while the mark stays refused:** the move still lands, the mark is unchanged byte for byte, the
  fragment is kept however long that lasts, and the mark is named to the operator;
  (d) **the fragment moves back first:** after (a) with the mark cleared, a second move returns the
  fragment to the position before anything has settled it. GC never deletes it, past the grace
  included, and no mark is left on the position. This holds in every order under
  `ExpiredPendingPolicy::Defer`, the default, and under `Reclaim` when no GC pass overlaps the second
  move; that overlap is #1314 (Scope);
  (e) **nothing is left over:** at the end of (a), (b) and (d) the store holds no row it would not
  hold after the same move with a readable mark;
  (f) **an expired lease does not cut the grace short:** the chunk still holds an expired `pending:`
  entry and GC runs under `Reclaim`. The mark is cleared, or replaced by an old one, just before the
  move lands. A GC pass then starts, and the move's second commit lands inside it. Run it once for
  each store call the pass makes, the commit landing just before that call. Every time the fragment is
  still there one millisecond before the grace ends, and gone after it.
  Seeded simulation (`crates/dst/tests/custodian.rs`, the property at `:9393`) gains two arms: the
  pass stops between the commits, and a GC pass overlaps them, starting anywhere from before the move
  lands to after the mark is settled. Both stay under `Defer`: under `Reclaim`, a pass that starts
  before the move lands can meet #1314. Its coverage leg shows that both windows are reached.
  `cargo xtask ci` is green.
- Repo + branch target: getwyrd/wyrd @ main
- Scope: the window in which a vacated fragment's grace is owed but nothing durable says so, for
  the committed movers, together with everything that may then delete the fragment or reuse the
  position. / out of scope: withholding the move when the mark is refused (#1281 rejected that: a
  damaged chunk would stay unrepaired); overwriting a mark that is still refused; the staged
  re-place's own vacated marks, which it withholds on (`reconstruction/staged.rs:350`); an in-place
  repair behind a late commit (#1100); settling the pre-marks of aborted moves (#825); a new
  `MetadataStore` operation; whether a fragment under a mark that stays unreadable should be reclaimed
  without an operator (#811 would change that rule; (c) keeps today's); a GC pass
  under `Reclaim` that deletes a fragment some move has just **placed** (#1314: it happens on the base
  with any move and any mark, so a durable settlement cannot close it); making stores refuse (#1282).

## 2. Disposition claimed               ← sign-off confirms or overrides
- Outcome: likely-fix
- Confidence: medium
- Recommendation: (set by Do)

## 3. Correctness (Check — chain)
- C1 Spec: none — brief.md
- C2 Reproduction (red pre-fix): none — (no gate configured)
- C3 Change: none — patch.diff
- C4 Wyrd gate: cargo xtask ci (fmt/clippy/build/test/deny/conformance): pass — xtask ci: all checks passed
- C4 per-fix red->green: this patch's test red pre-fix, green post-fix: pass — run-verify.sh: PASS — red without the fix, green with it (20 test(s) ran, 15 red without the fix).
- C4 diff coverage: changed lines executed by the patch's tests: pass — diff coverage 94.8% — 367 of 387 instrumentable changed lines executed (floor 80%); 387 of 1431 changed lines were instr
- C5 surviving mutants on the bundle diff (cargo mutants --in-diff): fail — 77 mutants tested in 25m: 3 missed, 56 caught, 18 unviable

## 4. Conformance (Check — stack)
- T1 Structure: none — (no gate configured)
- T2 Shape: none — (no gate configured)
- T3 Runtime: none — (no gate configured)
- T4 batched multi-pass rubric review (3x codex, union, triaged): pass — review-branch: 0 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_1311/review-
- T4 contribution artifacts complete (user-impact opener + tracker id in both): deferred — pr-description.md not drafted yet — the substantive T4 audit of the contribution artifacts runs at publish
- T4 tikv feature compiles (crate + server selection arms): pass —     Finished `dev` profile [unoptimized + debuginfo] target(s) in 14.74s
- T5 Judgment: none — reviewer + human sign-off
- T5 judgment: → see §5.

## 5. Advisory review (artifact-only, decorrelated)
Reviewer ran without build-notes.md. Summary:

Review #1311 — preserving a vacated fragment's grace and eventual reclamation across interrupted moves and concurrent GC: no in-scope implementation defect found.

| Item | Verdict | Basis |
|------|---------|-------|
| C1 Spec | PASS | The acceptance cases distinguish grace preservation, eventual cleanup, position reuse, and the expressly excluded #1314 race; later instructions settle the refused-record and mixed-version decisions (`brief.md:15`, `brief.md:225`, `brief.md:253`). |
| C2 Reproduction (red pre-fix) | PASS | Independently stashing production changes produced 15 assertion failures out of 20 integration tests, including premature reclamation, plus two failing simulation tests; both builds succeeded (`reviewer-red.log:141`, `reviewer-dst-red.log:264`, `crates/custodian/tests/vacated_mark_settlement.rs:671`). |
| C3 Change | PASS | The patch covers the required adoption, reclamation, and position-reuse boundaries within the accepted scope; all 23 target file hashes match the patch and only the specified integration test file is newly added under tests (`crates/custodian/src/premark.rs:689`, `crates/custodian/src/gc.rs:785`, `crates/custodian/src/reconstruction/staged.rs:582`, `brief.md:69`). |
| C4 Verification (red→green) | PASS | Restoring the patch gives 20/20 integration tests, 1,723 core/custodian tests, and both simulation tests green, including the exact failing seeds; frozen full-CI evidence also passes (`reviewer-green.log:29`, `reviewer-validation.log:8`, `reviewer-dst-green.log:14`, `reviewer-dst-replays.log:1`, `gate-logs/C4-ci.log:6424`). |
| C5 Causal adequacy | PASS | The lost durable obligation is closed at adoption, and each deletion path remains protected across settlement; tests exercise interrupted commits, concurrent GC, and moves back, with no capability-probe smell (`crates/custodian/src/premark.rs:690`, `crates/custodian/src/vacated.rs:224`, `crates/custodian/src/gc.rs:880`, `crates/custodian/src/gc.rs:989`). |
| T1 Structure | PASS | The shared metadata key and existing store seam preserve dependency direction; the statics and repository hygiene scanners pass (`crates/core/src/metadata.rs:477`, `crates/custodian/src/vacated.rs:69`, `reviewer-statics.log:4`, `reviewer-guards.log:17`). |
| T2 Shape | PASS | The persisted record reuses the established mark codec, canonical-key checks contain malformed keys, and living architecture documentation states the format and compatibility restriction (`crates/custodian/src/vacated.rs:276`, `crates/custodian/src/vacated.rs:352`, `docs/design/architecture/05-building-block-view.md:260`, `docs/design/architecture/08-crosscutting-concepts.md:93`). |
| T3 Runtime | PASS | Settlement pages bound memory, the three-operation reclaim intent respects the existing batch budget, and unsettled machine-actionable work cannot falsely certify convergence (`crates/custodian/src/vacated.rs:77`, `crates/custodian/src/gc.rs:231`, `crates/custodian/src/gc.rs:687`, `crates/custodian/tests/vacated_mark_settlement.rs:1271`). |
| T4 Contribution | N/A | Publication artifacts are intentionally absent at Check; their substantive audit must rerun at publish. The separate prior-art check was completed by affected file path (`gate-logs/T4-contribution.log:10`, `brief.md:94`; evidence below). |
| T5 Judgment | PASS | The patch follows the settled decisions to hold moves with refused evidence, exclude older custodians, and leave #1314 and oversized adoptions outside this change; no scope re-entry is needed (`brief.md:225`, `brief.md:253`, `brief.md:266`, `crates/custodian/src/premark.rs:650`, `crates/custodian/src/gc.rs:975`). |
| Validation — fitness-to-purpose | NEEDS-HUMAN | Confirm the intended deployment can enforce the already-approved prohibition on older custodians, including in-flight moves and rollback, and carry it into release instructions — mixed versions can still lose grace (`crates/custodian/src/vacated.rs:34`, `docs/design/architecture/08-crosscutting-concepts.md:93`). |

Source citations are relative to `$PDCA_TARGET`, this leaf's disposable `target/`; evidence citations are relative to this directory. The source matches the patch, with no stale-target caveat. Both stash exercises restored the patch byte-for-byte; no implementation was edited.

The independent reruns establish executable red→green evidence. The integration command was `cargo test --offline --locked -p wyrd-custodian --test vacated_mark_settlement`; the red leg kept the new test while stashing the tracked patch. The simulation command was `RUSTFLAGS="--cfg madsim" MADSIM_TEST_NUM=50 cargo test --offline --locked -p wyrd-dst --test custodian an_unreadable_vacated_mark`, retaining the updated simulation tests while stashing production changes. Both patched tests passed, and the two failing seeds were replayed successfully (`reviewer-dst-replays.log:1`). The coverage assertions require an attempted GC swap between the move's commits, for GC starting both before and after adoption (`crates/dst/tests/custodian.rs:9939`, `crates/dst/tests/custodian.rs:10064`). The full core/custodian rerun passed 1,723 tests with one ignored test; formatting, docs lint, whitespace, statics, and actual repository hygiene guards also passed (`reviewer-suites.log:1`, `reviewer-validation.log:1`, `reviewer-guards.log:4`). The dry-run's printed build commands are not counted as executed checks.

The remaining frozen gate results are supported by their captured output:

- **C4-ci: PASS.** The log includes compilation, tests, dependency checks, conformance, statics, and madsim, ending with all checks passed (`gate-logs/C4-ci.log:6424`). Full CI was not independently repeated: this disposable snapshot lacks the advisory-database gitlink required by the CI pin check, confirmed by running `cargo xtask advisories` (`reviewer-ci-limitation.log:3`, `xtask/src/lib.rs:225`). That harness limitation is not a patch defect or an unmet dependency in the frozen run.
- **C4-verify: PASS.** Its 20 green / 15 red counts agree with the independent rerun (`gate-logs/C4-verify.log:150`).
- **C4-diff-cov: PASS.** The captured result is 367/387 instrumentable changed lines, 94.8%; 1,044 other changed lines were unscored. This is coverage evidence, not proof of every path (`gate-logs/C4-diff-cov.log:1374`).
- **C5-mutants: FAIL, non-gating.** The captured run reports 56 caught, 18 unviable, and three missed mutations (`gate-logs/C5-mutants.log:90`). Returning true from `Debt::stands` removes an early exit, but settlement still requires the exact record and mark and stops after eight attempts (`crates/custodian/src/premark.rs:740`, `crates/custodian/src/premark.rs:779`, `crates/custodian/src/vacated.rs:224`). The other survivors remove settlement-success and malformed-key telemetry (`crates/custodian/src/vacated.rs:413`, `crates/custodian/src/vacated.rs:471`). These expose retry/observability assertion gaps, without demonstrating a grace or reclamation defect in the submitted implementation; the mutation result is not relabeled green (`AGENTS.md:72`).
- **T4-batch-review: PASS.** Three captured reviews report no findings (`gate-logs/T4-batch-review.log:10`). **T4-contribution: N/A**, deferred to mandatory publish-time auditing (`gate-logs/T4-contribution.log:10`). **host-tikv: PASS**, both feature-compilation commands completed; this is not live-cluster validation (`gate-logs/host-tikv.log:114`, `gate-logs/host-tikv.log:213`).

The path-based prior-art check confirms this is the outstanding settlement gap. I read merged history at base `bd13ee0` for `premark.rs`, `gc.rs`, and `reconstruction/staged.rs`, and checked the new `vacated.rs` path, which has no prior history. The relevant predecessor is [PR #1313](https://github.com/getwyrd/wyrd/pull/1313), with [commit 81f2f356](https://github.com/getwyrd/wyrd/commit/81f2f356e00021916f7e1a2a600180c7ce219cee) expressly deferring this gap to #1311. I also enumerated all 28 closed-unmerged PRs returned by the repository search and intersected their actual changed filenames with all 23 patch paths. Only [#647](https://github.com/getwyrd/wyrd/pull/647) and [#336](https://github.com/getwyrd/wyrd/pull/336) intersected; their subjects are segmented maps and DST global-state policy, not an earlier settlement solution. This corroborates `brief.md:94` without relying on title-only searches.

Deployment fitness remains the human decision. The release/runbook must stop older custodians, finish their in-flight moves before starting the new version, and prohibit rollback onto stores that may hold settlement records. Tier-1 disk-fault and Tier-2 kill/reconstruct follow-up observation is warranted for this durability change, as the standing rubric requests (`AGENTS.md:78`); neither campaign was run here. The brief declares no external prerequisite (`brief.md:85`): the refusal wrappers exercise the real maintenance paths over redb and simulated metadata and demonstrably reproduce the failure. Production refusal behavior belongs to dependent #1282. Post-restore marking leaves the debt intact and GC preserves a sufficiently young existing mark; restore's reference protections and existing pending-entry exclusion remain in force (`crates/custodian/src/restore.rs:794`, `crates/custodian/src/restore.rs:849`, `crates/custodian/src/vacated.rs:211`).
<!-- pdca:leaf-complete -->

### Advisory — adversary

# Adversarial review: issue 1311

One finding needs a decision. I could not refute the rest of the fix.

- NEEDS-HUMAN [human] — **Steady removals of other objects can stop GC from ever settling a record, so the vacated fragment is never reclaimed.** This needs no older custodian.
  - **Cause:** `settle_all` settles nothing while any `retire:bytes:` obligation is present, whatever that obligation names (`crates/custodian/src/vacated.rs:379-385`). A step runs GC before the retirement drain (`crates/custodian/src/reconciliation.rs:166`, `:213`). So one routed removal, abort or multipart supersede between two steps is enough to make GC wait again, even if each obligation drains at once.
  - **Failing case (run in scratch):** I moved a fragment over an undecodable mark, then had the operator clear the mark. One unrelated object was removed before each step, and each removal drained fully before the next. After 400 GC passes (100 graces) the fragment and its record were still there, with 400 `retirement-owed` waits. The same workload over a readable mark reclaimed the fragment after one grace.
  - **Unwarranted claims:** "the wait ends with the last of them" (`vacated.rs:329-331`) holds only if removals pause. "Is reclaimed after it" (`crates/custodian/src/premark.rs:112`) and "goes after it" (`docs/design/architecture/14-threat-model.md:151`) are unqualified. The brief's success criterion and its "bounded time" invariant are not met on such a store.
  - **Why this is your decision:** you asked for this wait in round 2 and kept the guards in round 3. But round 3 also ruled out the only state this wait protects, a record left by an older custodian. Its cost now falls only on supported stores.
  - **Options:** drop the wait; accept it, correct the three claims and file a follow-up; or, while an obligation is present, settle with the pass's own time instead of the move's. I tried the last one in scratch: the fragment went after 1.25 graces. Two tests failed, `a_record_waits_for_a_removal_except_over_a_reclaim` and `i_a_removal_meets_an_older_custodians_record`. Both stopped at assertions that the record waits or that no mark is written. That is a trial, not a safety proof.

## Attempted and not refuted

- **Red→green proof.** The patched code is green in my own build: all 20 tests in `crates/custodian/tests/vacated_mark_settlement.rs` pass. I did not re-run that file on the base; `gate-logs/C4-verify.log` shows 15 of 20 red there. The five that pass on the base are (c) and the four (d) legs. Three of the (d) legs are not vacuous: at least one goes red when a pre-mark keeps the record, when GC settles without requiring the record, and when GC settles before it reads its window. No removal I made turned the fourth, `d_a_second_move_stops_before_it_lands`, red.
- **Simulation evidence, which C4-verify does not cover.** I ran the new `crates/dst/tests/custodian.rs` over the base production code, and both properties are red. I then isolated the two new arms. For a mark replaced under the move, the move alone passes on the base, the GC-overlap arm fails (the swap lands between the two commits and the fragment is gone), and the stopped-pass arm fails. The round 2 complaint that the GC arm detects nothing of its own is closed.
- **Round 3, item 3 (safeguards no test guards).** I removed each one alone, and each removal now turns a test red:
  - `require_absent` in `Debt::owe` (`vacated.rs:184`);
  - the pin on a young mark (`vacated.rs:214`) and on a `reclaiming` mark (`vacated.rs:219`);
  - the record delete at a fragment rebuilt in place, in the committed pre-mark (`premark.rs:569`) and in the staged one (`crates/custodian/src/reconstruction/staged.rs:582`).
- **Round 3, item 1 (settling after the window).** Moving `settle_all` back before `OrphanWindow::read` (`crates/custodian/src/gc.rs:618-631`) turns `d_a_move_back_past_the_grace_overlaps_a_gc_pass` red.
- **Other guards.** I also removed or reordered these one at a time, and every change is caught:
  - the swap's `require_absent`, and the record and mark reads, and their order, in the resume and expired-lease arms;
  - both reference classes and the retirement wait in `settle_all`;
  - the three inputs to GC's answer (`gc.rs:687-696`);
  - both early holds, and the placement precondition in the mover's `settle`.
  - The `debt.stands` check (`premark.rs:779`) is caught only by the simulation, because no custodian test asserts that the false `unsettled-vacated-mark` warning is absent. C4-ci runs the simulation, so I do not ask for a change.
- **Other writers and deleters.** I read the post-restore pass (`crates/custodian/src/restore.rs:865`), the orphan-identity cleanup, the staged re-place and the fragment-less sweep. I found no order with current custodians that loses a fragment's grace, apart from #1314. A restored record exposes a displaced last copy no more than a restored readable mark already does.
- **Not checked.** `C5-mutants` is still pending. The removals above were chosen by hand and are not a full sweep.

<!-- pdca:leaf-complete -->

### Advisory — code-review

No findings. I found no correctness bugs introduced by this diff and no actionable reuse, simplification, or efficiency issues.

Reviewed the adoption and settlement preconditions, all three GC deletion paths, destination reuse, retirement and staged protection, and regression-test interleavings. Validation relied on the frozen gate logs: CI and seeded DST passed; all 20 new regression tests passed, with 15 failing on pre-fix production code. Gates were not rerun, and the target source was not modified.

<!-- pdca:leaf-complete -->

### Advisory — security-review

Assets: bulk fragments, placement/GC metadata, the commit point and durability audit events; boundaries: custodian ↔ metadata authority and custodian ↔ D-server deletion (§14.1–14.2).

- Threat-model wording update — `docs/design/architecture/14-threat-model.md:151` (§14.7 Premature GC; §14.5 Premature GC) adds the settlement guarantee without its new deployment prerequisite. `crates/custodian/src/vacated.rs:34` and `docs/design/architecture/08-crosscutting-concepts.md:93` explicitly prohibit older custodians, rolling upgrades, rollback and older moves still in flight once settlement records may exist: otherwise an old settlement timestamp can shorten a later move's reader grace. Add this agreed pre-release restriction, or a direct reference to §8.7 / ADR-0050 decision 7, alongside the threat model's guarantee.

No implementation-level weakening or missing abuse-case test identified within the agreed scope. The patch strengthens premature-GC protection through atomic settlement evidence, conditional reclamation and conservative holds for unreadable records. The new tests assert grace preservation, eventual reclamation, move-back safety and fail-closed holds; seeded coverage explicitly requires GC swap attempts between the move's commits (`crates/dst/tests/custodian.rs:10064`; §14.6–14.7).

Reading-only review. Frozen gate evidence reports 20/20 new integration tests passing, 15 failing without the fix, and the seeded properties passing. No builds or tests were run for this review.
<!-- pdca:leaf-complete -->

### Finding triage — shadow mode, does not route (docs/finding-triage.md)

**Would:** rebuild — 1 IMPL P0-P2 finding\(s\); 1 HUMAN finding\(s\) held for the handover.  
**Today's rule (auto-iterate, as `pdca flow` applies it) decides:** stop-for-human.  
**Success criterion met (model's view):** yes.

| Type | Prio | Finding | Where | Source |
|---|---|---|---|---|
| HUMAN | P1 | While any \`retire:bytes:\` obligation is present, \`settle\_all\` settles no record, so steady unrelated removals can stop a vacated fragment from ever being reclaimed; the adversary saw no reclaim after 400 GC passes \(100 graces\). | crates/custodian/src/vacated.rs:379-385 | check-advisory-adversary |
| IMPL | P2 | The threat model's Premature GC row states the settlement guarantee without the rule against older custodians, rolling upgrades, rollback and older moves still in flight, and its 'goes after it' is unqualified. | docs/design/architecture/14-threat-model.md:151 | check-advisory-security-review |
| IMPL | P3 | cargo mutants left 3 survivors: \`Debt::stands\` returning true, and the removal of the settlement-success and malformed-key telemetry. | crates/custodian/src/premark.rs:779 | C5-mutants |
| IMPL | P3 | The Tier-1 disk-fault and Tier-2 kill/reconstruct observation campaigns that the standing rubric asks for on durability changes were not run. | AGENTS.md:78 | check-review |

Proposed follow-up issues (IMPL P3):

* Assert unsettled-vacated-mark warning absence and settlement telemetry so the surviving C5 mutants are killed
* Run Tier-1 disk-fault and Tier-2 kill/reconstruct campaigns over vacated-mark settlement

Notes: All gating gates pass, the T4 batch review is clean, the 20 named tests go red→green \(15 red on base\), and both simulation arms are red on base. The named legs \(a\)–\(f\) are met. The adversary argues that the criterion's 'reclaimed after it' and the bounded-time invariant fail on a store with steady removals; that rests on the human-ordered retirement wait, so it is listed as a HUMAN item rather than counted against the criterion. The size-backstop row in §6 is not listed as a finding, because the brief accepts the size and round 3 kept the work whole. The reviewer's deployment reminder is not listed either: the human must still confirm that the release notes carry the no-mixed-versions declaration from build-notes §6, and that operators can enforce it. The builder also asks for a follow-up issue on adoptions over MAX\_BATCH\_OPS, and left four scratch directories under $PDCA\_SCRATCH that can be deleted.

## 6. NEEDS-HUMAN — items the human must clear before sign-off
- [x] Validation — fitness-to-purpose — Confirm the intended deployment can enforce the already-approved prohibition on older custodians, including in-flight moves and rollback, and carry it into release instructions — mixed versions can still lose grace (`crates/custodian/src/vacated.rs:34`, `docs/design/architecture/08-crosscutting-concepts.md:93`).
- [x] **Steady removals of other objects can stop GC from ever settling a record, so the vacated fragment is never reclaimed.** This needs no older custodian.
- [x] size backstop — this slice is behaving oversized: production logic is 200 KB, tests 127 KB (threshold 150 KB of logic); patch touches 16 production file(s), 7 test file(s) (threshold 15 production files). Recommend answering `iterate-plan` at sign-off and authoring the split in the re-plan (`pdca split`), rather than `iterate-do`: a slice that is too big yields implementation-shaped findings every round, and splitting authors briefs, which is Plan's beat.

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
- By / date: Eduard Ralph / 2026-12-25

## 10. Act candidates (hints for the next Act review)
- Plan advisory: 2 finding(s); brief revised: yes (plan-advisory-*.md)
- (empty is the common case)
- Follow-up issue: remove or bound GC's wait on pending `retire:bytes:` obligations in `settle_all` (steady removals stop a vacated fragment from ever being reclaimed; reproduced at sign-off), correct the three "is reclaimed after it" claims (`vacated.rs:329-331`, `premark.rs:112`, `14-threat-model.md:151`), and add the older-custodian rule to the threat model.
- Follow-up issue: adoptions over `MAX_BATCH_OPS` (`premark.rs`), named in round 2; no open issue found.
- Follow-up issue: tests for the three surviving C5 mutants (`Debt::stands`, `emit_settled`, `emit_malformed_key`).
