# Result — issue 1312 / refused-value-answers-as-damaged

## 1. Spec (from brief.md)              ← Check verifies against THIS
- Defect: a store may refuse to return a value over 100,000 bytes. Four readers give that a
  different outcome from a value they can read but not decode, although both mean "this row is
  damaged". Each reads with a plain `get` or `scan` and passes the refusal on as a store fault:
  1. **part commit:** `crates/core/src/multipart/commit.rs:1515`, the first session read after a
     commit answered `Conflict`. What it finds is ignored, yet a refusal ends the attempt;
  2. **staging:** `crates/core/src/multipart/stage.rs:1708`, `:1728` and `:2366` (the attempt's own
     slot), `:2377` and `:2398` (its owned entry), read after a batch that did not land;
  3. **create:** `crates/core/src/multipart/create.rs:672`, the admission ledger. The refusal ends
     the create before the bucket is judged;
  4. **bucket delete:** `crates/server/src/container_delete.rs:224`, the scan of the upload sessions.
     One refused session anywhere fails the whole scan.
- Success criterion: each reader gives one outcome for a refused value and for a damaged one.
  `crates/core/tests/refused_value_outcomes.rs` passes, RED on the base and GREEN with the change. It
  runs each case on in-memory redb behind a wrapper that refuses values over the ceiling and on plain
  in-memory redb, with 100,001 bytes that do not decode, and expects on both:
  (a) **part commit:** the session is oversized only at that first read and repaired right after. The
  part is `Committed`;
  (b) **staging, slot:** a batch of unknown outcome did not land, the slot is oversized and the
  session is deleted. The answer is `Refused(NoSuchUpload)`, not in doubt. With the session
  unchanged, it is `Stop::SlotLost` with nothing in doubt. Both are shown for a renewal and for an
  intent;
  (c) **staging, entry:** the owned entry is oversized at the re-read after the slot showed the batch
  had landed: `Stop::EntryLost`, nothing in doubt. It is oversized at the re-read after the session
  moved: the moved session's answer;
  (d) **create:** the bucket is missing and the ledger oversized: `Refused(NoSuchBucket)`. The bucket
  is there and the ledger oversized: the create stops with `CreateError::Ledger` and writes nothing.
  For (4), new cases in the `tests` module of `container_delete.rs` show, on both stores: a live
  upload in the bucket that sorts before the oversized session gives `NotEmpty`; an oversized session
  that sorts first, or with no live upload beside it, is an error that names its key; no fence is left
  in either case. One more case guards what must not change: a refusal of that scan which names a key
  outside `mpu:`, with a live upload of the bucket among its readable rows, is answered with the
  store's own error, not `NotEmpty`, and no fence is left. `cargo xtask ci` is green.
- Repo + branch target: getwyrd/wyrd @ main
- Scope: the different outcome in the four readers above; all four are fixed and none is
  accepted as it is. It includes making `rows_under` keep its module's contract (Notes for Do),
  which the bucket delete needs. / out of scope: reads where both kinds of value already stop with the same doubt
  and only the reported cause differs (`stage.rs:1798` and `:2354`, `commit.rs:1516-1517` and
  `:1405-1406`); the custodian's readers; making stores refuse (#1282); any change to what a damaged
  value does today; seeded coverage of the bucket fence (#1226, already marked in
  `container_delete.rs`).

## 2. Disposition claimed               ← sign-off confirms or overrides
- Outcome: likely-fix
- Confidence: medium
- Recommendation: (set by Do)

## 3. Correctness (Check — chain)
- C1 Spec: none — brief.md
- C2 Reproduction (red pre-fix): none — (no gate configured)
- C3 Change: none — patch.diff
- C4 Wyrd gate: cargo xtask ci (fmt/clippy/build/test/deny/conformance): pass — xtask ci: all checks passed
- C4 per-fix red->green: this patch's test red pre-fix, green post-fix: pass — run-verify.sh: PASS — red without the fix, green with it (22 test(s) ran red).
- C4 diff coverage: changed lines executed by the patch's tests: pass — diff coverage 99.6% — 243 of 244 instrumentable changed lines executed (floor 80%); 244 of 479 changed lines were instru
- C5 surviving mutants on the bundle diff (cargo mutants --in-diff): fail — ERROR cargo test failed in an unmutated tree, so no mutants were tested

