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
- C4 per-fix red->green: this patch's test red pre-fix, green post-fix: pass — run-verify.sh: PASS — red without the fix, green with it (5 test(s) ran red).
- C4 diff coverage: changed lines executed by the patch's tests: pass — diff coverage 100.0% — 38 of 38 instrumentable changed lines executed (floor 80%); 38 of 126 changed lines were instrume
- C5 surviving mutants on the bundle diff (cargo mutants --in-diff): pending — deferred to the settled round (rounds = "settled")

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

No implementation defect found in #1298’s bounded expired-lease sweep: revoked and concurrently changed entries remain protected; prior-art clearance and fitness-to-purpose remain human decisions.

| Item | Verdict | Basis |
|------|---------|-------|
| C1 Spec | PASS | Retention through GC cleanup, concurrent updates, ordinary expiry boundaries, and bounded commits have falsifiable criteria consistent with the existing retention invariant (`brief.md:13`; `target/docs/design/architecture/06-runtime-view.md:22`). |
| C2 Reproduction (red pre-fix) | PASS | The independently compiled base fails all five regressions, including deletion of the revoked entry and both concurrently changed entries (`pdca-reviewer-1298-work/red.log:19`, `pdca-reviewer-1298-work/red.log:55`; `target/crates/custodian/tests/gc_revoked_lease_sweep.rs:319`). |
| C3 Change | PASS | All five target postimages match the supplied patch, and the change stays within the agreed sweep, shared-state, documentation, and regression-test scope (`pdca-reviewer-1298-work/source-audit.log:1`; `target/crates/core/src/metadata/pending.rs:15`). |
| C4 Verification (red→green) | PASS | Restoring the identical patch changes five failures to five passes; both new seeded properties pass independently; complete-CI acceptance rests on the frozen log because the disposable target omits a gitlink (caveat below; `pdca-reviewer-1298-work/green-restored.log:15`; `pdca-reviewer-1298-work/ci.log:5626`; `gate-logs/C4-ci.log:6244`). |
| C5 Causal adequacy | PASS | Both record-loss causes are addressed: already-revoked entries survive, and byte-conditioned deletion cannot erase a committed revocation or renewal; the production-GC interleaving also proves unrelated leases progress (`target/crates/core/src/write.rs:959`, `target/crates/core/src/write.rs:999`; `target/crates/custodian/tests/gc_revoked_lease_sweep.rs:367`). |
| T1 Structure | PASS | The shared revoked-state definition preserves core-to-traits dependency direction and existing storage encoding; GC consumes it without acquiring new behavior (`target/crates/core/src/metadata/pending.rs:15`; `target/crates/custodian/src/gc.rs:134`). |
| T2 Shape | PASS | The earlier ordering mismatch is resolved by an explicitly unordered result contract, and malformed-key coverage now includes expired, revoked, and live entries (`target/crates/core/src/write.rs:913`; `target/crates/custodian/tests/gc_revoked_lease_sweep.rs:437`). |
| T3 Runtime | PASS | Conditional commits stay within the 500-operation limit, conflicts receive finite per-entry attempts, and store errors preserve earlier commits; backend termination remains contractual (`target/crates/core/src/write.rs:908`, `target/crates/core/src/write.rs:965`; `target/crates/custodian/tests/gc_revoked_lease_sweep.rs:399`, `target/crates/custodian/tests/gc_revoked_lease_sweep.rs:414`; `target/crates/traits/src/lib.rs:1423`). |
| T4 Contribution | NEEDS-HUMAN | Confirm affected-path prior-art clearance across merged history and closed/rejected work — the brief records a search, but the supplied target has only a synthetic base commit and no search-result evidence to independently settle it (`brief.md:104`; `pdca-reviewer-1298-work/source-audit.log:7`). |
| T5 Judgment | PASS | The tests exercise real GC and renewal behavior, and the seeded coverage requires all three race outcomes; the settled #1301/#1302 deferrals are respected (`target/crates/dst/tests/custodian.rs:9001`; `target/crates/core/src/write.rs:997`; `brief.md:80`). |
| Validation — fitness-to-purpose | NEEDS-HUMAN | Decide whether protecting this currently test-invoked sweep satisfies the intended product outcome — source inspection confirms that production has no caller, while the automated evidence establishes the specified retention behavior (`brief.md:45`; `pdca-reviewer-1298-work/source-audit.log:10`). |

Source citations use the supplied `target/` only; log and brief citations are relative to this review directory. No builder rationale was consulted.

