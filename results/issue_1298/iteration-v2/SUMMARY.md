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
- C4 diff coverage: changed lines executed by the patch's tests: pass — diff coverage 95.4% — 83 of 87 instrumentable changed lines executed (floor 80%); 87 of 213 changed lines were instrumen
- C5 surviving mutants on the bundle diff (cargo mutants --in-diff): pending — deferred to the settled round (rounds = "settled")

## 4. Conformance (Check — stack)
- T1 Structure: none — (no gate configured)
- T2 Shape: none — (no gate configured)
- T3 Runtime: none — (no gate configured)
- T4 batched multi-pass rubric review (3x codex, union, triaged): fail — review-branch: 2 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_1298/review-
- T4 contribution artifacts complete (user-impact opener + tracker id in both): deferred — pr-description.md not drafted yet — the substantive T4 audit of the contribution artifacts runs at publish
- T4 tikv feature compiles (crate + server selection arms): pass —     Finished `dev` profile [unoptimized + debuginfo] target(s) in 14.62s
- T5 Judgment: none — reviewer + human sign-off
- T5 judgment: → see §5.

## 5. Advisory review (artifact-only, decorrelated)
Reviewer ran without build-notes.md. Summary:

Review #1298: keep revoked and concurrently changed pending leases intact during expiry sweeps; the regression is fixed, with one result-order contract defect remaining.

| Item | Verdict | Basis |
|------|---------|-------|
| C1 Spec | PASS | The brief defines observable preservation, later fragment reclamation, renewal races and bounded commits, with explicit exclusions and no external dependency (`brief.md:13`, `brief.md:24`, `brief.md:31`, `brief.md:91`). |
| C2 Reproduction (red pre-fix) | PASS | Independently stashing the production fix while retaining the regression test produced five assertion failures, including three stranded fragments and deletion of the renewed lease (`pdca-reviewer-1298-work/red.log:19`, `pdca-reviewer-1298-work/red.log:59`; `crates/custodian/tests/gc_revoked_lease_sweep.rs:339`, `crates/custodian/tests/gc_revoked_lease_sweep.rs:431`). |
| C3 Change | PASS | The changes address the specified sweep and shared revoked representation; the previous malformed-key deletion finding is corrected and tested without changing stored bytes (`crates/core/src/metadata/pending.rs:14`, `crates/core/src/write.rs:1006`, `crates/custodian/tests/gc_revoked_lease_sweep.rs:481`). |
| C4 Verification (red→green) | PASS | Restoring the fix independently changes all five regression tests to green; focused core tests and seeded races also pass, while full CI is supported by its frozen log (`pdca-reviewer-1298-work/green.log:15`, `pdca-reviewer-1298-work/dst.log:261`, `gate-logs/C4-ci.log:6245`); the separate ordering counterexample is recorded under T5. |
| C5 Causal adequacy | PASS | Both causes are covered: already-revoked evidence survives and stale observations cannot authorize deletion after revocation or renewal; actual GC subsequently reclaims the fragments (`crates/core/src/write.rs:921`, `crates/core/src/write.rs:975`, `crates/custodian/tests/gc_revoked_lease_sweep.rs:413`). |
| T1 Structure | PASS | The shared revoked definition follows the existing dependency direction, adds no concrete backend dependency or mutable global, and leaves GC's state transition unchanged (`crates/core/src/metadata/pending.rs:129`, `crates/custodian/src/gc.rs:2101`; `pdca-reviewer-1298-work/statics.log:4`). |
| T2 Shape | PASS | Exact read bytes govern conditional deletion, canonical keys are checked, and unreadable entries remain present and explicitly reported; the stored representation is unchanged (`crates/core/src/write.rs:969`, `crates/core/src/write.rs:1000`, `crates/core/src/write.rs:1010`). |
| T3 Runtime | PASS | Independent tests cover expiry boundaries, bounded commits, progress despite conflicts and partial store failure; the two seeded tests exercise all three race orders under 50 simulation seeds (`crates/custodian/tests/gc_revoked_lease_sweep.rs:443`, `crates/dst/tests/custodian.rs:8993`; `pdca-reviewer-1298-work/dst.log:2`, `pdca-reviewer-1298-work/dst.log:258`). |
| T4 Contribution | FAIL | The frozen batch review remains unresolved: its two entries describe the same independently reproduced ordering defect; the contribution-artifact audit itself is N/A until its mandatory publish rerun (`gate-logs/T4-batch-review.log:13`, `gate-logs/T4-contribution.log:10`). |
| T5 Judgment | NEEDS-HUMAN [impl] | Reconcile the promised key ordering with conforming unordered stores — the production sweep returns `[2, 10, 1]` where its documented contract requires `[1, 10, 2]`, and the ordered fixtures conceal this case (`crates/core/src/write.rs:927`, `crates/core/src/write.rs:984`, `crates/traits/src/lib.rs:1442`; `pdca-reviewer-1298-work/ordering-probe.log:2`). |
| Validation — fitness-to-purpose | NEEDS-HUMAN | Accept the preventive scope for a sweep currently invoked only by tests — the demonstrated fix preserves revoked evidence, but does not introduce a production caller or expand GC's reclamation duties (`brief.md:45`, `crates/core/src/write.rs:937`, `crates/core/src/write.rs:919`). |

