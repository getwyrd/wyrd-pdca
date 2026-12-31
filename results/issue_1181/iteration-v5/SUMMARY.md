# Result — issue 1181 / unreadable-mark-holds-only-its-position

## 1. Spec (from brief.md)              ← Check verifies against THIS
- Defect: one damaged record can stop reclamation for a whole cluster. When a large object is deleted
  or overwritten, the custodian drains a *retirement obligation* by writing a grace mark (`orphan:`) at
  every position the object used. If the mark already at one position cannot be read, the drain stops
  there and holds the whole obligation as `unreadable-mark`, on every pass
  (`crates/custodian/src/retirement/marks.rs:483-492`). The object's other fragments are never reclaimed.
  And while any such obligation exists, GC reclaims no garbage from expired write leases anywhere, under
  `--gc-expired-pending` (`crates/custodian/src/gc.rs:613`).
- Success criterion: an unreadable mark holds back its own fragment and nothing else. A new test,
  `crates/custodian/tests/unreadable_mark_on_an_owed_position.rs`, works through the production writers
  and `reconcile_step`, with the orphan-identity marker made valid by the production cleanup. It runs
  once with a mark that does not decode and once with one over 100,000 bytes, which the store refuses to
  return:
  (a) after a routed delete, a routed overwrite, and a Complete replacing the object, for a flat and a
  segmented object, with such a mark on one owed position, the drain finishes the obligation in a
  bounded number of passes. Every other fragment is kept to one millisecond before its grace ends and
  gone after it;
  (b) under `ExpiredPendingPolicy::Reclaim`, unrelated expired-lease garbage waits while the obligation
  is being drained and is reclaimed once it is gone;
  (c) the damaged mark stays byte for byte as it was, its fragment is kept however long that lasts, and
  every GC pass names the mark to the operator;
  (d) once the operator clears the mark, or replaces it with an old one, the fragment is kept for a whole
  grace counted from the drain and is then reclaimed; no `retire:`, `orphan:` or other leftover row
  remains. `cargo xtask ci` is green.
