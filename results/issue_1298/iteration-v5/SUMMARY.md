# Result — issue 1298 / lease-sweep-keeps-revoked-entries

## 1. Spec (from brief.md)              ← Check verifies against THIS
- Defect: `write::sweep_expired_leases` deletes every `pending:` entry whose expiry is at or
  before `now` (`crates/core/src/write.rs:918-948`). Since #557 an entry can also be one GC has
  **revoked**: GC sets its expiry to 0 before it deletes any of the chunk's bytes, and keeps the entry
  until the chunk's last fragment is gone (`crates/custodian/src/gc.rs:46-60`, `:393-402`). The sweep
  reads that 0 as "expired long ago" and deletes the entry. Fragments GC had not deleted yet are then
  named by no record, so GC keeps them on disk for good. The sweep also deletes by key alone, with no
  condition on the value it read (`write.rs:922`, `:934-942`). So an entry it read as an ordinary
  expired lease, and that GC revokes before the sweep's commit, is deleted all the same.
- Success criterion: `crates/custodian/tests/gc_revoked_lease_sweep.rs` passes, RED on the base
  and GREEN with the change. Driving the production `reconcile_step` and
  `write::sweep_expired_leases` over one metadata store and a fragment fleet, it shows:
  (a) a GC pass under `ExpiredPendingPolicy::Reclaim` that revokes an expired lease but leaves the
  chunk's fragments (asserted first: the entry's value changed, the fragments are on disk) is followed
  by a sweep, at the pass's instant and again at a much later one. Each sweep answers `Ok`, does not
  list the chunk as reclaimed, and leaves the entry byte-identical;
  (b) once what held the fragments is gone, the next GC pass deletes every fragment of the chunk and
  then its entry;
  (c) in the same store, ordinary leases written after the first pass are swept as today: one expired
  exactly at `now` and one with expiry 1 are deleted and reported, one with expiry `now + 1` stays;
  (d) **an entry that changes between the sweep's read and its commit** is left as it now is. A
  test-local `MetadataStore` wrapper lets others act once, straight after the sweep's read of
  `pending:` returns. The store holds three leases the sweep reads as expired at 101: X with expiry
  100, Y and Z with expiry 101. In that gap a real GC pass at 100 under `Reclaim`, held as in (a),
  revokes X, and a writer whose clock reads 100 renews Y to a much later expiry through
  `metadata::renew_pending`. The sweep answers `Ok` and reports only Z. Z is gone, X is
  byte-identical to what GC wrote, Y to what the writer wrote. Once the hold is gone, the next GC pass deletes X's fragments and then X;
  (e) **bounded commits:** a sweep over more than `MAX_BATCH_OPS` expired leases deletes and reports
  every one, and no commit it sends carries more than `MAX_BATCH_OPS` preconditions, puts and deletes
  together (`crates/core/src/multipart/knobs.rs:283`).
  A seeded leg in `crates/dst/tests/custodian.rs` also races the sweep against a held GC pass and
  asserts that a lease whose revocation committed keeps its entry, whichever side commits first.
  `cargo xtask ci` is green.