**One finding: the new key-order promise is not upheld (P2).** `MetadataStore::scan` explicitly permits arbitrary ordering (`crates/traits/src/lib.rs:1442`). `rows_under` preserves that ordering (`crates/core/src/metadata/stored_value.rs:129`, `crates/core/src/metadata/stored_value.rs:149`), and the sweep appends results in that same order (`crates/core/src/write.rs:989`, `crates/core/src/write.rs:995`). An independent wrapper over real in-memory redb reverses only `scan`; with expired chunks 1, 10 and 2, the production sweep successfully deletes every lease but returns `[2, 10, 1]`. The assertion against the new key-order contract fails. Sort by the actual key before batching and cover an unordered scan, or remove the unintended ordering promise and make the tests order-independent. This affects the result contract; it does not invalidate the revoked-entry preservation evidence. The two frozen batch-review entries are duplicates of this finding.

**The independent checks support the core fix.** All source citations above refer to the supplied `$PDCA_TARGET`; the patch reverses cleanly in check-only mode, and its original working-tree changes were restored after the red run. No stale-target caveat applies. Reviewer evidence is retained under `pdca-reviewer-1298-work/`:

- `cargo test -p wyrd-custodian --test gc_revoked_lease_sweep --offline`: five failures with the production fix stashed, then five passes after `git stash pop` (`pdca-reviewer-1298-work/red.log:59`, `pdca-reviewer-1298-work/green.log:15`).
- `cargo test -p wyrd-core --offline sweep`: five matching tests pass, including the combined conflict/batch test and both oversized-value variants (`pdca-reviewer-1298-work/core-sweep.log:84`, `pdca-reviewer-1298-work/core-sweep.log:157`, `pdca-reviewer-1298-work/core-sweep.log:206`, `pdca-reviewer-1298-work/core-sweep.log:219`).
- `RUSTFLAGS='--cfg madsim' MADSIM_TEST_NUM=50 cargo test --offline -p wyrd-dst --test custodian lease_sweep -- --nocapture`: both race tests pass (`pdca-reviewer-1298-work/dst.log:258`).
- Formatting, core/custodian all-target clippy with warnings denied, real repository guards through `ci-dry-run`, statics, conformance and docs lint pass. The dry-run executed the guards; its printed workspace cargo steps are not claimed as executed.

**Frozen gate evidence is distinguished from independent reruns.** Instance-root wrappers are absent from this bundle; their absence is not a finding. Full workspace CI, differential coverage and TiKV feature checks were assessed from their captured logs, without claiming a fresh complete rerun:

