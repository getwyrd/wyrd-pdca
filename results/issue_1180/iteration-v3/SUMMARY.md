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
- C4 diff coverage: changed lines executed by the patch's tests: pass — diff coverage 100.0% — 76 of 76 instrumentable changed lines executed (floor 80%); 76 of 449 changed lines were instrume
- C5 surviving mutants on the bundle diff (cargo mutants --in-diff): pending — deferred to the settled round (rounds = "settled")

## 4. Conformance (Check — stack)
- T1 Structure: none — (no gate configured)
- T2 Shape: none — (no gate configured)
- T3 Runtime: none — (no gate configured)
- T4 batched multi-pass rubric review (3x codex, union, triaged): pass — review-branch: 0 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_1180/review-
- T4 contribution artifacts complete (user-impact opener + tracker id in both): deferred — pr-description.md not drafted yet — the substantive T4 audit of the contribution artifacts runs at publish
- T4 tikv feature compiles (crate + server selection arms): pass —     Finished `dev` profile [unoptimized + debuginfo] target(s) in 15.38s
- T5 Judgment: none — reviewer + human sign-off
- T5 judgment: → see §5.

## 5. Advisory review (artifact-only, decorrelated)
Reviewer ran without build-notes.md. Summary:

Review of #1180: restore deletion, both overwrites, multipart replacement and eventual reclamation of sound flat objects whose retirement obligation exceeds its value ceiling.

| Item | Verdict | Basis |
|------|---------|-------|
| C1 Spec | PASS | The criteria distinguish the cursor reserve from the store ceiling and require all four removals, grace-period safety, damage refusals and unchanged batch limits (`brief.md:20`, `brief.md:37`). |
| C2 Reproduction (red pre-fix) | PASS | Independently reproduced 9 failures among 15 tests, including the three removal refusals and Complete's held 100,023-byte advanced value (`reviewer-red.log:194`, `reviewer-red.log:214`, `reviewer-red.log:228`). |
| C3 Change | PASS | The scoped ceiling defect has an atomic, bounded retirement route for existing objects; all four callers share the same evidence construction and only the permitted integration-test file is added (`target/crates/core/src/metadata/retirement.rs:408`, `target/crates/core/src/multipart/complete.rs:2016`, `patch.diff:1008`). |
| C4 Verification (red→green) | PASS | Restoring the exact patch turns the independent suite green, 15/15; 14 retirement unit tests and formatting, spelling and docs scanners also pass; the frozen full CI log ends successfully (`reviewer-green.log:26`, `reviewer-unit.log:119`, `reviewer-scanners.log:1`, `gate-logs/C4-ci.log:6744`). |
| C5 Causal adequacy | PASS | The size mismatch is removed at durable evidence construction, without a capability probe; full reclamation and stale-drain rejection are exercised, and 12 distinct generated mutants are caught (`target/crates/core/src/metadata/retirement.rs:436`, `target/crates/custodian/tests/over_ceiling_flat_retirement.rs:1499`, `reviewer-mutation-summary.log:5`). |
| T1 Structure | PASS | Shared segment packing preserves the existing publication/retirement seam and introduces no backend dependency or separate drain algorithm (`target/crates/core/src/staged_publication.rs:700`, `target/crates/core/src/metadata/retirement.rs:464`). |
| T2 Shape | PASS | Existing persisted variants remain readable, and the living architecture explains the new retirement-only segment provenance and incarnation identity (`target/crates/core/src/multipart/retire.rs:277`, `target/docs/design/architecture/05-building-block-view.md:270`, `target/docs/design/architecture/06-runtime-view.md:98`). |
| T3 Runtime | PASS | Exercised removals and reclamation retain both batch limits, preserve fragments through grace and clear their evidence; the former large-batch exception is absent (`target/crates/core/src/metadata/retirement.rs:592`, `target/crates/custodian/tests/over_ceiling_flat_retirement.rs:875`, `target/crates/custodian/tests/over_ceiling_flat_retirement.rs:1101`, `reviewer-green.log:26`). |
| T4 Contribution | NEEDS-HUMAN | Corroborate the affected-path search of merged and closed/rejected work — the brief records its conclusion, but all 14 local path searches expose only a synthetic base with no remote or search transcript (`brief.md:88`, `reviewer-history.log:1`, `reviewer-history.log:33`). |
| T5 Judgment | PASS | The prior implementation concerns now have direct checks for repeated references, legacy expansion bounds, typed Complete refusals and inode-reuse races; seeded DST remains the settled #660 deferral (`target/crates/core/src/metadata/retirement/tests.rs:179`, `target/crates/custodian/tests/over_ceiling_flat_retirement.rs:1253`, `target/crates/custodian/tests/over_ceiling_flat_retirement.rs:1455`, `target/crates/core/src/metadata/retirement.rs:59`). |
| Validation — fitness-to-purpose | NEEDS-HUMAN | Accept release fitness and the ceiling-fix scope — lifecycle evidence exercises redb, live FoundationDB/TiKV behavior is unexercised, and legacy overwrites retain an independent pre-existing CAS limitation (`reviewer-green.log:26`, `gate-logs/host-tikv.log:2`, `target/crates/custodian/tests/over_ceiling_flat_retirement.rs:1464`). |

