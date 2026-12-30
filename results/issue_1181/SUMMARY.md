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
- C4 per-fix red->green: this patch's test red pre-fix, green post-fix: pass — run-verify.sh: PASS — red without the fix, green with it (17 test(s) ran, 17 red without the fix).
- C4 diff coverage: changed lines executed by the patch's tests: pass — diff coverage 89.2% — 198 of 222 instrumentable changed lines executed (floor 80%); 222 of 645 changed lines were instru
- C5 surviving mutants on the bundle diff (cargo mutants --in-diff): pending — deferred to the settled round (rounds = "settled")

## 4. Conformance (Check — stack)
- T1 Structure: none — (no gate configured)
- T2 Shape: none — (no gate configured)
- T3 Runtime: none — (no gate configured)
- T4 batched multi-pass rubric review (3x codex, union, triaged): pass — review-branch: 0 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_1181/review-
- T4 contribution artifacts complete (user-impact opener + tracker id in both): deferred — pr-description.md not drafted yet — the substantive T4 audit of the contribution artifacts runs at publish
- T4 tikv feature compiles (crate + server selection arms): pass —     Finished `dev` profile [unoptimized + debuginfo] target(s) in 14.90s
- T5 Judgment: none — reviewer + human sign-off
- T5 judgment: → see §5.

## 5. Advisory review (artifact-only, decorrelated)
Reviewer ran without build-notes.md. Summary:

Issue #1181: make an unreadable orphan mark hold only its own fragment; independent checks support the fix, with mutation-audit, prior-art, and fitness decisions still owed.

| Item | Verdict | Basis |
|------|---------|-------|
| C1 Spec | PASS | The acceptance criteria distinguish local quarantine, healthy-fragment grace, and expired-lease progress; retained session records remain outside scope (`brief.md:11`, `brief.md:43`). |
| C2 Reproduction (red pre-fix) | PASS | Independently reverting production code reproduced the original persistent `unreadable-mark` hold for delete, overwrite, and Complete; all 17 tests failed (`reviewer-red.log:65`, `reviewer-red.log:105`). |
| C3 Change | PASS | The changes address retirement progress and its settlement/GC dependencies, update the living protocol docs, and add exactly one integration-test file that compiles against the pre-fix API (`patch.diff:588`, `patch.diff:1689`, `patch.diff:3190`, `reviewer-red.log:1`). |
| C4 Verification (red→green) | PASS | Restoring the patch passed all 17 regression tests and 323 neighboring/unit/key tests; independent scanners passed, and the frozen full-CI log reports completion (`reviewer-verification.log:350`, `reviewer-keys.log:203`, `reviewer-scanners.log:1`, `gate-logs/C4-ci.log:6762`). |
| C5 Causal adequacy | NEEDS-HUMAN | Decide whether to await the settled-round mutation audit — `C5-mutants` is pending with no frozen log and its configured wrapper is unavailable here; surviving-mutant adequacy remains unverified despite the reproduced functional fix (`check-gates.json:69`). |
| T1 Structure | PASS | Per-position protection remains in the existing settlement subsystem behind `MetadataStore`; GC and both mover paths account for the second slot, preserving dependency direction (`patch.diff:235`, `patch.diff:370`, `patch.diff:401`, `patch.diff:1237`). |
| T2 Shape | PASS | Canonical record/key handling and the existing retained-position holds remain explicit; key-format tests, formatting, spelling, and documentation checks pass (`patch.diff:1167`, `reviewer-keys.log:203`, `reviewer-scanners.log:1`). |
| T3 Runtime | PASS | The exercised cases preserve damaged bytes, enforce grace at deletion, release unrelated garbage after draining, and stay within transaction budgets; additional reads are charged and GC intent batches shrink to 125 (`patch.diff:189`, `patch.diff:730`, `reviewer-verification.log:166`, `reviewer-verification.log:350`). |
| T4 Contribution | NEEDS-HUMAN | Confirm the affected-path closed/rejected-work sweep — all 20 paths were checked through available target history, but the brief's negative tracker-search result has no inspectable closed/rejected file-list evidence in this bundle (`reviewer-prior-art.log:1`, `brief.md:74`). |
| T5 Judgment | PASS | Deterministic cases now exercise repair before/after claim and grace commits, paused GC deletion, interrupted drains, and damaged settlement records; the recorded #660 seeded-DST deferral is settled and accurately described (`patch.diff:959`, `patch.diff:1716`, `patch.diff:3221`, `reviewer-verification.log:350`). |
| Validation — fitness-to-purpose | NEEDS-HUMAN | Accept the operational contract — repaired fragments receive the drain-recorded grace, an already-authorized reclaim can precede that grace, and the spare namespace requires the documented custodian upgrade/rollback restriction (`patch.diff:1716`, `patch.diff:3208`). |

