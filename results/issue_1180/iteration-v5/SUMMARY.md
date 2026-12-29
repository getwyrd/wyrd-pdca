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
- C4 diff coverage: changed lines executed by the patch's tests: pass — diff coverage 100.0% — 76 of 76 instrumentable changed lines executed (floor 80%); 76 of 463 changed lines were instrume
- C5 surviving mutants on the bundle diff (cargo mutants --in-diff): pending — deferred to the settled round (rounds = "settled")

## 4. Conformance (Check — stack)
- T1 Structure: none — (no gate configured)
- T2 Shape: none — (no gate configured)
- T3 Runtime: none — (no gate configured)
- T4 batched multi-pass rubric review (3x codex, union, triaged): pass — review-branch: 0 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_1180/review-
- T4 contribution artifacts complete (user-impact opener + tracker id in both): deferred — pr-description.md not drafted yet — the substantive T4 audit of the contribution artifacts runs at publish
- T4 tikv feature compiles (crate + server selection arms): pass —     Finished `dev` profile [unoptimized + debuginfo] target(s) in 17.08s
- T5 Judgment: none — reviewer + human sign-off
- T5 judgment: → see §5.

## 5. Advisory review (artifact-only, decorrelated)
Reviewer ran without build-notes.md. Summary:

Review issue #1180: make sound flat objects removable by delete, both overwrites, and multipart Complete, with bounded retirement evidence and eventual fragment reclamation.

No new implementation defect found. Independent testing reproduced nine pre-fix failures and passed all 15 tests after restoring the patch; 127 related tests also passed. Prior-art corroboration and production fitness remain human decisions.

| Item | Verdict | Basis |
|------|---------|-------|
| C1 Spec | PASS | Removal, grace, reclamation, exact ceilings, damaged-record refusal, and budget preservation have observable acceptance criteria and an exercised reproduction (`brief.md:20`; `target/crates/custodian/tests/over_ceiling_flat_retirement.rs:1080`). |
| C2 Reproduction (red pre-fix) | PASS | Stashing production changes while retaining the new test reproduced nine failures, including Complete's 100,023-byte cursor update against a 100,000-byte ceiling (`reviewer-rerun.log:192`, `reviewer-rerun.log:211`). |
| C3 Change | PASS | A removal retains every retired reference in the same atomic commit, including Complete, without weakening the existing batch limits (`target/crates/core/src/metadata/retirement.rs:411`, `target/crates/core/src/multipart/complete.rs:1950`, `target/crates/core/src/metadata/retirement.rs:592`). |
| C4 Verification (red→green) | PASS | Independent red→green completed with 15/15 green and 127 related tests green; the frozen full-CI log also ends successfully (`reviewer-rerun.log:269`; `reviewer-checks.log:128`, `reviewer-checks.log:226`, `reviewer-checks.log:261`; `gate-logs/C4-ci.log:6737`). |
| C5 Causal adequacy | PASS | The evidence removes the oversized-value cause while preserving complete retirement evidence; repeated references, legacy expansion, and a late drain across inode reuse now pass, with no added capability-probe workaround (`target/crates/core/src/metadata/retirement.rs:455`; `target/crates/custodian/tests/over_ceiling_flat_retirement.rs:1455`, `target/crates/custodian/tests/over_ceiling_flat_retirement.rs:1499`; `reviewer-rerun.log:266`). |
| T1 Structure | PASS | The shared retirement and segment-building helpers stay crate-private, preserving backend trait boundaries and one segment encoding path (`target/crates/core/src/metadata/retirement.rs:403`, `target/crates/core/src/staged_publication.rs:700`). |
| T2 Shape | PASS | Existing obligation/segment record shapes remain readable, and the living architecture now explains the additional retirement use of segment groups (`target/crates/core/src/multipart/retire.rs:277`; `target/docs/design/architecture/05-building-block-view.md:270`; `target/docs/design/architecture/06-runtime-view.md:98`). |
| T3 Runtime | PASS | Exercised removals preserve both budgets and every old fragment through grace, then reclaim them; the longest-root tests cover stored legacy encodings and wide schemes without a large-batch exception (`target/crates/custodian/tests/over_ceiling_flat_retirement.rs:874`, `target/crates/custodian/tests/over_ceiling_flat_retirement.rs:1101`; `target/crates/core/src/metadata/retirement/tests.rs:179`; `reviewer-checks.log:128`). |
| T4 Contribution | NEEDS-HUMAN | Corroborate the brief's affected-path prior-art conclusion for merged and closed/rejected work — all 15 local path searches found only the synthetic base or no history, with no remote or search transcript to establish that conclusion (`brief.md:88`; `reviewer-history.log:1`, `reviewer-history.log:33`). |
| T5 Judgment | PASS | Tests check exact retained references, refusal side effects, reclamation, and late-drain behavior rather than only counts; the existing seeded-DST deferral remains settled under #660 (`target/crates/custodian/tests/over_ceiling_flat_retirement.rs:1106`, `target/crates/custodian/tests/over_ceiling_flat_retirement.rs:1179`, `target/crates/custodian/tests/over_ceiling_flat_retirement.rs:1565`; `target/crates/core/src/metadata/retirement.rs:59`). |
| Validation — fitness-to-purpose | NEEDS-HUMAN | Approve production fitness and rollout — the demonstrated lifecycle behavior is on redb with an in-process fleet; TiKV evidence is compilation only, and real deployment behavior was not exercised (`target/crates/custodian/tests/over_ceiling_flat_retirement.rs:576`; `gate-logs/host-tikv.log:2`, `gate-logs/host-tikv.log:213`). |

