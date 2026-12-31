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
- T4 tikv feature compiles (crate + server selection arms): pass —     Finished `dev` profile [unoptimized + debuginfo] target(s) in 15.60s
- T5 Judgment: none — reviewer + human sign-off
- T5 judgment: → see §5.

## 5. Advisory review (artifact-only, decorrelated)
Reviewer ran without build-notes.md. Summary:

The #1180 patch restores bounded deletion, overwrite and multipart replacement of sound flat objects whose retirement obligation would exceed its ceiling; no builder-fixable defect was found.

| Item | Verdict | Basis |
|------|---------|-------|
| C1 Spec | PASS | The acceptance contract distinguishes removal refusal from a stuck drain and makes reclamation, grace, damage refusal and both budgets falsifiable (`brief.md:20`, `brief.md:38`). |
| C2 Reproduction (red pre-fix) | PASS | Independently stashing the tracked fix leaves 9 failures and 6 passes; Complete reaches the asserted hold at an advanced value of 100,023 bytes (`reviewer-red.log:58`, `reviewer-red.log:87`). |
| C3 Change | PASS | The change addresses all four retirement writers within the approved bounded route, preserving the existing budget refusal instead of introducing an exemption (`target/crates/core/src/metadata/retirement.rs:436`, `target/crates/core/src/metadata/retirement.rs:592`, `target/crates/core/src/multipart/complete.rs:1950`). |
| C4 Verification (red→green) | PASS | After restoring the patch, all 15 regressions pass again; frozen full CI also passes, with the independent full-CI snapshot limitation recorded below (`reviewer-ci.log:2476`, `gate-logs/C4-ci.log:6737`, `reviewer-ci.log:5403`). |
| C5 Causal adequacy | PASS | Cursor-safe retirement evidence atomically preserves every chunk; this removes the oversized-value cause without a capability probe, and the inode-reuse test protects the next object's obligation from a late drain (`target/crates/core/src/metadata/retirement.rs:411`, `target/crates/core/src/metadata/retirement.rs:455`, `target/crates/custodian/tests/over_ceiling_flat_retirement.rs:1499`). |
| T1 Structure | PASS | All four writers share one retirement planner and the existing segment encoder, keeping persisted shape and backend behavior aligned without a new dependency or time source (`target/crates/core/src/staged_publication.rs:700`, `target/crates/core/src/multipart/complete.rs:2012`). |
| T2 Shape | PASS | The sole added test file uses existing APIs, and both living architecture descriptions cover the new retirement representation (`reviewer-integrity.log:5`, `target/docs/design/architecture/05-building-block-view.md:270`, `target/docs/design/architecture/06-runtime-view.md:98`). |
| T3 Runtime | PASS | The tested removals remain within 500 operations and 5,000,000 bytes; legacy expansion, 500-fragment chunks, exact ceilings and grace-bound reclamation are exercised without the rejected large-batch exception (`target/crates/custodian/tests/over_ceiling_flat_retirement.rs:875`, `target/crates/custodian/tests/over_ceiling_flat_retirement.rs:1101`, `target/crates/core/src/metadata/retirement/tests.rs:179`). |
| T4 Contribution | NEEDS-HUMAN | Corroborate the affected-path search of merged and closed/rejected work — all 14 local searches expose only a synthetic base with no remote, so the brief's prior-art conclusion remains unverified (`brief.md:88`, `reviewer-history.log:1`). |
| T5 Judgment | PASS | Boundary, damage, repeated-reference and stale-drain assertions cover the prior implementation concerns; all 12 compilable diff mutants are caught, including Complete's refusal classification (`reviewer-mutants-capped.log:25`, `reviewer-mutants-capped.log:27`, `target/crates/custodian/tests/over_ceiling_flat_retirement.rs:1253`). |
| Validation — fitness-to-purpose | NEEDS-HUMAN | Accept the demonstrated removal/reclamation behavior as sufficient for #1180's deployment purpose — runtime evidence is in-memory redb, TiKV evidence is compilation, and the full-CI advisory audit relies on the frozen run because this snapshot omits its Git pin (`target/crates/custodian/tests/over_ceiling_flat_retirement.rs:572`, `reviewer-tikv.log:204`, `reviewer-ci.log:5403`). |

The independent red→green supports the fix. In the disposable target I ran `cargo test --locked -p wyrd-custodian --test over_ceiling_flat_retirement`, stashed the tracked patch while retaining its new regression, reran the same command, and restored the stash. Green was 15/15; red was 6/15, with the expected ceiling refusals and Complete hold. The restored suite passes again inside the CI rerun. The target still matches `patch.diff`, and no stash remains (`reviewer-green.log:165`, `reviewer-red.log:91`, `reviewer-ci.log:2476`, `reviewer-snapshot.log:7`).