No new implementation defect was established. The original cluster-wide hold is removed in the tested scope, and the claim-before-grace protocol passes the previously missing GC-authorization ordering. This is advisory evidence, not acceptance approval.

The independent verification used real in-memory redb and the supplied production writers/`reconcile_step` test, with deterministic metadata/fragment seams for interleavings. It did not exercise a deployed cluster. The brief declares no external dependency, and the required compiler and runtime were exercised without a replacement tool. The test's seeded-DST limitation remains the tracked #660 deferral, not a new finding. A Tier-1 disk-fault or Tier-2 kill/reconstruct follow-up is warranted for operational durability observation, as the target rubric requests for custodian changes.

The verification results are reproducible from the sandbox source copy:

- Patched regression: 17 passed (`reviewer-green.log:167`). Reverting only production hunks while retaining the same test: 17 failed, including the three direct acceptance cases (`reviewer-red.log:65`, `reviewer-red.log:105`). Restoring those hunks: 17 passed again (`reviewer-verification.log:350`).
- Neighboring suites: custodian library 143, reclaim intent 9, multipart retirement marks 26, oversized readers 123, and multipart keys 22; all passed (`reviewer-verification.log:151`, `reviewer-verification.log:166`, `reviewer-verification.log:198`, `reviewer-verification.log:327`, `reviewer-keys.log:203`).
- Independent validators: `cargo fmt --all -- --check`, `typos`, docs lint, and a 102-page render/link audit all passed (`reviewer-scanners.log:1`).

The frozen gates have the following evidence boundaries. Their instance-scoped wrappers were not invoked from the target checkout; their captured output was inspected instead of treating absent wrappers as defects.

| Gate evidence | Verdict | Basis |
|---------------|---------|-------|
| C4-ci | PASS | The log includes fmt, clippy, build, workspace tests, dependency checks, conformance, statics, and DST, ending with all checks passed; this full run is frozen evidence, not an independent full-CI rerun (`gate-logs/C4-ci.log:30`, `gate-logs/C4-ci.log:6032`, `gate-logs/C4-ci.log:6762`). |
| C4-verify | PASS | The frozen run records 17 green and 17 red; the independent run confirms both outcomes and the direct hold symptom (`gate-logs/C4-verify.log:14`, `gate-logs/C4-verify.log:108`, `gate-logs/C4-verify.log:163`). |
| C4-diff-cov | PASS | The log reports 198/222 instrumentable changed lines covered, 89.2%, above 80%; 423 other changed lines are unscored, so this is not coverage of every changed line (`gate-logs/C4-diff-cov.log:1189`). |
| C5-mutants | NEEDS-HUMAN | Obtain or accept awaiting the settled-round mutation result — the manifest supplies neither an executed result nor a log for this row (`check-gates.json:69`). |
| T4-batch-review | PASS | The captured output reports three clean passes and zero blocking findings; it contains their summary, not their underlying transcripts (`gate-logs/T4-batch-review.log:10`). |
| T4-contribution | N/A | Publication artifacts are absent by design; the substantive contribution audit is owed to the mandatory publish rerun (`gate-logs/T4-contribution.log:10`). |
| host-tikv | PASS | The captured output shows actual TiKV crate and server-feature clippy compilation completing; it does not claim a live TiKV integration run (`gate-logs/host-tikv.log:2`, `gate-logs/host-tikv.log:213`). |

The supplied target differs from the frozen gate worktree. `$PDCA_TARGET` resolves to the shared worktree at commit `566c0ae`, with unrelated changes, rather than the advertised disposable patch-applied copy. Two documentation hunks do not apply there (`reviewer-target-state.log:1`, `reviewer-target-state.log:24`). This is a target-state caveat, not a patch defect or C4 failure. No target files were changed by this review. A target-HEAD archive inside this sandbox accepted all code hunks unchanged. Documentation checks used the exact preimage blobs named by the patch, read from the target's Git object store, then applied the documentation hunks. Changed-source citations therefore use `patch.diff`; target history and the target's root `AGENTS.md` supplied the standing conventions. All scratch artifacts remain inside the harness-owned review directory.