## 4. Conformance (Check — stack)
- T1 Structure: none — (no gate configured)
- T2 Shape: none — (no gate configured)
- T3 Runtime: none — (no gate configured)
- T4 batched multi-pass rubric review (3x codex, union, triaged): pass — review-branch: 0 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_1312/review-
- T4 contribution artifacts complete (user-impact opener + tracker id in both): deferred — pr-description.md not drafted yet — the substantive T4 audit of the contribution artifacts runs at publish
- T4 tikv feature compiles (crate + server selection arms): pass —     Finished `dev` profile [unoptimized + debuginfo] target(s) in 14.70s
- T5 Judgment: none — reviewer + human sign-off
- T5 judgment: → see §5.

## 5. Advisory review (artifact-only, decorrelated)
Reviewer ran without build-notes.md. Summary:

Review #1312: give refused oversized metadata values the same outcomes as damaged values in multipart readers, bucket deletion, and subsequent bucket-state reads.

| Item | Verdict | Basis |
|------|---------|-------|
| C1 Spec | PASS | Outcome parity is falsifiable, with first-pin reads, unrelated store errors, and possibly pending commits explicitly protected; `brief.md:16`, `brief.md:125`, `brief.md:130`. |
| C2 Reproduction (red pre-fix) | PASS | Independently removing production changes while retaining tests reproduced nine core failures, four server failures, and the prefix-contract failure; `reviewer-red-core.log:89`, `reviewer-red-server.log:318`, `reviewer-red-prefix.log:20`. |
| C3 Change | PASS | The named readers satisfy the requested distinction between row damage and store failure; refused bytes cannot become a new bucket precondition, and wrong-prefix refusals remain errors; `crates/core/src/metadata.rs:249`, `crates/core/src/metadata.rs:284`, `crates/core/src/metadata/stored_value.rs:175`. |
| C4 Verification (red→green) | PASS | Independent restoration passes 22 core regressions, four stored-value tests, and 105 server tests; frozen full CI passes, while local full CI has the snapshot-only advisory-gitlink caveat below; `reviewer-green-core.log:29`, `reviewer-green-prefix.log:11`, `reviewer-green-server.log:117`, `gate-logs/C4-ci.log:6425`. |
| C5 Causal adequacy | NEEDS-HUMAN | Decide whether additional non-gating mutation evidence is needed—the frozen run timed out on its unmutated baseline before testing any of 32 candidates, although independent reversions expose the reported defects; `gate-logs/C5-mutants.log:11`, `gate-logs/C5-mutants.log:1236`, `reviewer-negative-status.log:1`. |
| T1 Structure | PASS | Bucket-state judgment stays in the existing metadata seam and yields no bytes from which callers could fabricate a pin; no backend dependency, clock lifecycle, or persisted schema is added; `crates/core/src/metadata.rs:276`, `crates/core/src/metadata.rs:321`. |
| T2 Shape | PASS | The patch adds exactly one integration-test file, keeps the small server cases co-located, and strengthens the existing ledger assertion; the runtime documentation now distinguishes pin acquisition from later judgment; `crates/core/tests/refused_value_outcomes.rs:15`, `crates/core/tests/oversized_value_readers.rs:1354`, `docs/design/architecture/06-runtime-view.md:104`. |
| T3 Runtime | PASS | Both store models agree across descending scans, fence release, and still-pending outcomes; the scan-order and wrong-prefix protections each fail their tests when individually removed; `crates/server/src/container_delete.rs:474`, `crates/core/tests/refused_value_outcomes.rs:701`, `reviewer-negative-prefix.log:24`, `reviewer-negative-order.log:33`. |
| T4 Contribution | PASS | Affected-path history and all 28 closed/unmerged PR file lists were checked; no competing fix was found, and the frozen three-pass review is clean; contribution-artifact audit is N/A until its mandatory publish rerun; `reviewer-prior-art.log:3`, `reviewer-prior-art.log:16`, `gate-logs/T4-batch-review.log:13`, `gate-logs/T4-contribution.log:10`. |
| T5 Judgment | NEEDS-HUMAN | Confirm that scope includes object DELETE returning NoSuchBucket after a lost unlink or an absent-key reread—the extension names Create, Complete, and PUT, while these two additional client-visible paths also change; `brief.md:125`, `crates/server/src/lib.rs:1142`, `crates/server/src/lib.rs:1163`. |
| Validation — fitness-to-purpose | NEEDS-HUMAN | Approve parity for the planned #1282 rollout, including the existing SlotLost-without-doubt outcome under an unchanged session—the brief explicitly reserves that policy decision for the human; `brief.md:139`, `crates/core/tests/refused_value_outcomes.rs:585`. |