- Repo + branch target: getwyrd/wyrd @ main
- Scope: what the drain does at an owed position whose mark nobody can read, when no record the drain
  keeps still names that position (`retained` false, `marks.rs:327-329`): the obligations of a removed
  generation and of a chunk list. **Decided at Plan, among the issue's three options:** the drain gets
  past the mark. Refusing the delete up front would leave a user unable to delete an object, and not
  certifying the cleanup would stop all marked reclamation over one record. Docs in the same PR: the hold
  lists in `crates/custodian/src/retirement.rs:154-163` and `marks.rs:51`, and the paragraph of
  `06-runtime-view.md` that says an operator must clear such a drain hold. Also correct one sentence in
  the same crate, which #1182 needs before it can close: `crates/custodian/src/orphan_identity.rs:171-172`
  calls an older custodian's marks a one-time population. It must name the rollback case, by pointing at
  the rule that exists and no wider: until the first production release, no custodian older than the
  settlement record (`vacated:`, #1311) may run on a store once one may exist (architecture section 8.7,
  `08-crosscutting-concepts.md:95`; `crates/custodian/src/vacated.rs:43-49`). It is a comment only, and
  makes no new rule. / out of scope: a session's own staged records, whose hold stays
  (`retirement/sessions.rs:553-564`, and a `part:` record in `marks.rs`); reclaiming the fragment under a
  mark that stays unreadable without an operator (#811); a `reclaiming` mark under a retained record; GC's
  rule that expired-lease garbage waits while an obligation is owed.

## 2. Disposition claimed               ← sign-off confirms or overrides
- Outcome: likely-fix
- Confidence: medium
- Recommendation: (set by Do)

## 3. Correctness (Check — chain)
- C1 Spec: none — brief.md
- C2 Reproduction (red pre-fix): none — (no gate configured)
- C3 Change: none — patch.diff
- C4 Wyrd gate: cargo xtask ci (fmt/clippy/build/test/deny/conformance): pass — xtask ci: all checks passed
- C4 per-fix red->green: this patch's test red pre-fix, green post-fix: pass — run-verify.sh: PASS — red without the fix, green with it (8 test(s) ran, 7 red without the fix).
- C4 diff coverage: changed lines executed by the patch's tests: pass — diff coverage 92.2% — 142 of 154 instrumentable changed lines executed (floor 80%); 154 of 598 changed lines were instru
- C5 surviving mutants on the bundle diff (cargo mutants --in-diff): pending — deferred to the settled round (rounds = "settled")

## 4. Conformance (Check — stack)
- T1 Structure: none — (no gate configured)
- T2 Shape: none — (no gate configured)
- T3 Runtime: none — (no gate configured)
- T4 batched multi-pass rubric review (3x codex, union, triaged): fail — review-branch: 2 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_1181/review-
- T4 contribution artifacts complete (user-impact opener + tracker id in both): deferred — pr-description.md not drafted yet — the substantive T4 audit of the contribution artifacts runs at publish
- T4 tikv feature compiles (crate + server selection arms): pass —     Finished `dev` profile [unoptimized + debuginfo] target(s) in 15.03s
- T5 Judgment: none — reviewer + human sign-off
- T5 judgment: → see §5.

## 5. Advisory review (artifact-only, decorrelated)
Reviewer ran without build-notes.md. Summary:

Issue #1181 should let an unreadable orphan mark hold only its own fragment; advisory outcome: one reproduced retirement/GC race still violates the promised drain-time grace.

| Item | Verdict | Basis |
|------|---------|-------|
| C1 Spec | PASS | Isolation, progress, byte preservation and full grace have observable acceptance criteria; retained-session records remain explicitly outside scope (`brief.md:12`, `brief.md:43`). |
| C2 Reproduction (red pre-fix) | PASS | The retained regression compiles against the matching pre-fix base and fails seven cases on the old obligation-wide hold (`reviewer-red.log:7`, `reviewer-red.log:21`). |
| C3 Change | PASS | The change addresses unretained retirement positions, preserves retained-record holds, and documents the additional persisted key and compatibility boundary (`patch.diff:728`, `patch.diff:888`, `patch.diff:1678`). |
| C4 Verification (red→green) | PASS | The asserted regression independently changes from seven failures to eight passes; 221 related tests and format/docs/spelling checks pass. This does not discharge the additional failing interleaving below (`reviewer-green.log:17`, `reviewer-checks.log:16`, `reviewer-checks.log:377`). |
| C5 Causal adequacy | NEEDS-HUMAN [impl] | Make the settlement handoff exclude an already-authorized reclaim — both reviewer cases lose the fragment at 0 of 60,000 ms despite committed fresh grace evidence (`patch.diff:451`, `patch.diff:808`, `reviewer-race.log:7`). |
| T1 Structure | PASS | Settlement handling stays behind the existing metadata seam and shares key handling with GC and premarking; no new backend dependency or mutable production global appears (`patch.diff:931`, `patch.diff:1057`). |
| T2 Shape | PASS | Extra record reads and the longer key are budgeted, GC intents account for four operations, and the bounded-drain cases pass (`patch.diff:125`, `patch.diff:707`, `reviewer-green.log:12`). |
| T3 Runtime | FAIL | Overlapping admitted drain/GC passes can destroy a freshly protected fragment before its grace expires; this is a runtime failure, not merely a missing test (`reviewer-race.log:9`, `reviewer-race.log:19`). |
| T4 Contribution | FAIL | The required deep review has an unresolved defect: the frozen two reports describe the same independently reproduced race; the contribution-artifact audit remains deferred to publish (`gate-logs/T4-batch-review.log:13`, `gate-logs/T4-contribution.log:10`). |
| T5 Judgment | NEEDS-HUMAN [impl] | Add the operator-repair → GC-intent → settlement-commit interleaving to the regression — the supplied before/after hook runs GC later and therefore misses the C5 defect (`patch.diff:2052`, `patch.diff:2690`, `reviewer-race.log:33`). |
| Validation — fitness-to-purpose | NEEDS-HUMAN | Confirm operator fitness after the race is corrected — the spare-key rollout restriction and recovery rules for damaged settlement records need operational acceptance; passing tests cannot make that decision (`patch.diff:888`, `patch.diff:909`, `brief.md:31`). |

**One implementation defect: settlement can commit behind GC's irrevocable deletion decision.** The drain writes its new settlement record with a precondition on that record, but no condition that conflicts with a change to the orphan mark (`patch.diff:451`, `patch.diff:486`, `patch.diff:808`). GC requires both settlement keys absent when it authorizes reclamation (`patch.diff:174`), then destroys the fragment after the successful commit without rechecking newly arrived debt (target `crates/custodian/src/gc.rs:1082`, `crates/custodian/src/gc.rs:1128`). Both commits can therefore succeed in the wrong order.

The reviewer-only tests use the exact production patch, real in-memory redb, production unlink and `reconcile_step`, one elected custodian/zone, and one manual clock. They pause the drain before its first settlement commit, repair the unreadable mark to an old mark, run actual GC until its reclaim-intent commit succeeds, let the drain commit its fresh settlement record, and then release GC. For both an undecodable mark and a value exceeding 100,000 bytes, GC deletes the fragment while the fresh record remains. The recorded elapsed time is **0 ms**, with **60,000 ms** of grace owed (`reviewer-race.log:1`, `reviewer-race.log:7`, `reviewer-race.log:17`). C5, T3 and T5 refer to this single defect and its missing regression, not three independent findings.

The reachability limit is explicit: the default deployed loop awaits retirement before GC and does not overlap them (target `crates/server/src/custodian.rs:869`, `crates/server/src/custodian.rs:930`). The counterexample exercises overlapping calls through the admitted reconciliation seam, the same concurrency class the repository already tests for retirement-versus-GC correctness (target `crates/dst/tests/custodian.rs:8754`). It does not claim that one ordinary sequential server-loop iteration reproduced the race. The two frozen batch-review findings independently identify this same handoff (`gate-logs/T4-batch-review.log:13`).

Reproduce the two failing checks from this review directory:

```sh
cd pdca-reviewer-1181-worktree
CARGO_TARGET_DIR="$PWD/target" TMPDIR="$PWD" cargo test --offline -p wyrd-custodian --test reviewer_grace_race reviewer_ -- --nocapture
```

The harness is `pdca-reviewer-1181-worktree/crates/custodian/tests/reviewer_grace_race.rs`; only test scheduling was added. No production fix was made by the reviewer.

**The target-state mismatch was resolved for verification, without changing the target.** `$PDCA_TARGET` is a shared worktree at `566c0ae`, containing unrelated edits and missing the #1180 prerequisite used by this patch. It is not the disposable, patched copy described in the generic instructions. Direct application has documentation-context mismatches; reconstructing only changed files also exposes the missing prerequisite imports. Those are target-state caveats, not C4 defects. The target's own Git object database contains prerequisite commit `e4d1b61`, which matches all 20 existing-file preimage hashes. Its snapshot plus the patch matches all 21 postimage hashes (`reviewer-grounding.log:30`). All final reruns use that complete base under this review directory. Changed-source citations therefore use `patch.diff`; unchanged-source citations above were checked against `$PDCA_TARGET`. The shared target and its unrelated edits were left untouched.

**Verification supports the intended serial behavior, with the interleaving exception above.** Production changes were reversed in the scratch copy while retaining the new regression: seven failures and one pass. Restoring them produced eight passes (`reviewer-red.log:7`, `reviewer-green.log:17`). Related settlement, marking, oversized-value, repair, reclaim-intent and key-parser tests add 221 passes. `cargo fmt --all -- --check`, documentation lint and spelling checks also pass (`reviewer-checks.log:2`, `reviewer-checks.log:268`, `reviewer-checks.log:377`). The replay used the repository's pinned Rust 1.96.0. No external service or substituted tool was needed for these checks; the brief specifies no external dependencies (`brief.md:62`).

Frozen gate adjudication:

- **C4-ci — PASS from captured evidence.** The full CI wrapper was not independently replayed. Its log records formatting, Clippy, build, tests, dependency checks, conformance, statics and DST, ending with all checks passed (`gate-logs/C4-ci.log:30`, `gate-logs/C4-ci.log:5971`, `gate-logs/C4-ci.log:6755`).
- **C4-verify — PASS, independently reproduced.** The captured seven-red/eight-green result agrees with the reviewer rerun (`gate-logs/C4-verify.log:14`, `gate-logs/C4-verify.log:97`).
- **C4-diff-cov — PASS from captured evidence.** It reports 142/154 instrumentable changed lines, 92.2%; 444 other changed lines are unscored. This is line coverage, not coverage of concurrent orderings (`gate-logs/C4-diff-cov.log:1143`, `gate-logs/C4-diff-cov.log:1168`).
- **host-tikv — PASS from captured evidence.** Both requested feature-enabled Clippy builds completed; this establishes compilation, not a live TiKV exercise (`gate-logs/host-tikv.log:2`, `gate-logs/host-tikv.log:114`, `gate-logs/host-tikv.log:213`).
- **T4-batch-review — FAIL, independently corroborated as one defect.** The log contains two descriptions of the same missing exclusion between settlement and reclaim authorization (`gate-logs/T4-batch-review.log:13`).
- **T4-contribution — N/A.** The artifacts are intentionally drafted later; the substantive audit must rerun at publish (`gate-logs/T4-contribution.log:10`).
- **C5-mutants — N/A for this unsettled round; still pending.** It is scheduled only for the settled round and has no result log. No claim is made about surviving mutants; its scheduled check remains owed (`check-gates.json:69`).

**Prior art was checked by affected path.** Local merged/HEAD history was queried separately for every changed path, finding the routing and vacated-settlement antecedents. Changed-file lists were checked for all 31 returned closed/unmerged PRs. The only overlap was [PR #647](https://github.com/getwyrd/wyrd/pull/647), an earlier segmented-map change closed for needing smaller scope, not an earlier version of this unreadable-mark fix (`reviewer-prior-art-summary.log:1`, `reviewer-prior-art-summary.log:3`; complete evidence in `reviewer-prior-art.log` and `reviewer-prior-art-closed.json`). No matching rejected fix appeared in those results.

The capability-probe smell test does not fire: these are persisted-data validation branches, not optional-capability probes masking load-time effects. Damaged rows are preserved. The explicit seeded-DST deferral to #660 remains settled (`patch.diff:758`), and the threat-model text now accurately distinguishes deterministic coverage. Tier-1 disk-fault and Tier-2 kill/reconstruct observation would be useful follow-up for this durable handoff after its race is corrected; neither is claimed as executed here.

<!-- pdca:leaf-complete -->

### Advisory — adversary

# Adversarial review: issue 1181

**Result:** the red→green evidence holds. The fix does not fully hold: one concrete case regresses against the base.

I ran everything in a scratch clone of the patch's own base, `e4d1b61` (the parent matching every blob in `patch.diff`), with added probe tests. `$PDCA_TARGET` currently sits on a different base with another issue's uncommitted files. The `path:line`s below are the target's, and the cited custodian code is the code the patch changes or relies on.

## Findings

- NEEDS-HUMAN [impl] — **Any unrelated stuck obligation now holds the fragment forever, even after the operator repairs its mark. The base reclaimed it** (`crates/custodian/src/vacated.rs:413-424`; new dependency introduced at `crates/custodian/src/retirement/marks.rs:484`).
  - *Cause:* the drain now leaves a settlement record instead of a mark. `settle_all` settles no record while **any** `retire:bytes:` obligation is in the ledger. An ordinary drain mark waits only for its own obligation (`crates/custodian/src/gc.rs:1057-1063`).
  - *Failing case (run):* flat 170-chunk object with `b"not a mark"` at one position; delete it; plant one unrelated undecodable row at `retire:bytes:g:99:1`; run the drain; the operator clears the mark; run repair and GC passes over 200 graces.

    | | operator clears the mark | operator puts an old mark |
    |---|---|---|
    | base `e4d1b61` | reclaimed | reclaimed |
    | with the patch | **still held**, `vacated:1:1077:1` left | **still held**, same row left |

    In all four runs the object's own obligation had drained. Without the stuck row, both versions reclaim.
  - *Why it matters:* this breaks criterion (d) (reclaimed after a whole grace, no leftover row) and the invariant that one damaged record limits only what it describes. Permanent holds still exist by design, for example an unreadable mark under a `part:` record, or the patch's new `unreadable-settlement-record`. By the same rule, a cluster whose ledger is never seen empty never settles these records either.
  - *The brief asked for this check:* "Check its rule that GC settles nothing while an obligation is present against this use." The patch documents the wait in `06-runtime-view.md` but does not mention that it is worse than the base. `e_either_record_holds_the_fragment_while_none_is_settled` plants an unrelated obligation, but removes it before asserting reclamation, so it never shows the permanent hold.
  - *A bounded fix exists:* a drain's record carries its own retirement token. In scratch I made `settle_all` check only that token's obligation for such records, by one keyed read, and kept the global rule for records without a token (the older-custodian case the rule was written for). The failing case then reclaims, and these stay green: the 8 new tests, the crate's 143 unit tests, `vacated_mark_settlement`, `restored_reclaiming_mark`, `multipart_retirement_marks` and `retirement_routing`. A regression test for the case above is needed too.

- NEEDS-HUMAN [human] — **The two blocking T4 findings are one real interleaving, but no change to the drain's commit can fix it** (`crates/custodian/src/retirement/marks.rs:484`, `crates/custodian/src/gc.rs:1074`). Please adjudicate it rather than send it back for another rebuild.
  - *Reproduced:* the drain reads the unreadable mark, the operator replaces it with an old or `reclaiming` one, a GC pass runs, then the drain commits. The fragment gets no grace.
  - *Why pinning the mark does not help:* the fragment was already deleted **before** the drain's commit reached the store. If GC has only recorded its intent, it goes on to delete regardless. A lost precondition would only avoid a pointless record. A mark the store refuses to return has no known bytes to pin anyway.
  - *Not introduced here:* the same repair and GC pass just before the drain runs also deletes the fragment with no grace, on the base and with the patch. GC takes a readable mark at its word when no settlement record stands.
  - *Aftermath is clean:* the late record settles and no row is left beyond an undamaged run.
  - *Decision needed:* accept this as a stated limit, or open an issue for a GC-side rule covering marks repaired while their position is still owed.

- NEEDS-HUMAN [impl] — **The patch claims more than that interleaving allows** (`docs/design/architecture/14-threat-model.md:154`, and the header of the new `crates/custodian/tests/unreadable_mark_on_an_owed_position.rs`).
  - The threat-model row says the fragment keeps its whole grace "whatever the operator makes of the mark once the drain has reached it". The test header says (d) holds for a repair made "just before the step that reaches the position lands".
  - The probe above falsifies both when a GC pass runs in that window. `AsTheStepLands` lands only the operator's write there, never a GC pass.
  - Say the grace is guaranteed from when the drain's step has **landed**, and list this case among the header's stated limits.

## Attempted and not refuted

- **Red→green.** Reproduced independently: 8 of 8 pass with the patch; 7 of 8 fail with only the production source reverted. The one that passes on the base (`i_a_reclaiming_mark_gc_can_finish_is_waited_for`) pins existing behaviour. The tests drive `unlink`, `commit_overwrite`, a multipart Complete and `reconcile_step`, not a copy of them.
- **Round 4's defect (malformed settlement records rewritten).** Not found again. `Records::room` passes over any record it cannot decode, and the tests check that damaged rows stay byte for byte.
- **Round 1's deadlock (`reclaiming` mark beside a damaged record).** Not found again. The drain writes under the other key and goes on; only two unreadable records hold the obligation, and it is named.
- **The second key.** I looked for a reader or deleter that knows only the first. GC's intent, resumed reclaim, expired-lease delete, the settlement walk, and the committed and staged pre-marks all handle both.
- **Step budgets.** Three reads per unreadable position stay within the step's reads, operations and bytes, including an object made only of such marks.

I did not run a mutation sweep; `C5-mutants` is still pending in `check-gates.json`. Seeded simulation of this path is deferred to #660 and is not raised here.

<!-- pdca:leaf-complete -->

### Advisory — code-review

- NEEDS-HUMAN [impl] — **Fresh settlement can commit after GC has authorized deletion.** `crates/custodian/src/retirement/marks.rs:484` (target-source anchor for the replacement unreadable-mark branch) and `crates/custodian/src/retirement.rs:1025` (batch assembly): the new `Walk::owe` / `owed.record.write` path conditions its write on the settlement key, but not on the orphan mark. After the drain reads an unreadable mark, an operator can replace it with an expired legacy mark; overlapping GC can then commit its reclaim intent while both settlement keys are absent. The drain can still commit its fresh settlement, after which that GC deletes the fragment without rechecking the debt (`crates/custodian/src/gc.rs:1082`), inside the newly recorded grace. The outstanding obligation does not protect a legacy mark (`crates/custodian/src/gc.rs:1057`). The new test's `AsTheStepLands` hook injects the operator write but never runs GC between that write and the settlement commit, so its passing grace assertions miss this ordering. Make the settlement handoff conflict with intervening reclaim authorization, including for oversized marks, and add a deterministic regression that pauses GC after authorization and resumes deletion after the drain commits. The two frozen T4 findings describe this same defect.

No additional reuse, simplification, or efficiency findings. Validation relied on target-source inspection and the frozen logs: CI and the red/green regression check passed; no tests were rerun.

<!-- pdca:leaf-complete -->

### Advisory — security-review

Assets: fragment durability, retirement/settlement metadata, and audit events; boundaries: metadata/coordination → custodian maintenance → D-server deletion authority (§14.1–14.2).

- NEEDS-HUMAN [impl] — **The new settlement write can acknowledge fresh grace after GC has authorized deletion.** At `crates/custodian/src/retirement/marks.rs:484` (target anchor for the replaced unreadable-mark arm), the added `Walk::owe` queues a settlement write that conditions only its settlement key, besides the obligation condition in `crates/custodian/src/retirement.rs:1024`. If an operator restores an old readable mark after the drain reads the damaged mark, an overlapping GC pass can commit its reclaim intent while both settlement keys are absent. The drain's debt batch can then commit too; GC proceeds directly from its successful intent to deletion (`crates/custodian/src/gc.rs:1082`), without observing the new debt. Thus a fragment can be deleted inside the grace now recorded for it, weakening **§14.5 Premature GC**. The deployed loop currently serializes these passes, so this finding concerns overlapping passes, an interleaving already tested for readable marks (`crates/dst/tests/custodian.rs:8754`). Serialize the debt handoff with reclaim authorization and add a deterministic regression covering repair and GC authorization before the debt commit, asserting that a successfully established grace protects the fragment. The new test's before-commit repair hook does not interleave GC there; this is the missing case for **§14.6–14.7**, not a request to reopen seeded coverage deferred to #660. The two frozen T4 findings describe this same race.

No additional defence weakening found. Read-only review; no builds or tests run. Frozen C4 evidence reports passing CI and red-to-green verification.

<!-- pdca:leaf-complete -->

### Finding triage — shadow mode, does not route (docs/finding-triage.md)

**Would:** stop-for-human — 1 DESIGN P0/P1 finding\(s\) for the human.  
**Today's rule (auto-iterate, as `pdca flow` applies it) decides:** rebuild.  
**Success criterion met (model's view):** no.

| Type | Prio | Finding | Where | Source |
|---|---|---|---|---|
| IMPL | P1 | An unrelated stuck retire:bytes obligation anywhere in the store now holds the repaired fragment and its vacated: row forever, where the base reclaimed it. | crates/custodian/src/vacated.rs:413-424 | advisory adversary \(also the deferred HUMAN items on criterion \(d\) under other bytes obligations\) |
| DESIGN | P1 | Under overlapping drain and GC passes, an operator repair followed by GC's reclaim-intent commit lets the drain's fresh settlement record land after deletion is already authorized, so the fragment is deleted at 0 of 60,000 ms of its recorded grace. | crates/custodian/src/retirement/marks.rs:484 | T4 batched multi-pass rubric review \(gating, 2 blocking\); reviewer C5/T3/T5; advisory code-review; advisory security-review; advisory adversary |
| IMPL | P2 | The threat-model row and the new test's header claim whole grace for repairs made just before the drain's step lands, which the GC interleaving falsifies. | docs/design/architecture/14-threat-model.md:154 | advisory adversary |
| IMPL | P3 | The #1182 compatibility-comment correction was challenged as out of scope and overbroad, but the human already decided at plan review to keep it, narrowed to the settlement-record, pre-release rule. | crates/custodian/src/orphan\_identity.rs:171-172 | open-items §6 \(earlier plan-review objection\) |
| HUMAN | P3 | Criterion \(d\) is tested only for an operator who acts after the drain's step that met the mark, never earlier. | crates/custodian/tests/unreadable\_mark\_on\_an\_owed\_position.rs:193-194 | deferred HUMAN finding \(earlier round\) |
| HUMAN | P3 | Whether the surviving progress-condition mutants are equivalent or need a regression is still unsettled. | patch.diff:660 | deferred HUMAN finding \(earlier round, C5\) |

Proposed follow-up issues (IMPL P3):

* Verify orphan\_identity.rs rollback comment cites only the section 8.7 settlement-record rule

Notes: This is round 5, after 4 auto-iterations, with a 225 KB patch. The red T4 gate's two blocking findings are the single race above, and the reviewer, code-review and security-review all say so. The adversary argues convincingly that no drain-side change can fix it and that it pre-exists on the base, so another rebuild aimed at the drain's commit would likely waste a round. The human should choose between accepting it as a stated limit \(then record-reject the T4 items in review-rejected.md and narrow the docs\) and opening a GC-side issue. The deferred ADR-0045 items \(Debt::supersede overwriting malformed records, the scoped-exception decision, the 'rule conflict but no data loss' item\) appear resolved by this attempt's spare-key design; the reviewer and adversary both confirm damaged rows are preserved, so the human can likely tick them off. The spare key vacated:&lt;position&gt;:spare is a new persisted format addition, covered by the section 8.7 pre-release rule, that ADR-0050 decision 7 wants in the release notes; the human should accept that consciously at sign-off. In serial operation the gates are green: CI, red to green \(7 of 8 red pre-fix, 8 of 8 green\) and diff coverage at 92.2%.

## 6. NEEDS-HUMAN — items the human must clear before sign-off
- [ ] C5 Causal adequacy — Make the settlement handoff exclude an already-authorized reclaim — both reviewer cases lose the fragment at 0 of 60,000 ms despite committed fresh grace evidence (`patch.diff:451`, `patch.diff:808`, `reviewer-race.log:7`).
- [ ] T5 Judgment — Add the operator-repair → GC-intent → settlement-commit interleaving to the regression — the supplied before/after hook runs GC later and therefore misses the C5 defect (`patch.diff:2052`, `patch.diff:2690`, `reviewer-race.log:33`).
- [ ] Validation — fitness-to-purpose — Confirm operator fitness after the race is corrected — the spare-key rollout restriction and recovery rules for damaged settlement records need operational acceptance; passing tests cannot make that decision (`patch.diff:888`, `patch.diff:909`, `brief.md:31`).
- [ ] **Any unrelated stuck obligation now holds the fragment forever, even after the operator repairs its mark. The base reclaimed it** (`crates/custodian/src/vacated.rs:413-424`; new dependency introduced at `crates/custodian/src/retirement/marks.rs:484`).
- [ ] **The two blocking T4 findings are one real interleaving, but no change to the drain's commit can fix it** (`crates/custodian/src/retirement/marks.rs:484`, `crates/custodian/src/gc.rs:1074`). Please adjudicate it rather than send it back for another rebuild.
- [ ] **The patch claims more than that interleaving allows** (`docs/design/architecture/14-threat-model.md:154`, and the header of the new `crates/custodian/tests/unreadable_mark_on_an_owed_position.rs`).
- [ ] **Fresh settlement can commit after GC has authorized deletion.** `crates/custodian/src/retirement/marks.rs:484` (target-source anchor for the replacement unreadable-mark branch) and `crates/custodian/src/retirement.rs:1025` (batch assembly): the new `Walk::owe` / `owed.record.write` path conditions its write on the settlement key, but not on the orphan mark. After the drain reads an unreadable mark, an operator can replace it with an expired legacy mark; overlapping GC can then commit its reclaim intent while both settlement keys are absent. The drain can still commit its fresh settlement, after which that GC deletes the fragment without rechecking the debt (`crates/custodian/src/gc.rs:1082`), inside the newly recorded grace. The outstanding obligation does not protect a legacy mark (`crates/custodian/src/gc.rs:1057`). The new test's `AsTheStepLands` hook injects the operator write but never runs GC between that write and the settlement commit, so its passing grace assertions miss this ordering. Make the settlement handoff conflict with intervening reclaim authorization, including for oversized marks, and add a deterministic regression that pauses GC after authorization and resumes deletion after the drain commits. The two frozen T4 findings describe this same defect.
- [ ] **The new settlement write can acknowledge fresh grace after GC has authorized deletion.** At `crates/custodian/src/retirement/marks.rs:484` (target anchor for the replaced unreadable-mark arm), the added `Walk::owe` queues a settlement write that conditions only its settlement key, besides the obligation condition in `crates/custodian/src/retirement.rs:1024`. If an operator restores an old readable mark after the drain reads the damaged mark, an overlapping GC pass can commit its reclaim intent while both settlement keys are absent. The drain's debt batch can then commit too; GC proceeds directly from its successful intent to deletion (`crates/custodian/src/gc.rs:1082`), without observing the new debt. Thus a fragment can be deleted inside the grace now recorded for it, weakening **§14.5 Premature GC**. The deployed loop currently serializes these passes, so this finding concerns overlapping passes, an interleaving already tested for readable marks (`crates/dst/tests/custodian.rs:8754`). Serialize the debt handoff with reclaim authorization and add a deterministic regression covering repair and GC authorization before the debt commit, asserting that a successfully established grace protects the fragment. The new test's before-commit repair hook does not interleave GC there; this is the missing case for **§14.6–14.7**, not a request to reopen seeded coverage deferred to #660. The two frozen T4 findings describe this same race.
- [ ] C5 surviving mutants on the bundle diff (cargo mutants --in-diff) NEVER RAN — deferred to the settled round, which did not run on this patch; `pdca run <id>` runs it
- [ ] T4 batched multi-pass rubric review (3x codex, union, triaged) FAILED (gating) — review-branch: 2 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_1181/review-
- [ ] **Separate, overbroad compatibility change.** `brief.md:49-52` adds a correction “left over from #1182” and requires saying that no older custodian may run “on a store a newer one has used.” The supplied #1181 thread asks for an escape from the unreadable-mark retirement hold, restored expired-lease reclamation, and a red-before-fix test (`notes.json`, “Done when”); this compatibility correction is independently shippable. Moreover, the cited architecture rule is narrower: “Until the first production release, no custodian older than this record may run on a store once one may exist” (`$PDCA_TARGET/docs/design/architecture/08-crosscutting-concepts.md:95`), specifically the settlement record. That restriction is already documented at `$PDCA_TARGET/crates/custodian/src/vacated.rs:43-49` and `crates/custodian/src/orphan_identity.rs:162-164`. Remove the #1182 cleanup from this brief, or explain why this fix requires it and preserve the existing record-specific, pre-release restriction instead of introducing a blanket downgrade prohibition.
- [ ] **Success criterion (d) is proven only for an operator who acts after the drain has met the mark.** The earliest case tested is "straight after the drain's step that met the mark" (`crates/custodian/tests/unreadable_mark_on_an_owed_position.rs:193-194`).
- [ ] C5 Causal adequacy — Decide whether three surviving progress-condition mutants are equivalent in reachable drain states or require a regression — the full 933-test suite does not distinguish them, so that part of the causal evidence remains unsettled (`patch.diff:660`, `review-mutants-full.log:8`).
- [ ] **Criterion (d) fails while any other bytes obligation is present** (`crates/custodian/src/vacated.rs:413-421`, post-patch 445; `crates/custodian/src/gc.rs:2258-2261`). The drain now hands the damaged position to `settle_all`, which settles nothing while *any* `retire:bytes:` row exists, whatever that row names.
- [ ] **The drain overwrites a settlement record it cannot read, which the ADR forbids as written** (`Debt::supersede`, post-patch `crates/custodian/src/vacated.rs:219-234`; `docs/design/adr/0045-metadata-validation-boundaries.md`, decision 3: maintenance loops must "never act on or rewrite a malformed record").
- [ ] **After the operator repairs the mark, the fragment is reclaimed only if a GC pass finds no `retire:bytes:` obligation anywhere in the store.** `crates/custodian/src/vacated.rs:445-453` leaves every settlement record in place while any obligation is present. The brief asked for this rule to be checked against the new use. Criterion (d) has no such condition, and every test here uses a store with a single obligation. Two runs show the effect:
- [ ] T5 Judgment — Decide whether to authorize a scoped ADR-0045 exception or require a preserving design — automatic replacement destroys malformed settlement bytes that current policy reserves for operator action (`patch.diff:757`, `docs/design/adr/0045-metadata-validation-boundaries.md:58`).
- [ ] **After the operator repairs the mark, the fragment still waits for every other obligation in the store. On the base it did not.** `crates/custodian/src/vacated.rs:413` settles no record while any `retire:bytes:` row exists (`crates/custodian/src/gc.rs:2258`). The base drain marked the position itself once the mark was cleared, so it never depended on that rule. Now it does. I ran two probes in the new test's own rig: a flat object is deleted, its mark is damaged, and the operator clears the mark.
- [ ] **The T4 blocking finding is correct as a rule conflict, but I found no data loss behind it.** `Debt::supersede` (`crates/custodian/src/vacated.rs:233-235` *(patched)*) overwrites a settlement record that does not decode. ADR-0045 decision 3 says maintenance loops MUST "never act on or rewrite a malformed record" (`docs/design/adr/0045-metadata-validation-boundaries.md:55-58`). I looked for a case where the lost record said more than its replacement and found none: the obligation still names the position, and the new record grants a whole grace. There is a precedent, since a mover's pre-mark already deletes such a record unread (`crates/custodian/src/premark.rs:572`). Another build round will not settle this: round 1 rejected both holding the obligation on the damaged record and finishing past it. **Decision:** accept the exception and record it in ADR-0045, which the patch leaves unchanged, or refuse it and choose which of those two costs to take.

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
- Iteration delta (if iterating): Auto-iterate (round 5): rebuilding for the implementation-level findings — C5 Causal adequacy — Make the settlement handoff exclude an already-authorized reclaim — both reviewer cases lose the fragment at 0 of 60,000 ms despite committed fresh grace evidence (`patch.diff:451`, `patch.diff:808`, `reviewer-race.log:7`).; T5 Judgment — Add the operator-repair → GC-intent → settlement-commit interleaving to the regression — the supplied before/after hook runs GC later and therefore misses the C5 defect (`patch.diff:2052`, `patch.diff:2690`, `reviewer-race.log:33`).; **Any unrelated stuck obligation now holds the fragment forever, even after the operator repairs its mark. The base reclaimed it** (`crates/custodian/src/vacated.rs:413-424`; new dependency introduced at `crates/custodian/src/retirement/marks.rs:484`).; **The patch claims more than that interleaving allows** (`docs/design/architecture/14-threat-model.md:154`, and the header of the new `crates/custodian/tests/unreadable_mark_on_an_owed_position.rs`).; **Fresh settlement can commit after GC has authorized deletion.** `crates/custodian/src/retirement/marks.rs:484` (target-source anchor for the replacement unreadable-mark branch) and `crates/custodian/src/retirement.rs:1025` (batch assembly): the new `Walk::owe` / `owed.record.write` path conditions its write on the settlement key, but not on the orphan mark. After the drain reads an unreadable mark, an operator can replace it with an expired legacy mark; overlapping GC can then commit its reclaim intent while both settlement keys are absent. The drain can still commit its fresh settlement, after which that GC deletes the fragment without rechecking the debt (`crates/custodian/src/gc.rs:1082`), inside the newly recorded grace. The outstanding obligation does not protect a legacy mark (`crates/custodian/src/gc.rs:1057`). The new test's `AsTheStepLands` hook injects the operator write but never runs GC between that write and the settlement commit, so its passing grace assertions miss this ordering. Make the settlement handoff conflict with intervening reclaim authorization, including for oversized marks, and add a deterministic regression that pauses GC after authorization and resumes deletion after the drain commits. The two frozen T4 findings describe this same defect.; **The new settlement write can acknowledge fresh grace after GC has authorized deletion.** At `crates/custodian/src/retirement/marks.rs:484` (target anchor for the replaced unreadable-mark arm), the added `Walk::owe` queues a settlement write that conditions only its settlement key, besides the obligation condition in `crates/custodian/src/retirement.rs:1024`. If an operator restores an old readable mark after the drain reads the damaged mark, an overlapping GC pass can commit its reclaim intent while both settlement keys are absent. The drain's debt batch can then commit too; GC proceeds directly from its successful intent to deletion (`crates/custodian/src/gc.rs:1082`), without observing the new debt. Thus a fragment can be deleted inside the grace now recorded for it, weakening **§14.5 Premature GC**. The deployed loop currently serializes these passes, so this finding concerns overlapping passes, an interleaving already tested for readable marks (`crates/dst/tests/custodian.rs:8754`). Serialize the debt handoff with reclaim authorization and add a deterministic regression covering repair and GC authorization before the debt commit, asserting that a successfully established grace protects the fragment. The new test's before-commit repair hook does not interleave GC there; this is the missing case for **§14.6–14.7**, not a request to reopen seeded coverage deferred to #660. The two frozen T4 findings describe this same race.; T4 batched multi-pass rubric review (3x codex, union, triaged) FAILED (gating) — review-branch: 2 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_1181/review-. Deferred, not addressed here: 2 finding(s) that need human judgment, held in deferred-findings.json for the human at handover — not build work
- By / date: auto-iterate / 2026-12-28

## 10. Act candidates (hints for the next Act review)
- Plan advisory: 1 finding(s); brief revised: yes (plan-advisory-*.md)
- (empty is the common case)