No builder-fixable defect was found. Independent red→green execution supports the bounded repair; prior-art corroboration and release fitness remain human decisions.

- **Independent execution:** `git stash` removed the tracked fix while retaining the new regression; `cargo test --offline --locked -p wyrd-custodian --test over_ceiling_flat_retirement` failed 9/15 on the base, then passed 15/15 after `git stash pop`. The restored production diff matched byte-for-byte. The target also passed `git apply --reverse --check patch.diff`, so no stale-target caveat applies (`reviewer-scanners.log:10`). The unit command was `cargo test --offline --locked -p wyrd-core --lib metadata::retirement::tests`.
- **Mutation evidence:** the 24 diff-selected candidates yielded 12 distinct test-caught mutations and 12 noncompiling generated expressions, with no survivors or timeouts. Nine caught mutations required capping warnings in the scratch copy; noncompiling candidates are not counted as test coverage. The previously surviving deletion of Complete's `Stop::Record` arm is now caught. Both library suites and the new integration test ran in the mutation baseline (`reviewer-mutation-summary.log:1`). This supplements the harness's still-pending settled-round mutation task (`check-gates.json:70`).
- **Frozen gate adjudication:** the instance-scoped wrappers were assessed from their captured logs. Full workspace CI passed (`gate-logs/C4-ci.log:6744`); coverage reports 76/76 instrumentable changed lines across 888 tests, with 373 changed lines unscored (`gate-logs/C4-diff-cov.log:1174`); the three recorded rubric reviews report no findings (`gate-logs/T4-batch-review.log:10`); and TiKV/server feature compilation passed (`gate-logs/host-tikv.log:213`). These broader checks were not independently rerun. **T4 contribution artifacts: N/A** — absent by design at Check; their substantive audit must rerun at publish (`gate-logs/T4-contribution.log:10`).
- **Fitness boundaries:** the regression uses production removal, cleanup, drain and GC paths over real in-memory redb and reproduces the forbidden failure on the base. It does not establish deployed FoundationDB/TiKV performance. The large-batch exception that motivated the earlier timeout concern has been removed. Legacy records without placement fields are verified for deletion; the other removals already compare re-encoded prior bytes and can conflict independently of record length (`target/crates/core/src/metadata/ops.rs:329`, `target/crates/core/src/metadata/ops.rs:660`). This is a scope boundary, not a newly introduced defect. No `INTEGRATION.md` was supplied, so additional project-specific §4 human checks are not claimed cleared.

<!-- pdca:leaf-complete -->

### Advisory — adversary