- Repo + branch target: getwyrd/wyrd @ main
- Scope: the sweep destroys the one record that names a revoked chunk's leftover fragments. What
  value means "revoked" must have **one** definition, used by both GC and the sweep. Today it is a
  private constant in the custodian (`gc.rs:402`), which `wyrd-core` cannot depend on, so the
  definition belongs in core beside the entry it describes (`crates/core/src/metadata/pending.rs`).
  Its value stays 0 and the stored bytes do not change. Update the doc comments that describe the
  sweep: its own (`write.rs:902-917`), the module's (`write.rs:22-25`) and the `lease_expiry_millis`
  field's. The sweep has no chunk store, so it cannot tell whether fragments remain; it leaves every
  revoked entry to GC, and the doc comment says so. Leaving one is not a fault: it must not add to
  `UnreadablePendingEntries`.
  An entry that changed after the sweep read it is not the sweep's to delete, whoever changed it. It
  costs only itself: every other expired lease of the call is still deleted and reported. It is not a
  fault either: it is left out of the result and out of `UnreadablePendingEntries`, and a later sweep
  or GC pass judges it afresh. A store error still ends the call, as today, but what earlier commits
  of the call deleted stays deleted. The sweep's doc comment states all of this, and stops saying "in
  one atomic commit"; the doc of `UnreadablePendingEntries` (`write.rs:972-975`) stops saying that
  every readable expired lease was reclaimed.
  / out of scope: the fragments of an **ordinary** expired lease, which the sweep still leaves on disk
  with no record when it deletes the entry (`write.rs:905-906` says so,
  and (c) keeps it), tracked in #1302: put `// deferred: #1302` where the sweep deletes the entry; when GC itself revokes or retires an entry, including an
  entry GC has no fragment to reclaim for: a chunk with none on disk, or one a committed object names
  because its writer died between commit and release (`05-building-block-view.md:274`). GC retires an
  entry only in a pass that also reclaims a fragment of its chunk (`gc.rs:646-650`), so such an entry
  stays. That is today's GC, tracked in #1301, not this change; the sweep's doc comment must not claim otherwise; removing the sweep or hiding it from non-test callers
  (tests in three crates use it); `sweep_pending`, a writer's release of its own leases; arming
  `ExpiredPendingPolicy::Reclaim` anywhere; the architecture docs, which already state the rule.

## 2. Disposition claimed               ← sign-off confirms or overrides
- Outcome: likely-fix
- Confidence: medium
- Recommendation: (set by Do)

## 3. Correctness (Check — chain)
- C1 Spec: none — brief.md
- C2 Reproduction (red pre-fix): none — (no gate configured)
- C3 Change: none — patch.diff
- C4 Wyrd gate: cargo xtask ci (fmt/clippy/build/test/deny/conformance): pass — xtask ci: all checks passed
- C4 per-fix red->green: this patch's test red pre-fix, green post-fix: pass — run-verify.sh: PASS — red without the fix, green with it (6 test(s) ran red).
- C4 diff coverage: changed lines executed by the patch's tests: pass — diff coverage 100.0% — 41 of 41 instrumentable changed lines executed (floor 80%); 41 of 143 changed lines were instrume
- C5 surviving mutants on the bundle diff (cargo mutants --in-diff): pending — deferred to the settled round (rounds = "settled")

## 4. Conformance (Check — stack)
- T1 Structure: none — (no gate configured)
- T2 Shape: none — (no gate configured)
- T3 Runtime: none — (no gate configured)
- T4 batched multi-pass rubric review (3x codex, union, triaged): pass — review-branch: 0 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_1298/review-
- T4 contribution artifacts complete (user-impact opener + tracker id in both): deferred — pr-description.md not drafted yet — the substantive T4 audit of the contribution artifacts runs at publish
- T4 tikv feature compiles (crate + server selection arms): pass —     Finished `dev` profile [unoptimized + debuginfo] target(s) in 14.66s
- T5 Judgment: none — reviewer + human sign-off
- T5 judgment: → see §5.

## 5. Advisory review (artifact-only, decorrelated)
Reviewer ran without build-notes.md. Summary:

Review #1298: preserve revoked and concurrently changed pending leases during expiry sweeps — the scoped implementation passes review, with a target-state verification caveat and human fitness-to-purpose sign-off remaining.