The independent full CI has a snapshot caveat, not a patch defect. `cargo xtask ci` passes spelling, documentation lint/render, repository guards, formatting, workspace clippy/build, the affected suites, dependency-usage checks, conformance vectors, static-state/dependency guards, and the existing simulator clippy/test suite. Its advisory-index test fails because `.github/advisory-db` is absent from both this synthetic base and its index; the advisory audit consequently cannot run here. The run exits 1 with exactly those two reported failures; the patch does not touch that path (`reviewer-ci.log:5403`, `reviewer-ci.log:6152`, `reviewer-snapshot.log:1`). The simulator campaign passes (`reviewer-ci.log:6056`). The frozen gate does show the real advisory pin and audits followed by a full pass (`gate-logs/C4-ci.log:5960`, `gate-logs/C4-ci.log:6005`, `gate-logs/C4-ci.log:6737`); C4 does not claim that the independent full CI was green.

The remaining evidence has these limits:

- **C4-diff-cov — PASS from the frozen log:** 76/76 instrumentable changed lines executed across 888 tests; 387 changed lines are unscored. This is not coverage of every changed line. Its instance-scoped wrapper is not part of this target (`gate-logs/C4-diff-cov.log:1150`, `gate-logs/C4-diff-cov.log:1163`).
- **C5-mutants — independently exercised:** the supplied row is pending with no frozen mutation result. I ran `cargo mutants --in-diff ../patch.diff --cap-lints true --gitignore true --test-package wyrd-core --test-package wyrd-custodian --cargo-arg=--lib --cargo-arg=--test=over_ceiling_flat_retirement` in a copied scratch tree. Twelve mutants were caught, twelve were unviable because required `Default` implementations do not exist, and none survived or timed out. Unviable mutants are not counted as test detections (`reviewer-mutants-capped.log:27`).
- **host-tikv — PASS independently:** both requested clippy checks complete for `wyrd-metadata-tikv --features tikv --tests` and `wyrd-server --features tikv,etcd --tests`; neither exercises a live TiKV service (`reviewer-tikv.log:105`, `reviewer-tikv.log:204`). The brief declares no external dependency, and this fix uses no budget exemption (`brief.md:80`, `target/crates/core/src/metadata/retirement.rs:594`).
- **T4-batch-review — PASS from the frozen log:** all three review passes report no findings. This establishes that review ran, not that an affected-path prior-art search ran (`gate-logs/T4-batch-review.log:10`).
- **T4-contribution — N/A:** contribution artifacts are absent by design at Check; their substantive audit must rerun at publish. This deferred row requires no human clearance now (`gate-logs/T4-contribution.log:10`).

The tracked seeded-DST deferral remains settled under #660 and is not re-raised (`target/crates/core/src/metadata/retirement.rs:59`). Source citations refer to the supplied target; the patch was not edited.

<!-- pdca:leaf-complete -->

### Advisory — adversary

# Adversarial review: issue 1180, round 4

**Result: I could not refute the fix. No NEEDS-HUMAN findings.** I re-ran the proof and my own probes in a scratch copy of `$PDCA_TARGET`. Everything ran on in-memory redb; nothing here exercises TiKV or FoundationDB.

## The evidence holds

- **Red→green reproduced.** With the fix, all 15 tests pass. With `crates/core` and `crates/custodian/src` reverted and the test kept, 9 fail and 6 pass, the same nine as `gate-logs/C4-verify.log`. The brief's check on (b) is met: the base holds the obligation with `value-past-ceiling: the advanced value is 100023 bytes, past 100000` (`crates/custodian/tests/over_ceiling_flat_retirement.rs:1156`).
- **The tests catch the two regressions I tried by hand.**
  - Naming the group from `(inode, version)` alone at `crates/core/src/metadata/retirement.rs:463` fails only the late-drain test (`over_ceiling_flat_retirement.rs:1499`).
  - Deleting the `Unretirable::Obligation` arm at `crates/core/src/multipart/complete.rs:2019`, the survivor from iteration 2, fails the unsupported-scheme test (`over_ceiling_flat_retirement.rs:1253`).

## Attempts to break the fix, all failed