The independent reproduction exercised the submitted regression file against the base with tracked changes stashed, then against the restored patch. The base returned `[1, 2, 3]` where the revoked-entry test requires `[2, 3]`, deleted the concurrently revoked and renewed entries instead of reporting only `[3]`, and sent 501 operations in one commit. All five tests pass after restoration, including subsequent fragment reclamation by GC, the late sweep, malformed keys, and partial progress before a store error. The raw tracked diff was identical before and after the stash cycle (`pdca-reviewer-1298-work/red.log:19`; `pdca-reviewer-1298-work/red.log:27`; `pdca-reviewer-1298-work/red.log:39`; `pdca-reviewer-1298-work/green-restored.log:9`).

The local full-CI rerun exited 1 with two check failures from one target-state caveat: `.github/advisory-db` is missing from both the synthetic base tree and the current index (`pdca-reviewer-1298-work/ci.log:5778`). The custodian DST binary completed with 68 passed, zero failed, and one pre-existing ignored test (`pdca-reviewer-1298-work/ci.log:5694`). This fails the index-pin test and prevents the advisory audit; the patch does not touch either the gitlink or `.gitmodules` (`pdca-reviewer-1298-work/target-state.log:1`; `pdca-reviewer-1298-work/ci.log:5049`, `pdca-reviewer-1298-work/ci.log:5068`). The frozen original-worktree log shows that same index-pin test passing, identifies the pinned RustSec commit, runs the advisory checks, and ends with all checks passed (`gate-logs/C4-ci.log:5048`, `gate-logs/C4-ci.log:5489`, `gate-logs/C4-ci.log:6244`). C4 therefore uses the frozen complete-CI evidence alongside the independent targeted results, without attributing the snapshot failure to this patch.

| Gate evidence | Verdict | Basis |
|---------------|---------|-------|
| C4-ci | PASS | Frozen full run passes; independent rerun passes formatting, lint/build, docs, repository guards, conformance, and the new regression properties, subject to the missing-gitlink caveat above (`gate-logs/C4-ci.log:6244`; `pdca-reviewer-1298-work/ci.log:24`, `pdca-reviewer-1298-work/ci.log:5069`, `pdca-reviewer-1298-work/ci.log:5659`). |
| C4-verify | PASS | Independently reproduced five red tests followed by five green tests (`pdca-reviewer-1298-work/red.log:55`; `pdca-reviewer-1298-work/green-restored.log:15`). |
| C4-diff-cov | PASS | The instance-scoped wrapper is outside this target; its readable frozen log reports 38/38 instrumentable changed lines executed, with 88 other changed lines unscored (`gate-logs/C4-diff-cov.log:1319`, `gate-logs/C4-diff-cov.log:1332`). |
| C5-mutants | N/A | Scheduled for the settled round and not executed in this bundle; no mutation result is claimed (`check-gates.json`, row `C5-mutants`). |
| T4-batch-review | PASS | The frozen three-pass review reports no findings and zero blocking items (`gate-logs/T4-batch-review.log:10`). |
| T4-contribution | N/A | Contribution artifacts are intentionally drafted later; their substantive audit must rerun at publish (`gate-logs/T4-contribution.log:10`). |
| host-tikv | PASS | Both feature-enabled Clippy commands independently compile successfully, including server selection arms (`pdca-reviewer-1298-work/tikv.log:224`, `pdca-reviewer-1298-work/tikv.log:409`). |

The declared external prerequisites are satisfied for the scoped regression: the tests compile and run with production GC and a real redb adapter, and the same fixture exhibits the forbidden failure on the base (`brief.md:91`; `target/crates/custodian/tests/gc_revoked_lease_sweep.rs:185`; `pdca-reviewer-1298-work/red.log:27`). The new condition checks ledger state rather than probing an optional capability, so the C5 capability-probe smell-test does not trigger. The preserved ordinary-lease fragment behavior and fragment-free GC retirement remain settled under #1302 and #1301. Tier-1/Tier-2 campaigns are outside this bounded, currently test-invoked sweep change; existing nightly custodian coverage remains useful, but no new live-service prerequisite is needed for its stated acceptance criteria.

<!-- pdca:leaf-complete -->

### Advisory — adversary

# Adversarial review: issue 1298

**I could not refute the fix.** I re-ran the proof in a scratch copy of the target and found no input that breaks the patch. There are no NEEDS-HUMAN items. Two paths are correct but untested; they are listed below as notes.

## Untested paths (the code is right; not worth a round on their own)

Each variant below breaks a behaviour the sweep's doc comment promises. Each still passes the new test file, the `wyrd-core` unit tests and the six core test files that call the sweep. I did not run these two variants under DST or in the `server` tests. The brief's criterion asks for neither case, so I have not tagged them for a rebuild.