| Item | Verdict | Basis |
|------|---------|-------|
| C1 Spec | PASS | The criteria protect GC's evidence of remaining fragments and explicitly include races and bounded commits; this matches the existing architecture invariant (`brief.md:13`, `target/docs/design/architecture/06-runtime-view.md:22`). |
| C2 Reproduction (red pre-fix) | PASS | The base compiled and all six regression tests failed, including deletion of revoked/renewed leases and a 501-operation commit (`pdca-reviewer-1298-work/red.log:21`, `pdca-reviewer-1298-work/red.log:63`). |
| C3 Change | PASS | The five affected paths match the scoped fix, preserve the stored revocation value, and exactly match the supplied patch; no target-source mismatch was found (`target/crates/core/src/metadata/pending.rs:19`, `pdca-reviewer-1298-work/source-audit.log:1`). |
| C4 Verification (red→green) | PASS | All six tests and both new seeded properties pass independently; complete-CI evidence comes from the frozen green run because the local synthetic index lacks the advisory-db gitlink (`pdca-reviewer-1298-work/green-restored.log:17`, `pdca-reviewer-1298-work/ci.log:5554`, `gate-logs/C4-ci.log:6245`). |
| C5 Causal adequacy | PASS | Revocation and concurrent replacement invalidate deletion authority at commit time, removing the demonstrated record-loss cause; the checks concern lease state, not an optional capability or load-time workaround (`target/crates/core/src/write.rs:1013`, `target/crates/core/src/write.rs:1022`). |
| T1 Structure | PASS | The shared revocation definition respects the core-to-traits dependency direction, and the production change needs no new clock, backend dependency, or mutable global (`target/crates/core/src/metadata/pending.rs:19`, `target/crates/custodian/src/gc.rs:135`). |
| T2 Shape | PASS | Malformed keys remain explicit errors, while result ordering and partial-progress documentation match the store contract and observed behavior (`target/crates/core/src/write.rs:913`, `target/crates/core/src/write.rs:932`, `target/crates/core/src/write.rs:995`, `target/crates/traits/src/lib.rs:1442`). |
| T3 Runtime | PASS | One changed lease cannot prevent later batches from progressing, and each commit stays within the 500-operation budget; waiting inherits the metadata backend's termination contract (`target/crates/custodian/tests/gc_revoked_lease_sweep.rs:521`, `target/crates/core/src/write.rs:964`, `target/crates/traits/src/lib.rs:1423`). |
| T4 Contribution | PASS | Independent searches covered every affected path in merged history and closed/unmerged work; no duplicate fix or relevant rejection was found, and the frozen multi-pass review is clean (`pdca-reviewer-1298-work/prior-art.log:1`, `pdca-reviewer-1298-work/prior-art.log:179`, `gate-logs/T4-batch-review.log:13`). |
| T5 Judgment | PASS | The regression evidence now distinguishes raw stored bytes, conflicts across batches, released leases, and malformed live/revoked keys; the previous unsupported ordering promise is removed (`target/crates/custodian/tests/gc_revoked_lease_sweep.rs:258`, `target/crates/custodian/tests/gc_revoked_lease_sweep.rs:521`, `target/crates/custodian/tests/gc_revoked_lease_sweep.rs:606`, `target/crates/core/src/write.rs:913`). |
| Validation — fitness-to-purpose | NEEDS-HUMAN | Accept this as protection for the currently test-invoked sweep — the verified behavior protects a future caller but does not itself deliver production cleanup; #1301 and #1302 remain settled scope deferrals (`brief.md:45`, `brief.md:78`, `pdca-reviewer-1298-work/source-audit.log:19`). |

The regression evidence exercises the production sweep and GC. I stashed the tracked patch, retained the new regression test, ran `cargo test --offline -p wyrd-custodian --test gc_revoked_lease_sweep`, restored the patch, and repeated the same command: six failures became six passes. The tracked diff and test were restored byte-for-byte (`pdca-reviewer-1298-work/stash-restore.log:18`). The seeded checks independently passed under the CI runner's 50-seed configuration, including the assertion that all three relevant commit/read orders occur (`pdca-reviewer-1298-work/ci.log:5554`, `pdca-reviewer-1298-work/ci.log:5601`; `target/crates/dst/tests/custodian.rs:9001`). Both native TiKV feature-clippy commands also passed (`pdca-reviewer-1298-work/host-tikv.log:225`, `pdca-reviewer-1298-work/host-tikv.log:411`). No live TiKV topology test is claimed; the brief requires no external service, and the test topology demonstrably exhibits the forbidden failure on the base.