The causal review found no optional-capability probe or load-time symptom guard. The drain transfers durable protection to an independently settled position, which removes the whole-obligation hold. A position with both settlement slots unreadable still requires operator repair, as the explicit test and hold state require; that multiple-record case does not contradict the specified single-mark isolation (`patch.diff:468`, `patch.diff:989`).

<!-- pdca:leaf-complete -->

### Advisory — adversary

# Adversarial review: issue 1181, iteration 6

**Result: I could not refute the fix.** One residual case needs a human's risk decision. The rest are small notes that do not justify another build round.

Line numbers are on the unpatched target at `$PDCA_TARGET`; names of new code are from `patch.diff`. I ran everything in a throwaway clone of the target. There the patch applies cleanly except for hunks in `05-building-block-view.md` and `06-runtime-view.md`, which I read against the versions the patch was cut from.

## Needs a decision

- NEEDS-HUMAN [human] — **In one case the drain still records a full grace over a fragment that GC deletes at once, and the threat model says it never does** (`docs/design/architecture/14-threat-model.md:154`; code at `crates/custodian/src/retirement/marks.rs:480`).
  - **Claim:** the patched row says "where GC has already decided to reclaim the fragment, under a mark an operator put back, the drain records no grace for it".
  - **Failing order, reproduced:**
    1. The drain reads an unreadable mark.
    2. An operator puts an old mark back.
    3. An overlapping GC pass commits its `reclaiming` swap and stops just before the delete.
    4. The `vacated:` record at that position becomes undecodable.
    5. The drain claims `vacated-spare:`, reads `reclaiming` beside a record nobody can read, and commits a fresh grace.
    6. GC resumes and deletes the fragment 0 ms into that 60,000 ms grace.
  - **Already known to the builder:** the new `retirement/unmarkable.rs` module doc admits this in brackets and says nothing at the position tells the two cases apart. Neither the threat-model row nor `06-runtime-view.md` mentions it.
  - **A nearer gap in the same row:** after the claim, if the operator puts back a mark that is already `reclaiming`, the fragment also goes at once although GC had decided nothing. The patch's own test accepts this (`Race::taken`, `unrecorded && PutsReclaiming`).
  - **Severity: low.** The reproduced order needs two damaged values, an operator repair and overlapping passes, and GC had already chosen to delete.
  - **Decision:** accept the residual and add one clause to the row, or ask for a different rule at a `reclaiming` mark beside an unreadable record.

## Attempts that did not refute it

- **Red to green evidence: holds.** I re-ran both legs: 17 of 17 pass with the patch, and 17 of 17 fail with the production code reverted. The test drives `reconcile_step` and the production writers, not a copy.
  - "17 red" overstates the proof. Eight tests fail on the reported defect: the obligation is held as `unreadable-mark` (`crates/custodian/src/retirement/marks.rs:484`). The other nine (seven `r_*`, `s_between_two_steps_of_the_drain`, `s_neither_record_can_be_read`) fail only because the base has no claim step or no new hold name. Eight are enough.
- **The round 5 race (repair, then GC intent, then settlement commit): closed.** I ran 1,499 seeded random interleavings of up to five overlapping drain and GC passes. They included passes killed midway, clock movement, all four repairs, and a `vacated:` record that was absent or damaged from the start. No fragment was deleted inside a recorded grace, and every run drained and cleaned up.
  - The probe can detect the defect: with the drain's second read of the mark disabled, 8 of 299 seeds failed.
  - With the `vacated:` record damaged midway, 34 of 999 further seeds tripped a check. I looked at the last 14: one was the early delete above, and 13 were my own check being too strict (deletes long after the grace, once the operator had cleared everything). I did not look at the other 20.
- **The new test's strength: good.** Five hand mutations were all caught: `owed_at` checking one key, the intent requiring one key absent, the grace commit counting as evidence for deletes, no immediate replan after a claim, and ignoring `reclaiming` on the second read. The `C5-mutants` row is still pending, so this does not replace it.
- **Reuse of an obligation's name: harmless.** The patch says "a token is never reused", but an inode id can be handed out again after a counter reset (`crates/core/src/inode_alloc.rs:43-49`). Chunk ids are not reused, so a new obligation never names an old position. The worst effect is a leftover claim or mark that waits for one more drain.
- **Deadlocks between the drain and GC: none found.** I checked a `reclaiming` mark beside this drain's claim, beside another writer's record, and with either key unreadable.