- `crates/core/src/write.rs:973-978`: **no test has a conflict in one batch with another batch after it.** I added a `break` after the lone retries, so a sweep that meets one changed entry drops every later batch and still answers `Ok`. All tests passed. Leg (d) (`crates/custodian/tests/gc_revoked_lease_sweep.rs:338`) has three leases in one batch, and leg (e) (`:389`) has no conflict. The patch itself is correct here: with 501 expired leases and three renewed in the gap, across the first two batches, it deleted and reported the other 498 and left the three. `C5-mutants` is still pending.
- `crates/core/src/write.rs:974`: **no test has a store error on a lone retry.** I changed that `await?` to treat an error as "not deleted", so the sweep answers `Ok` over a store fault. All tests passed. `gc_revoked_lease_sweep.rs:406-411` fails only a whole-batch commit. The patch itself is correct here: a fault on the second lone retry ended the call with that fault.

## What I tried, and could not refute

- **Red to green.** Green on the patch (5 of 5) and red on the base (0 of 5), both re-run by me. The test drives the production `reconcile_step` and `sweep_expired_leases` over a real redb store, not a copy.
- **The base failure is the reported one.** On the base, leg (a) (`gc_revoked_lease_sweep.rs:301`) stops at its first assertion, so the gate log never shows stranded fragments. I wrote a probe that ignores the sweep's answer: on the base all 3 fragments are still on disk two GC passes later, and on the patch none are.
- **Partial fixes are caught.** Each of these turns at least one new test red:
  - deleting by key alone (`write.rs:999`)
  - dropping the revoked check, or using `<` for `<=` (`write.rs:959`)
  - dropping the lone retries (`write.rs:973`)
  - doubling the batch size
  - dropping the key-spelling check (`write.rs:1014`)
- **The seeded leg.** Both DST tests pass with 500 seeds; the gate uses 50. The plain key-only partial fix goes red there for a side reason: the simulated store refuses its unconditional commit after a lost lock race (`crates/dst/tests/custodian.rs:8946`). So I gave that partial fix an unrelated precondition. It then failed on the intended assertion, that the sweep took the entry GC wrote (`:8966`). The leg does test the property.
- **Backends.** The sweep's batches always carry a precondition. On TiKV and FoundationDB a lost race is therefore a `Conflict` that the sweep retries, not an error (`crates/metadata-tikv/src/lib.rs:1371`, `crates/metadata-fdb/src/lib.rs:1482`). This is from reading the code; I ran no live cluster.
- **An ordinary lease with expiry 0.** The sweep would now leave one in place for good. The write path's leases are stamped clock plus TTL (`crates/core/src/write.rs:728`, `:762`), so a zero needs both to be zero. The only zero I found written under `pending:` in production is GC's revocation (`crates/custodian/src/gc.rs:2044`).
- **Earlier rounds' findings.** All are closed: the doc comment no longer promises an order, and the misspelled-key test (`gc_revoked_lease_sweep.rs:432`) covers expired, live and revoked entries.

<!-- pdca:leaf-complete -->

### Advisory — code-review

- No findings on either lens: no introduced correctness bugs or actionable reuse, simplification, or efficiency issues found. Reviewed the shared revoked marker (`crates/core/src/metadata/pending.rs:15`), conditional deletion and bounded conflict fallback (`crates/core/src/write.rs:944`), regression fixtures (`crates/custodian/tests/gc_revoked_lease_sweep.rs:301`), and seeded race assertions (`crates/dst/tests/custodian.rs:8894`).

Validation used the frozen gate evidence: CI passed, all five regression tests passed with the patch and failed on the base, and both new DST race tests passed. No builds were rerun; the target was only read.

<!-- pdca:leaf-complete -->

### Advisory — security-review

Assets: chunk fragments, metadata/pending leases, and the commit point (§14.1). Boundaries: zonal metadata and custodian maintenance, with indirect effects on D-server reclamation (§14.2).

