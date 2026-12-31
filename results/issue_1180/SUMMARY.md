# Result — issue 1180 / sound-flat-map-always-removable

## 1. Spec (from brief.md)              ← Check verifies against THIS
- Defect: some sound objects can be published and then never deleted or overwritten. A flat object
  (its whole chunk list in one record) too large to be retired inside one batch gets one *retirement
  obligation*, a record that tells the custodian which fragments to reclaim. That record must stay within
  `RETIRE_VALUE_CEILING` (99,931 bytes), while the object's own record may be 100,000. In between,
  `generation_obligation` refuses (`crates/core/src/metadata/retirement.rs:412-428`), and delete and both
  overwrites fail with "the object needs repair before it can be removed" (`:171`). There is nothing to
  repair. Reproduced on 2026-12-26 (issue comment): a record of 99,977 bytes was published on redb and its
  delete was then refused.
  Multipart Complete has the opposite fault, found at Plan by reading. When it replaces such an object it
  installs the obligation with no size check (`crates/core/src/multipart/complete.rs:2001-2011`). Being
  over 99,931 bytes only means that the room for the drain's position (at most 69 bytes) is not
  guaranteed. The obligation gets stuck when the record **with that position written in** passes 100,000
  bytes (`crates/custodian/src/retirement.rs:1163-1178`). The shortest position takes 46 bytes, so any
  obligation over 99,954 bytes that needs more than one step is stuck at its first one. The drain then
  holds it as `value-past-ceiling` for good, and the old fragments are never reclaimed.
- Success criterion: every sound flat object the store can hold can be deleted, overwritten and
  replaced by a Complete under a valid orphan-identity marker, and its fragments are then reclaimed. A
  new test, `crates/custodian/tests/over_ceiling_flat_retirement.rs`, works through the production
  writers and `reconcile_step`, with the marker made valid by running the production cleanup:
  (a) for a flat RS(6,3) object whose record fits 100,000 bytes and whose obligation would be over
  99,931, `unlink`, the unleased overwrite and the leased overwrite each commit. One millisecond before
  the grace ends every old fragment is still there; after it every one is gone, and no `retire:` or
  `orphan:` record is left;
  (b) a multipart Complete over such an object publishes, the old fragments go the same way, and no
  obligation is ever held. The object here is one whose obligation would be over 99,954 bytes (the 793
  chunks of the repro give 99,967), so that the base really gets stuck on it;
  (c) a record of exactly 100,000 bytes behaves as in (a), and one whose obligation is exactly 99,931
  bytes still takes the obligation route;
  (d) damaged objects (a wrong-length placement, a missing segment) are still refused. `unlink` and the
  two overwrites write nothing. A Complete does what it does today: the prior object's inode, dirent and
  segments are unchanged, nothing is published, no obligation is added, and its fence is released, which
  moves the session's epoch by two (`crates/custodian/tests/retirement_routing.rs:1846-1885`);
  (e) every other publication past the operation budget is still refused with `BatchOverOps`, and every
  one past the byte budget with `BatchOverBytes`.
  No refusal tells the operator to repair a sound object. `cargo xtask ci` is green.