# Adversarial review — issue 1180 (advisory)

**Result: I could not refute the fix.** The red→green is real and goes through the production path. Two smaller items remain: one false comment, and one success-criterion claim that is wider than what holds. Neither shows a case where the new routing loses or strands a fragment.

## Findings

- NEEDS-HUMAN [impl] — `crates/custodian/src/retirement.rs:151-156`: **the patch adds a false statement, which its own other comment contradicts.** (Comment only, minor.)
  - This comment says every installer is held to `RETIRE_VALUE_CEILING`. The patch adds that the ceiling hold is only for an obligation installed "by an earlier build".
  - `crates/core/src/multipart/retire.rs:689-691`, also written by this patch, says the `{chunks}` installer "does not measure a wider scheme's list".
  - The code agrees with the second. `obligation_for` (`crates/core/src/multipart/commit.rs:1209`) and `part_chunks` (`crates/core/src/multipart/retire.rs:1241`) check the scheme and never the length.
  - Concrete case, by arithmetic and not run: RS(20,5), 20-digit D-server ids and 16 MiB chunks. A part of 156 chunks, 47 of them with 38-digit ids and the rest with 39, gives a `{chunks}` value of 99,961 bytes. The store takes that, but the drain's shortest position does not fit, so this build can install an obligation that is held.
  - Someone looking at a `value-past-ceiling` hold would be told this build cannot have caused it. Fix: except the `{chunks}` list at `:151-156`. The missing check itself is older and outside this brief.

- NEEDS-HUMAN [human] — `crates/core/src/metadata/ops.rs:329`, `:660` and `crates/core/src/staged_publication.rs:1080`: **"every sound flat object the store can hold can be deleted, overwritten and replaced by a Complete" is still false for records written before placement was recorded, at any length.**
  - All three sites require `encode(prior)`. That adds `"placement":[]`, so it never equals the stored bytes.
  - I ran it on the patched tree under a valid marker with records of 246, 3,838 and 56,759 bytes. `unlink` commits. Both overwrites answer `Conflict`, and Complete answers `Refused(OperationAborted)`. A retry reads the same record and re-encodes it the same way, so it cannot succeed.
  - The patch did not cause this and its size routing is not involved. It is disclosed only in a test comment (`crates/custodian/tests/over_ceiling_flat_retirement.rs:1464-1468`), with no tracking issue named.
  - To decide: accept the criterion as covering only records this build encodes, and file an issue for the rest, or widen the scope.

## What I tried and could not break

- **The evidence.** I re-ran both legs in a scratch copy. With the fix, 15 of 15 pass. With `crates/core` and `crates/custodian/src` reverted and the test kept, 9 of 15 fail, the same nine as in `gate-logs/C4-verify.log`. The reasons are the right ones: `ValueOverCeiling` for the unlink and overwrites, and for Complete the hold the brief asked for ("the advanced value is 100023 bytes, past 100000"). The (d) and (e) tests are green on both sides, as the brief says they should be.
- **A test that passes for the wrong reason.**
  - Naming the group by `(inode, version)` alone (`crates/core/src/metadata/retirement.rs:463`) fails test (g).
  - Writing the `seg:` rows without `require_absent` (`:417`) fails seven tests.
  - A narrow `cargo mutants` run over the new helpers gave 12 mutants: 2 caught, 0 missed, 10 that do not compile. The caught ones include the `Stop::Record` arm at `crates/core/src/multipart/complete.rs:2019`, which survived in round 2. The whole-diff `C5-mutants` gate is still pending.
