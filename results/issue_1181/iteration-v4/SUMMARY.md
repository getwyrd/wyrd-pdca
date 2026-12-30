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
- C4 per-fix red->green: this patch's test red pre-fix, green post-fix: pass — run-verify.sh: PASS — red without the fix, green with it (7 test(s) ran, 7 red without the fix).
- C4 diff coverage: changed lines executed by the patch's tests: pass — diff coverage 94.8% — 73 of 77 instrumentable changed lines executed (floor 80%); 77 of 335 changed lines were instrumen
- C5 surviving mutants on the bundle diff (cargo mutants --in-diff): pending — deferred to the settled round (rounds = "settled")

## 4. Conformance (Check — stack)
- T1 Structure: none — (no gate configured)
- T2 Shape: none — (no gate configured)
- T3 Runtime: none — (no gate configured)
- T4 batched multi-pass rubric review (3x codex, union, triaged): fail — review-branch: 1 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_1181/review-
- T4 contribution artifacts complete (user-impact opener + tracker id in both): deferred — pr-description.md not drafted yet — the substantive T4 audit of the contribution artifacts runs at publish
- T4 tikv feature compiles (crate + server selection arms): pass —     Finished `dev` profile [unoptimized + debuginfo] target(s) in 14.87s
- T5 Judgment: none — reviewer + human sign-off
- T5 judgment: → see §5.

## 5. Advisory review (artifact-only, decorrelated)
Reviewer ran without build-notes.md. Summary:

Issue #1181: let unreadable orphan marks hold only their own fragments; behavioral verification passes, but malformed-settlement replacement conflicts with ADR-0045.

| Item | Verdict | Basis |
|------|---------|-------|
| C1 Spec | PASS | The requested isolation, grace boundary, audit behavior, and retained-session exclusions are falsifiable and scoped; no external dependency is declared (`brief.md:12`, `brief.md:43`, `brief.md:62`). |
| C2 Reproduction (red pre-fix) | PASS | The unchanged new regression compiles against the pre-fix production tree and all seven tests fail because retirement never finishes (`review-red.log:15`, `review-red.log:72`). |
| C3 Change | PASS | The change addresses removed generations and chunk lists while preserving retained-record holds; it includes the required living-doc updates and exactly one new test file (`patch.diff:559`, `patch.diff:1366`, `patch.diff:2531`). |
| C4 Verification (red→green) | PASS | Restoring the fix yields 161 targeted passes, including all seven red tests; independent scanners pass and the frozen full-CI log reports success (`review-green.log:181`, `review-reruns.md:5`, `gate-logs/C4-ci.log:6755`). |
| C5 Causal adequacy | PASS | Durable per-position grace evidence allows the global obligation to finish without modifying the unreadable orphan mark; the bounded-drain, expired-lease, repair, and retained-record cases pass, with no capability-probe workaround (`patch.diff:572`, `patch.diff:597`, `review-green.log:18`, `review-green.log:181`). |
| T1 Structure | PASS | The existing settlement codec and GC ownership model support the new actor without a new dependency or metadata namespace; production global-state scanning passes (`patch.diff:223`, `patch.diff:763`, `review-statics.log:3`). |
| T2 Shape | PASS | Added record reads consume the existing budget, and the all-damaged-position regression checks bounded batches and forward progress (`patch.diff:597`, `patch.diff:630`, `review-green.log:36`). |
| T3 Runtime | PASS | Real redb reruns preserve fragments through grace-minus-one, collect healthy positions, retain damaged bytes, emit operator evidence, and release unrelated expired leases after draining (`patch.diff:2319`, `review-green.log:172`). |
| T4 Contribution | FAIL | The frozen review's malformed-record preservation finding is independently grounded in the standing rule and unconditional replacement; the later publication-artifact audit is separately N/A (`gate-logs/T4-batch-review.log:13`, `docs/design/adr/0045-metadata-validation-boundaries.md:58`, `patch.diff:763`). |
| T5 Judgment | NEEDS-HUMAN | Decide whether to authorize a scoped ADR-0045 exception or require a preserving design — automatic replacement destroys malformed settlement bytes that current policy reserves for operator action (`patch.diff:757`, `docs/design/adr/0045-metadata-validation-boundaries.md:58`). |
| Validation — fitness-to-purpose | NEEDS-HUMAN | Accept the operational repair contract for deployment — the specified damaged-mark cases pass, while independent damage to a settlement row can still require a second operator repair (`brief.md:25`, `patch.diff:1394`, `patch.diff:1402`, `review-green.log:173`). |