**Independent evidence.** The unchanged new regression file ran with tracked changes stashed, then again after `git stash pop`: six passed and nine failed before the fix; all 15 passed afterward. Complete's red failure was the actual drain hold, not a compile failure. The restored patch also passed 14 core retirement unit tests, 88 multipart Complete tests, and 25 retirement-routing tests. `git diff --check`, `cargo fmt --all -- --check`, `typos`, and the documentation linter all passed (`reviewer-checks.log:1`). A reverse-application check succeeded against the supplied target after restoration; no stash remains. Only the requested new test file is added under a `tests/` directory, and its successful pre-fix compilation establishes that it requires no new production symbol.

**Frozen gate evidence and its limits.** The harness wrappers are instance-scoped; their logs were inspected rather than executed from another checkout. Full CI records formatting, lint/build/tests, dependency checks, conformance, statics, and DST success (`gate-logs/C4-ci.log:11`, `gate-logs/C4-ci.log:6005`, `gate-logs/C4-ci.log:6737`). Coverage reports 76/76 instrumentable changed lines across 888 tests, with 387 changed lines unscored; this is not a claim that every changed line executed (`gate-logs/C4-diff-cov.log:1150`). The batched review reports three clean passes (`gate-logs/T4-batch-review.log:10`). TiKV crate and server feature checks compile successfully; they are not backend runtime tests (`gate-logs/host-tikv.log:2`).

- **T4 contribution-artifact gate: N/A.** The PR description is absent by design; the substantive audit runs at publish (`gate-logs/T4-contribution.log:10`). This is not a missing-evidence finding.
- **C5 mutation scan: pending.** It is scheduled for the settled round and has no current result; no mutation-strength claim is made (`check-gates.json:69`).
- **Scope and deferrals.** The supplied brief names no external dependency (`brief.md:80`). The current route stays within the normal operation budget, so the earlier large-batch timeout concern does not describe this patch. Seeded routed-removal DST remains explicitly deferred to #660. Previously installed oversized obligations and pre-existing legacy overwrite CAS behavior are outside this change's demonstrated repair; the legacy regression explicitly tests deletion (`target/crates/core/src/metadata/retirement.rs:59`; `target/crates/custodian/tests/over_ceiling_flat_retirement.rs:1464`).

The target was readable and matched the patch; no stale-target or host-failure caveat was needed. Production source was restored unchanged after the red run. This review is advisory and does not gate acceptance.
<!-- pdca:leaf-complete -->

### Advisory — adversary

# Adversary review: issue 1180

**Verdict: I could not refute the fix.** One minor comment defect the builder can fix, and one scope question for the human. Neither changes what the patch does for the objects the issue is about.

## Findings