## Notes, no action required

- **One new line has no test.** If the movers' pre-mark deletes only `vacated:` and not `vacated-spare:` (`crates/custodian/src/premark.rs:572`, `crates/custodian/src/reconstruction/staged.rs:582`), the whole `wyrd-custodian` suite still passes. I found no reachable failure, because a spare record stands only where a removed object was and its chunk ids are never placed again. If the file is reopened, add the second key to the case at `crates/custodian/tests/staged_repair.rs:958`.
- **A comment went stale.** `crates/custodian/src/gc.rs:204-205` still says a reclaim intent "costs one more" operation than a two-operation record. With the second key it costs two more.
- **A new sentence is too strong.** The text added after `crates/custodian/src/vacated.rs:67` says the drain "never returns to a position it has answered for". It does within an unfinished segmented step, which `s_between_two_steps_of_the_drain` relies on.

<!-- pdca:leaf-complete -->

### Advisory — code-review

No findings on either lens: introduced correctness bugs, or actionable reuse, simplification, and efficiency improvements.

Reviewed the diff against the read-only target source and frozen gate evidence, including the claim/settlement handoff, GC interleavings, cursor progress, operation budgets, and regression assertions. Frozen evidence reports CI passing, all 17 new regression tests green with the fix and red without it, and 89.2% instrumentable diff coverage. No builds or tests were rerun.

<!-- pdca:leaf-complete -->

### Advisory — security-review

Assets and boundaries: bulk fragments, retirement/orphan/settlement metadata and atomic commits; custodian deletion authority across metadata and D-server boundaries (§14.1–§14.2).

- `docs/design/architecture/14-threat-model.md:154` — **Qualify the new §14.7 Premature GC assertion.** It says an already-authorized reclaim makes the drain record no grace. The new `unmarkable::past` path, introduced at target anchor `crates/custodian/src/retirement/marks.rs:480`, explicitly documents an exception: a settlement record damaged after reclaim authorization can cause the drain to record fresh grace beside a `reclaiming` mark while the outstanding reclaim can still delete the fragment. The successful-intent deletion path at `crates/custodian/src/gc.rs:1082` does not recheck that record. Reflect this documented corruption/concurrency limitation in the threat model rather than asserting the unconditional property (§14.5 Premature GC; §14.7).

No additional defence weakening identified. Review was read-only; frozen evidence reports passing CI and all 17 new regression tests. No build or tests were run. Seeded coverage remains explicitly deferred to #660.

<!-- pdca:leaf-complete -->

### Finding triage — shadow mode, does not route (docs/finding-triage.md)