The outstanding concern is compliance with the malformed-record preservation policy. `recorded()` classifies undecodable and refused settlement values as replaceable (`patch.diff:614`, `patch.diff:618`); `Debt::supersede()` then overwrites their key without preserving the bytes (`patch.diff:763`). The existing ADR expressly forbids maintenance from rewriting malformed records. The new comment acknowledges that conflict, but an implementation comment does not amend the standing rule. The targeted test expressly requires this replacement and passes (`review-green.log:32`). T5 requests a policy/Plan decision: passing behavior tests cannot authorize an exception to the standing rule. No tracked-issue deferral settles this exception in the supplied evidence.

Verification is independently reproduced within the supplied target's limits. The target is a shared worktree at `566c0ae`, with unrelated changes and a base differing from the gate worktree; it was not modified. All scratch files remain beneath this review directory. The coherent target production baseline produced the seven assertion failures, and restoring the patch produced 31 multipart-retirement, 123 oversized-value, and seven new regression passes. Details and commands are in `review-reruns.md:1`. Patch-added source citations use `patch.diff` because those additions are absent from `$PDCA_TARGET`; the ADR citation was checked directly there. Documentation preimage differences and an initial mixed-baseline compilation error are target-state caveats, not C4 defects.

| Frozen gate | Adjudication | Evidence and limit |
|---|---|---|
| C4-ci | PASS | Full log contains 3,901 passing tests, zero failing tests, and 16 ignored tests; formatting, Clippy, build, dependency checks, and DST stages culminate in success (`gate-logs/C4-ci.log:6755`). Full CI was not independently repeated. |
| C4-verify | PASS | Captures seven green tests and seven assertion-level red tests; independently reproduced (`gate-logs/C4-verify.log:10`, `gate-logs/C4-verify.log:77`). |
| C4-diff-cov | PASS | 73/77 instrumentable changed lines executed, 94.8%; 258 additional changed lines were unscored, so this is not coverage of all changed lines (`gate-logs/C4-diff-cov.log:1159`). |
| C5-mutants | N/A | Scheduled for the settled round and still pending; no mutation result is claimed (`check-gates.json`, row `C5-mutants`). |
| T4-batch-review | FAIL | One convention finding is captured with its substance and independently confirmed above; this reviewer does not override the gate (`gate-logs/T4-batch-review.log:13`). |
| T4-contribution | N/A | Publication artifacts are intentionally absent; the substantive audit must rerun at publish (`gate-logs/T4-contribution.log:10`). |
| host-tikv | PASS | Captured Clippy compilation of the TiKV crate and server feature arms finishes successfully; it does not demonstrate a live TiKV deployment (`gate-logs/host-tikv.log:2`, `gate-logs/host-tikv.log:213`). |

The prior-art check was performed by all 14 affected paths. Local `origin/main` history contains 210 touching commits and no #1181 reference (`review-merged-history.log:1`), including the routing and earlier settlement work. A closed/unmerged GitHub search returned 31 candidates; their changed-file lists were checked against those paths (`review-prior-art.json:1`). Only [PR #647](https://github.com/getwyrd/wyrd/pull/647) overlaps: its broad segmented-map implementation was closed with a request to split it into smaller work, not as a rejected unreadable-mark fix. The relevant merged settlement work appears in [PR #1325](https://github.com/getwyrd/wyrd/pull/1325) and [PR #1342](https://github.com/getwyrd/wyrd/pull/1342). No duplicate or rejected attempt at this fix was found in that evidence.

The #660 seeded-simulation deferral is settled under the reviewer protocol (`patch.diff:627`). The threat-model edit now accurately distinguishes deterministic drain coverage from existing seeded move coverage (`patch.diff:2580`); the previous false coverage claim is not repeated. The supplied target contains no `INTEGRATION.md`, so this review applies the provided rubric without inventing additional human-only requirements. No toolchain or external-service dependency prevented the brief's required reproduction.