- NEEDS-HUMAN [impl] — `crates/core/src/multipart/retire.rs:320-324` and `crates/core/src/multipart/error.rs:340-343`: **two comments still state the rule this patch breaks.** (Comments only, minor.) `RetireGeneration`'s doc says "a flat generation retires by its copied `chunks`" and "The obligation mirrors the committed map it retires"; the doc of `RetireGenerationBothSources` repeats the second sentence. Since this patch, a flat generation past the ceiling is owed by a segment group its root never named (`crates/core/src/metadata/retirement.rs:463-469`). The patch corrected `RetiredMap`'s doc 40 lines above (`retire.rs:277-283`), so `retire.rs` now contradicts itself. The conclusion both comments draw, exactly one source and never both, is still true. Only the reason needs the same exception `RetiredMap` got.

- NEEDS-HUMAN [human] — `crates/custodian/tests/over_ceiling_flat_retirement.rs:1464-1467`: **one class of sound flat object still cannot be overwritten or replaced by a Complete, at any length, and no issue is named for it.** The brief's criterion is "every sound flat object the store can hold can be deleted, overwritten and replaced by a Complete". A record stored before placement was recorded has no `placement` field. The two overwrites and the Complete flip pin the prior as re-encoded (`encode(prior)`: `crates/core/src/metadata/ops.rs:329`, `:660`; `crates/core/src/staged_publication.rs:1080`), and the re-encoding adds `"placement":[]`, so the pin can never match. I ran it with 1, 100 and 1,580 chunks: `unlink` answers `Committed`, both overwrites `Conflict`, Complete `Refused(OperationAborted)`. These are retry answers that no retry can satisfy. It is not a regression: the patch does not touch those lines, and only the test comment mentions the limit. Decide whether such records can exist in a real store. If they can, file an issue; if not, record that the criterion excludes them.

## What I attacked, and what held

- **Red→green, re-run in a scratch clone.** With the patch 15 of 15 pass. With the production files reverted, 9 of 15 fail. The base really does get stuck on (b): `value-past-ceiling: the advanced value is 100023 bytes, past 100000`. This matches `gate-logs/C4-verify.log`. The tests go through the production writers, `complete_upload` and `reconcile_step`, not a copy of them.
- **One of the 9 reds is weaker than it looks.** `f_a_long_run_of_chunks_of_no_bytes…` (`over_ceiling_flat_retirement.rs:1477`) fails on the base at its first removal, the `unlink`, because of the refusal's wording; the base refuses that `unlink` too. The other 8 fail on behaviour.
- **Lists the tests do not cover.** 12 generated roots of 99,995 to 99,999 bytes mixed four schemes, empty and full placements, repeated chunks and ids of many widths. Each was unlinked in 20 or 22 operations, every chunk was owed in order, and the drain and GC reclaimed every fragment with no hold.
- **Chunks of no bytes.** Ten of them alone in the last segment record are enough for a refusal. I found no writer that makes one: the write path and part staging both skip empty pieces.
- **Other readers of `seg:` records.** The orphan-identity cleanup walks any group an obligation names (`crates/custodian/src/orphan_identity.rs:1655-1720`). The restore pass reads only a session's own groups. I found no reader that takes the new records for damage or for live references.
- **A reused inode id.** Naming the group by inode and version alone makes test (g) and the unit test `a_retired_groups_name_is_one_objects_alone` fail, so the digest is really pinned.
- **The absence pins on the records.** Dropping `require_absent` from the `seg:` rows fails 1 unit test and 7 integration tests.
- **Mutants.** `C5-mutants` is still pending in `check-gates.json`. My narrow sweep over `owed_generation`, `retired_group`, `installed` and `superseded` gave 7 mutants: 2 caught, 0 missed, 5 that do not compile. The caught ones include the `Obligation => Stop::Record` arm that survived in round 2.
- **Budget.** No exception was added to the shared committer, and (e) is green before and after. The route adds at most 40 operations for the records.

## Not checked

- Nothing here ran on FoundationDB or TiKV. `host-tikv` only shows that the feature compiles. The large-batch timeout risk the brief accepted no longer applies under a valid marker, because no marks ride in these batches. With no valid marker, a flat delete still sends every mark in one batch, as before.

<!-- pdca:leaf-complete -->

### Advisory — code-review

