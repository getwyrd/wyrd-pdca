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
- C4 diff coverage: changed lines executed by the patch's tests: pass — diff coverage 100.0% — 37 of 37 instrumentable changed lines executed (floor 80%); 37 of 122 changed lines were instrume
- C5 surviving mutants on the bundle diff (cargo mutants --in-diff): pending — deferred to the settled round (rounds = "settled")

## 4. Conformance (Check — stack)
- T1 Structure: none — (no gate configured)
- T2 Shape: none — (no gate configured)
- T3 Runtime: none — (no gate configured)
- T4 batched multi-pass rubric review (3x codex, union, triaged): pass — review-branch: 0 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_1298/review-
- T4 contribution artifacts complete (user-impact opener + tracker id in both): deferred — pr-description.md not drafted yet — the substantive T4 audit of the contribution artifacts runs at publish
- T4 tikv feature compiles (crate + server selection arms): pass —     Finished `dev` profile [unoptimized + debuginfo] target(s) in 14.82s
- T5 Judgment: none — reviewer + human sign-off
- T5 judgment: → see §5.

## 5. Advisory review (artifact-only, decorrelated)
Reviewer ran without build-notes.md. Summary:

Review #1298: preserve revoked or concurrently changed pending leases during the expired-lease sweep — no implementation defect found; fitness-to-purpose remains for human sign-off.

| Item | Verdict | Basis |
|------|---------|-------|
| C1 Spec | PASS | The retention invariant and criteria (a)–(e) specify observable preservation, eventual GC completion, ordinary expiry, concurrent changes and bounded commits; they agree with the existing architecture rule (`brief.md:13`; `docs/design/architecture/06-runtime-view.md:22`). |
| C2 Reproduction (red pre-fix) | PASS | Independently stashing the tracked patch while retaining its new test reproduced all five assertion failures, including revoked-entry deletion and loss of concurrent updates (`pdca-reviewer-1298-work/red.log:197`; `crates/custodian/tests/gc_revoked_lease_sweep.rs:278`). |
| C3 Change | PASS | The change enforces the specified deletion authority without changing the stored revocation value or GC policy; target base and patched blob IDs match the supplied diff (`crates/core/src/write.rs:924`; `crates/core/src/write.rs:976`; `pdca-reviewer-1298-work/source-audit.log:8`). |
| C4 Verification (red→green) | PASS | Restoring the patch independently turns all five regressions green; both simulation properties also pass with 50 seeds, while the frozen full-CI log reports completion (`pdca-reviewer-1298-work/green.log:15`; `pdca-reviewer-1298-work/dst.log:262`; `gate-logs/C4-ci.log:6244`). |
| C5 Causal adequacy | PASS | Both causes are addressed: revoked records are ineligible and stale observations cannot authorize deletion; real GC revocation and writer renewal preserve exact bytes while an unaffected lease is reclaimed (`crates/core/src/write.rs:924`; `crates/core/src/write.rs:976`; `crates/custodian/tests/gc_revoked_lease_sweep.rs:306`). |
| T1 Structure | PASS | GC and the sweep share one revocation definition within the existing dependency direction; the sweep stays on the metadata trait and introduces no clock source or shared mutable global (`crates/core/src/metadata/pending.rs:14`; `crates/custodian/src/gc.rs:134`; `pdca-reviewer-1298-work/statics.log:6`). |
| T2 Shape | PASS | Stored-byte compatibility is preserved, malformed keys are surfaced instead of deleted, and the result contract now agrees with unspecified scan ordering (`crates/custodian/tests/gc_revoked_lease_sweep.rs:159`; `crates/core/src/write.rs:931`; `crates/core/src/write.rs:1008`; `crates/traits/src/lib.rs:1442`). |
| T3 Runtime | PASS | Conditional commits obey the operation bound, conflict fallback is finite, and store errors stop later commits without undoing completed work; the independent batch and fault tests pass (`crates/core/src/write.rs:907`; `crates/core/src/write.rs:985`; `crates/custodian/tests/gc_revoked_lease_sweep.rs:341`; `crates/custodian/tests/gc_revoked_lease_sweep.rs:361`). |
| T4 Contribution | PASS | Independent affected-path merged-history and closed/unmerged PR searches found no earlier equivalent fix; the frozen multi-pass review reports no findings, and the contribution-artifact subgate is N/A until publish (`pdca-reviewer-1298-work/prior-art.log:2`; `gate-logs/T4-batch-review.log:10`; `gate-logs/T4-contribution.log:10`). |
| T5 Judgment | PASS | Earlier key-handling and ordering concerns are resolved: malformed expired, live and revoked entries are exercised, ordering is explicitly unspecified, and the simulation asserts all three relevant race orders are reached (`crates/custodian/tests/gc_revoked_lease_sweep.rs:383`; `crates/core/src/write.rs:931`; `crates/dst/tests/custodian.rs:8977`). |
| Validation — fitness-to-purpose | NEEDS-HUMAN | Accept the demonstrated preservation and eventual-reclamation behavior as sufficient for #1298 — the sweep currently has only test callers, so the benefit protects its future use (`brief.md:45`; `crates/custodian/tests/gc_revoked_lease_sweep.rs:277`; `crates/custodian/tests/gc_revoked_lease_sweep.rs:288`). |