**Would:** stop-for-human — 4 HUMAN finding\(s\).  
**Today's rule (auto-iterate, as `pdca flow` applies it) decides:** stop-for-human.  
**Success criterion met (model's view):** yes.

| Type | Prio | Finding | Where | Source |
|---|---|---|---|---|
| HUMAN | P1 | The patch adds a persisted claim value and a \`vacated-spare:\` key that a custodian with #1311 but without this patch cannot see, so a rollback could delete a protected fragment. | patch.diff:3208 \(crates/core/src/metadata.rs:552\) | check-review \(Validation — fitness-to-purpose\); build-notes |
| HUMAN | P2 | The patched threat-model row says the drain never records grace over a fragment GC has already chosen to reclaim, but a residual case does exactly that and fragments are deleted 0 ms into a 60,000 ms grace. | docs/design/architecture/14-threat-model.md:154 \(code: crates/custodian/src/retirement/marks.rs:480, crates/custodian/src/gc.rs:1082\) | check-advisory-adversary \(NEEDS-HUMAN\); check-advisory-security-review |
| HUMAN | P2 | The size backstop trips at 15 production files and 5 test files after 5 auto-iterations, and it recommends answering iterate-plan and splitting. | size-signal.json | size backstop |
| IMPL | P3 | There is no inspectable closed/rejected file-list evidence behind the brief's negative prior-art tracker search. | brief.md:74 | check-review \(T4 Contribution\) |
| IMPL | P3 | No test covers the mover pre-mark deleting \`vacated-spare:\` as well as \`vacated:\`, and the whole custodian suite passes without it. | crates/custodian/src/premark.rs:572; crates/custodian/src/reconstruction/staged.rs:582 | check-advisory-adversary |
| IMPL | P3 | A GC comment still says a reclaim intent costs one more operation, but with the second key it costs two more. | crates/custodian/src/gc.rs:204-205 | check-advisory-adversary |
| IMPL | P3 | A new sentence says the drain never returns to a position it has answered for, which is false within an unfinished segmented step. | crates/custodian/src/vacated.rs:67 | check-advisory-adversary |
| IMPL | P3 | The reviewer asks for a Tier-1 disk-fault or Tier-2 kill/reconstruct follow-up to observe the custodian change's durability operationally. | — | check-review |
| HUMAN | P3 | The brief still carries the one-sentence #1182 compatibility-comment correction that the plan reviewer asked to remove as out of scope. | brief.md:49-52 | open-items \(plan review\) |

Proposed follow-up issues (IMPL P3):

* Record closed/rejected-PR sweep evidence for #1181's affected paths before publish
* Cover vacated-spare deletion in the staged\_repair pre-mark test \(staged\_repair.rs:958\)
* Fix stale reclaim-intent operation-count comment in gc.rs
* Correct the 'never returns to an answered position' claim in vacated.rs docs
* Tier-1/Tier-2 durability run for unreadable-mark drain \(#1181\)

Notes: All gating gates pass: xtask ci, T4 batch review with 0 blocking, and host-tikv. Red→green is reproduced 17/17, and the adversary notes only 8 of those reds hit the original defect, which is enough. Diff coverage is 89.2%. C5-mutants is pending for the settled round, so I did not list it as a finding; the reviewer's C5 NEEDS-HUMAN rows and the deferred 'three surviving progress-condition mutants' item hinge on that result. Most deferred HUMAN items from earlier rounds appear to be resolved by this build and should be checked off rather than re-decided: the spare key avoids rewriting damaged records \(ADR-0045\), the drain's record no longer waits for other obligations, and the claim-then-reread closes the round-5 race. The reviewer's target checkout \(shared worktree at 566c0ae\) rejects two documentation hunks \(05-building-block-view.md and 06-runtime-view.md\), consistent with the declared conflicts with 1180 and 1274; expect a rebase.

## 6. NEEDS-HUMAN — items the human must clear before sign-off
- [x] C5 Causal adequacy — Decide whether to await the settled-round mutation audit — `C5-mutants` is pending with no frozen log and its configured wrapper is unavailable here; surviving-mutant adequacy remains unverified despite the reproduced functional fix (`check-gates.json:69`).
- [x] T4 Contribution — Confirm the affected-path closed/rejected-work sweep — all 20 paths were checked through available target history, but the brief's negative tracker-search result has no inspectable closed/rejected file-list evidence in this bundle (`reviewer-prior-art.log:1`, `brief.md:74`).
- [x] Validation — fitness-to-purpose — Accept the operational contract — repaired fragments receive the drain-recorded grace, an already-authorized reclaim can precede that grace, and the spare namespace requires the documented custodian upgrade/rollback restriction (`patch.diff:1716`, `patch.diff:3208`).
- [x] C5-mutants — Obtain or accept awaiting the settled-round mutation result — the manifest supplies neither an executed result nor a log for this row (`check-gates.json:69`).
- [x] **In one case the drain still records a full grace over a fragment that GC deletes at once, and the threat model says it never does** (`docs/design/architecture/14-threat-model.md:154`; code at `crates/custodian/src/retirement/marks.rs:480`).
- [x] C5 surviving mutants on the bundle diff (cargo mutants --in-diff) NEVER RAN — deferred to the settled round, which did not run on this patch; `pdca run <id>` runs it
- [x] **Separate, overbroad compatibility change.** `brief.md:49-52` adds a correction “left over from #1182” and requires saying that no older custodian may run “on a store a newer one has used.” The supplied #1181 thread asks for an escape from the unreadable-mark retirement hold, restored expired-lease reclamation, and a red-before-fix test (`notes.json`, “Done when”); this compatibility correction is independently shippable. Moreover, the cited architecture rule is narrower: “Until the first production release, no custodian older than this record may run on a store once one may exist” (`$PDCA_TARGET/docs/design/architecture/08-crosscutting-concepts.md:95`), specifically the settlement record. That restriction is already documented at `$PDCA_TARGET/crates/custodian/src/vacated.rs:43-49` and `crates/custodian/src/orphan_identity.rs:162-164`. Remove the #1182 cleanup from this brief, or explain why this fix requires it and preserve the existing record-specific, pre-release restriction instead of introducing a blanket downgrade prohibition.
- [x] size backstop — this slice is behaving oversized: patch touches 15 production file(s), 5 test file(s) (threshold 15 production files). Recommend answering `iterate-plan` at sign-off and authoring the split in the re-plan (`pdca split`), rather than `iterate-do`: a slice that is too big yields implementation-shaped findings every round, and splitting authors briefs, which is Plan's beat.
- [x] **Success criterion (d) is proven only for an operator who acts after the drain has met the mark.** The earliest case tested is "straight after the drain's step that met the mark" (`crates/custodian/tests/unreadable_mark_on_an_owed_position.rs:193-194`).
- [x] C5 Causal adequacy — Decide whether three surviving progress-condition mutants are equivalent in reachable drain states or require a regression — the full 933-test suite does not distinguish them, so that part of the causal evidence remains unsettled (`patch.diff:660`, `review-mutants-full.log:8`).
- [x] **Criterion (d) fails while any other bytes obligation is present** (`crates/custodian/src/vacated.rs:413-421`, post-patch 445; `crates/custodian/src/gc.rs:2258-2261`). The drain now hands the damaged position to `settle_all`, which settles nothing while *any* `retire:bytes:` row exists, whatever that row names.
- [x] **The drain overwrites a settlement record it cannot read, which the ADR forbids as written** (`Debt::supersede`, post-patch `crates/custodian/src/vacated.rs:219-234`; `docs/design/adr/0045-metadata-validation-boundaries.md`, decision 3: maintenance loops must "never act on or rewrite a malformed record").
- [x] **After the operator repairs the mark, the fragment is reclaimed only if a GC pass finds no `retire:bytes:` obligation anywhere in the store.** `crates/custodian/src/vacated.rs:445-453` leaves every settlement record in place while any obligation is present. The brief asked for this rule to be checked against the new use. Criterion (d) has no such condition, and every test here uses a store with a single obligation. Two runs show the effect:
- [x] T5 Judgment — Decide whether to authorize a scoped ADR-0045 exception or require a preserving design — automatic replacement destroys malformed settlement bytes that current policy reserves for operator action (`patch.diff:757`, `docs/design/adr/0045-metadata-validation-boundaries.md:58`).
- [x] **After the operator repairs the mark, the fragment still waits for every other obligation in the store. On the base it did not.** `crates/custodian/src/vacated.rs:413` settles no record while any `retire:bytes:` row exists (`crates/custodian/src/gc.rs:2258`). The base drain marked the position itself once the mark was cleared, so it never depended on that rule. Now it does. I ran two probes in the new test's own rig: a flat object is deleted, its mark is damaged, and the operator clears the mark.
- [x] **The T4 blocking finding is correct as a rule conflict, but I found no data loss behind it.** `Debt::supersede` (`crates/custodian/src/vacated.rs:233-235` *(patched)*) overwrites a settlement record that does not decode. ADR-0045 decision 3 says maintenance loops MUST "never act on or rewrite a malformed record" (`docs/design/adr/0045-metadata-validation-boundaries.md:55-58`). I looked for a case where the lost record said more than its replacement and found none: the obligation still names the position, and the new record grants a whole grace. There is a precedent, since a mover's pre-mark already deletes such a record unread (`crates/custodian/src/premark.rs:572`). Another build round will not settle this: round 1 rejected both holding the obligation on the damaged record and finishing past it. **Decision:** accept the exception and record it in ADR-0045, which the patch leaves unchanged, or refuse it and choose which of those two costs to take.
- [x] **The two blocking T4 findings are one real interleaving, but no change to the drain's commit can fix it** (`crates/custodian/src/retirement/marks.rs:484`, `crates/custodian/src/gc.rs:1074`). Please adjudicate it rather than send it back for another rebuild.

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
- By / date: Eduard Ralph / 2026-12-28

## 10. Act candidates (hints for the next Act review)
- Plan advisory: 1 finding(s); brief revised: yes (plan-advisory-*.md)
- (empty is the common case)
- Follow-up for #1181: correct the threat-model sentence and two inaccurate comments (`gc.rs:204-205`, `vacated.rs`), cover the test gaps, and add the release-note line for `vacated-spare:` and the claim value.