- **Other readers of `seg:` records.** The drain (`crates/custodian/src/retirement/marks.rs:1013`), the orphan-identity cleanup (`crates/custodian/src/orphan_identity.rs:1608`) and the restore fence (`crates/custodian/src/restore.rs:1281`) all reach a group through the obligation, root or session that names it. I found none that assumes a `seggrp:` reservation or a session behind every group.
- **The "at most twenty records" bound** (`crates/core/src/metadata/retirement/tests.rs`). It holds by my arithmetic for mixed lists too: a segment closed by count uses at least 158 × 33 stored bytes, and one closed by size uses far more.
- **Leased overwrites near the operation budget.** The `seg:` rows cost room. Over an 800-chunk prior, an overwrite of up to 494 new chunks commits when the obligation is 99,931 bytes, but only up to 482 when it would be 99,967. From 483 it is refused as `OverBudget`, with a message that calls the object sound. This is documented at `crates/core/src/metadata/ops.rs:500-506`, and the brief puts `OverBudget` out of scope, so I do not count it as a refutation. The new test's leased overwrite publishes only one chunk (`over_ceiling_flat_retirement.rs:823`), so it does not show this limit.
- **Not exercised:** FoundationDB and TiKV. Under a valid marker no removal takes the large-batch route the brief worried about; the largest routed batch I saw was 500 operations and about 260 KB.

<!-- pdca:leaf-complete -->

### Advisory — code-review

- No introduced correctness bugs found. Reviewed atomic installation of the retirement obligation and segment rows (`crates/core/src/metadata/retirement.rs:411`), Complete's integration (`crates/core/src/multipart/complete.rs:1950`), and the stale-drain regression across inode reuse (`crates/custodian/tests/over_ceiling_flat_retirement.rs:1499`).
- No actionable reuse, simplification, or efficiency findings. The retirement path shares the existing segment planner (`crates/core/src/staged_publication.rs:700`) and retains the normal batch limits (`crates/core/src/metadata/retirement.rs:592`).

Validation: inspected the read-only target and frozen gate logs; no tests rerun. The supplied evidence records passing CI, all 15 regression tests passing (9 fail without the fix), and 100% coverage of 76 instrumentable changed lines. This is an advisory review, not an acceptance decision.

<!-- pdca:leaf-complete -->

### Advisory — security-review

Assets: metadata/namespace, commit integrity, fragment retention and reclamation; boundaries: gateway/core → metadata commit authority, and custodian → D-server deletion authority (§14.1–14.2).

No security findings. The diff changes retirement bookkeeping without an identified weakening of the reviewed defences.

- Atomicity and limits remain intact: the obligation and its segment records are installed together under absence preconditions (`crates/core/src/metadata/retirement.rs:411`), with marker/restore-fence pins and both batch budgets retained (`crates/core/src/metadata/retirement.rs:592`). Complete installs the same evidence in its publication batch (`crates/core/src/multipart/complete.rs:1950`). Relevant protections: §14.5 Torn write / half-commit observable, Premature GC, and Write-path DoS / resource exhaustion.
- Validation remains fail-closed: placement validation precedes routing (`crates/core/src/metadata/retirement.rs:328`); unsupported schemes are rejected before conversion (`crates/core/src/metadata/retirement.rs:455`); segment construction retains encoded-size and count bounds (`crates/core/src/staged_publication.rs:735`). Relevant protections: §14.5 Premature GC and Oversized metadata value.
- Abuse-case assertions cover retention until reader grace expires, preservation of the replacement's fragments, and rejection of a stale drain across inode reuse (`crates/custodian/tests/over_ceiling_flat_retirement.rs:893`, `crates/custodian/tests/over_ceiling_flat_retirement.rs:1499`; §14.6–14.7 Premature GC / atomicity). The existing seeded-DST deferral to #660 remains explicit and is not re-raised.

Reading review only; no builds or tests run. Frozen evidence reports all 15 new integration tests passing and the existing GC and restore-fence regressions passing. No dependency, CI-action, authentication, transport, or secret-handling changes appear in the diff.
<!-- pdca:leaf-complete -->

### Finding triage — shadow mode, does not route (docs/finding-triage.md)