The full-CI rerun completed with two failed check groups caused by the same target-state limitation (`pdca-reviewer-1298-work/ci.log:5705`); the custodian DST binary finished with 68 passes and one existing ignored test (`pdca-reviewer-1298-work/ci.log:5621`). Both `HEAD` and the synthetic index omit `.github/advisory-db`, independently of the patch (`pdca-reviewer-1298-work/source-audit.log:73`). Consequently the index-specific test and advisory-pin preparation fail (`pdca-reviewer-1298-work/ci.log:4977`, `pdca-reviewer-1298-work/ci.log:4995`). This is not a patch defect or a locally green full-CI result. The frozen original-worktree log shows that exact test passing, the database pinned, and the complete gate passing (`gate-logs/C4-ci.log:5049`, `gate-logs/C4-ci.log:5490`, `gate-logs/C4-ci.log:6245`). The target's source remains usable for grounding and independent red→green verification.

The remaining gate evidence is bounded as follows:

- **C4-diff-cov: PASS from frozen evidence.** The instance-scoped wrapper is not part of this target. Its log records 41/41 instrumentable changed lines executed, with 102 other changed production lines unscored; this is not coverage of every changed line (`gate-logs/C4-diff-cov.log:1320`, `gate-logs/C4-diff-cov.log:1333`).
- **C5-mutants: independent scan completed.** The bundle schedules this for the settled round (`check-gates.json:69`). Running native `cargo mutants --in-diff` against the core and custodian suites found 17 mutations: seven caught by tests, ten unviable, none surviving (`pdca-reviewer-1298-work/mutants.log:23`). Unviable mutations include compiler/lint rejections and are not counted as test catches.
- **T4-batch-review: PASS from frozen evidence.** The log records three clean passes and zero blocking findings (`gate-logs/T4-batch-review.log:10`). This advisory review independently inspected the changed semantics and tests.
- **T4-contribution: N/A.** Publication artifacts are absent by design; the substantive contribution audit must rerun at publish (`gate-logs/T4-contribution.log:10`). This is not a missing-evidence escalation.

The affected-path prior-art check was independently completed through GitHub, rather than inferred from the snapshot's single synthetic commit. [PR #1291](https://github.com/getwyrd/wyrd/pull/1291) explicitly leaves the expiry-sweep defect as a follow-up; [PR #1293](https://github.com/getwyrd/wyrd/pull/1293) addresses oversized stored values. Closed/unmerged path searches found only the unrelated segmented-map [PR #647](https://github.com/getwyrd/wyrd/pull/647) among unmerged matches. Queries and results for all five changed paths are retained in `pdca-reviewer-1298-work/prior-art.json` and `pdca-reviewer-1298-work/prior-art.log:1`.

The standing rubric's clock, dependency-direction, metadata-boundary, serialization-identity, and seeded-concurrency requirements are satisfied on the touched surfaces. The existing architecture already states the restored invariant. No additional Tier-1 disk-fault or Tier-2 kill/reconstruct campaign is warranted for this test-only sweep and shared-constant change; regular scheduled coverage remains appropriate. The tracked #1301/#1302 deferrals are not reopened.

<!-- pdca:leaf-complete -->

### Advisory — adversary

# Adversarial review: issue 1298

I could not break the fix. One finding: a documented error path has no test. The shipped code on that path is correct.

## Finding