No builder-fixable defect was reproduced. The remaining decisions concern mutation evidence, the additional DELETE scope, and product acceptance. Source citations above are relative to `$PDCA_TARGET` (`./target`); evidence citations are relative to this review directory.

- **Independent verification supports the fix.** I stashed the production patch, retained the new integration test, and reapplied only the co-located test hunks. The red runs compiled and failed on assertions, not missing symbols. After restoration, `cargo test -p wyrd-core --test refused_value_outcomes`, `cargo test -p wyrd-core --lib metadata::stored_value::tests`, and `cargo test -p wyrd-server --lib` all passed. Removing only the prefix protection made the outside-`mpu:` case incorrectly answer `NotEmpty`; removing only sorting failed both ordering cases. Restoring both passed all eight container-delete tests (`reviewer-negative-restored.log:17`). All 11 patch files were restored byte-for-byte, and their Git blob IDs match the patch postimages (`reviewer-restoration.log:1`, `reviewer-negative-status.log:3`).

- **The local aggregate CI failure is a target-state caveat.** `cargo xtask ci` ran formatting, Clippy, workspace build/tests, documentation lint/render/link audit, dependency-use scanning, conformance, statics/deployment guards, and DST. Its two failed checks have one cause: this synthetic checkout has no `.github/advisory-db` gitlink in its index, although `.gitmodules` declares it. The advisory-index test fails and the advisory audit cannot obtain its pin (`reviewer-ci.log:5224`, `reviewer-ci.log:5242`, `reviewer-ci.log:5956`). This does not implicate the patch, which changes neither the submodule nor the checker. The frozen original-worktree log shows the pinned advisory checks and full CI succeeding (`gate-logs/C4-ci.log:5663`, `gate-logs/C4-ci.log:6425`). Local DST also completed successfully; its largest suite passed 72 tests (`reviewer-ci.log:5872`).

- **Frozen gate results retain their actual limits.** C4-verify agrees with the independent red→green results (`gate-logs/C4-verify.log:14`, `gate-logs/C4-verify.log:90`). Diff coverage reports 243/244 instrumentable lines, with 235 additional changed lines unscored and a documented generous treatment of co-located tests; this is not coverage of every changed line (`gate-logs/C4-diff-cov.log:10`, `gate-logs/C4-diff-cov.log:1339`). The TiKV gate compiled both requested feature selections (`gate-logs/host-tikv.log:114`, `gate-logs/host-tikv.log:213`). The mutation timeout establishes neither a surviving mutant nor a patch regression. **T4-contribution: N/A**—its subjects are intentionally drafted after Check and its substantive audit must rerun at publish (`gate-logs/T4-contribution.log:10`).

The prior-art investigation covers all 11 affected paths at base `bd13ee0`, plus exact changed-path comparisons against every closed/unmerged PR and the open-PR list. The only rejected-work overlap was unrelated segmented-map work in PR #647; no open PRs were returned (`reviewer-prior-art.log:18`). The tracked #1226 DST deferral remains settled. The five human findings mentioned in `brief.md:144` were not supplied as `deferred-findings.json`; this report does not clear them. The refusing-store wrapper demonstrably exposes the forbidden outcomes; production activation remains the explicitly separate #1282 work.

<!-- pdca:leaf-complete -->

### Advisory — adversary

# Adversarial review: issue 1312, refused-value-answers-as-damaged

**Result: I tried to refute the evidence, the fix and the verdict, and could not. No NEEDS-HUMAN findings.**

All runs were in a throwaway copy of `$PDCA_TARGET`, since deleted. An early write probe of mine
left an empty file `x` in the root of `$PDCA_TARGET`. I removed it, and `git status` there now lists
only this patch.

## The evidence

- **Red to green, re-run: it holds.** `crates/core/tests/refused_value_outcomes.rs` passes 22 of 22
  with the patch. With `crates/core/src` put back to the base, 9 fail and 13 pass. The 9 are exactly
  the refusing-store legs of the nine paired cases, and they reach the production functions, not a copy.