Source citations beginning `crates/` or `docs/` are relative to `$PDCA_TARGET`; evidence paths are relative to this report. All five affected files match the patch's blob IDs. The tracked diff hash is identical before and after the red/green run, and no stash remains (`pdca-reviewer-1298-work/source-audit.log:8`). There is no stale-target caveat.

Independent verification passed: the five regression tests, both lease-sweep simulation properties with `RUSTFLAGS="--cfg madsim" MADSIM_TEST_NUM=50`, formatting, typos, documentation lint, repository guards, the statics scanner, conformance vectors, and all-target clippy for core and custodian. Commands and exit codes are retained in `pdca-reviewer-1298-work/*.log`. The local `ci-dry-run` covers repository guards; full-workspace CI is adjudicated from the frozen log below. The tests exercise production GC and sweep code over real redb and filesystem fragment stores. The retirement-row hold permits the original failure, as the independent red run demonstrates; no external dependency was substituted or left unsatisfied (`crates/custodian/tests/gc_revoked_lease_sweep.rs:61`; `crates/custodian/src/gc.rs:2125`).

| Gate evidence | Verdict | Basis |
|---------------|---------|-------|
| C4-ci | PASS | Frozen output shows format, clippy, build, tests, dependency checks and simulation completing successfully; full workspace CI was not independently repeated (`gate-logs/C4-ci.log:6244`). |
| C4-verify | PASS | Frozen five-test red→green agrees with the independent stash/restore run (`gate-logs/C4-verify.log:14`; `gate-logs/C4-verify.log:63`). |
| C4-diff-cov | PASS | Frozen measurement covers 37/37 instrumentable changed lines; 85 other changed lines are unscored, so this is execution coverage rather than proof of every behavior (`gate-logs/C4-diff-cov.log:1332`). |
| C5-mutants | N/A | This row is pending for the settled round; no mutation result is asserted or inferred (`check-gates.json:70`). |
| T4-batch-review | PASS | Frozen output records three clean review passes and zero blocking findings (`gate-logs/T4-batch-review.log:10`). |
| T4-contribution | N/A | Contribution artifacts are intentionally absent during Check; the substantive audit must rerun at publish (`gate-logs/T4-contribution.log:10`). |
| host-tikv | PASS | Frozen output shows both requested feature-enabled clippy invocations completing; this establishes compilation, not a live TiKV deployment exercise (`gate-logs/host-tikv.log:2`; `gate-logs/host-tikv.log:213`). |