- NEEDS-HUMAN [impl] — `crates/core/src/write.rs:973`, test at `crates/custodian/tests/gc_revoked_lease_sweep.rs:582`: **no test covers a store fault on the one-at-a-time retry.** The doc comment says "A store error ends the call" (`write.rs:934`). The fault test fails commit 2 of a sweep with no conflict (`gc_revoked_lease_sweep.rs:586`), so it only reaches the whole-batch commit at `write.rs:967`. Failing case: I replaced the `?` at `:973` so that an `Err` counts as "not deleted". All 6 tests in this file, the `wyrd-core` and `wyrd-custodian` suites, and both new DST legs (50 seeds) stayed green. With three expired leases, one released in the read-to-commit gap and commit 3 failing, that version answers `Ok([3])` and leaves `pending:2` in place with no error. That is the silent success the rubric's *Absent or unsupported entries* class forbids. The shipped code answers `Err` in the same run, after 3 commits. Fix: add that case to the fault test. `Tap` already supports it: set `fault_on: Some(3)` over `Tap::with_gap`. This is a small test gap, not a behaviour defect.

## Attempted and could not refute

- **Red→green evidence.** I reproduced it in a scratch clone: 6 of 6 tests fail with the three production files reverted, and 6 of 6 pass with the patch. The tests drive the production `reconcile_step` and `sweep_expired_leases`, not a copy. Three of the six reds come from the shared operation-count check (`gc_revoked_lease_sweep.rs:156`). That is the claim of the plain large-sweep test, but not of the changed-entry test or the store-fault test, so I checked those two separately with the mutants below.
- **Partial fixes.** Skipping revoked entries without the condition on the bytes read fails (d) and the changed-entry test. Keeping the condition but not skipping revoked entries fails (a) and the misspelled-key test. Both partial fixes also turn both seeded legs red.
- **Round 4 findings.** Both are closed. Stopping after the first conflicted batch now fails `e_a_changed_entry_costs_a_large_sweep_only_itself`. Re-encoding the bytes read now fails that test and (c).
- **Other mutants.** These all go red: `<` for `<=` at the expiry boundary, no key-spelling check, stopping at the first lone conflict, dropping `reclaimed` from the error, and swallowing a whole-batch error. One more survives this file, and I do not count it as a defect: a sweep that sends every lease in its own commit. It is slower but still correct, and the brief sets only an upper bound on a commit.
- **Seeded legs.** Both pass on 400 seeds, so the leg that asserts every commit order is reached did not flake.
- **Revoked value against real leases.** I looked for a production writer that could stamp an ordinary lease with expiry 0, which the sweep would now never delete. I found none: the CLI's clock reads 0, but it adds a 60,000 ms lease time.
- **Other sweeps of `pending:`.** In production code, only this sweep, GC's own retirement (`crates/custodian/src/gc.rs:639`) and a writer's release (`crates/core/src/metadata/pending.rs:202`) delete these entries. The brief allows the last two.
- **Batch bound.** Each lease costs one precondition and one delete, so 250 leases make exactly `MAX_BATCH_OPS`. This is the same bound GC uses for its conditional commits (`crates/custodian/src/gc.rs:214`).

## Not checked

- I did not run the sweep against a real TiKV or FoundationDB. The seeded legs use the simulated TiKV model.
- `C5-mutants` is still pending in `check-gates.json`. My mutants were chosen by hand and do not replace that sweep.

<!-- pdca:leaf-complete -->

### Advisory — code-review

No findings on either advisory lens.

- Correctness: no introduced defect found in the revoked-entry guard, raw-byte conditional deletes, bounded batches, or conflict fallback (`crates/core/src/write.rs:955`, `crates/core/src/write.rs:963`, `crates/core/src/write.rs:1012`). The regression tests exercise conflicts across batches and noncanonical value encodings (`crates/custodian/tests/gc_revoked_lease_sweep.rs:521`); the simulation checks retained entries and commit ordering (`crates/dst/tests/custodian.rs:8956`, `crates/dst/tests/custodian.rs:9001`).
- Reuse, simplification and efficiency: no actionable cleanup found. The revoked sentinel has one shared definition (`crates/core/src/metadata/pending.rs:19`), and the sweep uses the existing decoder and operation budget (`crates/core/src/write.rs:908`, `crates/core/src/write.rs:997`).