- No introduced correctness findings. The obligation and its segment records are installed atomically with absence checks (`crates/core/src/metadata/retirement.rs:411`); Complete uses the same installation path (`crates/core/src/multipart/complete.rs:1950`). The stale-drain regression checks retirement after inode reuse (`crates/custodian/tests/over_ceiling_flat_retirement.rs:1499`).
- No reuse, simplification, or efficiency findings. The patch shares the existing segment encoder (`crates/core/src/staged_publication.rs:700`) and uses the existing segment drain (`crates/custodian/src/retirement/marks.rs:1013`), retaining operation and byte limits (`crates/core/src/metadata/retirement.rs:592`).

Validation evidence: frozen logs report CI passing, all 15 regression tests passing with nine failing before the fix, and 100% coverage of instrumentable changed lines. No tests were rerun; the target remained read-only.

<!-- pdca:leaf-complete -->

### Advisory — security-review

Assets: fragments, metadata/namespace and the commit point; boundaries: gateway/core → metadata authority, and metadata → custodian/D-server reclamation (§14.1–§14.2).

No security findings: no weakening of the threat model's defences identified in this diff.

- Atomic retirement is preserved: the obligation and its segment records are installed together under absence preconditions (`crates/core/src/metadata/retirement.rs:411`), including Complete's flip (`crates/core/src/multipart/complete.rs:1950`). Routed removals retain both batch limits (`crates/core/src/metadata/retirement.rs:592`), and the shared committer retains its limits (`crates/core/src/staged_publication.rs:605`). Relevant rubric: §14.5 Torn write / half-commit observable and Write-path DoS / resource exhaustion.
- Abuse-case assertions preserve reader grace and replacement fragments (`crates/custodian/tests/over_ceiling_flat_retirement.rs:875`), refuse damaged metadata without publication (`crates/custodian/tests/over_ceiling_flat_retirement.rs:1179`), and protect a replacement obligation from a stale drain after inode reuse (`crates/custodian/tests/over_ceiling_flat_retirement.rs:1499`). Relevant rubric: §14.5 Premature GC and §14.6–§14.7. Seeded routing DST remains explicitly deferred to #660 (`crates/core/src/metadata/retirement.rs:59`); this settled deferral is not a new finding.

Reading review only; no build or tests run. Frozen evidence records all 15 focused tests passing, with nine failing without the fix, and the CI gate passing. No dependency, unsafe-code, authentication, TLS or logging changes introduce additional exposure.
<!-- pdca:leaf-complete -->

### Finding triage — shadow mode, does not route (docs/finding-triage.md)

