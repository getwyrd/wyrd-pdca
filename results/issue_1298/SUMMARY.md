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
- C4 per-fix red->green: this patch's test red pre-fix, green post-fix: pass — run-verify.sh: PASS — red without the fix, green with it (7 test(s) ran red).
- C4 diff coverage: changed lines executed by the patch's tests: pass — diff coverage 100.0% — 41 of 41 instrumentable changed lines executed (floor 80%); 41 of 146 changed lines were instrume
- C5 surviving mutants on the bundle diff (cargo mutants --in-diff): fail — 17 mutants tested in 2m: 2 missed, 13 caught, 2 unviable

## 4. Conformance (Check — stack)
- T1 Structure: none — (no gate configured)
- T2 Shape: none — (no gate configured)
- T3 Runtime: none — (no gate configured)
- T4 batched multi-pass rubric review (3x codex, union, triaged): pass — review-branch: 0 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_1298/review-
- T4 contribution artifacts complete (user-impact opener + tracker id in both): deferred — pr-description.md not drafted yet — the substantive T4 audit of the contribution artifacts runs at publish
- T4 tikv feature compiles (crate + server selection arms): pass —     Finished `dev` profile [unoptimized + debuginfo] target(s) in 14.58s
- T5 Judgment: none — reviewer + human sign-off
- T5 judgment: → see §5.

## 5. Advisory review (artifact-only, decorrelated)
Reviewer ran without build-notes.md. Summary:

No implementation defects found in #1298’s fix for expiry sweeps deleting revoked or concurrently changed pending leases.

| Item | Verdict | Basis |
|------|---------|-------|
| C1 Spec | PASS | The criteria protect GC’s remaining-fragment evidence while preserving ordinary cleanup, concurrent-writer ownership, and bounded commits; they match the existing architecture invariant (`brief.md:12`; `docs/design/architecture/06-runtime-view.md:22`). |
| C2 Reproduction (red pre-fix) | PASS | With the tracked fix stashed and the new test retained, all seven tests fail, including deletion of the revoked chunk and leases changed after the read (`pdca-reviewer-1298-work/red-green.log:215`; `crates/custodian/tests/gc_revoked_lease_sweep.rs:436`). |
| C3 Change | PASS | The change stays within the requested sweep/GC ownership boundary and preserves the stored revocation value; no unrelated production behavior change was found (`crates/core/src/metadata/pending.rs:19`; `crates/core/src/write.rs:949`; `crates/custodian/src/gc.rs:135`). |
| C4 Verification (red→green) | PASS | Independent red→green passes; frozen full CI passes. The independent full-CI failure concerns the synthetic target’s omitted, unchanged advisory gitlink, not this patch (`pdca-reviewer-1298-work/red-green.log:251`; `gate-logs/C4-ci.log:6246`; `pdca-reviewer-1298-work/snapshot-caveat.log:2`). |
| C5 Causal adequacy | PASS | Tests distinguish revoked retention, a revocation/renewal after the read, and progress beyond a conflicted batch; both frozen surviving mutants are caught by the existing custodian tests (`crates/custodian/tests/gc_revoked_lease_sweep.rs:469`; `crates/custodian/tests/gc_revoked_lease_sweep.rs:533`; `pdca-reviewer-1298-work/mutants-selected.log:6`). |
| T1 Structure | PASS | The shared record definition remains in core, preserving dependency direction; the sweep needs only its existing metadata-store seam (`crates/core/src/metadata/pending.rs:19`; `crates/custodian/src/gc.rs:135`; `crates/core/src/write.rs:949`). |
| T2 Shape | PASS | Existing stored bytes retain their identity, malformed keys remain visible as errors, and the result promises no unsupported scan ordering (`crates/core/src/write.rs:913`; `crates/core/src/write.rs:995`; `crates/custodian/tests/gc_revoked_lease_sweep.rs:270`; `crates/custodian/tests/gc_revoked_lease_sweep.rs:655`). |
| T3 Runtime | PASS | Cleanup has bounded commits and finite conflict retries; store faults stop it without undoing completed work, including faults during individual retries (`crates/core/src/write.rs:908`; `crates/core/src/write.rs:963`; `crates/custodian/tests/gc_revoked_lease_sweep.rs:616`). |
| T4 Contribution | PASS | Independent affected-path history and closed/unmerged-work searches found no competing correction; the frozen multi-pass review is clean. The later contribution-artifact audit is N/A until publish (`pdca-reviewer-1298-work/prior-art.log:1`; `gate-logs/T4-batch-review.log:13`; `gate-logs/T4-contribution.log:10`). |
| T5 Judgment | PASS | Earlier implementation concerns have concrete regressions, and the seeded tests exercise the production race in each required ordering; no remaining scope or root-cause dispute was found (`crates/custodian/tests/gc_revoked_lease_sweep.rs:533`; `crates/custodian/tests/gc_revoked_lease_sweep.rs:616`; `crates/dst/tests/custodian.rs:9020`). |
| Validation — fitness-to-purpose | NEEDS-HUMAN | Confirm this preventive repair satisfies #1298 and accept the frozen full-gate evidence for the snapshot’s omitted advisory pin — the sweep has no production caller, and that omission limits independent full-CI reproduction (`brief.md:45`; `pdca-reviewer-1298-work/snapshot-caveat.log:2`; `gate-logs/C4-ci.log:5491`). |

