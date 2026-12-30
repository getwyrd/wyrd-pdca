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
- C4 per-fix red->green: this patch's test red pre-fix, green post-fix: pass — run-verify.sh: PASS — red without the fix, green with it (6 test(s) ran, 6 red without the fix).
- C4 diff coverage: changed lines executed by the patch's tests: pass — diff coverage 94.8% — 73 of 77 instrumentable changed lines executed (floor 80%); 77 of 329 changed lines were instrumen
- C5 surviving mutants on the bundle diff (cargo mutants --in-diff): pending — deferred to the settled round (rounds = "settled")

## 4. Conformance (Check — stack)
- T1 Structure: none — (no gate configured)
- T2 Shape: none — (no gate configured)
- T3 Runtime: none — (no gate configured)
- T4 batched multi-pass rubric review (3x codex, union, triaged): pass — review-branch: 0 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_1181/review-
- T4 contribution artifacts complete (user-impact opener + tracker id in both): deferred — pr-description.md not drafted yet — the substantive T4 audit of the contribution artifacts runs at publish
- T4 tikv feature compiles (crate + server selection arms): pass —     Finished `dev` profile [unoptimized + debuginfo] target(s) in 16.74s
- T5 Judgment: none — reviewer + human sign-off
- T5 judgment: → see §5.

## 5. Advisory review (artifact-only, decorrelated)
Reviewer ran without build-notes.md. Summary:

Review #1181: confine an unreadable orphan mark to its own fragment so retired-object reclamation and unrelated expired-lease GC can finish.

| Item | Verdict | Basis |
|------|---------|-------|
| C1 Spec | PASS | The containment, grace, operator-repair and eventual-cleanup requirements are falsifiable, with retained upload parts explicitly excluded (`brief.md:12`, `brief.md:43`). |
| C2 Reproduction (red pre-fix) | PASS | Independently reproduced all six assertion failures on the exact patch base: the retirement drain never finishes (`review-red-exact.log:13`, `review-red-exact.log:56`). |
| C3 Change | PASS | The change stays within generation/chunk-list containment and the approved rollback-comment correction; retained-part holds remain covered (`patch.diff:567`, `patch.diff:1148`, `brief.md:83`). |
| C4 Verification (red→green) | PASS | Independent exact-base reruns change six failures to six passes; both modified suites also pass, totaling 159 tests, consistent with the frozen CI evidence (`review-green-exact.log:38`, `review-green-exact.log:167`, `review-green-exact.log:179`, `gate-logs/C4-ci.log:6753`). |
| C5 Causal adequacy | NEEDS-HUMAN | Decide whether three surviving progress-condition mutants are equivalent in reachable drain states or require a regression — the full 933-test suite does not distinguish them, so that part of the causal evidence remains unsettled (`patch.diff:660`, `review-mutants-full.log:8`). |
| T1 Structure | PASS | The existing settlement-record and metadata-store seams can carry the obligation without a new backend dependency or storage subsystem (`patch.diff:223`, `patch.diff:633`, `patch.diff:761`). |
| T2 Shape | PASS | Stored mark encoding and the public API remain compatible; living architecture documentation covers the added writer, and the sole new test compiles before the production fix (`patch.diff:537`, `patch.diff:1288`, `review-red-exact.log:3`). |
| T3 Runtime | PASS | The added read spends the existing per-step budget, grace uses the drain's existing clock, and the all-damaged-list budget regression passes (`patch.diff:604`, `patch.diff:1114`, `crates/custodian/src/retirement.rs:1004`, `review-green-exact.log:38`). |
| T4 Contribution | N/A | Contribution artifacts are intentionally drafted after Check; their substantive audit must rerun at publish (`gate-logs/T4-contribution.log:10`). Prior art by affected path and the frozen rubric review were separately checked below. |
| T5 Judgment | PASS | The scope preserves the operator boundary and retained-record protections; the explicit seeded-DST deferral to #660 is settled under the standing protocol (`brief.md:55`, `brief.md:73`, `patch.diff:626`). |
| Validation — fitness-to-purpose | NEEDS-HUMAN | Accept operator-managed repair of the isolated fragment — automated checks establish the specified reclamation behavior, but the operational acceptability of that remaining repair obligation requires sign-off (`brief.md:23`, `patch.diff:313`). |