Prior-art clearance is independently supported by GitHub histories for all five affected paths and closed/unmerged PR searches using those same paths. The relevant predecessors are [GC revocation, PR #1291](https://github.com/getwyrd/wyrd/pull/1291) and [oversized-value handling, PR #1293](https://github.com/getwyrd/wyrd/pull/1293). The unmerged path match, [PR #647](https://github.com/getwyrd/wyrd/pull/647), concerns segmented chunk maps. No open PR matched `sweep_expired_leases`; query results are retained in `pdca-reviewer-1298-work/prior-art.log:1`.

The runtime selection checks address invalid deletion authority directly; the capability-probe/load-time symptom-guard trigger does not apply. Existing deferrals #1301 and #1302 remain settled and are not raised again. Tier-1 disk-fault and Tier-2 kill/reconstruction campaigns need no additional run for this metadata-only sweep repair; the fragment-deletion algorithm is unchanged. No visual or manual reproduction remains outstanding.

<!-- pdca:leaf-complete -->

### Advisory — adversary

# Adversarial review: issue 1298, lease-sweep-keeps-revoked-entries

**Verdict:** I could not refute the fix. I found no input that makes the shipped sweep delete a
revoked or changed entry. I did find two properties the patch documents that no test pins. Both are
small test additions; the production code is right in both cases.

All runs were in a scratch copy of the target, never in the target itself.

## Findings

- NEEDS-HUMAN [impl] — `crates/core/src/write.rs:985-999`, tests at
  `crates/custodian/tests/gc_revoked_lease_sweep.rs:295` and `:340`: **no test covers a lost commit
  in a sweep that needs several commits.** The doc comment (`write.rs:943-944`) and the brief's Scope
  both say a changed entry "costs only itself" and every other expired lease of the call is still
  deleted and reported. Leg (d) has three leases, so one batch. Leg (e) has 501 leases and no
  conflict. The two are never combined. Failing case: I added `break;` after the lone-retry loop, so
  the sweep stops at the first batch that loses, leaves every later expired lease in place, and still
  answers `Ok`. All 5 tests in this file, the whole `wyrd-core` suite and both new DST legs (50
  seeds) stayed green. Fix: renew or revoke one lease of the first batch in the read-to-commit gap of
  the large sweep, then assert that every other lease is gone and reported.
- NEEDS-HUMAN [impl] — `crates/core/src/write.rs:919-924` and `:971`: **"the raw bytes the sweep read,
  never a re-encoding of them" is not tested.** Every ordinary lease in the new tests is written with
  `metadata::encode`, so its raw bytes and its re-encoding are identical. The decoder accepts other
  spellings on purpose, for a mixed-version fleet (`crates/core/src/metadata/pending.rs:48`). Failing
  case: I made `:971` keep `metadata::encode(&entry)` instead of `read`. The 5 tests and the whole
  `wyrd-core` suite stayed green. An expired `{"lease_expiry_millis":100,"written_by":"a later
  build"}` was then never swept and never reported, because its commit always answers `Conflict` and
  the sweep treats that as no fault. The shipped code sweeps it correctly. Fix: add one expired lease
  in such a spelling to a leg. This is the rubric's *Serialization identity* class, and it can go in
  the same change as the finding above.

## Attempted, could not refute

- **The red→green evidence holds.** The 5 tests pass in my copy with the fix. I did not re-run the
  base leg; `gate-logs/C4-verify.log` shows all 5 red there, each on its own property and none on a
  compile error. The tests call the production `reconcile_step` and `sweep_expired_leases`, not
  copies.
- **The partial fix is caught.** I kept the skip of revoked entries and removed the precondition
  (`write.rs:924`). Leg (d) went red, and so did both DST legs, one of them on the order
  `[SweepRead, Revoked, Swept]`. This confirms the brief's falsifiability claim without
  `build-notes.md`.
- **The DST legs are not flaky on the seeds I tried.** I looked for a schedule where both sides lose
  the lease ("nobody had it", `crates/dst/tests/custodian.rs:8863`) or where
  `prop_lease_sweep_reaches_every_order` (`:8975`) misses an order. 2,000 seeds and then 40,000 more
  all passed. `gate-logs/C4-ci.log` also shows both legs run and green under the gate's 50 seeds.
- **Spurious `Conflict`.** A lock held by another transaction can answer `Conflict` for an entry that
  did not change, and the sweep then leaves it without a report. It would have to hit both the whole
  batch and the lone retry, a later sweep takes the entry, and GC's own `revoke_expired_leases`
  behaves the same way. Not a defect of this diff.
- **Revoked spelling, malformed keys and result order.** A revoked entry in a non-canonical spelling
  is still recognised and left. Misspelled keys are now tested expired, live and revoked. The doc
  comment says "in no particular order" (`write.rs:931`).
- **Not raised.** The brief defers the fragments of ordinary expired leases (#1302) and revoked
  entries GC never retires (#1301). I treated both as settled.

## Limits of the evidence

- `C5-mutants` is still pending in `check-gates.json`, so nothing there speaks to mutation strength
  yet. The two mutants above are hand-written; do not assume the C5 sweep will generate either one.

<!-- pdca:leaf-complete -->

### Advisory — code-review

No findings. The diff is clean under both advisory lenses: introduced correctness bugs and actionable reuse, simplification, or efficiency issues.

Reviewed the shared revocation constant (`crates/core/src/metadata/pending.rs:14`, `crates/custodian/src/gc.rs:134`), conditional deletion and bounded conflict fallback (`crates/core/src/write.rs:962`), regression tests (`crates/custodian/tests/gc_revoked_lease_sweep.rs:260`), and seeded race coverage (`crates/dst/tests/custodian.rs:8768`) against the read-only target source.

Frozen gate evidence confirms all five regression tests fail on the base and pass with the patch, both added DST tests pass, and CI passes. No tests were rerun for this advisory review.

<!-- pdca:leaf-complete -->

### Advisory — security-review

Assets: pending-lease metadata, the atomic commit point, and bulk fragments; boundaries: zonal metadata/coordination and custodian reclamation authority over D-server storage (§14.1–§14.2).

- No security findings: the diff strengthens the ledger discipline behind §14.5 “Torn write / half-commit observable” and “Premature GC.” Deletes require the exact bytes read (`crates/core/src/write.rs:924`), revoked entries remain untouched (`crates/core/src/write.rs:976`), and conflicts retain those preconditions on individual retries (`crates/core/src/write.rs:993`). Store errors propagate; malformed entries remain in place and are reported. The shared zero sentinel preserves GC's existing meaning (`crates/core/src/metadata/pending.rs:14`); no threat-model update is needed.
- Abuse-case coverage supports §14.6–§14.7: the production-path regression preserves revoked and concurrently renewed entries (`crates/custodian/tests/gc_revoked_lease_sweep.rs:295`), while seeded DST checks retention, eventual fragment reclamation, and all three relevant race orders (`crates/dst/tests/custodian.rs:8936`, `crates/dst/tests/custodian.rs:8975`). Frozen `C4-verify.log` records all five regression tests failing before the fix and passing afterward; `C4-ci.log` records both new DST properties and the existing GC safety properties passing. No missing abuse-case test identified for this diff.

Reading-only advisory review against the target's threat model, SECURITY.md, and relevant ADRs. No builds or tests were run. Existing deferrals #1301 and #1302 are not reopened.
<!-- pdca:leaf-complete -->

### Finding triage — shadow mode, does not route (docs/finding-triage.md)

**Would:** rebuild — 2 IMPL P0-P2 finding\(s\).  
**Today's rule (auto-iterate, as `pdca flow` applies it) decides:** rebuild.  
**Success criterion met (model's view):** yes.

| Type | Prio | Finding | Where | Source |
|---|---|---|---|---|
| IMPL | P2 | No test combines a lost commit with a sweep that needs several commits, so a regression that stops after the first losing batch and still answers Ok goes undetected. | crates/core/src/write.rs:985-999 \(tests at crates/custodian/tests/gc\_revoked\_lease\_sweep.rs:295, :340\) | check-advisory-adversary |
| IMPL | P2 | No test checks that the sweep's delete precondition uses the raw bytes it read rather than a re-encoding, so a non-canonical spelling of an expired lease is never exercised. | crates/core/src/write.rs:919-924, :971 | check-advisory-adversary |

Notes: All gating gates pass, and the reviewer, code and security advisories found nothing. C5 mutants is pending and T4-contribution is deferred to publish, so neither is a finding. Both open items are small test additions on production code the adversary confirmed correct, and they can go in one change: add a conflicting entry to the large leg \(e\)-style sweep, and add an expired lease in a non-canonical spelling. The §6 \[human\] item about revocation landing between the sweep's read and its delete was the plan-review finding. The brief has since been revised to cover it \(invariant, criterion \(d\), Scope\), and the patch closes it with per-entry byte preconditions. Leg \(d\) and the seeded DST race verify this, and that leg went red against the partial fix. The human can tick it as resolved rather than treat it as still open. This is the fourth auto-iteration \(auto\_iters=3\), so the max\_auto\_iters backstop may apply.

## 6. NEEDS-HUMAN — items the human must clear before sign-off
- [ ] Validation — fitness-to-purpose — Accept the demonstrated preservation and eventual-reclamation behavior as sufficient for #1298 — the sweep currently has only test callers, so the benefit protects its future use (`brief.md:45`; `crates/custodian/tests/gc_revoked_lease_sweep.rs:277`; `crates/custodian/tests/gc_revoked_lease_sweep.rs:288`).
- [ ] `crates/core/src/write.rs:985-999`, tests at `crates/custodian/tests/gc_revoked_lease_sweep.rs:295` and `:340`: **no test covers a lost commit in a sweep that needs several commits.** The doc comment (`write.rs:943-944`) and the brief's Scope both say a changed entry "costs only itself" and every other expired lease of the call is still deleted and reported. Leg (d) has three leases, so one batch. Leg (e) has 501 leases and no conflict. The two are never combined. Failing case: I added `break;` after the lone-retry loop, so the sweep stops at the first batch that loses, leaves every later expired lease in place, and still answers `Ok`. All 5 tests in this file, the whole `wyrd-core` suite and both new DST legs (50 seeds) stayed green. Fix: renew or revoke one lease of the first batch in the read-to-commit gap of the large sweep, then assert that every other lease is gone and reported.
- [ ] `crates/core/src/write.rs:919-924` and `:971`: **"the raw bytes the sweep read, never a re-encoding of them" is not tested.** Every ordinary lease in the new tests is written with `metadata::encode`, so its raw bytes and its re-encoding are identical. The decoder accepts other spellings on purpose, for a mixed-version fleet (`crates/core/src/metadata/pending.rs:48`). Failing case: I made `:971` keep `metadata::encode(&entry)` instead of `read`. The 5 tests and the whole `wyrd-core` suite stayed green. An expired `{"lease_expiry_millis":100,"written_by":"a later build"}` was then never swept and never reported, because its commit always answers `Conflict` and the sweep treats that as no fault. The shipped code sweeps it correctly. Fix: add one expired lease in such a spelling to a leg. This is the rubric's *Serialization identity* class, and it can go in the same change as the finding above.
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
- Iteration delta (if iterating): Auto-iterate (round 4): rebuilding for the implementation-level findings — `crates/core/src/write.rs:985-999`, tests at `crates/custodian/tests/gc_revoked_lease_sweep.rs:295` and `:340`: **no test covers a lost commit in a sweep that needs several commits.** The doc comment (`write.rs:943-944`) and the brief's Scope both say a changed entry "costs only itself" and every other expired lease of the call is still deleted and reported. Leg (d) has three leases, so one batch. Leg (e) has 501 leases and no conflict. The two are never combined. Failing case: I added `break;` after the lone-retry loop, so the sweep stops at the first batch that loses, leaves every later expired lease in place, and still answers `Ok`. All 5 tests in this file, the whole `wyrd-core` suite and both new DST legs (50 seeds) stayed green. Fix: renew or revoke one lease of the first batch in the read-to-commit gap of the large sweep, then assert that every other lease is gone and reported.; `crates/core/src/write.rs:919-924` and `:971`: **"the raw bytes the sweep read, never a re-encoding of them" is not tested.** Every ordinary lease in the new tests is written with `metadata::encode`, so its raw bytes and its re-encoding are identical. The decoder accepts other spellings on purpose, for a mixed-version fleet (`crates/core/src/metadata/pending.rs:48`). Failing case: I made `:971` keep `metadata::encode(&entry)` instead of `read`. The 5 tests and the whole `wyrd-core` suite stayed green. An expired `{"lease_expiry_millis":100,"written_by":"a later build"}` was then never swept and never reported, because its commit always answers `Conflict` and the sweep treats that as no fault. The shipped code sweeps it correctly. Fix: add one expired lease in such a spelling to a leg. This is the rubric's *Serialization identity* class, and it can go in the same change as the finding above.. Deferred, not addressed here: 1 finding(s) that need human judgment, held in deferred-findings.json for the human at handover — not build work
- By / date: auto-iterate / 2026-12-24

## 10. Act candidates (hints for the next Act review)
- Plan advisory: 1 finding(s); brief revised: yes (plan-advisory-*.md)
- (empty is the common case)