Source citations resolve inside `$PDCA_TARGET`; evidence paths resolve in this review directory. The supplied source matches `patch.diff`: reverse-application checking and `git diff --check` pass, and the stash and mutation runs restored the supplied patch (`pdca-reviewer-1298-work/source-audit.log:15`).

The independent checks support the fix’s behavior:

- **Red→green reproduced:** `cargo test --offline --locked -p wyrd-custodian --test gc_revoked_lease_sweep` ran against the stashed production base, then the restored patch: 0/7 passed before, 7/7 afterward. The baseline failures include the actual revoked-entry deletion and read-to-commit race, not a compilation failure (`pdca-reviewer-1298-work/red-green.log:215`; `pdca-reviewer-1298-work/red-green.log:251`).
- **Seeded execution passed independently:** both new sweep tests pass under the CI runner’s 50-seed configuration, including the test that requires all three relevant race orderings. The custodian DST binary reports 68 passed and one ignored; all remaining DST binaries finish without failure (`xtask/src/main.rs:1780`; `pdca-reviewer-1298-work/ci.log:5511`; `pdca-reviewer-1298-work/ci.log:5557`; `pdca-reviewer-1298-work/ci.log:5578`).
- **The two mutation survivors are covered:** explicitly including `wyrd-custodian` and its `gc_revoked_lease_sweep` target catches both `/`→`*` at `crates/core/src/write.rs:908` and `==`→`!=` at `crates/core/src/write.rs:973`. The former sends 1,002 operations against the 500-operation ceiling; the latter reports the two changed leases instead of the unchanged one. Thus the frozen non-gating mutation failure does not establish a missing regression in this patch (`gate-logs/C5-mutants.log:14`; `gate-logs/C5-mutants.log:20`; `pdca-reviewer-1298-work/mutants-selected.log:4`).
- **The local full-CI caveat is grounded:** both `git ls-tree HEAD -- .github/advisory-db` and `git ls-files -s -- .github/advisory-db` return no entry. The unchanged integrity test requires that gitlink at `xtask/tests/advisory_db.rs:67`; its absence also prevents the dependency audit. The frozen run actually fetches pin `40f5be6fb12ed93fc591bf4ab23b7d793b3f2239`, passes the dependency checks, and finishes CI successfully (`pdca-reviewer-1298-work/ci.log:4933`; `pdca-reviewer-1298-work/snapshot-caveat.log:2`; `gate-logs/C4-ci.log:5488`; `gate-logs/C4-ci.log:6246`). The local run finishes with exit 1 and exactly these two reported failures (`pdca-reviewer-1298-work/ci.log:5662`). This is a target-state caveat, not a C4 patch defect.

The remaining frozen gate evidence has these limits and dispositions:

- **C4-diff-cov — PASS from the captured log:** 41/41 instrumentable changed lines executed; 105 other changed lines were unscored. This is not a claim that all 146 changed lines were measured (`gate-logs/C4-diff-cov.log:1321`).
- **host-tikv — PASS from the captured log:** both requested feature-enabled clippy builds finish successfully; this establishes compilation, not a live-cluster run (`gate-logs/host-tikv.log:2`; `gate-logs/host-tikv.log:213`).
- **T4-batch-review — PASS from the captured log:** three clean passes, zero blocking findings (`gate-logs/T4-batch-review.log:10`).
- **T4-contribution — N/A:** the PR description is intentionally drafted after Check; the substantive artifact audit must rerun at publish (`gate-logs/T4-contribution.log:10`). No human clearance is requested for this deferred row.

The prior-art investigation covers all five affected paths through main commit histories and closed-PR searches, with additional symbol and unmerged-work searches. Relevant merged lineage is [PR #1291](https://github.com/getwyrd/wyrd/pull/1291) and [PR #1293](https://github.com/getwyrd/wyrd/pull/1293). The closed, unmerged [PR #647](https://github.com/getwyrd/wyrd/pull/647) concerns segmented chunk maps, not this correction. Exact queries, returned entries, and URLs are retained in `pdca-reviewer-1298-work/prior-art.json`; the compact result is `pdca-reviewer-1298-work/prior-art.log:1`.

The #1301 and #1302 deferrals remain settled. The change adds no clock source or capability probe and leaves fragment I/O and reconstruction unchanged; routine Tier-1/Tier-2 durability monitoring is sufficient, with no additional fault campaign indicated by this diff.

<!-- pdca:leaf-complete -->

### Advisory — adversary

# Adversarial review: issue 1298, round 6

**Result: attempted to refute the evidence, the fix and the verdict; could not.** No finding needs a human or another build round.

I worked in a scratch copy of the target. I did not re-run `cargo xtask ci` (I read `gate-logs/C4-ci.log`), and I did not run against a real TiKV or FDB.

## The evidence

- **Red→green reproduces, for the right reason.** With the production files put back to the base, all 7 tests in `crates/custodian/tests/gc_revoked_lease_sweep.rs` fail; with the patch all 7 pass. On the base, leg (a) reports `{1298}` where nothing is expected (`:436`), leg (d) reports `{1298, 1299, 1300}` where only `{1300}` is (`:496`), and leg (e) sends 501 operations in one commit (`:170`). The tests call the production `reconcile_step` and `write::sweep_expired_leases`; only the stores are doubles.
- **The partial fixes stay red.** I tried four: no revoked check (`crates/core/src/write.rs:1013`), no condition on the value read (`:1022`), the condition only on the whole batch, and the condition only on the lone retries. Each one fails both the custodian tests and the two new seeded legs (50 seeds). So the brief's claim that a skip-only fix fails (d) and the seeded race holds.
- **The seeded legs are not flaky.** `crates/dst/tests/custodian.rs:8991` and `:9001` passed over 5,000 seeds. I looked for a schedule where GC and the sweep both lose a lease, which would break the "exactly one side" assertion, and found none.
- **The gaps from earlier rounds are closed.** I replayed them as mutants: stopping after the first lost batch, re-encoding the value read, swallowing a store error on a lone retry, and skipping the key check for live entries. Each now fails at least one test.
- **Hand mutants: 19 of 20 caught.** The survivor blanks the `key` text inside `RecordError::MalformedKey` (`crates/core/src/write.rs:1002`). It is cosmetic: the skipped key is also reported beside that error, and that copy is tested. Not worth a round.

## The fix

- **Inputs tried over a real `redb` store, with scans returned in reverse order:** chunk ids 0 and `u128::MAX`; expiries 0, 1, `now`, `now + 1` and `u64::MAX`; sweeps at 0, 100 and `u64::MAX`; and two concurrent sweeps over 1,200 leases. Every expired lease was deleted and reported exactly once, the entry with expiry 0 always stayed, and a sweep with nothing to delete sent no commit.
- **Writer races, by reading.** A publish only pins its lease and does not change it, so a sweep that commits after it can still delete the entry; the object then names the fragments. A sweep that commits first turns the publish into a `Conflict`. Neither order loses data.
- **Other code that could delete a revoked entry.** The only other production deletes under `pending:` are GC's own (`crates/custodian/src/gc.rs:639`) and a writer's release (`crates/core/src/metadata/pending.rs:202`). Every production caller of that release runs after a committed publish (`crates/core/src/write.rs:570`, `:642`; `crates/server/src/lib.rs:479`). The brief excludes both.

## The verdict

- **`C5-mutants` is `pending`, so `overall: pass` says nothing about mutants yet.** When it runs, check which tests it uses. The `wyrd-core` suite alone passes with all four partial fixes above, because the tests that catch them are in `wyrd-custodian` and `wyrd-dst`. If the gate runs only the mutated crate's tests, survivors at `crates/core/src/write.rs:1012-1023` may be a scoping artefact and not a test gap.
- **Already deferred, not raised again:** the fragments of an ordinary expired lease (#1302, marked at `crates/core/src/write.rs:1020`) and revoked entries whose chunk has no fragment left to reclaim (#1301).

<!-- pdca:leaf-complete -->

### Advisory — code-review

No findings on either advisory lens: no introduced correctness bugs or actionable reuse, simplification, or efficiency issues identified in this diff.

Reviewed the shared revocation definition (`crates/core/src/metadata/pending.rs:19`), conditional deletion and bounded conflict retries (`crates/core/src/write.rs:949`), and the regression and simulation assertions (`crates/custodian/tests/gc_revoked_lease_sweep.rs:426`, `crates/custodian/tests/gc_revoked_lease_sweep.rs:533`, `crates/custodian/tests/gc_revoked_lease_sweep.rs:616`, `crates/dst/tests/custodian.rs:8870`).

Validation used the frozen gate evidence; no builds were rerun. It records seven regression tests failing on the base and passing with the patch, passing CI including both added DST legs, and execution of all 41 instrumentable changed production lines.

<!-- pdca:leaf-complete -->

### Advisory — security-review

Assets: pending-lease metadata and chunk-fragment integrity/reclamation; boundaries: zonal metadata, custodian maintenance, and D-server storage (§14.1–§14.2).

No security findings. This diff strengthens the existing ledger defence; no threat-model update is needed.

- `crates/core/src/write.rs:1012` preserves revoked entries, and `crates/core/src/write.rs:1022` conditions deletion on the exact bytes read, protecting concurrent revocations and renewals. The shared sentinel remains zero (`crates/core/src/metadata/pending.rs:19`); GC's grace, fencing, and clock policy are unchanged. This supports §14.5 **Premature GC** and **Torn write / half-commit observable** (ADR-0011, ADR-0015).
- `crates/core/src/write.rs:995` retains value validation and adds canonical-key validation before deletion; malformed rows remain in place and are reported. Both batch and individual commit errors propagate (`crates/core/src/write.rs:967`, `crates/core/src/write.rs:973`). No new fail-open path was found against §14.5 **Premature GC** and ADR-0045 decision 3.
- Abuse-case assertions remain substantive: revoked entries survive until fragment reclamation (`crates/custodian/tests/gc_revoked_lease_sweep.rs:427`), renewal races preserve the changed lease (`crates/custodian/tests/gc_revoked_lease_sweep.rs:469`), and seeded races assert preservation and reach both commit orders (`crates/dst/tests/custodian.rs:8956`, `crates/dst/tests/custodian.rs:9001`). Existing referenced-fragment and reader-grace assertions remain intact (`crates/dst/tests/custodian.rs:1084`, `crates/dst/tests/custodian.rs:1108`), satisfying the touched §14.6–§14.7 **Premature GC** surface. No missing abuse-case test identified.

Reading review only. Frozen `C4-verify` evidence reports seven regressions red before the fix and green afterward; `C4-ci` reports passing new and existing GC/DST checks. No build or tests were run for this review. Deferred #1301/#1302 behavior is outside this finding set.
<!-- pdca:leaf-complete -->

### Finding triage — shadow mode, does not route (docs/finding-triage.md)

**Would:** ready-for-accept — only follow-up issues remain.  
**Today's rule (auto-iterate, as `pdca flow` applies it) decides:** stop-for-human.  
**Success criterion met (model's view):** yes.

| Type | Prio | Finding | Where | Source |
|---|---|---|---|---|
| IMPL | P3 | The C5 mutants gate reports 2 surviving mutants \(\`/\`→\`\*\` at crates/core/src/write.rs:908 and \`==\`→\`\!=\` at :973\), but both are caught once the wyrd-custodian gc\_revoked\_lease\_sweep tests are included. | crates/core/src/write.rs:908 | C5 surviving mutants \(C5-mutants, non-gating\) |
| IMPL | P3 | A hand mutant that blanks the \`key\` text inside RecordError::MalformedKey survives the tests. | crates/core/src/write.rs:1002 | advisory adversary review |

Proposed follow-up issues (IMPL P3):

* Scope cargo-mutants --in-diff to run dependent crates' tests \(custodian, dst\) for core changes
* Assert the key text carried in the sweep's MalformedKey error

Notes: All gating gates pass: xtask ci, the T4 batch review \(3 clean passes\) and tikv clippy. Red→green was reproduced independently \(0/7 before the fix, 7/7 after\), and the seeded DST legs pass over 50 and 5,000 seeds. The §6 HUMAN item \(revocation landing between the sweep's read and its delete\) was answered by the brief revision: criterion \(d\), bounded commits \(e\) and the seeded race leg cover it, and the reviewers confirm the patch meets them. The human can tick it at sign-off. The reviewer's validation row also asks the human to accept the frozen full-CI evidence. Independent full CI failed locally only because the synthetic snapshot omits the .github/advisory-db gitlink, which is a target-state caveat, not a patch defect. Behaviour changes beyond revoked entries: a live entry under a misspelled pending: key now yields UnreadablePendingEntries instead of Ok, and the error text says "row\(s\)". This is the sixth build attempt \(auto\_iters 5\), with a patch of about 57 KB, mostly tests.

## 6. NEEDS-HUMAN — items the human must clear before sign-off
- [x] Validation — fitness-to-purpose — Confirm this preventive repair satisfies #1298 and accept the frozen full-gate evidence for the snapshot’s omitted advisory pin — the sweep has no production caller, and that omission limits independent full-CI reproduction (`brief.md:45`; `pdca-reviewer-1298-work/snapshot-caveat.log:2`; `gate-logs/C4-ci.log:5491`).
- [x] **The success criterion misses revocation between the sweep's read and delete.** `brief.md:14-17` runs GC before the sweeps, but `brief.md:29-32` promises that no sweep deletes revoked evidence before the fragments are gone. On the target, `crates/core/src/write.rs:922` reads the entries, then `:934-942` deletes expired keys without a value precondition; `crates/traits/src/lib.rs:1572-1575` explicitly says a batch without preconditions never returns `Conflict`. A sweep can therefore read expiry 100, GC can replace it with 0 (`crates/custodian/src/gc.rs:2052-2060`) while the retirement hold preserves the fragments (`:874-880`), and the sweep can then delete the now-revoked entry using its stale read. Merely skipping zero-valued entries passes every proposed assertion while leaving this route to the same stranded fragments (`gc.rs:931-933`). Revise the brief to require preservation when revocation lands between scan and commit, with a deterministic interleaving regression and explicit commit-conflict/reporting behavior. If overlapping calls are intentionally excluded, state and justify that limitation in the scope, invariant, and API documentation instead of promising unconditional preservation.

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
- Follow-up (P3, wyrd): assert the key text carried in the `MalformedKey` error that `sweep_expired_leases` reports; blanking it (`crates/core/src/write.rs:1002`) fails no test.
- Follow-up (P3, process): C5 `scripts/mutants-in-diff` should also run dependent crates' tests (custodian, dst) for core changes; its 2 misses on 1298 are both caught by `gc_revoked_lease_sweep.rs`.