**Would:** stop-for-human — 2 HUMAN finding\(s\).  
**Today's rule (auto-iterate, as `pdca flow` applies it) decides:** rebuild.  
**Success criterion met (model's view):** yes.

| Type | Prio | Finding | Where | Source |
|---|---|---|---|---|
| HUMAN | P1 | Records stored before placement was recorded \(no \`placement\` field\) can be deleted but still cannot be overwritten \(unleased or leased\) or replaced by a Complete, at any length; no issue is filed for this. | crates/custodian/tests/over\_ceiling\_flat\_retirement.rs:1464-1467 \(cause: crates/core/src/metadata/ops.rs:329, :660; crates/core/src/staged\_publication.rs:1080\) | advisory-adversary; also the deferred C1 Spec finding and the deferred finding at ops.rs:329/:660 \(duplicates\) |
| IMPL | P3 | The docs of \`RetireGeneration\` and \`RetireGenerationBothSources\` still say a flat generation retires by its copied chunks and that the obligation mirrors the committed map, which this patch makes untrue for over-ceiling flat generations. | crates/core/src/multipart/retire.rs:320-324; crates/core/src/multipart/error.rs:340-343 | advisory-adversary |
| IMPL | P3 | A multipart part's \`\{chunks\}\` obligation can still exceed the ceiling and get stuck under a very wide scheme \(156 chunks of RS\(20,5\) with 20-digit server ids reach 100,007 bytes with the cursor\), because the server caps parts at 158 chunks whatever the scheme. | crates/server/src/multipart.rs:661 | build-notes \(Found, not fixed #2\) |
| HUMAN | P3 | The affected-path prior-art conclusion \(merged and closed/rejected work\) cannot be corroborated from the reviewer's snapshot; build-notes now record a full by-path PR search and give commands to repeat it. | brief.md:88 | check-review T4 Contribution \(NEEDS-HUMAN\) |

Proposed follow-up issues (IMPL P3):

* Update RetireGeneration / RetireGenerationBothSources docs for segment-group-owed flat generations
* Bound multipart part \{chunks\} obligations below RETIRE\_VALUE\_CEILING for wide erasure schemes

Notes: All gating gates pass: xtask ci is green, red→green shows 15 tests with 9 red on the base, diff coverage is 100%, the batch review is clean, and the TiKV build compiles. C5 mutants are pending and the T4 contribution check is deferred to publish. The required base hold is quoted \(advanced value 100,023 &gt; 100,000\). The patch uses no large batch and no committer exception, so the FoundationDB/TiKV timeout concern no longer applies under a valid marker. With no valid marker, a flat delete still sends every mark in one batch, as on the base. Three §6 rows \(the Complete size condition, 'nothing written' including Complete, and the hidden shared-budget exception\) are Plan-review findings that the revised brief already resolved, and this patch satisfies them; the human can tick them as resolved. criterion\_met is true for every object the reviewers exercised, but it depends on the human's legacy-record scope decision: if pre-placement records can exist in a deployment, the literal criterion is not met for them.

## 6. NEEDS-HUMAN — items the human must clear before sign-off
- [ ] T4 Contribution — Corroborate the brief's affected-path prior-art conclusion for merged and closed/rejected work — all 15 local path searches found only the synthetic base or no history, with no remote or search transcript to establish that conclusion (`brief.md:88`; `reviewer-history.log:1`, `reviewer-history.log:33`).
- [ ] Validation — fitness-to-purpose — Approve production fitness and rollout — the demonstrated lifecycle behavior is on redb with an in-process fleet; TiKV evidence is compilation only, and real deployment behavior was not exercised (`target/crates/custodian/tests/over_ceiling_flat_retirement.rs:576`; `gate-logs/host-tikv.log:2`, `gate-logs/host-tikv.log:213`).
- [ ] `crates/core/src/multipart/retire.rs:320-324` and `crates/core/src/multipart/error.rs:340-343`: **two comments still state the rule this patch breaks.** (Comments only, minor.) `RetireGeneration`'s doc says "a flat generation retires by its copied `chunks`" and "The obligation mirrors the committed map it retires"; the doc of `RetireGenerationBothSources` repeats the second sentence. Since this patch, a flat generation past the ceiling is owed by a segment group its root never named (`crates/core/src/metadata/retirement.rs:463-469`). The patch corrected `RetiredMap`'s doc 40 lines above (`retire.rs:277-283`), so `retire.rs` now contradicts itself. The conclusion both comments draw, exactly one source and never both, is still true. Only the reason needs the same exception `RetiredMap` got.
- [ ] `crates/custodian/tests/over_ceiling_flat_retirement.rs:1464-1467`: **one class of sound flat object still cannot be overwritten or replaced by a Complete, at any length, and no issue is named for it.** The brief's criterion is "every sound flat object the store can hold can be deleted, overwritten and replaced by a Complete". A record stored before placement was recorded has no `placement` field. The two overwrites and the Complete flip pin the prior as re-encoded (`encode(prior)`: `crates/core/src/metadata/ops.rs:329`, `:660`; `crates/core/src/staged_publication.rs:1080`), and the re-encoding adds `"placement":[]`, so the pin can never match. I ran it with 1, 100 and 1,580 chunks: `unlink` answers `Committed`, both overwrites `Conflict`, Complete `Refused(OperationAborted)`. These are retry answers that no retry can satisfy. It is not a regression: the patch does not touch those lines, and only the test comment mentions the limit. Decide whether such records can exist in a real store. If they can, file an issue; if not, record that the criterion excludes them.
- [ ] C5 surviving mutants on the bundle diff (cargo mutants --in-diff) NEVER RAN — deferred to the settled round, which did not run on this patch; `pdca run <id>` runs it
- [ ] **The Complete regression's size condition does not establish its promised RED.** `brief.md:13-16` says an over-ceiling obligation can never advance, and `brief.md:21-33` specifies only an obligation over 99,931 bytes, then permits merely recording that case (b) was not red. The drain actually holds when the **encoded advanced value exceeds 100,000**, not when the initial value exceeds 99,931 (`crates/custodian/src/retirement.rs:1163-1178`). The 69-byte reservation is the widest possible cursor; ordinary cursors are shorter (`crates/core/src/multipart/retire.rs:599-603,656-666`). For example, the encoded cursor suffix for generation entry 792/item 8 is 57 bytes, so a 99,932-byte obligation still fits with it. Revise the defect to distinguish violating the reservation from actually becoming stuck, and require case (b)'s fixture to demonstrate an advanced value over 100,000 and the corresponding hold on the base. A note that it was not red does not validate the added defect claim.
- [ ] **“Damaged objects … refused with nothing written” incorrectly includes Complete.** `brief.md:29` gives this blanket criterion after covering all four removals. Complete acquires its fence before checking the target (`crates/core/src/multipart/complete.rs:1565-1567,1596-1598`), and refusal writes the session back when releasing that fence (`:1333-1346`). The existing regression explicitly expects the session epoch to advance by two while the prior object remains unchanged (`crates/custodian/tests/retirement_routing.rs:1842-1846,1873-1883`). Split the criterion: zero writes for unlink and the two metadata overwrites; for Complete, unchanged prior inode/dirent/segments, no publication or generation obligation, and a released fence. Otherwise satisfying the criterion entails an unrelated change to the Complete protocol.
- [ ] **The permitted oversized fallback hides a change to the shared publication budget.** `brief.md:45-50` includes Complete and accepts roughly 6,800 operations because the no-marker path already sends them. That precedent is only the direct metadata path (`crates/core/src/metadata/retirement.rs:325-333`). Complete calls `staged_publication::publish_stamped` (`crates/core/src/multipart/complete.rs:1677-1681`), whose preparation clamps the operation budget to `MAX_BATCH_OPS` (`crates/core/src/staged_publication.rs:604-609`) and whose flip rejects an oversized contribution with `BatchOverOps` (`:1067-1082`). Simply adding inline marks therefore still refuses Complete. Revise the scope to select a bounded retirement route, or explicitly include and constrain an exception in this shared committer with regression coverage preserving its other budget checks. The existing no-marker fallback is also not a liveness justification: the cited proposal explains that oversized operation counts can time out indefinitely (`docs/design/proposals/draft/0016-multipart-commit-protocol.md:630-648`), which an in-memory redb success does not resolve.
- [ ] C1 Spec — Decide whether “every sound flat object” includes legacy records without `placement`—their deletion now works, but both overwrites still conflict and Complete refuses; this pre-existing limitation needs an explicit scope disposition (`brief.md:18`; `target/crates/custodian/tests/over_ceiling_flat_retirement.rs:1358`; `reviewer-legacy.log:14`).
- [ ] `crates/core/src/metadata/ops.rs:329`, `:660` and `crates/core/src/staged_publication.rs:1080`: **"every sound flat object the store can hold can be deleted, overwritten and replaced by a Complete" is still false for records written before placement was recorded, at any length.**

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
- Iteration delta (if iterating): Auto-iterate (round 5): rebuilding for the implementation-level findings — T4 Contribution — Corroborate the brief's affected-path prior-art conclusion for merged and closed/rejected work — all 15 local path searches found only the synthetic base or no history, with no remote or search transcript to establish that conclusion (`brief.md:88`; `reviewer-history.log:1`, `reviewer-history.log:33`).; `crates/core/src/multipart/retire.rs:320-324` and `crates/core/src/multipart/error.rs:340-343`: **two comments still state the rule this patch breaks.** (Comments only, minor.) `RetireGeneration`'s doc says "a flat generation retires by its copied `chunks`" and "The obligation mirrors the committed map it retires"; the doc of `RetireGenerationBothSources` repeats the second sentence. Since this patch, a flat generation past the ceiling is owed by a segment group its root never named (`crates/core/src/metadata/retirement.rs:463-469`). The patch corrected `RetiredMap`'s doc 40 lines above (`retire.rs:277-283`), so `retire.rs` now contradicts itself. The conclusion both comments draw, exactly one source and never both, is still true. Only the reason needs the same exception `RetiredMap` got.. Deferred, not addressed here: 4 finding(s) that need human judgment, held in deferred-findings.json for the human at handover — not build work
- By / date: auto-iterate / 2026-12-28

## 10. Act candidates (hints for the next Act review)
- Plan advisory: 3 finding(s); brief revised: yes (plan-advisory-*.md)
- (empty is the common case)