| Gate | Verdict | Evidence |
|------|---------|----------|
| C4-ci | PASS | Full captured CI ends with all checks passed (`gate-logs/C4-ci.log:6245`). |
| C4-verify | PASS | Captured five-test red→green agrees with the independent rerun (`gate-logs/C4-verify.log:71`). |
| C4-diff-cov | PASS | 83 of 87 instrumentable changed lines executed, 95.4%; 126 changed lines were unscored (`gate-logs/C4-diff-cov.log:1337`). |
| T4-batch-review | FAIL | Two reports of one ordering-contract defect, reproduced independently (`gate-logs/T4-batch-review.log:13`). |
| T4-contribution | N/A | Artifacts are intentionally drafted later; substantive contribution checking must rerun at publish (`gate-logs/T4-contribution.log:10`). |
| host-tikv | PASS | The captured crate and server feature compilations complete successfully (`gate-logs/host-tikv.log:114`, `gate-logs/host-tikv.log:213`). |
| C5-mutants | N/A | Marked pending for the settled round, not executed or claimed as passing in this round (`check-gates.json:70`). |

**Prior-art checking was refreshed by affected file path.** GitHub main-history queries returned 22 commits for `crates/core/src/write.rs`, 2 for `crates/core/src/metadata/pending.rs`, 35 for `crates/custodian/src/gc.rs`, 47 for `crates/dst/tests/custodian.rs`, and none for the new regression file. Closed-PR searches used those same full paths. In addition, the complete changed-file lists of all 28 closed, unmerged PRs returned by GitHub were intersected with the five affected paths: only [PR #647](https://github.com/getwyrd/wyrd/pull/647) (segmented maps) and [PR #336](https://github.com/getwyrd/wyrd/pull/336) (DST global-state isolation) overlap, both unrelated to this fix. The relevant merged predecessors are [PR #1291](https://github.com/getwyrd/wyrd/pull/1291) and [PR #1293](https://github.com/getwyrd/wyrd/pull/1293); no earlier implementation or rejection of this fix was found. Evidence is retained in `pdca-reviewer-1298-work/prior-art-history.json`, `pdca-reviewer-1298-work/prior-art-closed.json` and `pdca-reviewer-1298-work/prior-art-unmerged-files.json`.

The `is_revoked` check enforces a persisted-state distinction; it is not a capability probe hiding an eager initialization cause. No new clock source or unmet external build/service dependency was found. The explicit #1301 and #1302 deferrals remain settled and are not raised again. Because the sweep has no production caller and GC behavior is unchanged, additional disk-fault or kill/reconstruct campaigns are not needed to establish this patch's stated criterion.

<!-- pdca:leaf-complete -->

### Advisory — adversary

# Adversarial review: issue 1298

I could not refute the data-safety fix. I did refute one documented guarantee, and one new behaviour has no test. All runs below were in a scratch copy of the target.

## Findings

- NEEDS-HUMAN [impl] — `crates/core/src/write.rs:927`: **the doc comment promises the reclaimed ids "in key order", and the code does not deliver that.** `MetadataStore::scan` says "Order is unspecified" (`crates/traits/src/lib.rs:1442-1443`). The sweep keeps whatever order the scan returned (`write.rs:968`, `:984`). Failing case: on a store backed by a `HashMap`, the shape of the double the sweep already runs over at `crates/core/tests/mutation_regressions.rs:34` and `:244`, six leases expired at `now` came back as `[2, 6, 1, 4, 3, 5]`. The same comment also says the sweep works "in any scan order" (`:961`). The brief asks for no order, so either drop ", in key order" or sort `expired` by key before batching. This confirms both blocking findings in the red `T4-batch-review` row; they are one defect.
- NEEDS-HUMAN [impl] — `crates/custodian/tests/gc_revoked_lease_sweep.rs:480-504`: **the skip of a misspelled key is tested only for expired entries.** The doc comment says "any value under a key no writer spells" is skipped and reported (`write.rs:953`). So a store holding only a *live* lease at `pending:07` now makes the sweep return `Err(UnreadablePendingEntries)`, where the base returned `Ok([])`. I changed the sweep to check the key only when the entry is expired and unrevoked, and all 5 tests in this file still passed. Add a live and a revoked entry under a misspelled key to that test. The behaviour itself matches GC, which names such keys whatever their expiry (`crates/custodian/src/gc.rs`, `revoke_expired_leases`), so only the test is missing.

## Note, no action required

- `crates/core/src/write.rs:946-948`: the comment says what "earlier commits deleted stays deleted" after a store error. It does not say that the failing commit may itself have landed. With a store that applies the commit and then returns `Err`, the call failed and both leases were gone. The code is right to pass the error on, as the base did. GC's matching comment does state this case, so a clause here would help if the comment is being edited anyway.

## Attempted, could not refute

- **Red→green proof.** Reproduced. All 5 tests fail with the three production files reverted to the base, and all 5 pass with the fix. They drive the real `reconcile_step` and `sweep_expired_leases`. Each red is an assertion about the defect, not a compile error.
- **Partial fixes.** Each of these made at least one test in the new file fail:
  - skipping revoked entries without a precondition fails (d);
  - a precondition without the revoked skip fails (a), (b) and the key test;
  - no one-by-one retry after a conflict fails (d);
  - a full `MAX_BATCH_OPS` leases per commit fails (e);
  - accepting non-canonical keys fails the key test.
- **Seeded leg** (`crates/dst/tests/custodian.rs:8768-9008`). `C4-ci.log` shows both new tests ran and passed. I ran them over 400 seeds with no failure. Both go red under the skip-only fix and under the precondition-only fix, so the race they claim to reach is real.
- **Concurrent revoke or renew.** The delete is conditional on the raw bytes read, and the retry uses those same bytes. I found no order in which a committed revocation or renewal is deleted.
- **An ordinary lease mistaken for a revoked one.** This needs a lease written with expiry 0. The server and CLI write leases with TTLs of 30 s and 60 s (`crates/server/src/lib.rs:128`, `crates/server/src/cli.rs:110`), so neither can produce one.
- **Deferrals.** Leftover fragments of ordinary leases (#1302) and revoked entries with no fragments (#1301) are tracked, so I did not raise them.

I did not run a `cargo mutants` sweep. `C5-mutants` is still pending, and the mutations above were made by hand.

<!-- pdca:leaf-complete -->

### Advisory — code-review

- NEEDS-HUMAN [impl] — `crates/core/src/write.rs:989`: The newly documented key-order guarantee (`crates/core/src/write.rs:927`) is not enforced. `rows_under` preserves scan order (`crates/core/src/metadata/stored_value.rs:129`), and `MetadataStore::scan` explicitly leaves ordering unspecified (`crates/traits/src/lib.rs:1442`). A conforming scan returning `pending:2` before `pending:1` makes the sweep report `[2, 1]`. The new tests use ordered stores, so they miss this. Either sort expired leases by raw key before batching and test an unordered scan, or remove the unnecessary ordering promise. This is one defect, reported twice in the frozen T4 review.

No additional introduced correctness bugs or worthwhile reuse, simplification, or efficiency findings identified. Reviewed the target source and frozen gate evidence; did not rerun gates or modify target files.

<!-- pdca:leaf-complete -->

### Advisory — security-review

Assets: pending-lease metadata and chunk fragments; boundaries: zonal metadata/coordination (L4/L5), custodian maintenance (L4), and its D-server reclamation authority (§14.1–§14.2).

No security findings. The diff strengthens existing lease/GC protections; no weakened defence, missing abuse-case test, or required threat-model update was identified.

- `crates/core/src/write.rs:921`, `crates/core/src/write.rs:975`, `crates/core/src/write.rs:994`: revoked entries are retained, and both batch deletes and individual conflict retries require the exact bytes read. Only committed deletes are reported; store errors propagate. This strengthens the ledger discipline supporting §14.5 “Premature GC” and “Torn write / half-commit observable”.
- `crates/core/src/metadata/pending.rs:14`, `crates/custodian/src/gc.rs:2101`, `crates/core/src/write.rs:969`, `crates/core/src/write.rs:1006`: the shared revocation definition preserves expiry zero and GC behaviour. Value validation and oversized-value refusal remain intact; noncanonical keys are now skipped and reported. No clock, grace-window, fencing, or publication check is relaxed (§14.5 “Premature GC”, “Clock skew”, and “Split-brain custodian”).
- `crates/custodian/tests/gc_revoked_lease_sweep.rs:349`, `crates/custodian/tests/gc_revoked_lease_sweep.rs:431`, `crates/dst/tests/custodian.rs:8938`, `crates/dst/tests/custodian.rs:8993`: regression assertions cover preservation across renewal/revocation races, fragment deletion before ledger removal, and all three sweep/GC orderings. Existing referenced-fragment and reader-grace assertions remain at `crates/dst/tests/custodian.rs:1084` and `crates/dst/tests/custodian.rs:1108` (§14.6–§14.7).

Read-only review using the target source, SECURITY.md, relevant ADRs, and frozen gate evidence. C4-ci records the relevant tests passing; C4-verify records all five integration tests failing before the fix and passing afterward. No build or tests were run for this review. Existing deferrals #1301 and #1302 are not re-raised.
<!-- pdca:leaf-complete -->

### Finding triage — shadow mode, does not route (docs/finding-triage.md)

**Would:** rebuild — 2 IMPL P0-P2 finding\(s\); gating gate red: T4 batched multi-pass rubric review \(3x codex, union, triaged\).  
**Today's rule (auto-iterate, as `pdca flow` applies it) decides:** rebuild.  
**Success criterion met (model's view):** yes.

| Type | Prio | Finding | Where | Source |
|---|---|---|---|---|
| IMPL | P0 | The sweep's doc comment promises reclaimed ids "in key order", but the sweep keeps the scan's order, and \`MetadataStore::scan\` leaves that order unspecified; an unordered store returns \`\[2, 10, 1\]\`. | crates/core/src/write.rs:927 | T4-batch-review \(gating, 2 blocking entries at write.rs:968 and :989\); reviewer T5; advisory-adversary; advisory-code-review |
| IMPL | P2 | The skip-and-report of a pending entry under a misspelled key is tested only for expired entries; a hand mutation that checks the key only for expired, unrevoked entries passes all 5 tests. | crates/custodian/tests/gc\_revoked\_lease\_sweep.rs:480-504 | advisory-adversary |
| IMPL | P3 | The store-error clause in the sweep's doc comment says earlier commits stay deleted, but not that the failing commit may itself have landed. | crates/core/src/write.rs:946-948 | advisory-adversary \(note, no action required\) |

Proposed follow-up issues (IMPL P3):

* Document in sweep\_expired\_leases that a commit returning Err may itself have applied

Notes: The success criterion holds: the 5 new tests go red on the base and green with the fix, the seeded DST legs pass and go red under partial fixes, and \`cargo xtask ci\` passes. The gate is red only because of the key-order doc promise, which the brief does not require, so dropping ', in key order' is the simplest fix \(sorting by key is the alternative\). The \[human\] §6 row about revocation landing between the sweep's read and its delete is the plan-review finding the brief already absorbed as criteria \(d\) and \(e\). Reviewers and the adversary confirm the patch covers that race, so the human can tick it as resolved. Build notes ask the human to weigh one behaviour change at sign-off: a store holding any misspelled pending key, live or expired, now makes the sweep return Err where the base returned Ok. This matches GC's rule and the brief does not decide it.

## 6. NEEDS-HUMAN — items the human must clear before sign-off
- [ ] T5 Judgment — Reconcile the promised key ordering with conforming unordered stores — the production sweep returns `[2, 10, 1]` where its documented contract requires `[1, 10, 2]`, and the ordered fixtures conceal this case (`crates/core/src/write.rs:927`, `crates/core/src/write.rs:984`, `crates/traits/src/lib.rs:1442`; `pdca-reviewer-1298-work/ordering-probe.log:2`).
- [ ] Validation — fitness-to-purpose — Accept the preventive scope for a sweep currently invoked only by tests — the demonstrated fix preserves revoked evidence, but does not introduce a production caller or expand GC's reclamation duties (`brief.md:45`, `crates/core/src/write.rs:937`, `crates/core/src/write.rs:919`).
- [ ] `crates/core/src/write.rs:927`: **the doc comment promises the reclaimed ids "in key order", and the code does not deliver that.** `MetadataStore::scan` says "Order is unspecified" (`crates/traits/src/lib.rs:1442-1443`). The sweep keeps whatever order the scan returned (`write.rs:968`, `:984`). Failing case: on a store backed by a `HashMap`, the shape of the double the sweep already runs over at `crates/core/tests/mutation_regressions.rs:34` and `:244`, six leases expired at `now` came back as `[2, 6, 1, 4, 3, 5]`. The same comment also says the sweep works "in any scan order" (`:961`). The brief asks for no order, so either drop ", in key order" or sort `expired` by key before batching. This confirms both blocking findings in the red `T4-batch-review` row; they are one defect.
- [ ] `crates/custodian/tests/gc_revoked_lease_sweep.rs:480-504`: **the skip of a misspelled key is tested only for expired entries.** The doc comment says "any value under a key no writer spells" is skipped and reported (`write.rs:953`). So a store holding only a *live* lease at `pending:07` now makes the sweep return `Err(UnreadablePendingEntries)`, where the base returned `Ok([])`. I changed the sweep to check the key only when the entry is expired and unrevoked, and all 5 tests in this file still passed. Add a live and a revoked entry under a misspelled key to that test. The behaviour itself matches GC, which names such keys whatever their expiry (`crates/custodian/src/gc.rs`, `revoke_expired_leases`), so only the test is missing.
- [ ] `crates/core/src/write.rs:989`: The newly documented key-order guarantee (`crates/core/src/write.rs:927`) is not enforced. `rows_under` preserves scan order (`crates/core/src/metadata/stored_value.rs:129`), and `MetadataStore::scan` explicitly leaves ordering unspecified (`crates/traits/src/lib.rs:1442`). A conforming scan returning `pending:2` before `pending:1` makes the sweep report `[2, 1]`. The new tests use ordered stores, so they miss this. Either sort expired leases by raw key before batching and test an unordered scan, or remove the unnecessary ordering promise. This is one defect, reported twice in the frozen T4 review.
- [ ] C5 surviving mutants on the bundle diff (cargo mutants --in-diff) NEVER RAN — deferred to the settled round, which did not run on this patch; `pdca run <id>` runs it
- [ ] T4 batched multi-pass rubric review (3x codex, union, triaged) FAILED (gating) — review-branch: 2 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_1298/review-
- [ ] **The success criterion misses revocation between the sweep's read and delete.** `brief.md:14-17` runs GC before the sweeps, but `brief.md:29-32` promises that no sweep deletes revoked evidence before the fragments are gone. On the target, `crates/core/src/write.rs:922` reads the entries, then `:934-942` deletes expired keys without a value precondition; `crates/traits/src/lib.rs:1572-1575` explicitly says a batch without preconditions never returns `Conflict`. A sweep can therefore read expiry 100, GC can replace it with 0 (`crates/custodian/src/gc.rs:2052-2060`) while the retirement hold preserves the fragments (`:874-880`), and the sweep can then delete the now-revoked entry using its stale read. Merely skipping zero-valued entries passes every proposed assertion while leaving this route to the same stranded fragments (`gc.rs:931-933`). Revise the brief to require preservation when revocation lands between scan and commit, with a deterministic interleaving regression and explicit commit-conflict/reporting behavior. If overlapping calls are intentionally excluded, state and justify that limitation in the scope, invariant, and API documentation instead of promising unconditional preservation.

## 7. Proven / not proven
- Proven by which oracle: gates overall = fail (stub oracles).
- Unproven / needs manual run: anything flagged in §6.

## 8. Ready-to-ship attachments
- patch.diff
- tracker-comment.md     (ALWAYS, every tracker item)
- build-notes.md         (builder rationale — for the human, not the reviewer)

## 9. Check sign-off                     ← human completes Check here
- Disposition confirmed / overridden:
- Outcome: iterated-to-Do
- Iteration delta (if iterating): Auto-iterate (round 2): rebuilding for the implementation-level findings — T5 Judgment — Reconcile the promised key ordering with conforming unordered stores — the production sweep returns `[2, 10, 1]` where its documented contract requires `[1, 10, 2]`, and the ordered fixtures conceal this case (`crates/core/src/write.rs:927`, `crates/core/src/write.rs:984`, `crates/traits/src/lib.rs:1442`; `pdca-reviewer-1298-work/ordering-probe.log:2`).; `crates/core/src/write.rs:927`: **the doc comment promises the reclaimed ids "in key order", and the code does not deliver that.** `MetadataStore::scan` says "Order is unspecified" (`crates/traits/src/lib.rs:1442-1443`). The sweep keeps whatever order the scan returned (`write.rs:968`, `:984`). Failing case: on a store backed by a `HashMap`, the shape of the double the sweep already runs over at `crates/core/tests/mutation_regressions.rs:34` and `:244`, six leases expired at `now` came back as `[2, 6, 1, 4, 3, 5]`. The same comment also says the sweep works "in any scan order" (`:961`). The brief asks for no order, so either drop ", in key order" or sort `expired` by key before batching. This confirms both blocking findings in the red `T4-batch-review` row; they are one defect.; `crates/custodian/tests/gc_revoked_lease_sweep.rs:480-504`: **the skip of a misspelled key is tested only for expired entries.** The doc comment says "any value under a key no writer spells" is skipped and reported (`write.rs:953`). So a store holding only a *live* lease at `pending:07` now makes the sweep return `Err(UnreadablePendingEntries)`, where the base returned `Ok([])`. I changed the sweep to check the key only when the entry is expired and unrevoked, and all 5 tests in this file still passed. Add a live and a revoked entry under a misspelled key to that test. The behaviour itself matches GC, which names such keys whatever their expiry (`crates/custodian/src/gc.rs`, `revoke_expired_leases`), so only the test is missing.; `crates/core/src/write.rs:989`: The newly documented key-order guarantee (`crates/core/src/write.rs:927`) is not enforced. `rows_under` preserves scan order (`crates/core/src/metadata/stored_value.rs:129`), and `MetadataStore::scan` explicitly leaves ordering unspecified (`crates/traits/src/lib.rs:1442`). A conforming scan returning `pending:2` before `pending:1` makes the sweep report `[2, 1]`. The new tests use ordered stores, so they miss this. Either sort expired leases by raw key before batching and test an unordered scan, or remove the unnecessary ordering promise. This is one defect, reported twice in the frozen T4 review.; T4 batched multi-pass rubric review (3x codex, union, triaged) FAILED (gating) — review-branch: 2 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_1298/review-. Deferred, not addressed here: 1 finding(s) that need human judgment, held in deferred-findings.json for the human at handover — not build work
- By / date: auto-iterate / 2026-12-24

## 10. Act candidates (hints for the next Act review)
- Plan advisory: 1 finding(s); brief revised: yes (plan-advisory-*.md)
- (empty is the common case)
