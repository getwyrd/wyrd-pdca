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
- C4 per-fix red->green: this patch's test red pre-fix, green post-fix: pass — run-verify.sh: PASS — red without the fix, green with it (4 test(s) ran red).
- C4 diff coverage: changed lines executed by the patch's tests: pass — diff coverage 100.0% — 37 of 37 instrumentable changed lines executed (floor 80%); 37 of 121 changed lines were instrume
- C5 surviving mutants on the bundle diff (cargo mutants --in-diff): pending — deferred to the settled round (rounds = "settled")

## 4. Conformance (Check — stack)
- T1 Structure: none — (no gate configured)
- T2 Shape: none — (no gate configured)
- T3 Runtime: none — (no gate configured)
- T4 batched multi-pass rubric review (3x codex, union, triaged): pass — review-branch: 0 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_1298/review-
- T4 contribution artifacts complete (user-impact opener + tracker id in both): deferred — pr-description.md not drafted yet — the substantive T4 audit of the contribution artifacts runs at publish
- T4 tikv feature compiles (crate + server selection arms): pass —     Finished `dev` profile [unoptimized + debuginfo] target(s) in 14.50s
- T5 Judgment: none — reviewer + human sign-off
- T5 judgment: → see §5.

## 5. Advisory review (artifact-only, decorrelated)
Reviewer ran without build-notes.md. Summary:

The #1298 fix preserves revoked and concurrently changed pending leases so the sweep cannot erase GC's reclamation evidence; no implementation defect was found, with human fitness sign-off and a local target-state caveat remaining.

| Item | Verdict | Basis |
|------|---------|-------|
| C1 Spec | PASS | The acceptance contract distinguishes GC-owned records, ordinary expiry, concurrent changes and bounded commits, and matches the existing reclamation invariant (`brief.md:11`; `docs/design/architecture/06-runtime-view.md:22`). |
| C2 Reproduction (red pre-fix) | PASS | Independently stashing the production fix while retaining its tests compiled successfully and failed all four regressions for the expected behavioral reasons (`review-red.log:7`; `review-red.log:16`; `review-red.log:31`). |
| C3 Change | PASS | The five-file patch stays within the agreed ownership contract; GC policy, expiry-zero representation and production activation remain unchanged (`crates/core/src/metadata/pending.rs:15`; `crates/custodian/src/gc.rs:2042`; `crates/core/src/write.rs:942`). |
| C4 Verification (red→green) | PASS | Restoring the fix independently passed all four regressions; frozen full CI passes, while the local full-CI rerun has the missing-gitlink caveat documented below (`review-restored-green.log:12`; `gate-logs/C4-ci.log:6243`; `review-ci.log:4972`). |
| C5 Causal adequacy | PASS | Reclamation evidence survives both existing revocations and intervening revocations/renewals, unrelated expired leases progress, and GC subsequently removes fragments before their entry (`crates/custodian/tests/gc_revoked_lease_sweep.rs:377`; `crates/custodian/tests/gc_revoked_lease_sweep.rs:414`; `crates/custodian/tests/gc_revoked_lease_sweep.rs:337`). |
| T1 Structure | PASS | The common lease-state definition belongs in core without reversing the custodian dependency, and both consumers use it (`crates/core/src/metadata/pending.rs:127`; `crates/core/src/write.rs:978`; `crates/custodian/src/gc.rs:2101`). |
| T2 Shape | PASS | Exact stored bytes remain the comparison identity and malformed values still surface through the existing explicit error channel; no encoding migration is required (`crates/core/src/write.rs:924`; `crates/core/src/write.rs:973`; `crates/core/src/write.rs:1004`). |
| T3 Runtime | PASS | The 501-lease and injected-fault tests establish bounded commits and retained earlier progress; seeded simulation also exercises every contested ordering (`crates/custodian/tests/gc_revoked_lease_sweep.rs:427`; `crates/custodian/tests/gc_revoked_lease_sweep.rs:448`; `crates/dst/tests/custodian.rs:9013`; `review-ci.log:5571`). |
| T4 Contribution | N/A | Commit/PR contribution artifacts are intentionally drafted after Check; their substantive audit is owed to the mandatory publish rerun (`gate-logs/T4-contribution.log:10`). |
| T5 Judgment | PASS | Independent affected-path searches covered merged history and closed/unmerged work without finding a competing revoked-sweep fix; tracked #1301/#1302 deferrals remain settled (`review-prior-art.log:1`; `crates/core/src/write.rs:922`; `crates/core/src/write.rs:940`). |
| Validation — fitness-to-purpose | NEEDS-HUMAN | Maintainer must accept fitness for #1298's preventive scope — the sweep currently has no production caller, so passing lifecycle regressions establish correctness without establishing deployed impact (`brief.md:45`; `crates/core/src/write.rs:929`). |