- Repo + branch target: getwyrd/wyrd @ main
- Scope: retiring a sound flat generation whose obligation would not fit, for every operation that
  removes one (the three in `metadata/retirement.rs` and Complete's supersede).
  **Decided at Plan:** objects already stored must become removable, so tightening what may be published
  is not enough by itself. It is acceptable that such a removal sends one batch past the 500-operation
  budget (about 6,800 operations for 757 chunks): the same removal already does so whenever no marker is
  valid (`retirement.rs:327-329`). A route that stays within the budget is better, and is the first choice
  for all four operations. That precedent covers `unlink` and the two overwrites only. Complete sends its
  flip through the shared committer, which cuts every budget to `MAX_BATCH_OPS`
  (`crates/core/src/staged_publication.rs:604-609`) and refuses a flip past it (`:1076-1082`), so adding
  the marks to the flip and nothing else makes Complete refuse. If no route within the budget is found, an
  exception in that committer is in scope, for one case only: the orphan marks of a sound flat prior whose
  obligation would not fit. The byte budget still holds for it, and (e) pins the rest.
  **What the large batch costs:** proposal 0016 (`:634-645`) says a batch of about 1,000 marks can pass
  the 5-second limit of FoundationDB and TiKV, and then fails every time. A pass on in-memory redb proves
  nothing about that. If Do takes the large batch anywhere, the comment there and `build-notes.md` say it.
  Correct with the fix: the comments at `crates/core/src/metadata/inode.rs:221-226`,
  `crates/core/src/metadata.rs:706-708` and `crates/core/src/multipart/retire.rs:672-678` (the claim
  that the other installers' values are "at most half" of the ceiling), and the retirement paragraph of
  `06-runtime-view.md`. / out of scope: `Unretirable::OverBudget`, a sound refusal with its own words;
  segmented maps, whose obligation is a few fixed fields; obligations that an earlier build installed
  over the ceiling and that are held today; the cursor's format.

## 2. Disposition claimed               ← sign-off confirms or overrides
- Outcome: likely-fix
- Confidence: medium
- Recommendation: (set by Do)

## 3. Correctness (Check — chain)
- C1 Spec: none — brief.md
- C2 Reproduction (red pre-fix): none — (no gate configured)
- C3 Change: none — patch.diff
- C4 Wyrd gate: cargo xtask ci (fmt/clippy/build/test/deny/conformance): pass — xtask ci: all checks passed
- C4 per-fix red->green: this patch's test red pre-fix, green post-fix: pass — run-verify.sh: PASS — red without the fix, green with it (15 test(s) ran, 9 red without the fix).
- C4 diff coverage: changed lines executed by the patch's tests: pass — diff coverage 100.0% — 76 of 76 instrumentable changed lines executed (floor 80%); 76 of 496 changed lines were instrume
- C5 surviving mutants on the bundle diff (cargo mutants --in-diff): pending — deferred to the settled round (rounds = "settled")

## 4. Conformance (Check — stack)
- T1 Structure: none — (no gate configured)
- T2 Shape: none — (no gate configured)
- T3 Runtime: none — (no gate configured)
- T4 batched multi-pass rubric review (3x codex, union, triaged): pass — review-branch: 0 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_1180/review-
- T4 contribution artifacts complete (user-impact opener + tracker id in both): deferred — pr-description.md not drafted yet — the substantive T4 audit of the contribution artifacts runs at publish
- T4 tikv feature compiles (crate + server selection arms): pass —     Finished `dev` profile [unoptimized + debuginfo] target(s) in 15.57s
- T5 Judgment: none — reviewer + human sign-off
- T5 judgment: → see §5.

## 5. Advisory review (artifact-only, decorrelated)
Reviewer ran without build-notes.md. Summary:

Review issue #1180: make sound near-ceiling flat objects removable by unlink, both overwrites, and multipart Complete, with their old fragments reclaimed after grace.

| Item | Verdict | Basis |
|------|---------|-------|
| C1 Spec | PASS | The four removal paths, exact size boundaries, damage refusals, and retained batch budgets have falsifiable acceptance criteria (`brief.md:20`, `brief.md:37`). |
| C2 Reproduction (red pre-fix) | PASS | Independently reproduced nine failures on the stashed base, including Complete holding a 100,023-byte advanced obligation; six controls passed (`reviewer-rerun.log:215`, `reviewer-rerun.log:229`). |
| C3 Change | PASS | The change stays within the authorized retirement/publication scope and updates the living description of retirement evidence (`target/crates/core/src/metadata/retirement.rs:437`, `target/docs/design/architecture/06-runtime-view.md:98`). |
| C4 Verification (red→green) | PASS | Restoring the identical patch makes all 15 regression tests pass; full CI is supported by its frozen successful log, with the local snapshot's missing advisory gitlink caveat below (`reviewer-rerun.log:262`, `reviewer-rerun.log:286`, `gate-logs/C4-ci.log:6739`). |
| C5 Causal adequacy | PASS | Retirement retains evidence for every old chunk without an oversized obligation or budget exemption, and the inode-reuse race preserves the replacement obligation; this removes the size mismatch rather than guarding an unavailable capability (`target/crates/core/src/metadata/retirement.rs:458`, `target/crates/custodian/tests/over_ceiling_flat_retirement.rs:1567`). |
| T1 Structure | PASS | Shared segment planning and atomic installation preserve existing backend seams and evidence ownership across all four callers (`target/crates/core/src/staged_publication.rs:700`, `target/crates/core/src/metadata/retirement.rs:412`, `target/crates/core/src/multipart/complete.rs:1950`). |
| T2 Shape | PASS | Existing record codecs still express exactly one reclamation source; the exact 99,931-byte boundary and current architecture documentation agree with the new route (`target/crates/core/src/multipart/retire.rs:277`, `target/crates/core/src/metadata/retirement/tests.rs:128`, `target/docs/design/architecture/05-building-block-view.md:270`). |
| T3 Runtime | PASS | Executed tests preserve grace and keep maximum-size, legacy, repeated-reference, and wide-scheme removals within the batch budgets; the tested worst legacy encoding uses twenty records (`target/crates/custodian/tests/over_ceiling_flat_retirement.rs:875`, `target/crates/custodian/tests/over_ceiling_flat_retirement.rs:1101`, `target/crates/core/src/metadata/retirement/tests.rs:199`, `reviewer-validation.log:927`). |
| T4 Contribution | NEEDS-HUMAN | Corroborate the affected-path search of merged and closed/rejected work—the seventeen local path searches expose only a synthetic base or no history, so they cannot establish the brief's prior-art conclusion (`brief.md:88`, `reviewer-history.log:1`). |
| T5 Judgment | PASS | Regressions distinguish damage, fence release, budget violations, and stale-drain conflicts from success; all thirteen buildable diff mutants were caught after checking the focused-suite survivor against the complete core suite (`target/crates/custodian/tests/over_ceiling_flat_retirement.rs:1179`, `target/crates/custodian/tests/over_ceiling_flat_retirement.rs:1346`, `reviewer-mutants-capped.log:31`, `reviewer-mutants-display.log:6`). |
| Validation — fitness-to-purpose | NEEDS-HUMAN | Approve the size-based recovery scope—the tested four removal paths now finish reclamation, while oversized obligations already installed by older builds remain explicitly outside this repair (`brief.md:74`, `target/crates/custodian/src/retirement.rs:160`). |

No new implementation defect was found. The independent behavior checks support the fix; prior-art corroboration and fitness-to-purpose remain human decisions.

- **Behavior and preservation:** `git stash` kept the new regression file while restoring production to the base; the run failed for the claimed refusal and held-obligation reasons. After `git stash pop`, the tracked patch was byte-identical and all fifteen tests passed. Reverse-applicability of the complete supplied patch, including the new test file, was checked afterward; the stash is empty (`reviewer-rerun.log:229`, `reviewer-rerun.log:262`, `reviewer-integrity.log:1`). Tests observe each fragment before and after grace and require empty retirement, orphan, and segment ledgers, rather than relying only on a successful publication (`target/crates/custodian/tests/over_ceiling_flat_retirement.rs:889`).
- **Verification boundary:** independent formatting, lint/render, clippy, build, conformance, static guards, and the simulation run completed. The local `cargo xtask ci` exited 1 because the synthetic index omits `.github/advisory-db`: its index test failed and dependency auditing could not prepare the pin (`reviewer-validation.log:5409`, `reviewer-validation.log:6160`, `reviewer-integrity.log:10`). This is a snapshot caveat, not a patch defect. The frozen full CI log actually fetches the pin, passes dependency auditing, and finishes successfully (`gate-logs/C4-ci.log:5960`, `gate-logs/C4-ci.log:5986`, `gate-logs/C4-ci.log:6739`). Both TiKV feature compile checks independently passed (`reviewer-tikv.log:208`); these establish compilation, not a live TiKV transaction benchmark. The brief declares no external dependency, and the patch retains the operation limit (`brief.md:80`, `target/crates/core/src/metadata/retirement.rs:595`).
- **Scanner evidence:** the frozen coverage log reports 76/76 instrumentable changed lines executed across 888 tests; 420 changed lines are unscored, so this is not coverage of every changed line (`gate-logs/C4-diff-cov.log:1163`). The frozen mutation row is pending, not green (`check-gates.json:69`). Independent mutation runs exercised all 25 candidates: thirteen were caught and twelve were unbuildable because generated replacements required unsupported `Default` implementations. The sole focused-suite survivor, the diagnostic formatter, was caught by the complete core suite (`reviewer-mutants-capped.log:31`, `reviewer-mutants-display.log:6`). Mutation-only lint capping prevented unused-code warnings from masquerading as test detections; ordinary validation retained warnings denied.
- **Contribution and standing protocol:** the frozen three-pass review reports zero findings (`gate-logs/T4-batch-review.log:10`). `T4-contribution` is **N/A** this round: publication artifacts are intentionally drafted later, and their substantive audit must rerun at publish (`gate-logs/T4-contribution.log:10`). The existing seeded-DST deferral remains settled under #660 (`target/crates/core/src/metadata/retirement.rs:60`). No `INTEGRATION.md` is present in the supplied target. The missing affected-path historical evidence is a human corroboration item, not an implementation iteration request.

<!-- pdca:leaf-complete -->

### Advisory — adversary

# Adversary: issue 1180, round 6

**Not refuted.** I attacked the red→green proof, the new segment-record route, the group name and the drain, and found no input that breaks the fix. There are no NEEDS-HUMAN items. The last three bullets say what the green does not prove.

## The evidence

- **Red→green reproduced in my own copy.** With production reverted and the test kept, 9 of 15 tests in `crates/custodian/tests/over_ceiling_flat_retirement.rs` fail; with the fix, 15 of 15 pass. The failures are the right ones. The unlink and both overwrites are refused at 99,967 bytes. The Complete commits, and its obligation is then held on pass 1: `value-past-ceiling: the advanced value is 100023 bytes` (assertion at `:879`). That is the hold the brief asked to see on the base. (d), (e) and the at-ceiling case (c) pass on both sides, as the brief expects.
- **The tests go through production code.** They call the real writers, Complete, the production marker cleanup and `reconcile_step`. The store wrapper only records batches and can delay a call.
- **Ten hand-written mutants, all killed.** I ran these because the `C5-mutants` row is still pending. Each was run against the `wyrd-core` retirement unit tests, `multipart_complete` and the new file:
  - group named from inode and version only (`crates/core/src/metadata/retirement.rs:464`), killed by `g_a_late_drain_of_one_object…` as well as a unit test;
  - group at epoch 1 (`:500`);
  - ceiling `<=` changed to `<` (`:458`);
  - `seg:` rows put without `require_absent` (`:418`);
  - placement proof skipped on the flat route (`:329`);
  - gate pin dropped, and budget `||` changed to `&&` (`:593-595`);
  - last segment row dropped (`crates/core/src/staged_publication.rs:727`);
  - Complete's install skipped (`crates/core/src/multipart/complete.rs:1951`);
  - the `Unretirable::Obligation` arm deleted (`complete.rs:2019`), which is the mutant that survived in round 2.

## Attempts to break the fix

- **A sound list the new route would refuse.** `segment_rows` refuses a record that holds no bytes, even for a single zero-byte chunk alone in the last record. No writer makes one: `plan_write` cuts with `data.chunks` and the streaming writer skips an empty tail (`crates/core/src/write.rs:192`, `:895`). The other refusal, a chunk reference wider than 50,000 bytes, is out of reach: the widest scheme has 510 fragments, about 11 KB.
- **Another reader mistaking the new `seg:` rows.** The post-restore check reads only `Completing` sessions' groups (`crates/custodian/src/restore.rs:1251-1312`). The orphan-identity cleanup reads the rows through the obligation and has no epoch rule (`crates/custodian/src/orphan_identity.rs:1657-1716`). The terminal session delete looks up its own nonce. No global `seg:` scan exists.
- **GC running between drain steps.** A long list now drains per record, over several steps. GC cannot take the early marks meanwhile: a mark carrying the obligation's event protects its fragment until the obligation is gone (`crates/custodian/src/retirement/marks.rs:32-37`).
- **The earlier 500-operation concern.** It no longer applies. No mark rides in the removal's batch, no committer exception was added, and the longest root adds at most 20 records (`crates/core/src/metadata/retirement/tests.rs:179`). The FoundationDB/TiKV 5-second risk that the brief attached to the large batch goes with it.

## What the green does not prove

- **C5 is still open.** My mutants cover the added functions only, not the whole diff. The settled-round sweep is still owed.
- **Overwrite and Complete are not shown for records stored without `placement`.** The test covers only the unlink (`over_ceiling_flat_retirement.rs:1464-1470`). The other three require the prior as re-encoded (`crates/core/src/metadata/ops.rs:265`, `:329`; `crates/core/src/staged_publication.rs:1080`), so they conflict at any length. This predates the patch, and the field's own doc calls that schema never deployed (`crates/core/src/metadata/chunk_map.rs:29`), so I do not count it against the fix.
- **The patch documents a similar gap without an issue number.** A multipart part's `{chunks}` obligation is not measured against the ceiling and can be held for good under a much wider scheme (`crates/core/src/multipart/retire.rs:692`, `crates/custodian/src/retirement.rs:157`, and `06-runtime-view.md`). It is outside the brief's scope. I found no production caller that sets a gateway scheme other than RS(6,3) (`with_durability`, `crates/server/src/lib.rs:267`, is called only from tests). An issue reference would keep it from being lost.

<!-- pdca:leaf-complete -->

### Advisory — code-review

No findings on either advisory lens: no introduced correctness bugs or actionable reuse, simplification, or efficiency issues identified.

Reviewed atomic obligation/segment installation (`crates/core/src/metadata/retirement.rs:412`), shared retirement preparation (`crates/core/src/metadata/retirement.rs:437`), Complete integration (`crates/core/src/multipart/complete.rs:1950`), and reuse of the segment planner (`crates/core/src/staged_publication.rs:700`), including their consumers and regression tests. All source references were checked against `$PDCA_TARGET`.

Validation evidence came from the frozen gate logs: CI passed; all 15 regression tests passed, with nine failing when the production fix was reverted; all 76 instrumentable changed lines were covered. Tests were not rerun in this read-only review.

<!-- pdca:leaf-complete -->

### Advisory — security-review

Assets and boundaries: metadata/namespace, commit point and bulk fragments (§14.1); gateway/core → zonal metadata and custodian → D-server reclamation (§14.2).

No security findings. No adverse security effect or weakened defence identified in this diff.

- Atomic retirement evidence and resource limits remain intact: the obligation and its segment records are installed together under absence preconditions (`crates/core/src/metadata/retirement.rs:412`), including Complete's flip (`crates/core/src/multipart/complete.rs:1950`). The full routed batch retains both limits (`crates/core/src/metadata/retirement.rs:593`), and segment construction retains encoded-size bounds (`crates/core/src/staged_publication.rs:735`). Threat model: §14.5 Torn write / half-commit observable, Write-path DoS / resource exhaustion, and oversized metadata value; ADR-0015 and ADR-0022.
- Reader grace and fail-closed validation remain covered: the new integration tests assert retention before grace, reclamation afterward and preservation of the replacement's fragments (`crates/custodian/tests/over_ceiling_flat_retirement.rs:889`), and unchanged object state on damaged-input refusals (`crates/custodian/tests/over_ceiling_flat_retirement.rs:1179`). Threat model: §14.5 Premature GC; §14.6–§14.7 abuse-case coverage; ADR-0011 and ADR-0045.
- Retirement identity includes the removed generation's chunk list (`crates/core/src/metadata/retirement.rs:464`). The overlapping-drain regression verifies that a stale deletion leaves the next object's obligation intact after inode reuse (`crates/custodian/tests/over_ceiling_flat_retirement.rs:1562`). Threat model: §14.1 metadata integrity and §14.5 Premature GC / orphan-ledger discipline. Seeded routing coverage remains explicitly deferred to #660 (`crates/core/src/metadata/retirement.rs:60`), respected as settled scope.

Reading review only; no builds or tests run. Frozen gate evidence reports all 15 new integration tests passing and nine failing without the fix.
<!-- pdca:leaf-complete -->

### Finding triage — shadow mode, does not route (docs/finding-triage.md)

**Would:** stop-for-human — 2 HUMAN finding\(s\).  
**Today's rule (auto-iterate, as `pdca flow` applies it) decides:** stop-for-human \(auto-iterate budget spent, 5/5\).  
**Success criterion met (model's view):** yes.

| Type | Prio | Finding | Where | Source |
|---|---|---|---|---|
| HUMAN | P2 | Flat records stored without a \`placement\` field can be deleted, but neither overwrite nor a Complete can replace them at any length, because the prior is pinned as re-encoded with \`"placement":\[\]\`. | crates/custodian/tests/over\_ceiling\_flat\_retirement.rs:1464 | deferred finding \(earlier round\) + check-advisory-adversary |
| IMPL | P3 | A multipart part's \`\{chunks\}\` obligation is not measured against the ceiling and can be held for good under a very wide scheme, such as 156 chunks of RS\(20,5\). | crates/core/src/multipart/retire.rs:692 | check-advisory-adversary |
| HUMAN | P3 | The brief's prior-art conclusion is not independently corroborated: the reviewer's seventeen local path searches saw only a synthetic base or no history. | brief.md:88 | check-review \(T4 Contribution NEEDS-HUMAN\) |

Proposed follow-up issues (IMPL P3):

* Bound multipart part \{chunks\} retirement obligations against RETIRE\_VALUE\_CEILING for wide schemes

Notes: All gating gates pass. The 3-pass batch review found nothing, the reviewer reproduced red→green \(9 of 15 tests red on the base\), and the base hold is quoted at 100,023 bytes. C5 mutants is pending, but the reviewer's and the adversary's own mutant runs caught everything buildable. The final route uses no large batch and adds no committer exception, so the FoundationDB/TiKV timeout risk the brief flagged no longer applies. The three \[human\] §6 items on the brief's wording \(size condition, Complete 'nothing written', oversized fallback\) appear resolved by the Plan-review revision of the brief and by this design; the human can tick them. The T4 prior-art item has driven several rebuild rounds even though no patch can clear it, so treat it as a human tick and not as build work. The criterion is met except for legacy placement-less records, which await the human's scope disposition.

## 6. NEEDS-HUMAN — items the human must clear before sign-off
- [x] T4 Contribution — Corroborate the affected-path search of merged and closed/rejected work—the seventeen local path searches expose only a synthetic base or no history, so they cannot establish the brief's prior-art conclusion (`brief.md:88`, `reviewer-history.log:1`).
- [x] Validation — fitness-to-purpose — Approve the size-based recovery scope—the tested four removal paths now finish reclamation, while oversized obligations already installed by older builds remain explicitly outside this repair (`brief.md:74`, `target/crates/custodian/src/retirement.rs:160`).
- [x] C5 surviving mutants on the bundle diff (cargo mutants --in-diff) NEVER RAN — deferred to the settled round, which did not run on this patch; `pdca run <id>` runs it
- [x] **The Complete regression's size condition does not establish its promised RED.** `brief.md:13-16` says an over-ceiling obligation can never advance, and `brief.md:21-33` specifies only an obligation over 99,931 bytes, then permits merely recording that case (b) was not red. The drain actually holds when the **encoded advanced value exceeds 100,000**, not when the initial value exceeds 99,931 (`crates/custodian/src/retirement.rs:1163-1178`). The 69-byte reservation is the widest possible cursor; ordinary cursors are shorter (`crates/core/src/multipart/retire.rs:599-603,656-666`). For example, the encoded cursor suffix for generation entry 792/item 8 is 57 bytes, so a 99,932-byte obligation still fits with it. Revise the defect to distinguish violating the reservation from actually becoming stuck, and require case (b)'s fixture to demonstrate an advanced value over 100,000 and the corresponding hold on the base. A note that it was not red does not validate the added defect claim.
- [x] **“Damaged objects … refused with nothing written” incorrectly includes Complete.** `brief.md:29` gives this blanket criterion after covering all four removals. Complete acquires its fence before checking the target (`crates/core/src/multipart/complete.rs:1565-1567,1596-1598`), and refusal writes the session back when releasing that fence (`:1333-1346`). The existing regression explicitly expects the session epoch to advance by two while the prior object remains unchanged (`crates/custodian/tests/retirement_routing.rs:1842-1846,1873-1883`). Split the criterion: zero writes for unlink and the two metadata overwrites; for Complete, unchanged prior inode/dirent/segments, no publication or generation obligation, and a released fence. Otherwise satisfying the criterion entails an unrelated change to the Complete protocol.
- [x] **The permitted oversized fallback hides a change to the shared publication budget.** `brief.md:45-50` includes Complete and accepts roughly 6,800 operations because the no-marker path already sends them. That precedent is only the direct metadata path (`crates/core/src/metadata/retirement.rs:325-333`). Complete calls `staged_publication::publish_stamped` (`crates/core/src/multipart/complete.rs:1677-1681`), whose preparation clamps the operation budget to `MAX_BATCH_OPS` (`crates/core/src/staged_publication.rs:604-609`) and whose flip rejects an oversized contribution with `BatchOverOps` (`:1067-1082`). Simply adding inline marks therefore still refuses Complete. Revise the scope to select a bounded retirement route, or explicitly include and constrain an exception in this shared committer with regression coverage preserving its other budget checks. The existing no-marker fallback is also not a liveness justification: the cited proposal explains that oversized operation counts can time out indefinitely (`docs/design/proposals/draft/0016-multipart-commit-protocol.md:630-648`), which an in-memory redb success does not resolve.
- [x] C1 Spec — Decide whether “every sound flat object” includes legacy records without `placement`—their deletion now works, but both overwrites still conflict and Complete refuses; this pre-existing limitation needs an explicit scope disposition (`brief.md:18`; `target/crates/custodian/tests/over_ceiling_flat_retirement.rs:1358`; `reviewer-legacy.log:14`).
- [x] `crates/core/src/metadata/ops.rs:329`, `:660` and `crates/core/src/staged_publication.rs:1080`: **"every sound flat object the store can hold can be deleted, overwritten and replaced by a Complete" is still false for records written before placement was recorded, at any length.**
- [x] `crates/custodian/tests/over_ceiling_flat_retirement.rs:1464-1467`: **one class of sound flat object still cannot be overwritten or replaced by a Complete, at any length, and no issue is named for it.** The brief's criterion is "every sound flat object the store can hold can be deleted, overwritten and replaced by a Complete". A record stored before placement was recorded has no `placement` field. The two overwrites and the Complete flip pin the prior as re-encoded (`encode(prior)`: `crates/core/src/metadata/ops.rs:329`, `:660`; `crates/core/src/staged_publication.rs:1080`), and the re-encoding adds `"placement":[]`, so the pin can never match. I ran it with 1, 100 and 1,580 chunks: `unlink` answers `Committed`, both overwrites `Conflict`, Complete `Refused(OperationAborted)`. These are retry answers that no retry can satisfy. It is not a regression: the patch does not touch those lines, and only the test comment mentions the limit. Decide whether such records can exist in a real store. If they can, file an issue; if not, record that the criterion excludes them.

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
- Plan advisory: 3 finding(s); brief revised: yes (plan-advisory-*.md)
- (empty is the common case)
- Follow-up issue to file (wyrd): flat records stored without `placement` can be deleted but not overwritten or replaced by a Complete, at any length, because the prior is required as re-encoded; the backfill pass makes the same comparison (`crates/custodian/src/backfill.rs`), so check it too.
- Follow-up issue to file (wyrd): a multipart part's `{chunks}` retirement obligation is not measured against `RETIRE_VALUE_CEILING` and can be held for good under a very wide scheme (e.g. 156 chunks of RS(20,5)).