Validation used the frozen gate evidence: `cargo xtask ci` passed, and all six new regression tests failed on the base and passed with the patch. No builds were rerun and no target files were modified.

<!-- pdca:leaf-complete -->

### Advisory — security-review

Assets: pending-lease metadata and bulk-fragment durability; boundaries: core–zonal metadata (L4) and the custodian's maintenance/delete authority (§14.1–§14.2).

No security findings. The diff strengthens the existing lease/orphan-ledger defence; no weakened mitigation or missing abuse-case test was identified.

- `crates/core/src/write.rs:1013` retains revoked entries, and `crates/core/src/write.rs:1022` conditions deletion on the exact bytes read. Conflict retries retain that condition (`crates/core/src/write.rs:971`), protecting entries revoked or renewed after the scan. The shared revocation sentinel remains zero (`crates/core/src/metadata/pending.rs:19`). These changes reinforce §14.5 Premature GC and Torn write / half-commit observable without changing GC's grace, fencing or clock policy.
- `crates/core/src/write.rs:995` preserves ordinary-lease decoding and oversized-value refusal, adds canonical-key validation, and reports skipped rows. Commits are operation-bounded and store errors propagate (`crates/core/src/write.rs:963`). This preserves the fail-safe maintenance posture supporting §14.5 Premature GC and ADR-0045 decision 3.
- `crates/custodian/tests/gc_revoked_lease_sweep.rs:415` and `crates/custodian/tests/gc_revoked_lease_sweep.rs:457` assert revoked-entry retention, renewal-race protection and eventual fragment cleanup. The seeded assertions and schedule-coverage checks at `crates/dst/tests/custodian.rs:8950` and `crates/dst/tests/custodian.rs:9001` exercise both commit orders, supporting §14.6–§14.7's GC/lease abuse cases.

Frozen C4 evidence records six regression tests failing before the fix and passing afterward, plus CI success including both added DST checks. This was a reading-only review; no builds or tests were run. The existing threat model still describes the affected assets, boundaries and mitigation.
<!-- pdca:leaf-complete -->

### Finding triage — shadow mode, does not route (docs/finding-triage.md)