Source citations resolve inside `$PDCA_TARGET`; evidence citations resolve in this review directory. The supplied patch reverse-checks cleanly against the target, and the production files were restored byte-for-byte after the red run (`review-context.log:11`). No implementation changes were made.

The independent red→green run used `cargo test --offline --locked -p wyrd-custodian --test gc_revoked_lease_sweep`. The base deleted the revoked chunk, deleted both changed leases, submitted a 501-operation commit and missed the injected second-commit failure. The restored fix passed all four tests. The held-retirement fixture therefore demonstrably exposes the forbidden behavior; its successful result does not rest on a topology incapable of reproducing the bug. The seeded `lease_sweep_never_takes_a_revoked_entry` and `lease_sweep_reaches_every_order` tests also passed locally (`review-ci.log:5547`; `review-ci.log:5571`).

The completed local `CARGO_NET_OFFLINE=true cargo xtask ci` rerun exited 1 with exactly two failed checks, both caused by the absent advisory gitlink (`review-ci.log:5700`). Its result must not be presented as green. Its synthetic base lacks `.github/advisory-db` in both HEAD and the index, and this patch does not touch that path (`review-context.log:30`). Consequently the index assertion and advisory-pin preparation fail (`review-ci.log:4972`; `review-ci.log:4990`). This is a target-state limitation, not a C4 patch defect: the frozen run actually pinned the advisory database and passed all three dependency-wall invocations (`gate-logs/C4-ci.log:5488`; `gate-logs/C4-ci.log:5511`; `gate-logs/C4-ci.log:5530`; `gate-logs/C4-ci.log:5533`). No missing external dependency underlies the four regression tests.

The remaining frozen gate evidence supports only the following claims:

| Gate | Verdict | Basis |
|------|---------|-------|
| C4-ci | PASS | Frozen full run completed successfully, including both new DST tests (`gate-logs/C4-ci.log:6090`; `gate-logs/C4-ci.log:6114`; `gate-logs/C4-ci.log:6243`); local snapshot limitation described above. |
| C4-verify | PASS | Captured four-test red→green independently reproduced (`gate-logs/C4-verify.log:14`; `gate-logs/C4-verify.log:57`; `review-restored-green.log:12`). |
| C4-diff-cov | PASS | Captured output reports 37/37 instrumentable changed lines executed; 84 other changed production lines were unscored, so this is not coverage of all 121 lines (`gate-logs/C4-diff-cov.log:1777`; `gate-logs/C4-diff-cov.log:1790`). |
| C5-mutants | N/A | Configured as pending until the settled round; no mutation result is asserted for this round (`check-gates.json:69`). |
| T4-batch-review | PASS | Captured three review passes report no findings and zero blocking results (`gate-logs/T4-batch-review.log:10`). |
| T4-contribution | N/A | Artifacts absent by design; substantive audit reruns at publish (`gate-logs/T4-contribution.log:10`). |
| host-tikv | PASS | Captured output shows both requested feature builds finishing; it demonstrates compilation, not a live TiKV deployment (`gate-logs/host-tikv.log:114`; `gate-logs/host-tikv.log:213`). |