- **One gate line overstates this.** The `C4-verify` row says "22 test(s) ran red". 22 ran and 9 were
  red (`gate-logs/C4-verify.log`, "13 passed; 9 failed"). The other 13 are the nine plain-redb legs
  and four guards for behaviour that must not change, so they should be green on the base. Read the
  row as "9 red". The verdict stands.
- **A loop could hide an unproven case: it does not.** Several cases loop over keys and outcomes, and
  the base run stops at the first failure, so the red log alone does not prove each read. I undid the
  changes one at a time by hand, 20 mutations in all. Every one was caught:
  - the three reads of `read_again` (`crates/core/src/metadata.rs:284`), and its creation-identity
    comparison;
  - each of the five staging reads in `crates/core/src/multipart/stage.rs`, the part commit's first
    session read, and the create's ledger read;
  - the create's re-read going back to one that takes a pin, and Complete ignoring a changed bucket;
  - the `rows_under` guard weakened (core test) and removed (server test);
  - in the bucket delete, the sort, and the scan itself;
  - in the gateway, `container_lost` and both re-reads of a DELETE.
- **`C5-mutants` is still pending** (deferred to the settled round). The hand mutations are not a
  substitute for that sweep.

## The fix

- **A bucket answer that changed by accident: none found.** `read_again` replaces three different
  comparisons. I compared it with the base for a missing record, a standing fence, a new creation, and
  a pin that holds no record. Each caller gets the same answer as before for values the store returns
  (`crates/core/src/metadata.rs:284`, `crates/server/src/lib.rs:560`).
- **A refused value taken as absent, or put in a precondition: none found.** Every read that takes a
  pin still uses the plain `get` (`crates/core/src/metadata.rs:249-250`) and stops with the store's
  error. The guards also cover the two less obvious cases: a create after an identity collision, and
  Complete's read behind its own fence.
- **Doubt let go too early: none found.** The staging reads keep their order. A batch that may still
  commit stays in doubt for Create and Complete, and the tests check it. Treating a damaged slot as
  settled was left with the human, so I did not reopen it.
- **Scan order (the round 1 blocker): fixed.** The sessions are sorted before they are judged
  (`crates/server/src/container_delete.rs:229-230`), and the tests scan in descending order too.
- **The architecture sentence (the round 3 blocker): now matches the code.** I checked
  `docs/design/architecture/06-runtime-view.md:104` against the PUT, DELETE, Create and Complete paths,
  including Complete's read behind its fence and a DELETE of an absent key.

## The verdict

- **Scope, for information.** The iteration 2 decision names three callers that read the bucket again.
  The patch also changes the two re-reads of an object DELETE (`crates/server/src/lib.rs:1142`,
  `:1163`). The invariant needs this: with either one put back to the base read,
  `a_delete_whose_container_is_damaged_under_it_has_no_container` fails. An undecodable value there
  keeps the answer it has today.

<!-- pdca:leaf-complete -->

### Advisory — code-review

No findings on either review lens: no patch-introduced correctness bugs or actionable reuse, simplification, or efficiency issues found.

Reviewed the changed source and regression tests in `$PDCA_TARGET`, with the frozen gate evidence. Tests were not re-run; the supplied CI, red/green verification, and diff-coverage gates passed.

<!-- pdca:leaf-complete -->

### Advisory — security-review

Assets: metadata/namespace, commit integrity, multipart leases and fencing state; boundaries: gateway (L1) to namespace/metadata authority (L2, L4/L5).

