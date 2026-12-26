# Result — issue 1326 / restored-reclaiming-mark-keeps-grace

## 1. Spec (from brief.md)              ← Check verifies against THIS
- Defect: when a move vacates a position whose `orphan:` mark nobody can read, it writes a
  settlement record (`vacated:<dserver>:<chunk>:<index>`, #1311) so the old fragment keeps its grace.
  If a `reclaiming` mark is then put at that position before the record is settled, settling leaves
  the mark and deletes the record at once (`crates/custodian/src/vacated.rs:219`). GC resumes a
  `reclaiming` mark with no age check (`crates/custodian/src/gc.rs:868`), so the same GC pass deletes
  the fragment while a reader of the old placement may still need it. GC cannot have written that
  mark: its swap to `reclaiming` requires that no record stands (`Intent::record`, `gc.rs`). It comes
  from outside, for example an operator restoring an old value over a damaged one.
- Success criterion: a fragment a move vacated keeps its whole grace, counted from the move, when
  a `reclaiming` mark appears at its position before the settlement record is settled, and is
  reclaimed after the grace. `crates/custodian/tests/restored_reclaiming_mark.rs` passes, RED on the
  base and GREEN with the change. Through `reconcile_step`, for both movers (a reconstruction and a
  rebalance) and both `ExpiredPendingPolicy` values, over a mark that does not decode:
  (a) **after the move's pass:** the damaged mark is replaced by a `reclaiming` one stamped long
  before the move, at 0 ms, at 1 ms and halfway through the grace. GC passes then run. One millisecond
  before the grace ends the fragment, the mark (byte for byte) and the record are still there, and no
  pass has answered `Satisfied`. One millisecond after it, the fragment, the mark and the record are
  gone;
  (b) **during the move's pass:** the same mark is put there right after the move's commit lands and
  before the move reads the mark again. Same guarantee;
  (c) **the mark changes again:** as in (a), and once a GC pass has run over the `reclaiming` mark
  the mark is cleared, inside the grace. A pass that then finds no mark settles as today: it writes
  the owed mark, stamped at the move, deletes the record, and a later pass may answer `Satisfied`. So
  only the fragment is held to (a) here: it is still there one millisecond before the grace ends, and
  one millisecond after it the fragment, the mark and the record are gone;
  (d) **after the grace:** the mark is put there when the grace is already over. The next passes
  reclaim the fragment and leave neither mark nor record.
  The seeded simulation property (`crates/dst/tests/custodian.rs:9947`, `:9995`) gains this change of
  the mark, and its coverage leg shows a run where the restored mark is still there when a GC pass
  looks at the record. `cargo xtask ci` is green.
- Repo + branch target: getwyrd/wyrd @ main
- Scope: the loss of a vacated fragment's grace when a `reclaiming` mark stands at its position
  while its settlement record does. / out of scope: any mark written by hand once the record is
  settled, or at a position that never had one (nothing in the store then says a grace is owed);
  overwriting a `reclaiming` mark (it stays terminal, `08-crosscutting-concepts.md:93`); how records
  settle under every other mark; #1314 (GC deleting a fragment a move has just placed); how long the
  grace is (#566); custodians older than the record; making stores refuse values (#1282).

## 2. Disposition claimed               ← sign-off confirms or overrides
- Outcome: likely-fix
- Confidence: medium
- Recommendation: (set by Do)

## 3. Correctness (Check — chain)
- C1 Spec: none — brief.md
- C2 Reproduction (red pre-fix): none — (no gate configured)
- C3 Change: none — patch.diff
- C4 Wyrd gate: cargo xtask ci (fmt/clippy/build/test/deny/conformance): pass — xtask ci: all checks passed
- C4 per-fix red->green: this patch's test red pre-fix, green post-fix: pass — run-verify.sh: PASS — red without the fix, green with it (4 test(s) ran, 3 red without the fix).
- C4 diff coverage: changed lines executed by the patch's tests: pass — diff coverage 95.6% — 43 of 45 instrumentable changed lines executed (floor 80%); 45 of 167 changed lines were instrumen
- C5 surviving mutants on the bundle diff (cargo mutants --in-diff): pass — 13 mutants tested in 3m: 11 caught, 2 unviable

## 4. Conformance (Check — stack)
- T1 Structure: none — (no gate configured)
- T2 Shape: none — (no gate configured)
- T3 Runtime: none — (no gate configured)
- T4 batched multi-pass rubric review (3x codex, union, triaged): pass — review-branch: 0 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_1326/review-
- T4 contribution artifacts complete (user-impact opener + tracker id in both): deferred — pr-description.md not drafted yet — the substantive T4 audit of the contribution artifacts runs at publish
- T4 tikv feature compiles (crate + server selection arms): pass —     Finished `dev` profile [unoptimized + debuginfo] target(s) in 14.72s
- T5 Judgment: none — reviewer + human sign-off
- T5 judgment: → see §5.

## 5. Advisory review (artifact-only, decorrelated)
Reviewer ran without build-notes.md. Summary:

Review of #1326: preserve a move-vacated fragment’s reader grace when a `reclaiming` mark is restored before settlement; no implementation defect found, with prior-art corroboration and fitness-to-purpose remaining for human sign-off.

| Item | Verdict | Basis |
|------|---------|-------|
| C1 Spec | PASS | Reader retention and eventual reclamation have explicit deadlines, cover both movers and lease policies, and exclude positions without an outstanding record (`brief.md:13`, `brief.md:54`; `crates/custodian/tests/restored_reclaiming_mark.rs:177`). |
| C2 Reproduction (red pre-fix) | PASS | Independently stashing the fix leaves the new test compilable and produces three failures from premature deletion or lost settlement evidence; the simulation also reproduces premature deletion at seed 1326 (`reviewer-red.log:38`; `reviewer-dst-red.log:15`). |
| C3 Change | PASS | Both settlement actors preserve the evidence readers need, and the living architecture and threat model describe the resulting guarantee (`crates/custodian/src/vacated.rs:242`; `crates/custodian/src/premark.rs:768`; `docs/design/architecture/06-runtime-view.md:88`; `docs/design/architecture/14-threat-model.md:151`). |
| C4 Verification (red→green) | PASS | Restoring the patch gives 4/4 regression passes; 141 unit tests, 22 settlement tests and both simulation tests across 50 seeds also pass independently; frozen full-CI evidence ends successfully (`reviewer-green.log:12`; `reviewer-settlement.log:148`; `reviewer-settlement.log:176`; `reviewer-dst-green50.log:12`; `gate-logs/C4-ci.log:6485`). |
| C5 Causal adequacy | PASS | Premature record deletion is the demonstrated cause; retaining that record protects both settlement paths without a capability probe, and all 11 compilable generated mutations are caught (`crates/custodian/src/vacated.rs:243`; `crates/custodian/src/premark.rs:772`; `reviewer-mutants-capped.log:16`). |
| T1 Structure | PASS | GC remains the authority for the grace window and pass time, while settlement stays behind the existing metadata seam; no second lifecycle clock or backend dependency is introduced (`crates/custodian/src/gc.rs:633`; `crates/custodian/src/vacated.rs:211`). |
| T2 Shape | PASS | The temporary wait remains distinct from unreadable metadata, and the single new integration-test file compiles against the base; formatting, spelling, docs lint and whitespace checks pass (`crates/custodian/src/vacated.rs:132`; `reviewer-red.log:4`; `reviewer-scanners.log:1`). |
| T3 Runtime | PASS | Tests establish retention through the last grace millisecond, reclamation at/after expiry, safe mark clearing, and progress despite pending retirement; exact mark/record conditions remain intact (`crates/custodian/src/vacated.rs:825`; `crates/custodian/tests/restored_reclaiming_mark.rs:419`; `crates/custodian/tests/vacated_mark_settlement.rs:1239`). |
| T4 Contribution | N/A | Publication artifacts are intentionally drafted after Check; their substantive contribution audit is owed to the mandatory publish rerun, not to this round (`gate-logs/T4-contribution.log:10`). |
| T5 Judgment | NEEDS-HUMAN | Corroborate or explicitly accept triage’s affected-path prior-art search — the brief reports merged and closed-unmerged searches, but the supplied target has one synthetic commit and no remote/PR history, so earlier rejected rationale cannot be independently checked (`brief.md:74`; `reviewer-prior-art.log:2`). |
| Validation — fitness-to-purpose | NEEDS-HUMAN | Accept the operational boundary of the repair guarantee — restored marks preserve grace while a settlement record stands, but manual changes after settlement or at positions without a record remain outside scope (`brief.md:54`; `brief.md:81`; `crates/custodian/tests/restored_reclaiming_mark.rs:1`). |

The independent evidence supports both safety and eventual progress:

- **Native reproduction:** ran `cargo test --offline -p wyrd-custodian --test restored_reclaiming_mark` with tracked changes stashed and the new test retained, then after `git stash pop`. The base failed cases (a), (b), and (c); case (d), restoration after grace, passed on both trees. The patched run passed all four. The existing suite also passed with `cargo test --offline -p wyrd-custodian --lib --test vacated_mark_settlement`, including the refusing-store restoration case and the post-grace mark-clearing race (`crates/custodian/tests/vacated_mark_settlement.rs:1785`, `crates/custodian/tests/vacated_mark_settlement.rs:1239`).
- **Simulation:** retained the extended simulation tests while stashing the three changed production modules. With `RUSTFLAGS='--cfg madsim' MADSIM_TEST_SEED=1326 MADSIM_TEST_NUM=1`, `cargo test --offline -p wyrd-dst --test custodian an_unreadable_vacated_mark` failed the schedule-coverage test on a restored mark and a prematurely deleted fragment. After restoration, both tests passed with `MADSIM_TEST_NUM=50`. The coverage assertion requires a GC read of the restored mark after adoption (`crates/dst/tests/custodian.rs:9980`, `crates/dst/tests/custodian.rs:10110`).
- **Mutation and scanners:** independently ran `cargo mutants --in-diff ../patch.diff -p wyrd-custodian` against the unit suite and both settlement integration suites, in a disposable copy inside this sandbox. The conclusive run used `--cap-lints=true`: 11 caught, zero missed/timeouts, two unviable because `Reconciled` and `MarkLeft` lack `Default`. Those two are not claimed as test kills. The initial uncapped run’s warning failures are not counted as coverage. Repository hygiene guards and the DST shared-global scanner passed (`reviewer-mutants-capped.log:3`, `reviewer-mutants-capped.log:6`, `reviewer-mutants-capped.log:16`; `reviewer-guards.log:16`, `reviewer-guards.log:19`).

The full-job conclusions below come from the frozen logs, not from claims that those entire jobs were independently repeated. The instance-root wrappers are absent from this target, as expected. `C4-ci` records successful docs rendering, lint/build/tests, dependency checks and the simulated tier; `C4-diff-cov` reports 43/45 instrumentable changed lines executed (95.6%), with 122 unscored lines and two misses; the batched review reports no findings; the TiKV log shows both requested feature builds finishing (`gate-logs/C4-ci.log:16`, `gate-logs/C4-ci.log:6485`; `gate-logs/C4-diff-cov.log:1353`, `gate-logs/C4-diff-cov.log:1366`; `gate-logs/T4-batch-review.log:13`; `gate-logs/host-tikv.log:213`). The harness’s `C5-mutants` row remains scheduled for the settled round; the independent scan above supplies additional evidence without changing that schedule (`check-gates.json:69`).

No unmet external dependency was identified: the brief declares none, native Rust/redb execution reproduced the forbidden failure, and the simulated interleaving also failed before the fix. Source citations were checked against the supplied, patched `$PDCA_TARGET`; it is consistent with the patch. Both stash operations were restored, the final tracked diff is byte-identical to the initial diff, and reverse-application checking covers the new file too. No implementation changes were made.

Prior-art corroboration is the remaining evidence limitation: the affected-path history query returned only the synthetic base commit, and the target has no remote or PR refs (`reviewer-prior-art.log:3`). Observe the next existing Tier-2 kill/reconstruct campaign for this custodian durability change; an additional Tier-1 disk campaign is unnecessary for this metadata-lifecycle change (`AGENTS.md:78`, `AGENTS.md:81`).

<!-- pdca:leaf-complete -->

### Advisory — adversary

# Adversarial review: issue 1326

**Result: attempted to refute the fix within the brief's scope; could not.** One scope question for the human, one comment nit. All runs were in a scratch copy of `$PDCA_TARGET`.

## Findings

- NEEDS-HUMAN [human] — **The same operator repair, made before the move instead of after it, still costs the fragment its whole grace.** Failing case, run on the patched code: the `reclaiming` mark is put over the damaged one while the placement still names the position, then the move runs, then one GC pass at the same instant. For both movers and both policies the move wrote no settlement record, and that GC pass deleted the fragment at +0 ms.
  - Cause: the adoption treats any `reclaiming` mark as GC's own decision and records no debt (`crates/custodian/src/premark.rs:684-697`, the `Vacated::Reclaiming` arm and `if unreadable`). This patch rests on the opposite fact, that such a mark can come from another writer (`crates/custodian/src/vacated.rs:29-35`).
  - This is existing behaviour, and the brief rules it out of scope ("a position that never had one"), so it is not a defect of this patch. But the brief's own invariant ("from the commit that stops naming a position … whatever another writer makes of the mark") does not hold there, and the brief names no tracking issue.
  - The patch also makes the loss a requirement in the simulation: when the move met the restored mark (`decided`), the property asserts that the fragment is **gone** after the first GC pass (`crates/dst/tests/custodian.rs:9876-9879`, `:9936`). A later fix would turn that property red.
  - Decision needed: accept this as out of bounds, or open a follow-up issue.

- **Comment nit, no action required for sign-off:** the patch shifts lines that `crates/custodian/src/orphan_identity.rs:152-166` cites as evidence, and those citations were exact on the base. `settle_all` was cited as `vacated.rs:340-408` and now starts at `:371`; `settle` was `premark.rs:749` and is now `:753`; `record_intents` was `gc.rs:1063` and is now `:1074`. Only the first is far enough off to mislead: it now opens in the doc comment and stops partway through the function.

## What I tried, and what held

- **Red and green evidence: reproduced.** `restored_reclaiming_mark.rs` passes 4 of 4 with the fix. On the base sources (a), (b) and (c) fail for the stated reasons ("reclaimed 0 ms in", "the move settled over it", "reclaimed once it was cleared") and (d) passes, as the brief says. The tests drive the real `reconcile_step` over redb, not a copy of the logic.
- **Simulation red: reproduced.** With the base custodian sources, both the campaign leg and the coverage leg fail. With the fix the campaign leg passed 5,000 seeds, against 50 in CI.
- **Coverage leg: not trivially true.** `gc_met_restored` is computed from a log copied before the property's own closing GC passes run, so only an overlapping pass can satisfy it (`crates/dst/tests/custodian.rs:9980`).
- **Test strength: eight hand-made mutations, all caught.** C5-mutants is still pending, so I checked these directly:
  - the grace boundary, `>=` changed to `>` (`vacated.rs:213`);
  - the grace never ending;
  - the move treating the grace as over (`premark.rs:768`);
  - the pin on the `reclaiming` mark dropped (`vacated.rs:242`), caught by one test only, `f_a_reclaiming_mark_is_cleared_as_gc_settles_past_the_grace`;
  - GC's resume arm skipping its read of the record;
  - GC's resume arm skipping its read of the mark (`gc.rs:890-900`);
  - a record inside its grace not counted as waiting;
  - a `reclaiming` record made to wait for a removal, caught by one unit test only.
- **Deadlock with a removal's drain: not found.** Inside the grace the wait ends with time. After it, `settle_all` skips the wait for a removal over a `reclaiming` mark (`vacated.rs:416`).
- **Fragment already missing from the server: ends cleanly.** GC sweeps the old `reclaiming` mark, the next pass settles the record with the owed mark, and that mark is later swept too. No mark or record is left.
- **Clock and window: consistent.** The record's grace uses the same pass time, window and saturating comparison as GC's test on a stamped mark (`vacated.rs:211-214`, `gc.rs:905-909`).

<!-- pdca:leaf-complete -->

### Advisory — code-review

- No introduced correctness bugs found. The grace boundary matches GC's existing rule; settlement retains its exact-value preconditions, and the mover conservatively leaves reclaiming records for GC (`crates/custodian/src/vacated.rs:211`, `crates/custodian/src/vacated.rs:242`, `crates/custodian/src/premark.rs:768`).
- No actionable reuse, simplification, or efficiency findings. Both callers continue using the shared settlement builder, and the new grace decision adds no metadata reads (`crates/custodian/src/vacated.rs:400`, `crates/custodian/src/premark.rs:769`).

Validation: inspected the changed tests and supplied frozen gate logs. CI, including the seeded simulation property and schedule coverage, passed. The new regression file passed all four tests; three failed with production changes reverted. Tests were not rerun in this read-only review.

<!-- pdca:leaf-complete -->

### Advisory — security-review

Assets: bulk fragments, orphan/settlement metadata and the commit point; boundaries: custodian (L4) ↔ metadata authority and D-server deletion, including operator-restored metadata (§14.1–§14.3).

- No security findings. The diff strengthens §14.5 “Premature GC”: settlement retains the record beside a restored `reclaiming` mark until the record's grace expires (`crates/custodian/src/vacated.rs:211`, `crates/custodian/src/vacated.rs:242`). GC supplies its existing pass time and grace window (`crates/custodian/src/gc.rs:633`); the mover conservatively leaves that decision to GC (`crates/custodian/src/premark.rs:768`). Exact-value preconditions, reference protection and fail-closed handling of unreadable metadata remain intact (`crates/custodian/src/vacated.rs:249`, `crates/custodian/src/vacated.rs:390`). No weakened defence or new exposure was identified.
- The §14.6–§14.7 premature-GC assertions remain substantive: both movers and lease policies retain fragments through grace and reclaim afterward; restoration during the move and subsequent clearing are covered (`crates/custodian/tests/restored_reclaiming_mark.rs:378`). The post-grace mark-precondition race remains covered (`crates/custodian/tests/vacated_mark_settlement.rs:1239`), and seeded DST checks retention and requires reaching the restored-mark interleaving (`crates/dst/tests/custodian.rs:9935`, `crates/dst/tests/custodian.rs:10110`). The threat-to-test map reflects the change (`docs/design/architecture/14-threat-model.md:151`). No missing abuse-case test identified for this diff.

Reading-only review. Frozen C4-verify evidence reports four tests passing with the fix and three failing without it; C4-ci records the relevant integration and seeded DST tests passing. No build or tests were run for this review.
<!-- pdca:leaf-complete -->

### Finding triage — shadow mode, does not route (docs/finding-triage.md)

**Would:** stop-for-human — 1 HUMAN finding\(s\).  
**Today's rule (auto-iterate, as `pdca flow` applies it) decides:** stop-for-human.  
**Success criterion met (model's view):** yes.

| Type | Prio | Finding | Where | Source |
|---|---|---|---|---|
| IMPL | P3 | A \`reclaiming\` mark restored before the move lands still costs the fragment its whole grace, and the patched simulation property asserts that loss for this schedule. | crates/custodian/src/premark.rs:684 | advisory adversary |
| IMPL | P3 | The patch shifts lines that orphan\_identity.rs cites as evidence, so its citations are now stale; \`settle\_all\` is cited as vacated.rs:340-408 but now starts at :371. | crates/custodian/src/orphan\_identity.rs:152 | advisory adversary |
| HUMAN | P3 | The prior-art search the brief reports \(merged and closed-unmerged PRs on vacated.rs, premark.rs and gc.rs\) could not be independently corroborated: the supplied target has one synthetic commit and no remote or PR refs. | brief.md:74 | reviewer \(T5 Judgment NEEDS-HUMAN\) |

Proposed follow-up issues (IMPL P3):

* Move adopting a hand-restored \`reclaiming\` mark records no settlement debt, so the vacated fragment loses its grace
* Refresh line citations in orphan\_identity.rs after #1326 moved settle\_all, settle and record\_intents

Notes: All gating gates pass. The new restored\_reclaiming\_mark.rs is red on the base for \(a\), \(b\) and \(c\), green with the fix, and \(d\) is green on both, as the brief requires. The reviewer and the adversary independently reproduced the simulation red and green, and all compilable mutants were caught. The §6 row "Case \(c\) requires behavior excluded by the scope" appears already resolved: the current brief gives \(c\) its own oracle \(only the fragment is held; ordinary settlement and a later \`Satisfied\` are allowed\), and the patch's \(c\) test follows it. The human can likely tick that row, so it is not re-listed. The adversary's pre-move restored-mark case is triaged as an out-of-scope follow-up. The human may still want to say explicitly whether to open that issue, because the patch's DST property now encodes the loss for that schedule. Build-notes also flag a residual: under \`Defer\`, bytes are kept for good if the mark is cleared after a past-grace settlement.

## 6. NEEDS-HUMAN — items the human must clear before sign-off
- [x] T5 Judgment — Corroborate or explicitly accept triage’s affected-path prior-art search — the brief reports merged and closed-unmerged searches, but the supplied target has one synthetic commit and no remote/PR history, so earlier rejected rationale cannot be independently checked (`brief.md:74`; `reviewer-prior-art.log:2`).
- [x] Validation — fitness-to-purpose — Accept the operational boundary of the repair guarantee — restored marks preserve grace while a settlement record stands, but manual changes after settlement or at positions without a record remain outside scope (`brief.md:54`; `brief.md:81`; `crates/custodian/tests/restored_reclaiming_mark.rs:1`).
- [x] **The same operator repair, made before the move instead of after it, still costs the fragment its whole grace.** Failing case, run on the patched code: the `reclaiming` mark is put over the damaged one while the placement still names the position, then the move runs, then one GC pass at the same instant. For both movers and both policies the move wrote no settlement record, and that GC pass deleted the fragment at +0 ms.
- [x] **Case (c) requires behavior excluded by the scope.** `brief.md:25` clears the restored `reclaiming` mark inside grace, then requires the “Same guarantee” as (a): unchanged mark bytes, a retained settlement record, and no `Satisfied` answer (`brief.md:20`). On the target, once that mark is cleared, `Vacated::Absent` writes the owed ordinary mark and deletes the record (`crates/custodian/src/vacated.rs:206`, `:223`, `:367`). A subsequent pass can legitimately answer `Satisfied` while the fragment remains inside grace; the existing test explicitly requires that outcome (`crates/custodian/tests/vacated_mark_settlement.rs:1274`, `:1279`). Preserving (a)'s metadata/status assertions in (c) therefore requires changing absent-mark settlement or convergence semantics, although `brief.md:55` excludes settlement under other marks. Give (c) its own oracle: retain the fragment through the owed grace and reclaim afterward, while allowing settlement into an ordinary mark, record removal, and the existing status behavior. Otherwise explicitly include and justify that additional behavior change.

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
- By / date: Eduard Ralph / 2026-12-26

## 10. Act candidates (hints for the next Act review)
- Plan advisory: 1 finding(s); brief revised: yes (plan-advisory-*.md)
- (empty is the common case)
- Follow-up issue: a `reclaiming` mark restored before a move leaves no settlement record, so the old copy loses its grace; the simulation property in `crates/dst/tests/custodian.rs` currently expects this.
- Cleanup: refresh the line references in `crates/custodian/src/orphan_identity.rs:152-166`, which #1326 shifted.