- **One chunk named in two different segment records** (100 repeats, 400 positions apart; the suite repeats only adjacent chunks). All four removals commit, nothing is held and every fragment is reclaimed (`crates/core/src/metadata/retirement.rs:436`).
- **GC running between every drain step, with the clock moved two grace windows each time.** Tried on that repeated list and on a 99,779-byte record of 2,770 one-fragment chunks stored without placements. The second becomes 18 segment records and a 44-operation batch. Both finish with no fragment, `orphan:`, `seg:` or `retire:` record left (`crates/custodian/src/retirement/marks.rs:1020`).
- **A stale overwrite sent after another removal won** (after an unlink, an unleased overwrite and a Complete). It answers `Conflict` and leaves the store byte-identical, so no stray `seg:` record is written (`crates/core/src/metadata/retirement.rs:411`).
- **A root that needs more than twenty segment records.** By arithmetic I found none: a record closes at 158 chunks or 50,000 bytes, and 100,000 stored bytes cannot fill a twenty-first (`crates/core/src/staged_publication.rs:736`).
- **Other readers of `seg:` records.** The orphan-identity cleanup reads the new group through its obligation, as it reads a segmented object's (`crates/custodian/src/orphan_identity.rs:1669`). Sessions open at epoch 0 and write segments only after a fence raises it, so epoch 0 is free (`crates/core/src/multipart/session.rs:350`).

## Notes, none worth another round

- **One sentence in the living doc is slightly too strong.** `docs/design/architecture/06-runtime-view.md:98` says the length of a flat object's record "never keeps the object from being … overwritten". A leased overwrite with 484 chunks commits over a prior whose obligation is 99,931 bytes, but is refused `OverBudget` (502 operations) when it is 99,932. The limit on the new version drops from 494 chunks to 482. The same paragraph describes that refusal, its text is accurate, and the gateway caps a single PUT at 158 chunks (`crates/server/src/lib.rs:95`), so only a library caller can reach it.
- **"Every sound flat object" does not cover overwriting records stored without a `placement` field.** At 600, 1,000 and 1,500 chunks the unlink commits, both overwrites answer `Conflict`, and a Complete answers `OperationAborted`. The cause predates this patch and does not depend on length: the commit requires the prior as re-encoded, not as stored (`crates/core/src/staged_publication.rs:1080`). The test says so openly (`over_ceiling_flat_retirement.rs:1467`). The placement backfill has the same condition (`crates/custodian/src/backfill.rs:268`): in my run it left the 600- and 1,000-chunk records unchanged and answered `Satisfied`. That deserves its own issue, not a change here.
- **For the pending `C5-mutants` row:** the deleted arm at `crates/core/src/multipart/complete.rs:2019` still survives `cargo test -p wyrd-core`; only the custodian test kills it. If the sweep runs only the mutated crate's tests, that survivor is already covered.

## Limits

- I ran no `cargo mutants` sweep, only the two hand-made mutations above.
- Seeded simulation of the new route is deferred to #660 (`crates/core/src/metadata/retirement.rs:59`), which I treat as settled.

<!-- pdca:leaf-complete -->

### Advisory — code-review

No findings on either advisory lens: no introduced correctness bugs or actionable reuse, simplification, or efficiency issues found in this diff.

Reviewed the patch against the read-only target source and frozen gate evidence, including atomic installation, segment encoding and drain compatibility, Complete refusal handling, batch limits, and regression assertions. The frozen logs report CI passing, all 15 regression tests passing (9 failing without the fix), and 100% coverage of instrumentable changed lines. Tests were not re-run for this advisory review.

<!-- pdca:leaf-complete -->

### Advisory — security-review

Assets: metadata/namespace, commit point, and bulk fragments; boundaries: core → metadata commit authority and custodian → D-server reclamation (§14.1–§14.2).

No security findings: this diff changes retirement handling without an identified weakening of a defence.

- Atomicity and resource limits remain intact: the obligation and its segment records are installed together under absence preconditions (`crates/core/src/metadata/retirement.rs:411`), with routing-marker/restore-fence pins and full batch-budget checks (`crates/core/src/metadata/retirement.rs:592`). Complete includes the same evidence in its atomic flip (`crates/core/src/multipart/complete.rs:1950`), still subject to both budgets (`crates/core/src/staged_publication.rs:1083`). These preserve §14.5 Torn write / half-commit observable and Write-path DoS / resource exhaustion.
- The abuse-case assertions check that every old fragment survives grace and every replacement fragment remains (`crates/custodian/tests/over_ceiling_flat_retirement.rs:875`), damaged metadata publishes nothing (`:1179`), and a stale drain cannot remove a later object's retirement evidence (`:1499`). These support §14.5 Premature GC and §14.6–§14.7. Seeded routed-removal DST remains explicitly deferred to #660 (`crates/core/src/metadata/retirement.rs:59`), as the brief permits.