**Would:** rebuild — 1 IMPL P0-P2 finding\(s\).  
**Today's rule (auto-iterate, as `pdca flow` applies it) decides:** rebuild.  
**Success criterion met (model's view):** yes.

| Type | Prio | Finding | Where | Source |
|---|---|---|---|---|
| IMPL | P2 | No test covers a store fault on the one-at-a-time conflict retry: replacing the \`?\` at write.rs:973 so an Err counts as 'not deleted' keeps every test and both DST legs green. | crates/core/src/write.rs:973 \(test at crates/custodian/tests/gc\_revoked\_lease\_sweep.rs:582\) | check-advisory-adversary |

Notes: The \[human\] §6 item \(revocation between the sweep's read and delete\) comes from plan review. The brief has since been revised to cover it: the invariant, criterion \(d\) and the Scope. The patch now conditions each delete on the exact bytes read \(write.rs:1022\), and test \(d\) plus the seeded DST leg pass. It looks resolved, so I have not re-listed it, but the human should confirm and tick it at sign-off. All gating gates pass and every reviewer is clean apart from the adversary's test gap, so the shipped behaviour is correct. C5 mutants is still pending for the settled round; the reviewer's own native run found 0 surviving mutants out of 17. Diff coverage is 41 of 41 instrumentable lines, but 102 changed production lines were not scored. The reviewer's local full-CI rerun failed only because of the synthetic index's missing advisory-db; the frozen C4 run is green. This is auto-iteration 5, and the remaining item is a small test-only gap.

## 6. NEEDS-HUMAN — items the human must clear before sign-off
- [ ] Validation — fitness-to-purpose — Accept this as protection for the currently test-invoked sweep — the verified behavior protects a future caller but does not itself deliver production cleanup; #1301 and #1302 remain settled scope deferrals (`brief.md:45`, `brief.md:78`, `pdca-reviewer-1298-work/source-audit.log:19`).
- [ ] `crates/core/src/write.rs:973`, test at `crates/custodian/tests/gc_revoked_lease_sweep.rs:582`: **no test covers a store fault on the one-at-a-time retry.** The doc comment says "A store error ends the call" (`write.rs:934`). The fault test fails commit 2 of a sweep with no conflict (`gc_revoked_lease_sweep.rs:586`), so it only reaches the whole-batch commit at `write.rs:967`. Failing case: I replaced the `?` at `:973` so that an `Err` counts as "not deleted". All 6 tests in this file, the `wyrd-core` and `wyrd-custodian` suites, and both new DST legs (50 seeds) stayed green. With three expired leases, one released in the read-to-commit gap and commit 3 failing, that version answers `Ok([3])` and leaves `pending:2` in place with no error. That is the silent success the rubric's *Absent or unsupported entries* class forbids. The shipped code answers `Err` in the same run, after 3 commits. Fix: add that case to the fault test. `Tap` already supports it: set `fault_on: Some(3)` over `Tap::with_gap`. This is a small test gap, not a behaviour defect.
- [ ] C5 surviving mutants on the bundle diff (cargo mutants --in-diff) NEVER RAN — deferred to the settled round, which did not run on this patch; `pdca run <id>` runs it
- [ ] **The success criterion misses revocation between the sweep's read and delete.** `brief.md:14-17` runs GC before the sweeps, but `brief.md:29-32` promises that no sweep deletes revoked evidence before the fragments are gone. On the target, `crates/core/src/write.rs:922` reads the entries, then `:934-942` deletes expired keys without a value precondition; `crates/traits/src/lib.rs:1572-1575` explicitly says a batch without preconditions never returns `Conflict`. A sweep can therefore read expiry 100, GC can replace it with 0 (`crates/custodian/src/gc.rs:2052-2060`) while the retirement hold preserves the fragments (`:874-880`), and the sweep can then delete the now-revoked entry using its stale read. Merely skipping zero-valued entries passes every proposed assertion while leaving this route to the same stranded fragments (`gc.rs:931-933`). Revise the brief to require preservation when revocation lands between scan and commit, with a deterministic interleaving regression and explicit commit-conflict/reporting behavior. If overlapping calls are intentionally excluded, state and justify that limitation in the scope, invariant, and API documentation instead of promising unconditional preservation.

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
- Iteration delta (if iterating): Auto-iterate (round 5): rebuilding for the implementation-level findings — `crates/core/src/write.rs:973`, test at `crates/custodian/tests/gc_revoked_lease_sweep.rs:582`: **no test covers a store fault on the one-at-a-time retry.** The doc comment says "A store error ends the call" (`write.rs:934`). The fault test fails commit 2 of a sweep with no conflict (`gc_revoked_lease_sweep.rs:586`), so it only reaches the whole-batch commit at `write.rs:967`. Failing case: I replaced the `?` at `:973` so that an `Err` counts as "not deleted". All 6 tests in this file, the `wyrd-core` and `wyrd-custodian` suites, and both new DST legs (50 seeds) stayed green. With three expired leases, one released in the read-to-commit gap and commit 3 failing, that version answers `Ok([3])` and leaves `pending:2` in place with no error. That is the silent success the rubric's *Absent or unsupported entries* class forbids. The shipped code answers `Err` in the same run, after 3 commits. Fix: add that case to the fault test. `Tap` already supports it: set `fault_on: Some(3)` over `Tap::with_gap`. This is a small test gap, not a behaviour defect.. Deferred, not addressed here: 1 finding(s) that need human judgment, held in deferred-findings.json for the human at handover — not build work
- By / date: auto-iterate / 2026-12-24

## 10. Act candidates (hints for the next Act review)
- Plan advisory: 1 finding(s); brief revised: yes (plan-advisory-*.md)
- (empty is the common case)