- **No security findings in this diff.** The sweep strengthens the ledger discipline behind §14.5 **Torn write / half-commit observable** and **Premature GC**: revoked entries are retained (`crates/core/src/write.rs:959`), and every delete—including conflict fallback—requires the exact bytes read (`crates/core/src/write.rs:973`, `crates/core/src/write.rs:999`). The shared revocation constant remains zero (`crates/core/src/metadata/pending.rs:15`); GC fencing, grace and clock rules are unchanged. Batches are bounded and store errors propagate (`crates/core/src/write.rs:908`, `crates/core/src/write.rs:969`). Malformed keys and values remain untouched and are reported (`crates/core/src/write.rs:979`, `crates/core/src/write.rs:1011`). No new disclosure, dependency, or trust boundary was identified.
- **No missing abuse-case test identified for the changed defence (§14.6–§14.7).** Tests assert retention through repeated sweeps, preservation of concurrently revoked/renewed entries, and eventual fragment reclamation (`crates/custodian/tests/gc_revoked_lease_sweep.rs:301`, `crates/custodian/tests/gc_revoked_lease_sweep.rs:338`). Seeded DST asserts preservation after committed revocation and verifies all three race outcomes are reached (`crates/dst/tests/custodian.rs:8964`, `crates/dst/tests/custodian.rs:9001`). The existing runtime description already requires retaining revoked entries until their fragments are gone (`docs/design/architecture/06-runtime-view.md:22`), so no threat-model update is needed.

Reading-only review. Frozen `gate-logs/C4-verify.log` records all five regression tests green with the fix and red without it; `gate-logs/C4-ci.log` records the new DST tests and existing premature-GC protections passing. No builds or tests were run for this review.

<!-- pdca:leaf-complete -->

### Finding triage — shadow mode, does not route (docs/finding-triage.md)

**Would:** stop-for-human — 1 HUMAN finding\(s\).  
**Today's rule (auto-iterate, as `pdca flow` applies it) decides:** rebuild.  
**Success criterion met (model's view):** yes.

| Type | Prio | Finding | Where | Source |
|---|---|---|---|---|
| IMPL | P3 | No test covers a conflict in one batch followed by a later batch; a sweep that stops after the lone retries would still pass every test. | crates/core/src/write.rs:973-978 | advisory adversary |
| IMPL | P3 | No test covers a store error during a lone per-entry retry; a variant that treats that error as 'not deleted' and answers Ok passes every test. | crates/core/src/write.rs:974 | advisory adversary |
| HUMAN | P3 | Prior-art clearance for the affected paths, including merged history and closed or rejected work, cannot be independently confirmed from the supplied target. | brief.md:104 | reviewer \(check-review T4 Contribution NEEDS-HUMAN\) |

Proposed follow-up issues (IMPL P3):

* Test sweep\_expired\_leases with a conflict in an early batch followed by later batches
* Test that a store error on a lone conflict retry ends sweep\_expired\_leases with Err

Notes: All gating gates pass: xtask ci, T4 batch review \(0 blocking\) and the tikv feature build. Red-to-green was reproduced independently, 5/5 red on the base and 5/5 green with the patch, and diff coverage is 100%. C5 mutants is pending and T4-contribution is deferred to publish, so neither is listed. The §6 \[human\] item about revocation landing between the sweep's read and its delete looks already resolved, so I did not re-list it. The brief was revised to bring that case into scope as criterion \(d\), and the patch now deletes only when the entry still holds the exact bytes it read. The reviewer \(C5\) and the adversary both confirm this, and the seeded DST leg covers it. The human can tick it at sign-off. The reviewer's local CI rerun failed only because the synthetic target lacks the .github/advisory-db gitlink; the frozen full-CI log passes. Production does not call the sweep yet, so the human's fitness-to-purpose decision still stands.

## 6. NEEDS-HUMAN — items the human must clear before sign-off
- [ ] T4 Contribution — Confirm affected-path prior-art clearance across merged history and closed/rejected work — the brief records a search, but the supplied target has only a synthetic base commit and no search-result evidence to independently settle it (`brief.md:104`; `pdca-reviewer-1298-work/source-audit.log:7`).
- [ ] Validation — fitness-to-purpose — Decide whether protecting this currently test-invoked sweep satisfies the intended product outcome — source inspection confirms that production has no caller, while the automated evidence establishes the specified retention behavior (`brief.md:45`; `pdca-reviewer-1298-work/source-audit.log:10`).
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
- Iteration delta (if iterating): Auto-iterate (round 3): rebuilding for the implementation-level findings — T4 Contribution — Confirm affected-path prior-art clearance across merged history and closed/rejected work — the brief records a search, but the supplied target has only a synthetic base commit and no search-result evidence to independently settle it (`brief.md:104`; `pdca-reviewer-1298-work/source-audit.log:7`).. Deferred, not addressed here: 1 finding(s) that need human judgment, held in deferred-findings.json for the human at handover — not build work
- By / date: auto-iterate / 2026-12-24

## 10. Act candidates (hints for the next Act review)
- Plan advisory: 1 finding(s); brief revised: yes (plan-advisory-*.md)
- (empty is the common case)