Reviewed target source and frozen evidence only; no build or tests run. The frozen verification log records all 15 integration tests passing and nine failing without the fix. No new dependency, unsafe code, disclosure path, or threat-model contradiction was identified.
<!-- pdca:leaf-complete -->

### Finding triage — shadow mode, does not route (docs/finding-triage.md)

**Would:** stop-for-human — 2 HUMAN finding\(s\).  
**Today's rule (auto-iterate, as `pdca flow` applies it) decides:** rebuild.  
**Success criterion met (model's view):** yes.

| Type | Prio | Finding | Where | Source |
|---|---|---|---|---|
| HUMAN | P1 | The success criterion's "every sound flat object … can be deleted, overwritten and replaced by a Complete" is still false for legacy records stored without a \`placement\` field: unlink commits, but both overwrites answer Conflict and Complete aborts, at any length. | crates/core/src/staged\_publication.rs:1080 | open-items §6 \(deferred HUMAN, two rows\) + check-advisory-adversary + build-notes 'Found, not fixed' 1 |
| IMPL | P3 | A multipart part's \`\{chunks\}\` retirement obligation can still exceed the ceiling and get stuck under very wide schemes \(156 chunks of RS\(20,5\) with 20-digit server ids give 100,007 bytes with the cursor\), because the server's 158-chunk part cap ignores the scheme. | crates/server/src/multipart.rs:661 | build-notes.md \(Found, not fixed 2\) |
| IMPL | P3 | The living doc says a flat object's record length "never keeps the object from being … overwritten", but a leased overwrite of 484 chunks over a prior with a 99,932-byte obligation is refused OverBudget \(502 operations\). | docs/design/architecture/06-runtime-view.md:98 | check-advisory-adversary |
| HUMAN | P3 | T4 Contribution is NEEDS-HUMAN: the reviewer cannot corroborate the prior-art search of merged and closed/rejected work, because the snapshot has a synthetic base with no remote. | brief.md:88 | check-review \(T4 Contribution\) |

Proposed follow-up issues (IMPL P3):

* Bound multipart part \{chunks\} retirement obligations under wide erasure schemes
* Qualify 06-runtime-view.md overwrite guarantee for the leased OverBudget case

Notes: All gating gates pass, and the T4 batch review is clean \(0 findings across 3 passes\). The reviewer and the adversary independently reproduced red→green \(9 red, 15 green\), including the base hold at 100,023 bytes for \(b\). No budget exception or large batch is used, so the FoundationDB/TiKV timeout concern from Plan does not arise. Runtime evidence is still in-memory redb only, and TiKV is compile-checked only. The three \[human\] §6 rows about the RED size condition, Complete's 'nothing written' criterion and the oversized fallback are Plan-review findings. The brief was already revised to resolve them \(criteria \(b\), \(d\) and the scope note\), so they are stale and can be ticked rather than treated as open. The legacy-record limitation is the only substantive gap in the criterion as literally worded; criterion\_met is true on the brief's tested cases \(a\)-\(e\) and the reviewers' PASS verdicts. C5-mutants is pending, and the reviewer's own run found 12 caught and none surviving.

## 6. NEEDS-HUMAN — items the human must clear before sign-off
- [ ] T4 Contribution — Corroborate the affected-path search of merged and closed/rejected work — all 14 local searches expose only a synthetic base with no remote, so the brief's prior-art conclusion remains unverified (`brief.md:88`, `reviewer-history.log:1`).
- [ ] Validation — fitness-to-purpose — Accept the demonstrated removal/reclamation behavior as sufficient for #1180's deployment purpose — runtime evidence is in-memory redb, TiKV evidence is compilation, and the full-CI advisory audit relies on the frozen run because this snapshot omits its Git pin (`target/crates/custodian/tests/over_ceiling_flat_retirement.rs:572`, `reviewer-tikv.log:204`, `reviewer-ci.log:5403`).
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
- Iteration delta (if iterating): Auto-iterate (round 4): rebuilding for the implementation-level findings — T4 Contribution — Corroborate the affected-path search of merged and closed/rejected work — all 14 local searches expose only a synthetic base with no remote, so the brief's prior-art conclusion remains unverified (`brief.md:88`, `reviewer-history.log:1`).. Deferred, not addressed here: 3 finding(s) that need human judgment, held in deferred-findings.json for the human at handover — not build work
- By / date: auto-iterate / 2026-12-28

## 10. Act candidates (hints for the next Act review)
- Plan advisory: 3 finding(s); brief revised: yes (plan-advisory-*.md)
- (empty is the common case)