The prior-art investigation queried all five affected file paths against merged history at the supplied base and closed PR text. It confirmed the relevant merged predecessors [#1291](https://github.com/getwyrd/wyrd/pull/1291) and [#1293](https://github.com/getwyrd/wyrd/pull/1293). The closed/unmerged result [#647](https://github.com/getwyrd/wyrd/pull/647) concerns segmented chunk maps, not this lease-sweep fix; the queries and results are preserved in `review-prior-art.log:1`.

The standing rubric's applicable checks found no new clock source, encoding change or mutable global. The C5 capability-probe smell-test does not fire: the predicate distinguishes persisted lease state. Existing architecture already specifies retention of revoked records. No additional Tier-1 disk-fault or Tier-2 kill/reconstruct campaign is warranted for this slice, which leaves production GC behavior unchanged and exercises the concurrent path in Tier 0. No `INTEGRATION.md` was supplied or found in the target (`review-context.log:29`), so no additional §4 human-only criteria are asserted as cleared.

<!-- pdca:leaf-complete -->

### Advisory — adversary

# Adversarial review: issue 1298

Verdict: the central fix was **not refuted**. One edge-case regression was found and reproduced.

## Findings

- NEEDS-HUMAN [impl] — `crates/core/src/write.rs:978-979` and `:991-1000`: **the sweep now silently deletes an expired entry whose key names no chunk, which the base kept when nothing else was swept.** The base committed only `if !reclaimed.is_empty()` (base `write.rs:941`). The patch drops that guard, pushes every expired key into the batch, and uses `parse_pending_key` only to build the answer. I ran both versions over an in-memory store at `now = 1000`:
  - Store holds only `pending:not-a-chunk` with expiry 100. Base: `Ok([])`, entry kept. Patch: `Ok([])`, **entry deleted and reported nowhere**. This contradicts the new doc at `write.rs:930-931` ("returns the chunk ids of those it deleted") and is the rubric's "never silent success, silent skip" class.
  - Store holds `pending:7` revoked (expiry 0) and `pending:07` with expiry 100. Patch: `Ok([7])` while the revoked `pending:7` is still there, so the sweep reports as reclaimed a chunk it left to GC. Criterion (a) says it must not. The base also misread this key (it answered `[7, 7]`), but it did delete both entries.
  - GC already refuses such keys: `crates/custodian/src/gc.rs:2095-2100` requires `metadata::pending_key(chunk) == key`, names the entry to an operator and leaves it in place. The sweep can delete that entry first. The same check in the sweep, with the key reported in `skipped`, would close both cases. No test covers either one.
  - Severity is low: nothing in production calls the sweep, and a writer never spells such a key. If the base had another lease to sweep in the same call, it also deleted the unparseable key silently.

- Style nit, not worth a rebuild alone: two edited comments were not re-wrapped. `crates/custodian/src/gc.rs:52` is now 166 characters and `:2056` is 109, in blocks wrapped at about 100. rustfmt does not catch this.

## Attempted to refute, could not

- **Red→green proof.** Re-run: 4 of 4 pass with the patch and 4 of 4 fail with only `write.rs` reverted. The failures are on the defect itself: `crates/custodian/tests/gc_revoked_lease_sweep.rs:377` and `:414` (revoked or renewed chunks reported as swept) and `:438` (one commit of 501 operations). The test drives the production `reconcile_step` and `sweep_expired_leases`, not a copy.
- **Fix that only skips revoked entries.** With the precondition removed from `write.rs:923-925`, criterion (d) fails, and so do both seeded legs (`crates/dst/tests/custodian.rs:9003`, `:9013`), as the brief requires. C4-verify does not show this, because it never runs the seeded legs.
- **Fix that only adds the precondition.** With `!entry.is_revoked()` removed from `write.rs:978`, both seeded legs fail.
- **Fix without the one-by-one retry.** With `write.rs:998-1002` removed, both seeded legs fail, so one contested entry costing the rest of its batch would be caught.
- **Seeded legs passing vacuously.** Both pass on the patch at 50 seeds, the count the gate uses. `:9013` asserts that all three orders are reached, including a revocation between the sweep's read and its commit.
- **Commit bound.** `SWEEP_BATCH` is 250 entries at two operations each, which equals `MAX_BATCH_OPS`. The retry sends one entry per commit.
- **One definition of "revoked".** GC writes and tests it through `metadata::REVOKED_EXPIRY_MILLIS` and `is_revoked` (`gc.rs:2044`, `:2101`), and the stored bytes are unchanged.

## Limits of this review

- C5-mutants is still `pending` in `check-gates.json`. The three hand-made mutations above are not a substitute for that sweep.
- No networked backend was run. The conflict behaviour was exercised only on in-memory stores and the simulated-TiKV model.
- **Accidental write to the target:** one of my test runs built inside `$PDCA_TARGET` after a failed `cd`, and left a gitignored `target/` build directory there. No source file changed (`git status` lists only the patch's own five files). I left the directory for the harness to dispose of.

<!-- pdca:leaf-complete -->

### Advisory — code-review

No findings. The diff is clean on both advisory lenses: introduced correctness bugs and reuse, simplification, or efficiency issues.

Reviewed the affected source in `$PDCA_TARGET`, including conditional deletion and conflict handling (`crates/core/src/write.rs:921`, `crates/core/src/write.rs:986`), the shared revocation definition (`crates/core/src/metadata/pending.rs:127`, `crates/custodian/src/gc.rs:2101`), and the regression and DST assertions (`crates/custodian/tests/gc_revoked_lease_sweep.rs:361`, `crates/dst/tests/custodian.rs:9013`). Frozen gate logs confirm CI passed, all four regression tests failed without the fix and passed with it, and both new DST tests passed. Checks were not rerun.

<!-- pdca:leaf-complete -->

### Advisory — security-review

Assets: pending-lease metadata, commit integrity, and chunk fragments; boundaries: zonal metadata (L4), custodian maintenance authority, and its control of D-server reclamation (§14.1–§14.2).

- No security findings. The patch strengthens §14.5 **Torn write / half-commit observable** and **Premature GC** orphan-ledger discipline: revoked entries survive the sweep, and every deletion requires the exact bytes read, including individual retries after a conflict (`crates/core/src/write.rs:924`, `crates/core/src/write.rs:978`, `crates/core/src/write.rs:998`). Store errors propagate, and commits are bounded.
- The shared revocation value remains zero (`crates/core/src/metadata/pending.rs:13`, `crates/custodian/src/gc.rs:2044`), preserving §14.5 **Clock skew** and **Premature GC** safeguards. GC's reference checks, reader-safe grace, fencing, and default deferral are unchanged. No new disclosure, external input surface, dependency, or threat-model wording update was identified.
- Abuse-case coverage remains substantive (§14.6–§14.7): tests assert revoked and renewed entries survive byte-for-byte, fragments are deleted before their ledger entry, and the seeded race reaches both commit orders and revocation between read and commit (`crates/custodian/tests/gc_revoked_lease_sweep.rs:337`, `crates/custodian/tests/gc_revoked_lease_sweep.rs:414`, `crates/dst/tests/custodian.rs:9013`). No missing abuse-case test identified for this change.

Reading-only review. Frozen `gate-logs/C4-verify.log` records all four regressions failing before the fix and passing afterward; `gate-logs/C4-ci.log` records passing race, grace-window, and referenced-fragment tests. No builds or tests were run during this review. Existing deferrals #1301 and #1302 remain outside this finding set.

<!-- pdca:leaf-complete -->

### Finding triage — shadow mode, does not route (docs/finding-triage.md)

**Would:** rebuild — 1 IMPL P0-P2 finding\(s\).  
**Today's rule (auto-iterate, as `pdca flow` applies it) decides:** rebuild.  
**Success criterion met (model's view):** yes.

| Type | Prio | Finding | Where | Source |
|---|---|---|---|---|
| IMPL | P2 | The sweep now deletes, unreported, an expired entry whose key is not a canonical chunk key, and can report chunk 7 as reclaimed from \`pending:07\` while the revoked \`pending:7\` stays in place. | crates/core/src/write.rs:978-979, :991-1000 | check-advisory-adversary \(also in §6 open-items as \[impl\]\) |
| IMPL | P3 | Two edited doc comments in gc.rs were not re-wrapped: line 52 is 166 characters and line 2056 is 109, in blocks wrapped at about 100. | crates/custodian/src/gc.rs:52, :2056 | check-advisory-adversary |

Proposed follow-up issues (IMPL P3):

* Re-wrap over-long doc comments in custodian gc.rs \(lines 52, 2056\)

Notes: The §6 \[human\] item about a revocation landing between the sweep's read and its delete is a plan-review finding the brief already answered: it added criterion \(d\), criterion \(e\) and the seeded leg. The patch satisfies it with per-entry byte preconditions and a one-by-one retry. Reviewers and the adversary confirmed this through red/green runs and partial-fix mutations, so the human can tick that row rather than treat it as open. The reviewer's local \`cargo xtask ci\` rerun exited 1 only because the synthetic base lacks the \`.github/advisory-db\` gitlink; the frozen C4-ci run passed. The adversary accidentally left a gitignored \`target/\` build directory in $PDCA\_TARGET, which the harness should clean up. C5 mutants are still pending for the settled round. The sweep has no production caller, so the fix is preventive.

## 6. NEEDS-HUMAN — items the human must clear before sign-off
- [ ] Validation — fitness-to-purpose — Maintainer must accept fitness for #1298's preventive scope — the sweep currently has no production caller, so passing lifecycle regressions establish correctness without establishing deployed impact (`brief.md:45`; `crates/core/src/write.rs:929`).
- [ ] `crates/core/src/write.rs:978-979` and `:991-1000`: **the sweep now silently deletes an expired entry whose key names no chunk, which the base kept when nothing else was swept.** The base committed only `if !reclaimed.is_empty()` (base `write.rs:941`). The patch drops that guard, pushes every expired key into the batch, and uses `parse_pending_key` only to build the answer. I ran both versions over an in-memory store at `now = 1000`:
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
- Iteration delta (if iterating): Auto-iterate (round 1): rebuilding for the implementation-level findings — `crates/core/src/write.rs:978-979` and `:991-1000`: **the sweep now silently deletes an expired entry whose key names no chunk, which the base kept when nothing else was swept.** The base committed only `if !reclaimed.is_empty()` (base `write.rs:941`). The patch drops that guard, pushes every expired key into the batch, and uses `parse_pending_key` only to build the answer. I ran both versions over an in-memory store at `now = 1000`:. Deferred, not addressed here: 1 finding(s) that need human judgment, held in deferred-findings.json for the human at handover — not build work
- By / date: auto-iterate / 2026-12-24

## 10. Act candidates (hints for the next Act review)
- Plan advisory: 1 finding(s); brief revised: yes (plan-advisory-*.md)
- (empty is the common case)