- No security findings: no weakened defence or new exposure identified in this diff. Admission still rejects an unreadable ledger (`crates/core/src/multipart/create.rs:422`; §14.5 Write-path DoS / resource exhaustion). Bucket re-reads classify the existing pin without supplying replacement precondition bytes (`crates/core/src/metadata.rs:284`), and deletion still stops on unreadable sessions while retaining ownership-fenced cleanup (`crates/server/src/container_delete.rs:169`, `crates/server/src/container_delete.rs:229`; §14.5 A write racing a bucket's deletion). The scan-prefix check strengthens refusal attribution (`crates/core/src/metadata/stored_value.rs:172`).
- No new abuse-case coverage gap identified. Tests preserve uncertainty while a publication may still land and assert that nothing is published under a damaged bucket (`crates/core/tests/refused_value_outcomes.rs:701`); first-read and wrong-key failures remain errors (`crates/core/tests/refused_value_outcomes.rs:841`, `crates/core/tests/refused_value_outcomes.rs:916`). Existing bucket-race tests still assert unchanged storage under a deletion fence and preservation of replacement objects (`crates/server/tests/s3_bucket_delete.rs:2020`, `crates/server/tests/s3_bucket_delete.rs:3064`; §14.6–14.7, Torn write / atomicity and A write racing a bucket's deletion).

Reading-only review of the patch against the target's threat model, SECURITY.md and relevant ADRs. Frozen C4 evidence reports all 22 new core tests passing (9 fail with production changes reverted), the server regressions passing, and all 30 bucket-deletion tests passing. No builds or tests were run for this review. No threat-model update is needed for these changes.
<!-- pdca:leaf-complete -->

### Finding triage — shadow mode, does not route (docs/finding-triage.md)

**Would:** stop-for-human — 4 HUMAN finding\(s\).  
**Today's rule (auto-iterate, as `pdca flow` applies it) decides:** stop-for-human.  
**Success criterion met (model's view):** yes.

| Type | Prio | Finding | Where | Source |
|---|---|---|---|---|
| HUMAN | P2 | Object DELETE \(single and bulk\) now answers NoSuchBucket after a lost unlink or an absent-key reread, which goes beyond the Create/Complete/PUT callers the iteration-2 extension names. | crates/server/src/lib.rs:1142 | reviewer T5 Judgment \(NEEDS-HUMAN\); deferred C3 Change; advisory-adversary \(info\) |
| HUMAN | P2 | Staging treats a damaged or refused slot as SlotLost with nothing in doubt, yet a later repair of the slot can let the held batch land, which contradicts commit.rs's rule that damage settles nothing. | crates/core/src/multipart/stage.rs:2374 | deferred human finding \(earlier round\); deferred C5 Causal adequacy; reviewer Validation row |
| HUMAN | P2 | Bucket reads that take a pin \(Complete behind its fence at complete.rs:1041, and Create after an identity collision\) still answer differently on the refusing store \(store error\) and on plain redb \(Published/Created\). | crates/core/src/multipart/complete.rs:1041 | deferred human finding \(earlier round\); build-notes For the human #1 |
| IMPL | P3 | The C4-verify gate reports '22 test\(s\) ran red' when only 9 of the 22 failed on the base \(13 were plain-redb legs and guards that are green by design\). | gate-logs/C4-verify.log | advisory-adversary |
| HUMAN | P3 | The mutation gate ran no mutants: cargo test failed or timed out on the unmutated baseline, so none of the 32 candidates was tested. | gate-logs/C5-mutants.log:11 | C5-mutants gate / reviewer C5 Causal adequacy \(NEEDS-HUMAN\) |

Proposed follow-up issues (IMPL P3):

* run-verify.sh: report failed-on-base count separately from tests run

Notes: All gating gates pass \(C4-ci, T4 batch review, tikv\), and all reviewers found no builder-fixable defect; T4-contribution is deferred to publish. I left out two §6 items as resolved. The plan-review rows\_under guard item is closed: the brief was revised, the patch adds the prefix check and the outside-mpu: negative case, and independent reversion shows it binds. The prior-art T5 item is closed: the reviewer checked all 11 paths and the 28 closed or unmerged PRs. The reviewer notes that the five deferred human findings were not supplied as deferred-findings.json, so the human should tick them from §6 directly. The local CI failure the reviewer saw comes from the synthetic checkout missing the advisory-db gitlink, not from the patch. The size is notable \(about 104 KB over 11 files, 4 rounds\).

## 6. NEEDS-HUMAN — items the human must clear before sign-off
- [x] C5 Causal adequacy — Decide whether additional non-gating mutation evidence is needed—the frozen run timed out on its unmutated baseline before testing any of 32 candidates, although independent reversions expose the reported defects; `gate-logs/C5-mutants.log:11`, `gate-logs/C5-mutants.log:1236`, `reviewer-negative-status.log:1`.
- [x] T5 Judgment — Confirm that scope includes object DELETE returning NoSuchBucket after a lost unlink or an absent-key reread—the extension names Create, Complete, and PUT, while these two additional client-visible paths also change; `brief.md:125`, `crates/server/src/lib.rs:1142`, `crates/server/src/lib.rs:1163`.
- [x] Validation — fitness-to-purpose — Approve parity for the planned #1282 rollout, including the existing SlotLost-without-doubt outcome under an unchanged session—the brief explicitly reserves that policy decision for the human; `brief.md:139`, `crates/core/tests/refused_value_outcomes.rs:585`.
- [x] **The bucket-delete plan relies on a guard that `rows_under` does not provide.** `brief.md:82-83` requires refusals naming unrelated keys to remain store faults and says “`value_at` and `rows_under` already tell them apart.” On the target at `bd13ee0`, `crates/core/src/metadata/stored_value.rs:166-168` sends scan errors to `with_refused`; that function checks only the error type and a nonempty oversized list (`:195-199`), without receiving or checking the requested prefix. A refusal naming only a key outside `mpu:`, but carrying an admissible live upload that sorts earlier, would therefore reach the `NotEmpty` branch at `crates/server/src/container_delete.rs:234-241` after the proposed helper substitution. Today the scan propagates that error at `:224`. The success cases in `brief.md:31-34` exercise oversized sessions, so they would miss this change in behavior. Revise the brief to explicitly account for validating that a refusal belongs to the upload-session scan, and require a negative case asserting the original store error and fence cleanup for an unrelated-key refusal; relying on the existing helper alone cannot satisfy the stated preservation requirement.
- [x] `crates/core/src/multipart/stage.rs:2374-2376` (also `:1712`, `:1816`): the brief's reason for dropping the doubt, "no batch that required those bytes can land", is false if the slot is repaired. Failing case, run on the refusing store: an intent answers `CommitUnknownResult { may_still_commit: true }` and the slot is oversized at the re-read. Staging answers `SlotLost` with nothing in doubt. The slot is then restored to its earlier bytes, the held batch answers `Committed`, and the `sidx:` entry appears. Before the patch, a refused slot kept the doubt here. `commit.rs` applies the opposite rule: "Damage settles nothing … a repair can let the round land" (`crates/core/src/multipart/commit.rs:909-910`, `:1085-1086`). An existing test pins that for this same slot key (`crates/core/tests/oversized_value_readers.rs:1531`, `a_batch_in_doubt_is_kept_in_doubt_by_an_oversized_slot`). The patch does what the brief asked, and it matches what staging already does for a damaged slot, so the builder should not change it alone. Decide whether to accept it (the late batch leaves only a slot lease and an owned entry, with no fragment written) or to open an issue to align staging with `commit.rs` for both kinds of value.
- [x] C3 Change — Approve the additional object DELETE scope — single and bulk deletion now report `NoSuchContainer` on a refused bucket reread, beyond the revised brief's named Create/Complete/PUT callers; `brief.md:125`, `crates/server/src/lib.rs:1111`, `crates/server/src/lib.rs:1142`, `crates/server/src/lib.rs:1163`.
- [x] C5 Causal adequacy — Decide the explicitly reserved damaged-slot semantics — parity is demonstrated, but treating a damaged slot as `SlotLost` with nothing in doubt remains the human's causal decision, not requested builder work; `brief.md:139`, `crates/core/src/multipart/stage.rs:1817`, `crates/core/tests/refused_value_outcomes.rs:585`.
- [x] T5 Judgment — Complete the affected-path prior-art check before sign-off — closed/rejected work for `stored_value.rs` and coverage of the expanded file set are not evidenced, and the target has only a synthetic base commit with no remote; `brief.md:73`, `reviewer-checks.log:15`, `reviewer-checks.log:26`.
- [x] `crates/core/src/multipart/complete.rs:1041`: this second read of the bucket still has two outcomes. The sign-off lists three callers, all reading after a commit that *lost*; this one reads after the fence commit *won*, so it is not on the list. With 100,001 undecodable bytes landing under `bucket:photos` or `bucket-creation:photos` between the two validations, plain redb answers `Ok(Published(..))` and the refusing store answers the store error above, with the fence released. The Create collision case differs the same way (`Created` against `CreateError::Store`). They cannot be made equal without changing what an undecodable value does today, because a refused value leaves no bytes to require. The choice is to accept both as covered by the "first read stops" rule, or to have `:1041` compare with the pin read at `:991` and answer `NoSuchBucket` on both stores. Accepting looks consistent with the sign-off, but it should be a decision and not an oversight.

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
- By / date: Eduard Ralph / 2026-12-24

## 10. Act candidates (hints for the next Act review)
- Plan advisory: 1 finding(s); brief revised: yes (plan-advisory-*.md)
- (empty is the common case)
- File a follow-up: staging drops the doubt on a damaged slot, but a repair can let the batch land; align `stage.rs` with `commit.rs` (#1312).