<!-- pdca:leaf-complete -->

### Advisory — adversary

# Adversarial review: issue 1181 (advisory)

**Result:** I could not refute the red→green proof or the drain fix itself. I did break criterion (d) when
another obligation is in the ledger: there the patch is worse than the base. That finding and the T4 row
both need a human decision. Neither calls for a rebuild before that decision.

Line numbers marked *(patched)* are in the tree with `patch.diff` applied. The others are in `$PDCA_TARGET`,
which does not contain the patch.

## For the human

- NEEDS-HUMAN [human] — **After the operator repairs the mark, the fragment still waits for every other
  obligation in the store. On the base it did not.** `crates/custodian/src/vacated.rs:413` settles no record
  while any `retire:bytes:` row exists (`crates/custodian/src/gc.rs:2258`). The base drain marked the
  position itself once the mark was cleared, so it never depended on that rule. Now it does. I ran two
  probes in the new test's own rig: a flat object is deleted, its mark is damaged, and the operator clears
  the mark.
  - *One unrelated obligation that nobody can decode is in the ledger.* Base: the fragment is reclaimed.
    Patch: it is still there more than 1,000 graces later, and GC reports `skip-vacated-mark` /
    `retirement-owed`.
  - *Only healthy traffic: one small object's obligation is installed before each GC pass, and each one
    drains normally.* Base: reclaimed. Patch: still there about 44 graces after the repair, with no
    obligation left at the end. `reconcile_step` runs GC before the drain, so steady large deletes can
    cause this in production.

  This misses criterion (d) and the invariant that a damaged record "limits only what it describes". The
  brief asked Do to check this exact rule against this use. The new test never has a second obligation, so
  it cannot see the problem. `06-runtime-view.md` *(patched)* does state the wait, so it looks deliberate,
  but it does not say this is a regression. `crates/custodian/src/retirement.rs:164-167` *(patched)* says
  only that the fragment "waits for an operator".
  **Decision:** accept the wait, or narrow #1311's rule for records a drain wrote. A narrow version looks
  feasible: such a record names its obligation, so GC can check that one key instead of the whole ledger.
  In a scratch prototype both probes were reclaimed and the shipped custodian tests passed. I did not run
  the DST suite on it, and I did not prove it safe.

- NEEDS-HUMAN [human] — **The T4 blocking finding is correct as a rule conflict, but I found no data loss
  behind it.** `Debt::supersede` (`crates/custodian/src/vacated.rs:233-235` *(patched)*) overwrites a
  settlement record that does not decode. ADR-0045 decision 3 says maintenance loops MUST "never act on or
  rewrite a malformed record" (`docs/design/adr/0045-metadata-validation-boundaries.md:55-58`). I looked for
  a case where the lost record said more than its replacement and found none: the obligation still names the
  position, and the new record grants a whole grace. There is a precedent, since a mover's pre-mark already
  deletes such a record unread (`crates/custodian/src/premark.rs:572`). Another build round will not settle
  this: round 1 rejected both holding the obligation on the damaged record and finishing past it.
  **Decision:** accept the exception and record it in ADR-0045, which the patch leaves unchanged, or refuse
  it and choose which of those two costs to take.

## Minor, not worth a rebuild alone

- **A replaced damaged record can go unreported by the drain.** `emit_owed` runs only when the commit answers
  `Committed` (`crates/custodian/src/retirement.rs:1058` *(patched)*). When the commit landed but its answer
  was lost, the next step found its own record and named neither the damaged record nor the mark (probe: 0
  events, against 1 of each normally). The comment at line 1416 says such damage is "never passed over in
  silence". The impact is small: GC names both on every pass while they stand, so only a record damaged and
  replaced between two GC passes is missed.
- **One stated rule has no test.** `marks.rs:96` *(patched)* says no batch both answers for a position and
  deletes the record naming it. I removed `run.evidenced = false` for settlement records (line 564
  *(patched)*), and the four relevant test files still passed (186 tests). I found no harm from the mutant,
  because both writes are in one atomic commit.

## Attempted and not refuted