**Would:** stop-for-human — 2 HUMAN finding\(s\).  
**Today's rule (auto-iterate, as `pdca flow` applies it) decides:** rebuild.  
**Success criterion met (model's view):** yes.

| Type | Prio | Finding | Where | Source |
|---|---|---|---|---|
| HUMAN | P2 | The criterion's 'every sound flat object' is still false for legacy records stored without a \`placement\` field: unlink works, but both overwrites return Conflict and Complete is refused, at any length. | crates/core/src/metadata/ops.rs:329 | check-advisory-adversary \(also C1 Spec, deferred from an earlier round; build-notes 'Found, not fixed'\) |
| IMPL | P3 | A patched comment in custodian retirement claims the ceiling hold can only come from an obligation installed 'by an earlier build', which the patch's own comment at multipart/retire.rs:689-691 contradicts. | crates/custodian/src/retirement.rs:151-156 | check-advisory-adversary |
| IMPL | P3 | The multipart part \`\{chunks\}\` obligation installer \(\`obligation\_for\`/\`part\_chunks\`\) never measures list length against the ceiling, so wide schemes \(e.g. RS\(20,5\) with long ids\) can install an obligation the drain holds for good. | crates/core/src/multipart/commit.rs:1209 | check-advisory-adversary |
| HUMAN | P3 | T4 Contribution: the brief's affected-path search of merged and closed/rejected work cannot be corroborated from the artifact-only snapshot, which has a synthetic base, no remote and no search transcript. | brief.md:88 | check-review \(T4 Contribution NEEDS-HUMAN\) |

Proposed follow-up issues (IMPL P3):

* Correct retirement.rs:151-156 comment to except the unmeasured \{chunks\} obligation installer
* Bound multipart \{chunks\} retirement obligations against RETIRE\_VALUE\_CEILING for wide schemes

Notes: All gating gates pass: CI is green, the T4 batched review is clean, and TiKV compiles. Red→green was reproduced independently \(9/15 red on the base, 15/15 green\). Diff coverage is 100%, and the earlier surviving mutant is now caught. C5 whole-diff mutants is pending, and T4 contribution is deferred to publish. The three \[human\] §6 items quoting plan-review text \(the size condition for RED, 'nothing written' including Complete, and the oversized-fallback budget exception\) were already resolved by the 2026-12-28 brief revision. The patch also uses no large batch and adds no committer exception, so I did not re-list those three. FoundationDB/TiKV behaviour is unexercised, but no routed batch exceeds 500 ops \(the largest seen was about 260 KB\). The leased-overwrite OverBudget limit near the budget is documented and out of scope. criterion\_met is true for criteria \(a\)–\(e\) as tested, with one exception the human must rule on: the legacy no-placement records.

## 6. NEEDS-HUMAN — items the human must clear before sign-off
- [ ] T4 Contribution — Corroborate the affected-path search of merged and closed/rejected work — the brief records its conclusion, but all 14 local path searches expose only a synthetic base with no remote or search transcript (`brief.md:88`, `reviewer-history.log:1`, `reviewer-history.log:33`).
- [ ] Validation — fitness-to-purpose — Accept release fitness and the ceiling-fix scope — lifecycle evidence exercises redb, live FoundationDB/TiKV behavior is unexercised, and legacy overwrites retain an independent pre-existing CAS limitation (`reviewer-green.log:26`, `gate-logs/host-tikv.log:2`, `target/crates/custodian/tests/over_ceiling_flat_retirement.rs:1464`).
- [ ] `crates/custodian/src/retirement.rs:151-156`: **the patch adds a false statement, which its own other comment contradicts.** (Comment only, minor.)
- [ ] `crates/core/src/metadata/ops.rs:329`, `:660` and `crates/core/src/staged_publication.rs:1080`: **"every sound flat object the store can hold can be deleted, overwritten and replaced by a Complete" is still false for records written before placement was recorded, at any length.**
- [ ] C5 surviving mutants on the bundle diff (cargo mutants --in-diff) NEVER RAN — deferred to the settled round, which did not run on this patch; `pdca run <id>` runs it
- [ ] **The Complete regression's size condition does not establish its promised RED.** `brief.md:13-16` says an over-ceiling obligation can never advance, and `brief.md:21-33` specifies only an obligation over 99,931 bytes, then permits merely recording that case (b) was not red. The drain actually holds when the **encoded advanced value exceeds 100,000**, not when the initial value exceeds 99,931 (`crates/custodian/src/retirement.rs:1163-1178`). The 69-byte reservation is the widest possible cursor; ordinary cursors are shorter (`crates/core/src/multipart/retire.rs:599-603,656-666`). For example, the encoded cursor suffix for generation entry 792/item 8 is 57 bytes, so a 99,932-byte obligation still fits with it. Revise the defect to distinguish violating the reservation from actually becoming stuck, and require case (b)'s fixture to demonstrate an advanced value over 100,000 and the corresponding hold on the base. A note that it was not red does not validate the added defect claim.
- [ ] **“Damaged objects … refused with nothing written” incorrectly includes Complete.** `brief.md:29` gives this blanket criterion after covering all four removals. Complete acquires its fence before checking the target (`crates/core/src/multipart/complete.rs:1565-1567,1596-1598`), and refusal writes the session back when releasing that fence (`:1333-1346`). The existing regression explicitly expects the session epoch to advance by two while the prior object remains unchanged (`crates/custodian/tests/retirement_routing.rs:1842-1846,1873-1883`). Split the criterion: zero writes for unlink and the two metadata overwrites; for Complete, unchanged prior inode/dirent/segments, no publication or generation obligation, and a released fence. Otherwise satisfying the criterion entails an unrelated change to the Complete protocol.
- [ ] **The permitted oversized fallback hides a change to the shared publication budget.** `brief.md:45-50` includes Complete and accepts roughly 6,800 operations because the no-marker path already sends them. That precedent is only the direct metadata path (`crates/core/src/metadata/retirement.rs:325-333`). Complete calls `staged_publication::publish_stamped` (`crates/core/src/multipart/complete.rs:1677-1681`), whose preparation clamps the operation budget to `MAX_BATCH_OPS` (`crates/core/src/staged_publication.rs:604-609`) and whose flip rejects an oversized contribution with `BatchOverOps` (`:1067-1082`). Simply adding inline marks therefore still refuses Complete. Revise the scope to select a bounded retirement route, or explicitly include and constrain an exception in this shared committer with regression coverage preserving its other budget checks. The existing no-marker fallback is also not a liveness justification: the cited proposal explains that oversized operation counts can time out indefinitely (`docs/design/proposals/draft/0016-multipart-commit-protocol.md:630-648`), which an in-memory redb success does not resolve.
- [ ] C1 Spec — Decide whether “every sound flat object” includes legacy records without `placement`—their deletion now works, but both overwrites still conflict and Complete refuses; this pre-existing limitation needs an explicit scope disposition (`brief.md:18`; `target/crates/custodian/tests/over_ceiling_flat_retirement.rs:1358`; `reviewer-legacy.log:14`).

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
- Iteration delta (if iterating): Auto-iterate (round 3): rebuilding for the implementation-level findings — T4 Contribution — Corroborate the affected-path search of merged and closed/rejected work — the brief records its conclusion, but all 14 local path searches expose only a synthetic base with no remote or search transcript (`brief.md:88`, `reviewer-history.log:1`, `reviewer-history.log:33`).; `crates/custodian/src/retirement.rs:151-156`: **the patch adds a false statement, which its own other comment contradicts.** (Comment only, minor.). Deferred, not addressed here: 4 finding(s) that need human judgment, held in deferred-findings.json for the human at handover — not build work
- By / date: auto-iterate / 2026-12-28

## 10. Act candidates (hints for the next Act review)
- Plan advisory: 3 finding(s); brief revised: yes (plan-advisory-*.md)
- (empty is the common case)