No confirmed production defect was found; C5 mutation adjudication and fitness-to-purpose remain human decisions. Independent red→green results support the stated fix, the prior round's damaged-settlement deadlock is covered, and the publish-time contribution audit remains deliberately outstanding.

The target-state mismatch was resolved for testing without changing the target. `$PDCA_TARGET` is a shared worktree at `6ee83b6`, with unrelated edits and missing #1180 content; it is not the disposable, patched repository described by the harness. Its own Git history contains `e4d1b61f12a051894c3fead8698b634c378cf25f`, which matches all thirteen existing-file preimages in `patch.diff`. I archived that revision inside this review directory, ran the new test against the unfixed production code, then applied the patch and checked all fourteen postimage hashes before rerunning. New/shifted source citations therefore use `patch.diff`; the target mismatch is not a patch defect (`review-target-state.log:1`).

Independent checks and frozen evidence have distinct scopes:

- **Independent execution:** `cargo test --offline --locked -p wyrd-custodian --test unreadable_mark_on_an_owed_position` produced six assertion failures before the fix. With the patch, that test plus `multipart_retirement_marks` and `oversized_value_readers` passed 6, 30 and 123 tests respectively. `cargo fmt --all -- --check`, `typos`, and the repository documentation linter also passed. The tests exercise production removal/reconciliation and real in-memory redb refusal of oversized values; the brief specifies no external dependency (`brief.md:62`).
- **Frozen gate adjudication:** the full CI log records 3,899 passing tests, zero failing tests, 16 ignored tests, conformance success, and the final all-checks-passed result. Diff coverage records 73/77 instrumentable changed lines (94.8%); 252 changed lines are unscored, not proven executed. The TiKV log shows real crate/server compilation, not a code-read substitute. These whole-gate results were read from their supplied logs, not independently rerun through instance-root wrappers (`gate-logs/C4-ci.log:6023`, `gate-logs/C4-ci.log:6753`, `gate-logs/C4-diff-cov.log:1141`, `gate-logs/C4-diff-cov.log:1158`, `gate-logs/host-tikv.log:213`).
- **Prior art:** inspected 210 merged-history commits selected by all fourteen affected paths, then all 595 closed PRs and the changed-file lists of all 30 unmerged PRs. Merged predecessors include routing [#1179](https://github.com/getwyrd/wyrd/pull/1179), settlement [#1325](https://github.com/getwyrd/wyrd/pull/1325), and reclaiming-mark grace [#1342](https://github.com/getwyrd/wyrd/pull/1342). The only closed/unmerged path overlap is [#647](https://github.com/getwyrd/wyrd/pull/647), a broad segmented-map implementation closed for needing smaller scope; it is not a rejected implementation of this unreadable-mark fix (`review-prior-art.log:80`). The supplied multi-pass review reports zero findings (`gate-logs/T4-batch-review.log:10`).

Mutation checking is **not a clean pass**. The independent diff-filtered run against the three selected suites tested 34 mutants: 10 caught, 7 survived, and 17 unviable (12 due to denied warnings and 5 to unsupported generated `Default` returns). Those compilation failures are not test kills. A second run with the full custodian suite and lint capping enabled confirmed all seven survivors; its unmutated baseline passed 933 tests, with one ignored (`review-mutants.log:37`, `review-mutants-full.log:3`, `review-mutants-full.log:11`).

Four survivors change accounting inside `owe`: operation decrement to increment/division, byte decrement to increment, and byte-cost addition to multiplication. The separate 233-read cap allows at most 116 debt writes, preserving the operation ceiling; even the multiplied byte charge remains below the available batch budget. These do not establish a behavioral test gap under the current bounds (`crates/custodian/src/retirement.rs:302`, `crates/custodian/src/retirement.rs:1193`, `patch.diff:604`, `patch.diff:630`). The remaining three change the idle/progress conjunctions in `finish` (`patch.diff:660`). No reachable failing scenario, nor a complete equivalence argument, was established for those three. **C5 therefore requests human adjudication of evidence, not a confirmed implementation defect**, and carries no `[impl]` tag. The harness's own settled-round mutation row remains pending; this independent run does not relabel it green (`check-gates.json:69`).

The C5 capability-probe smell-test does not fire: this change repairs the ownership/progress relationship for damaged data, rather than guarding a capability that should already be present. The same drain timestamp supplies the settlement mark, its write commits with obligation progress, and the original unreadable orphan bytes are preserved. No additional finding is raised for the tracked #660 deferral. Tier-1 disk-fault and Tier-2 kill/reconstruct observation would complement this custodian change; they are not claimed as executed here. No `INTEGRATION.md` was supplied or found under the target, so this report does not claim to clear any unavailable human-only checklist.

<!-- pdca:leaf-complete -->

### Advisory — adversary

# Adversarial review: issue 1181

**Basis.** Everything below comes from reading `patch.diff` against the target source and from the frozen gate logs. I ran no test. My one attempt at a scratch clone, to apply the patch and re-run the proof, was refused by this session's permission rules, and I did not work around that. `$PDCA_TARGET` does not have the patch applied, so line numbers are the target's unless marked "post-patch".

**Result.** I could not refute the core fix. Two points need a human decision, and one document claim is wrong.

## Findings

- NEEDS-HUMAN [human] — **Criterion (d) fails while any other bytes obligation is present** (`crates/custodian/src/vacated.rs:413-421`, post-patch 445; `crates/custodian/src/gc.rs:2258-2261`). The drain now hands the damaged position to `settle_all`, which settles nothing while *any* `retire:bytes:` row exists, whatever that row names.
  - Failing case: object A is deleted with an unreadable mark at P, and its drain finishes. An unrelated `{chunks}` obligation is held for good on a bad placement (`crates/custodian/src/retirement/marks.rs:998`). The operator clears the mark at P. Every GC pass then answers `retirement-owed`, and P's fragment is never reclaimed. A steady stream of routed deletes, with an obligation present at each GC pass, does the same.
  - A's other fragments are not affected, because their marks are checked against their own obligation only (`crates/custodian/src/gc.rs:914`, `1057`). So P depends on unrelated damage, which is what the brief's invariant forbids ("one damaged record limits only what it describes").
  - The brief asked for this rule to be checked against the new use. The patch keeps it and documents it. Every case in the new test file has exactly one obligation, so no test shows the effect.
  - The rule exists for records an older custodian left. A drain's record names its own obligation, so a keyed check like the one at `gc.rs:1057` may be enough. Decide whether to accept the limit, narrow the rule here, or file an issue.

- NEEDS-HUMAN [human] — **The drain overwrites a settlement record it cannot read, which the ADR forbids as written** (`Debt::supersede`, post-patch `crates/custodian/src/vacated.rs:219-234`; `docs/design/adr/0045-metadata-validation-boundaries.md`, decision 3: maintenance loops must "never act on or rewrite a malformed record").
  - The write has no precondition on the old value, and the audit event carries only the decoder's fault, so the damaged bytes are lost. If an operator repairs the record between the step's read and its commit, that repair is silently replaced.
  - The mover's rule in the same file is the opposite: a record that states no debt is "never rewritten" (`crates/custodian/src/vacated.rs:181-183`). The patch also changes the runtime view from "is never rewritten" to "rewritten by nothing but the drain" (`docs/design/architecture/06-runtime-view.md:88`).
  - The case for it is real. Leaving the record would bring back the iteration-1 leak or the permanent wait, and a mover's pre-mark already deletes such a record unread. But iteration 1 asked for the damaged record's exact-byte precondition, and this does something else. It is an exception to an ADR rule, so a human should accept it, and the ADR may need a note.

- NEEDS-HUMAN [impl] — **The threat model claims seeded simulation coverage that does not exist** (`docs/design/architecture/14-threat-model.md:154`). The patch adds "a fragment of a removed object under such a mark keeps the same grace, counted from the drain" to a row whose evidence ends "seeded in `wyrd-dst` `custodian`". The unreadable-mark property there covers moves only (`crates/dst/tests/custodian.rs:10541` onward), and the drain race there starts from a readable mark (`crates/dst/tests/custodian.rs:8754` onward). The patch's own comment on `Walk::owe` defers this coverage to #660. The deferral is settled; the row should say the drain case is covered by the deterministic test only.

## Notes, no action required

- **The new test's header claims more than it tests** (post-patch `crates/custodian/tests/unreadable_mark_on_an_owed_position.rs:20-22`). It says a damaged settlement record leaves the fragment "no less certain to go", for flat and segmented objects. The leg that damages the drain's own record runs only `Shape::Segmented` (line 1052). In a flat object the cursor has already passed the position (`crates/custodian/src/retirement/marks.rs:979`), so the record is not read again and the obligation finishes over two unreadable rows. If both are then cleared, nothing names the fragment. This needs two separate corruptions and is outside the brief's criterion, and the GC message now warns against clearing the record.
- **A unit-test comment is out of date** (`crates/custodian/src/vacated.rs:827-829`). It says the drain would wait for a reclaim while a record stands. After this patch it does not.
- **The red leg is one failure seen six times.** In `gate-logs/C4-verify.log` all six tests go red on the same assertion, "the drain never finishes" (post-patch test line 886). That proves (a). Legs (b), (c) and (d) were never seen red on their own. Reading them, a fix that skipped the mark without leaving a record would fail (d), so I do not think they are empty. The C5 mutation sweep, which would settle it, is still pending.

## Tried and could not refute

- **Production path.** The new test uses the production writers and `reconcile_step`. Only the damaged rows, part records and operator actions are planted.
- **Iteration-1 deadlock** (a `reclaiming` mark beside a damaged record). The step now replaces any record that is not its own and moves on. It waits for GC only when no record stands, and then GC has no record to stop it.
- **Iteration-1 leak.** Closed wherever a step reads the damaged record. What remains is the flat-object note above.
- **Grace restarting at every step.** A record carrying this obligation's event is left alone, so its first stamp holds.
- **Step limits and progress.** The extra read comes out of the 233 position reads, and a step that runs out resumes at the same position with a full budget. The record's write fits inside the space already reserved.
- **Records under a kept `part:` record.** Both hold arms are checked before the new one, so those holds are unchanged, as the brief requires.
- **Races with GC and the operator.** I traced the mark being cleared, replaced with an old one or made `reclaiming` between the drain's read and its commit. I found no order that deletes the fragment early once the drain's record has landed.
- **The rollback sentence** in `crates/custodian/src/orphan_identity.rs`. It points at the existing rule and adds none.

<!-- pdca:leaf-complete -->

### Advisory — code-review

No findings on either lens: no introduced correctness bugs or actionable reuse, simplification, or efficiency issues identified in this diff.

Reviewed cursor progress, settlement replacement, retained-record holds, grace preservation, read/batch budgets, and regression-test assertions against the read-only target source. Used the frozen gate evidence: CI passed, all six regression tests failed before the fix and passed afterward, and instrumentable diff coverage was 94.8%. No gates were rerun.

<!-- pdca:leaf-complete -->

### Advisory — security-review

Assets: bulk fragments, retirement/grace metadata, and the audit log; boundaries: the custodian’s L4 delete authority, L4/L5 metadata/coordination, and D-server storage.

- No security findings. The change anchored at `crates/custodian/src/retirement/marks.rs:484` preserves unreadable orphan marks and hands their grace obligation to a settlement record atomically with retirement progress, under the existing obligation precondition (`crates/custodian/src/retirement.rs:1024`). Settlement replacement derives its position and grace from the validated obligation. The existing clock source (`crates/custodian/src/retirement.rs:1007`), settlement preconditions and grace checks (`crates/custodian/src/vacated.rs:208`), and GC settlement guards (`crates/custodian/src/gc.rs:791`, `crates/custodian/src/gc.rs:891`, `crates/custodian/src/gc.rs:1001`) remain intact. No weakening identified under §14.5 Premature GC, Clock skew, Torn write, or Oversized metadata value.

The diff preserves staged-record holds and adds assertions for malformed/oversized marks, repaired and reclaiming marks, full reader grace, and bounded drain work (§14.6–14.7). Its threat-model update describes the added retirement coverage. No new dependency, unsafe code, credential exposure, or tenant-access surface appears.

Reading review only; no builds or tests run. Frozen evidence reports CI passing and all six new regression tests green with the fix and red without it. Seeded DST of the new drain handoff is explicitly deferred to #660; that settled deferral is not raised again.

<!-- pdca:leaf-complete -->

### Finding triage — shadow mode, does not route (docs/finding-triage.md)

**Would:** stop-for-human — 1 DESIGN P0/P1 finding\(s\) for the human.  
**Today's rule (auto-iterate, as `pdca flow` applies it) decides:** rebuild.  
**Success criterion met (model's view):** yes.

| Type | Prio | Finding | Where | Source |
|---|---|---|---|---|
| DESIGN | P1 | A drain-left settlement record at a cleared position is never settled while any unrelated \`retire:bytes:\` obligation exists, because \`settle\_all\` refuses to settle anything while any obligation is present. | crates/custodian/src/vacated.rs:413-421 \(post-patch 445\); crates/custodian/src/gc.rs:2258-2261 | check-advisory-adversary |
| HUMAN | P1 | \`Debt::supersede\` overwrites an unreadable settlement record with no precondition on its old bytes, which contradicts ADR-0045 decision 3 and the runtime view's earlier 'never rewritten'. | crates/custodian/src/vacated.rs:219-234 \(post-patch\); docs/design/adr/0045-metadata-validation-boundaries.md | check-advisory-adversary |
| IMPL | P2 | The threat-model row claims seeded \`wyrd-dst\` coverage for the drain's unreadable-mark case, but that DST covers moves only and the patch itself defers drain coverage to #660. | docs/design/architecture/14-threat-model.md:154 | check-advisory-adversary |
| HUMAN | P2 | Criterion \(d\) is proven only for an operator who acts after the drain has met the mark; an old mark put in place before the drain arrives lets GC delete the fragment at once, as on the base. | crates/custodian/tests/unreadable\_mark\_on\_an\_owed\_position.rs:193-194 | open-items \(HUMAN, deferred from an earlier round\) |
| IMPL | P3 | Three surviving mutants on the idle/progress conjunctions in \`finish\` are neither killed by the 933-test suite nor shown to be equivalent. | patch.diff:660 | check-review \(C5 Causal adequacy\) |
| IMPL | P3 | The objection that the #1182 rollback-comment correction is a separate, overbroad compatibility change repeats a plan-review finding already answered. | crates/custodian/src/orphan\_identity.rs:172-181 | open-items \(plan review\) |
| IMPL | P3 | The new test's header claims a damaged settlement record is covered for flat and segmented objects, but that leg runs only \`Shape::Segmented\`; in a flat object two corruptions can still leave a fragment named by nothing. | crates/custodian/tests/unreadable\_mark\_on\_an\_owed\_position.rs:20-22, 1052 | check-advisory-adversary |
| IMPL | P3 | A unit-test comment still says the drain waits for a reclaim while a settlement record stands, which is no longer true after this patch. | crates/custodian/src/vacated.rs:827-829 | check-advisory-adversary |

Proposed follow-up issues (IMPL P3):

* Kill or document as equivalent the three surviving \`finish\` progress-condition mutants in retirement/marks.rs
* Confirm the orphan\_identity.rs rollback sentence closes #1182
* Correct the unreadable\_mark\_on\_an\_owed\_position header and cover the flat-object damaged-record case
* Update the stale drain-waits-for-reclaim comment in vacated.rs unit tests

Notes: All gating gates pass, the T4 multi-pass review is clean, red-to-green was reproduced independently, and diff coverage is 94.8%. So the criterion's test scenarios, each with exactly one obligation, are met. The adversary shows \(d\) can fail when an unrelated obligation is present \(DESIGN P1 above\), which should stop the round for the human. In the red leg all six tests fail on one assertion \('the drain never finishes'\), so legs \(b\) to \(d\) were never seen red on their own; the pending C5 mutation row may settle this. The reviewer found the shared \`$PDCA\_TARGET\` worktree did not match the patch base and tested against an archived exact base. The patch is large \(about 187 KB across 14 files\).

## 6. NEEDS-HUMAN — items the human must clear before sign-off
- [ ] C5 Causal adequacy — Decide whether three surviving progress-condition mutants are equivalent in reachable drain states or require a regression — the full 933-test suite does not distinguish them, so that part of the causal evidence remains unsettled (`patch.diff:660`, `review-mutants-full.log:8`).
- [ ] Validation — fitness-to-purpose — Accept operator-managed repair of the isolated fragment — automated checks establish the specified reclamation behavior, but the operational acceptability of that remaining repair obligation requires sign-off (`brief.md:23`, `patch.diff:313`).
- [ ] **Criterion (d) fails while any other bytes obligation is present** (`crates/custodian/src/vacated.rs:413-421`, post-patch 445; `crates/custodian/src/gc.rs:2258-2261`). The drain now hands the damaged position to `settle_all`, which settles nothing while *any* `retire:bytes:` row exists, whatever that row names.
- [ ] **The drain overwrites a settlement record it cannot read, which the ADR forbids as written** (`Debt::supersede`, post-patch `crates/custodian/src/vacated.rs:219-234`; `docs/design/adr/0045-metadata-validation-boundaries.md`, decision 3: maintenance loops must "never act on or rewrite a malformed record").
- [ ] **The threat model claims seeded simulation coverage that does not exist** (`docs/design/architecture/14-threat-model.md:154`). The patch adds "a fragment of a removed object under such a mark keeps the same grace, counted from the drain" to a row whose evidence ends "seeded in `wyrd-dst` `custodian`". The unreadable-mark property there covers moves only (`crates/dst/tests/custodian.rs:10541` onward), and the drain race there starts from a readable mark (`crates/dst/tests/custodian.rs:8754` onward). The patch's own comment on `Walk::owe` defers this coverage to #660. The deferral is settled; the row should say the drain case is covered by the deterministic test only.
- [ ] C5 surviving mutants on the bundle diff (cargo mutants --in-diff) NEVER RAN — deferred to the settled round, which did not run on this patch; `pdca run <id>` runs it
- [ ] **Separate, overbroad compatibility change.** `brief.md:49-52` adds a correction “left over from #1182” and requires saying that no older custodian may run “on a store a newer one has used.” The supplied #1181 thread asks for an escape from the unreadable-mark retirement hold, restored expired-lease reclamation, and a red-before-fix test (`notes.json`, “Done when”); this compatibility correction is independently shippable. Moreover, the cited architecture rule is narrower: “Until the first production release, no custodian older than this record may run on a store once one may exist” (`$PDCA_TARGET/docs/design/architecture/08-crosscutting-concepts.md:95`), specifically the settlement record. That restriction is already documented at `$PDCA_TARGET/crates/custodian/src/vacated.rs:43-49` and `crates/custodian/src/orphan_identity.rs:162-164`. Remove the #1182 cleanup from this brief, or explain why this fix requires it and preserve the existing record-specific, pre-release restriction instead of introducing a blanket downgrade prohibition.
- [ ] **Success criterion (d) is proven only for an operator who acts after the drain has met the mark.** The earliest case tested is "straight after the drain's step that met the mark" (`crates/custodian/tests/unreadable_mark_on_an_owed_position.rs:193-194`).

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
- Iteration delta (if iterating): Auto-iterate (round 2): rebuilding for the implementation-level findings — **The threat model claims seeded simulation coverage that does not exist** (`docs/design/architecture/14-threat-model.md:154`). The patch adds "a fragment of a removed object under such a mark keeps the same grace, counted from the drain" to a row whose evidence ends "seeded in `wyrd-dst` `custodian`". The unreadable-mark property there covers moves only (`crates/dst/tests/custodian.rs:10541` onward), and the drain race there starts from a readable mark (`crates/dst/tests/custodian.rs:8754` onward). The patch's own comment on `Walk::owe` defers this coverage to #660. The deferral is settled; the row should say the drain case is covered by the deterministic test only.. Deferred, not addressed here: 4 finding(s) that need human judgment, held in deferred-findings.json for the human at handover — not build work
- By / date: auto-iterate / 2026-12-28

## 10. Act candidates (hints for the next Act review)
- Plan advisory: 1 finding(s); brief revised: yes (plan-advisory-*.md)
- (empty is the common case)