- **Red→green evidence.** Reproduced with separate build caches: 7 of 7 fail without the production change,
  each at "the drain never finishes", and 7 of 7 pass with it. The test drives the production writers and
  `reconcile_step`, not a copy of the logic.
- **Step bounds.** The extra read, operation and bytes per position stay within what the step reserves before
  it reads the mark. A step that runs out of reads there resumes at the same position.
- **Blind write of the record.** By reading, not by a race test: no ordering against a GC pass or an
  operator's repair, once the drain has met the mark, loses the fragment's protection. Seeded simulation of
  this race is deferred to #660, which is settled.
- **Damaged record beside a repaired mark.** This does need a second operator action, but only for its own
  fragment, and the test header, the module doc and `06-runtime-view.md` now all say so.

## Limits

- `C5-mutants` is still pending in `check-gates.json`, so mutation coverage of this diff is unsettled.
- The patch is stacked on #1180, which `$PDCA_TARGET` lacks. Its code applies there; the hunks for
  `05-building-block-view.md` and `06-runtime-view.md` do not. My runs used the target plus the code hunks,
  and I read those two documents from the patch.

<!-- pdca:leaf-complete -->

### Advisory — code-review

- NEEDS-HUMAN [impl] — `crates/custodian/src/retirement/marks.rs:484` (target-source anchor for the replaced unreadable-mark branch): **The new path rewrites malformed settlement records.** `recorded()` maps decoding failures and refused values to `Recorded::Other`, and `Debt::supersede()` unconditionally replaces their `vacated:` rows. This conflicts with the standing requirement to classify, skip, and emit NEEDS-HUMAN without rewriting malformed records (`docs/design/adr/0045-metadata-validation-boundaries.md:55`), which the existing `Debt::owe()` preserves (`crates/custodian/src/vacated.rs:196`). The new helper's comment acknowledges the rewrite; its post-commit `replaced-vacated-record` warning does not satisfy that requirement. Preserve malformed rows while retaining durable grace evidence and drain progress. This independently confirms the frozen T4 convention finding.

No additional correctness, reuse, simplification, or efficiency findings. Validation used the supplied frozen evidence: CI passed, all seven regression tests failed before the fix and passed afterward, and changed-line coverage was 94.8%; tests were not rerun. Source citations above refer to the read-only, pre-patch `$PDCA_TARGET`.

<!-- pdca:leaf-complete -->

### Advisory — security-review

Assets: bulk fragments, retirement/orphan metadata, atomic commit state and audit events. Boundaries: custodian (L4) ↔ zonal metadata, and custodian deletion authority over D servers.

- NEEDS-HUMAN [impl] — **The drain now overwrites quarantined settlement metadata.** At the changed mark guard (`crates/custodian/src/retirement/marks.rs:480`), the patch's new `recorded`/`Debt::supersede` path replaces undecodable and oversized `vacated:` values with an unconditional put. The target's existing writer preserves decode failures (`crates/custodian/src/vacated.rs:196`), and GC skips and reports them (`crates/custodian/src/vacated.rs:387`). Beside a `reclaiming` mark, replacement removes that operator-repair hold: GC can subsequently settle the replacement and delete the fragment after its fresh grace. This relaxes the malformed-metadata quarantine protecting **§14.5 Premature GC** and contradicts ADR-0045 decision 3 (`docs/design/adr/0045-metadata-validation-boundaries.md:55`), which forbids maintenance from rewriting malformed records. Preserve that boundary when transferring retirement debt; the added replacement tests currently assert the opposite policy. Fresh grace is tested, so this is a defence-policy regression, not a demonstrated premature deletion. The frozen T4 log independently flags the same convention breach.

No additional security findings. The patch preserves unreadable orphan marks and retained-part holds, uses the existing clock and bounded batches, and introduces no dependencies or transport/authentication changes. The §14.7 update correctly distinguishes deterministic drain tests from seeded simulation deferred to #660; that settled deferral is not a finding.

Reading review only. Frozen evidence reports seven regression tests green with the fix and red without it, and `cargo xtask ci` passing. No builds or tests were run for this review. All source line citations refer to the read-only target.
<!-- pdca:leaf-complete -->

### Finding triage — shadow mode, does not route (docs/finding-triage.md)

**Would:** stop-for-human — 1 DESIGN P0/P1 finding\(s\) for the human.  
**Today's rule (auto-iterate, as `pdca flow` applies it) decides:** rebuild.  
**Success criterion met (model's view):** no.

| Type | Prio | Finding | Where | Source |
|---|---|---|---|---|
| DESIGN | P1 | After the operator repairs the mark, the fragment is reclaimed only once a GC pass finds no \`retire:bytes:\` obligation anywhere in the store, so an unrelated undecodable obligation, or steady healthy deletes, delays or blocks it; on the base this did not happen. | crates/custodian/src/vacated.rs:413 | advisory adversary; deferred HUMAN findings from earlier rounds |
| HUMAN | P1 | \`Debt::supersede\` overwrites a settlement \(\`vacated:\`\) record that does not decode, or that the store refuses to return, which conflicts with ADR-0045 decision 3 \('never act on or rewrite a malformed record'\); the patch leaves ADR-0045 unchanged. | crates/custodian/src/vacated.rs:234 | T4 batched multi-pass rubric review \(gating\); check-review T5 Judgment; advisory code-review; advisory security-review; advisory adversary |
| HUMAN | P2 | Criterion \(d\) is proven only for an operator who acts after the drain has met the mark; an old mark put in place before the drain arrives lets GC delete the fragment at once, as on the base. | crates/custodian/tests/unreadable\_mark\_on\_an\_owed\_position.rs:193 | deferred HUMAN finding from an earlier round; build-notes item 3 |
| HUMAN | P2 | A settlement row damaged on its own beside a repaired mark needs a second operator repair, and damage after the drain has passed a position for good is never repaired by the drain. | patch.diff:1394 | check-review Validation — fitness-to-purpose; build-notes item 4 |
| IMPL | P3 | Three surviving progress-condition mutants are not distinguished by the 933-test suite, and the C5 mutants gate for this round is still pending. | patch.diff:660 | deferred C5 Causal adequacy finding from an earlier round |
| IMPL | P3 | The rule that no batch both answers for a position and deletes the record naming it has no test: removing \`run.evidenced = false\` for settlement records passes all 186 relevant tests. | crates/custodian/src/retirement/marks.rs:96 | advisory adversary |
| IMPL | P3 | A replaced damaged record goes unreported by the drain when the commit landed but its answer was lost, because \`emit\_owed\` runs only on \`Committed\`; this contradicts the comment that such damage is 'never passed over in silence'. | crates/custodian/src/retirement.rs:1058 | advisory adversary |
| IMPL | P3 | An earlier objection that the #1182 rollback-comment correction is a separate, overbroad compatibility change that should leave this brief. | brief.md:49 | §6 open-items \(plan review\) |

Proposed follow-up issues (IMPL P3):

* Settle surviving progress-condition mutants in the retirement drain
* Add a test pinning that no drain batch both evidences and deletes a position's record
* Report replaced vacated records when a drain commit's answer is lost
* Confirm the orphan\_identity rollback comment cites only the section 8.7 settlement-record rule

Notes: The T4 gating gate is red only because of the ADR-0045 rewrite finding. Under the routing rule a red gating gate triggers a rebuild, but a rebuild cannot settle it: the human must authorize the exception \(and amend ADR-0045 or record-reject the T4 finding in review-rejected.md\) or choose a preserving design. The adversary also shows criterion \(d\) failing once a second obligation is present, which is a regression from the base; a narrowed per-obligation settlement check was prototyped but not proven safe. Production logic is unchanged since iteration 3, auto-iterations are at 3, and the patch is about 198 KB across 14 files, so further auto-rebuilds are unlikely to help before these two decisions are made.

## 6. NEEDS-HUMAN — items the human must clear before sign-off
- [ ] T5 Judgment — Decide whether to authorize a scoped ADR-0045 exception or require a preserving design — automatic replacement destroys malformed settlement bytes that current policy reserves for operator action (`patch.diff:757`, `docs/design/adr/0045-metadata-validation-boundaries.md:58`).
- [ ] Validation — fitness-to-purpose — Accept the operational repair contract for deployment — the specified damaged-mark cases pass, while independent damage to a settlement row can still require a second operator repair (`brief.md:25`, `patch.diff:1394`, `patch.diff:1402`, `review-green.log:173`).
- [ ] **After the operator repairs the mark, the fragment still waits for every other obligation in the store. On the base it did not.** `crates/custodian/src/vacated.rs:413` settles no record while any `retire:bytes:` row exists (`crates/custodian/src/gc.rs:2258`). The base drain marked the position itself once the mark was cleared, so it never depended on that rule. Now it does. I ran two probes in the new test's own rig: a flat object is deleted, its mark is damaged, and the operator clears the mark.
- [ ] **The T4 blocking finding is correct as a rule conflict, but I found no data loss behind it.** `Debt::supersede` (`crates/custodian/src/vacated.rs:233-235` *(patched)*) overwrites a settlement record that does not decode. ADR-0045 decision 3 says maintenance loops MUST "never act on or rewrite a malformed record" (`docs/design/adr/0045-metadata-validation-boundaries.md:55-58`). I looked for a case where the lost record said more than its replacement and found none: the obligation still names the position, and the new record grants a whole grace. There is a precedent, since a mover's pre-mark already deletes such a record unread (`crates/custodian/src/premark.rs:572`). Another build round will not settle this: round 1 rejected both holding the obligation on the damaged record and finishing past it. **Decision:** accept the exception and record it in ADR-0045, which the patch leaves unchanged, or refuse it and choose which of those two costs to take.
- [ ] `crates/custodian/src/retirement/marks.rs:484` (target-source anchor for the replaced unreadable-mark branch): **The new path rewrites malformed settlement records.** `recorded()` maps decoding failures and refused values to `Recorded::Other`, and `Debt::supersede()` unconditionally replaces their `vacated:` rows. This conflicts with the standing requirement to classify, skip, and emit NEEDS-HUMAN without rewriting malformed records (`docs/design/adr/0045-metadata-validation-boundaries.md:55`), which the existing `Debt::owe()` preserves (`crates/custodian/src/vacated.rs:196`). The new helper's comment acknowledges the rewrite; its post-commit `replaced-vacated-record` warning does not satisfy that requirement. Preserve malformed rows while retaining durable grace evidence and drain progress. This independently confirms the frozen T4 convention finding.
- [ ] **The drain now overwrites quarantined settlement metadata.** At the changed mark guard (`crates/custodian/src/retirement/marks.rs:480`), the patch's new `recorded`/`Debt::supersede` path replaces undecodable and oversized `vacated:` values with an unconditional put. The target's existing writer preserves decode failures (`crates/custodian/src/vacated.rs:196`), and GC skips and reports them (`crates/custodian/src/vacated.rs:387`). Beside a `reclaiming` mark, replacement removes that operator-repair hold: GC can subsequently settle the replacement and delete the fragment after its fresh grace. This relaxes the malformed-metadata quarantine protecting **§14.5 Premature GC** and contradicts ADR-0045 decision 3 (`docs/design/adr/0045-metadata-validation-boundaries.md:55`), which forbids maintenance from rewriting malformed records. Preserve that boundary when transferring retirement debt; the added replacement tests currently assert the opposite policy. Fresh grace is tested, so this is a defence-policy regression, not a demonstrated premature deletion. The frozen T4 log independently flags the same convention breach.
- [ ] C5 surviving mutants on the bundle diff (cargo mutants --in-diff) NEVER RAN — deferred to the settled round, which did not run on this patch; `pdca run <id>` runs it
- [ ] T4 batched multi-pass rubric review (3x codex, union, triaged) FAILED (gating) — review-branch: 1 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_1181/review-
- [ ] **Separate, overbroad compatibility change.** `brief.md:49-52` adds a correction “left over from #1182” and requires saying that no older custodian may run “on a store a newer one has used.” The supplied #1181 thread asks for an escape from the unreadable-mark retirement hold, restored expired-lease reclamation, and a red-before-fix test (`notes.json`, “Done when”); this compatibility correction is independently shippable. Moreover, the cited architecture rule is narrower: “Until the first production release, no custodian older than this record may run on a store once one may exist” (`$PDCA_TARGET/docs/design/architecture/08-crosscutting-concepts.md:95`), specifically the settlement record. That restriction is already documented at `$PDCA_TARGET/crates/custodian/src/vacated.rs:43-49` and `crates/custodian/src/orphan_identity.rs:162-164`. Remove the #1182 cleanup from this brief, or explain why this fix requires it and preserve the existing record-specific, pre-release restriction instead of introducing a blanket downgrade prohibition.
- [ ] **Success criterion (d) is proven only for an operator who acts after the drain has met the mark.** The earliest case tested is "straight after the drain's step that met the mark" (`crates/custodian/tests/unreadable_mark_on_an_owed_position.rs:193-194`).
- [ ] C5 Causal adequacy — Decide whether three surviving progress-condition mutants are equivalent in reachable drain states or require a regression — the full 933-test suite does not distinguish them, so that part of the causal evidence remains unsettled (`patch.diff:660`, `review-mutants-full.log:8`).
- [ ] **Criterion (d) fails while any other bytes obligation is present** (`crates/custodian/src/vacated.rs:413-421`, post-patch 445; `crates/custodian/src/gc.rs:2258-2261`). The drain now hands the damaged position to `settle_all`, which settles nothing while *any* `retire:bytes:` row exists, whatever that row names.
- [ ] **The drain overwrites a settlement record it cannot read, which the ADR forbids as written** (`Debt::supersede`, post-patch `crates/custodian/src/vacated.rs:219-234`; `docs/design/adr/0045-metadata-validation-boundaries.md`, decision 3: maintenance loops must "never act on or rewrite a malformed record").
- [ ] **After the operator repairs the mark, the fragment is reclaimed only if a GC pass finds no `retire:bytes:` obligation anywhere in the store.** `crates/custodian/src/vacated.rs:445-453` leaves every settlement record in place while any obligation is present. The brief asked for this rule to be checked against the new use. Criterion (d) has no such condition, and every test here uses a store with a single obligation. Two runs show the effect:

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
- Iteration delta (if iterating): Auto-iterate (round 4): rebuilding for the implementation-level findings — `crates/custodian/src/retirement/marks.rs:484` (target-source anchor for the replaced unreadable-mark branch): **The new path rewrites malformed settlement records.** `recorded()` maps decoding failures and refused values to `Recorded::Other`, and `Debt::supersede()` unconditionally replaces their `vacated:` rows. This conflicts with the standing requirement to classify, skip, and emit NEEDS-HUMAN without rewriting malformed records (`docs/design/adr/0045-metadata-validation-boundaries.md:55`), which the existing `Debt::owe()` preserves (`crates/custodian/src/vacated.rs:196`). The new helper's comment acknowledges the rewrite; its post-commit `replaced-vacated-record` warning does not satisfy that requirement. Preserve malformed rows while retaining durable grace evidence and drain progress. This independently confirms the frozen T4 convention finding.; **The drain now overwrites quarantined settlement metadata.** At the changed mark guard (`crates/custodian/src/retirement/marks.rs:480`), the patch's new `recorded`/`Debt::supersede` path replaces undecodable and oversized `vacated:` values with an unconditional put. The target's existing writer preserves decode failures (`crates/custodian/src/vacated.rs:196`), and GC skips and reports them (`crates/custodian/src/vacated.rs:387`). Beside a `reclaiming` mark, replacement removes that operator-repair hold: GC can subsequently settle the replacement and delete the fragment after its fresh grace. This relaxes the malformed-metadata quarantine protecting **§14.5 Premature GC** and contradicts ADR-0045 decision 3 (`docs/design/adr/0045-metadata-validation-boundaries.md:55`), which forbids maintenance from rewriting malformed records. Preserve that boundary when transferring retirement debt; the added replacement tests currently assert the opposite policy. Fresh grace is tested, so this is a defence-policy regression, not a demonstrated premature deletion. The frozen T4 log independently flags the same convention breach.; T4 batched multi-pass rubric review (3x codex, union, triaged) FAILED (gating) — review-branch: 1 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_1181/review-. Deferred, not addressed here: 4 finding(s) that need human judgment, held in deferred-findings.json for the human at handover — not build work
- By / date: auto-iterate / 2026-12-28

## 10. Act candidates (hints for the next Act review)
- Plan advisory: 1 finding(s); brief revised: yes (plan-advisory-*.md)
- (empty is the common case)
