# Result — issue 557 / gc-expired-lease-reclaim-races-publish

## 1. Spec (from brief.md)              ← Check verifies against THIS
- Defect: a GC pass that reclaims expired-lease garbage (`ExpiredPendingPolicy::Reclaim`) can
  delete the bytes of an object whose lease-conditional commit succeeds during that pass. The
  object is then published over missing fragments. In `gc::reconcile`
  (`crates/custodian/src/gc.rs:493`) the pass:
  1. reads the committed reference set (`referenced_fragments`, called at `:527`, scan `:1388`);
  2. then reads which leases have expired (`expired_pending_chunks`, `:553-556`, `:2001-2021`);
  3. deletes the bytes of an unreferenced chunk with an expired lease (`:883`);
  4. only at the end deletes that chunk's `pending:` entry (`:613-617`).
  The writer's commit pins the exact bytes of each `pending:` entry (`live_lease_guards`,
  `crates/core/src/metadata/pending.rs:264-285`; `create_leased`, `metadata/ops.rs:48-77`). GC does
  not change those bytes until step 4, so nothing GC does in steps 1–3 can make the commit fail. A
  lease renewal (`renew_pending`, `pending.rs:221-248`) pins the same bytes and has the same hole.
  The deployed role defaults to `Defer` and does not run this input; `--gc-expired-pending` arms it.
- Success criterion: `crates/custodian/tests/gc_expired_lease_race.rs` passes, RED on the base
  and GREEN with the change. It drives `reconcile_step` with `ExpiredPendingPolicy::Reclaim` over
  test-local stores that let a writer act at a chosen point inside the pass. The writer's clock reads
  one millisecond before its lease's expiry; the pass runs at the expiry. The rule each leg asserts:
  **if the writer's batch answered `Committed`, every fragment of that chunk is still on disk after
  the pass; if the bytes are gone, the writer was answered `Conflict`.** Legs:
  (a) `create_leased` lands right after the pass's `inode:` scan;
  (b) `create_leased` lands right after the pass's `pending:` scan;
  (c) `create_leased` is tried once the pass has deleted the chunk's first fragment;
  (d) `renew_pending` lands right after the pass's `pending:` scan;
  (e) `renew_pending` is tried once the pass has deleted the chunk's first fragment.
  Three more legs guard what the fix must not break (green before and after):
  (f) **no evidence lost:** with several fragments of one chunk, a store fault on the second delete
  ends the pass; every fragment still on disk is still named by the ledger, and a later pass with no
  fault reclaims all of them and then removes the entry;
  (g) **one loser costs only itself:** when one chunk's writer wins, the other expired chunks of the
  same pass are still reclaimed;
  (h) **`Defer` is unchanged:** the pass writes nothing to any `pending:` entry.
  A seeded property in `crates/dst/tests/custodian.rs` races a commit and a renewal against a pass at
  the expiry boundary, asserts the same rule, and shows its seeds reach both outcomes (writer wins,
  GC wins). `cargo xtask ci` is green.
- Repo + branch target: getwyrd/wyrd @ main
- Scope: remove the race between GC's expired-lease reclaim and every batch that pins a lease, in
  `crates/custodian/src/gc.rs`. Also in scope, because the change makes them false:
  the arm's comment (`gc.rs:874-877`) and module doc; `InFlightLeases`' reason
  (`crates/core/src/write.rs:669-670`, comment only); the stale citation at
  `crates/core/src/metadata/pending.rs:261` (comment only); and
  `docs/design/architecture/06-runtime-view.md:22`, which says "GC retires the pending entry only
  after the fragments, the renewal's preconditions still hold" (`AGENTS.md`, "Docs currency").
  Ledger writes stay in bounded commits (`CLEANUP_BATCH`, `CONDITIONAL_BATCH`), and a commit whose
  result is unknown licenses no delete. The order the module doc sets for the staged class, the
  reference set, the `retire:bytes:` read and the window must still hold; argue it in
  `build-notes.md` for any read that moves. /
  out of scope: changing the default from `Defer`, or the `--gc-expired-pending` flag; the
  streaming PUT's missing clock re-check (#1276; leave its "yet" wording); a fragment write that
  lands after its chunk was reclaimed (known gap, stated in `06-runtime-view.md:22`);
  `write::sweep_expired_leases`, which deletes no bytes; the `orphan:` path; any change to what the
  writers commit or pin.

## 2. Disposition claimed               ← sign-off confirms or overrides
- Outcome: likely-fix
- Confidence: medium
- Recommendation: (set by Do)

## 3. Correctness (Check — chain)
- C1 Spec: none — brief.md
- C2 Reproduction (red pre-fix): none — (no gate configured)
- C3 Change: none — patch.diff
- C4 Wyrd gate: cargo xtask ci (fmt/clippy/build/test/deny/conformance): fail — xtask: cargo test -p wyrd-dst (--cfg madsim): exited with exit status: 101
- C4 per-fix red->green: this patch's test red pre-fix, green post-fix: pass — run-verify.sh: PASS — red without the fix, green with it (13 test(s) ran red).
- C4 diff coverage: changed lines executed by the patch's tests: unverifiable — the shipped test did not pass under llvm-cov, so diff coverage was not measured
- C5 surviving mutants on the bundle diff (cargo mutants --in-diff): pending — deferred to the settled round (rounds = "settled")

## 4. Conformance (Check — stack)
- T1 Structure: none — (no gate configured)
- T2 Shape: none — (no gate configured)
- T3 Runtime: none — (no gate configured)
- T4 batched multi-pass rubric review (3x codex, union, triaged): pass — review-branch: 0 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_557/review-b
- T4 contribution artifacts complete (user-impact opener + tracker id in both): deferred — pr-description.md not drafted yet — the substantive T4 audit of the contribution artifacts runs at publish
- T4 tikv feature compiles (crate + server selection arms): pass —     Finished `dev` profile [unoptimized + debuginfo] target(s) in 14.71s
- T5 Judgment: none — reviewer + human sign-off
- T5 judgment: → see §5.

## 5. Advisory review (artifact-only, decorrelated)
Reviewer ran without build-notes.md. Summary:

Review #557: prevent expired-lease GC from deleting fragments behind a successful lease-pinned publication or renewal while preserving reclamation evidence.

| Item | Verdict | Basis |
|------|---------|-------|
| C1 Spec | PASS | The publication-safety and retained-evidence obligations are falsifiable at explicit interleaving cuts; the existing-test constraint needs the separate T5 decision (`brief.md:21`, `brief.md:46`, `brief.md:70`). |
| C2 Reproduction (red pre-fix) | PASS | Independently stashing the tracked fix leaves 10 regression failures, including all five required races, with successful writers losing their fragments (`review-reruns.log:260`, `crates/custodian/tests/gc_expired_lease_race.rs:448`). |
| C3 Change | PASS | The change addresses the lease authority/read-order race within GC, preserves the deployed opt-in policy, and updates the living runtime description (`crates/custodian/src/gc.rs:538`, `crates/server/src/cli/custodian_role.rs:184`, `docs/design/architecture/06-runtime-view.md:22`). |
| C4 Verification (red→green) | FAIL | The new regression independently reaches 13/13 green, but required CI remains red: the existing network reachability assertion demands the sequence the fix forbids (`review-reruns.log:306`, `review-dst.log:264`, `crates/dst/tests/network.rs:2122`). |
| C5 Causal adequacy | PASS | Revocation removes publication authority before protection is read, and interrupted deletion retains evidence; the cause is removed without a capability probe or symptom guard (`crates/custodian/src/gc.rs:538`, `crates/custodian/src/gc.rs:2042`, `crates/custodian/tests/gc_expired_lease_race.rs:537`). |
| T1 Structure | PASS | The existing metadata trait and bounded conditional-commit pattern suffice; no new backend dependency or writer API is needed (`crates/custodian/src/gc.rs:2084`, `crates/custodian/src/gc.rs:968`). |
| T2 Shape | PASS | Exact stored bytes remain the CAS identity, malformed/aliased keys cannot authorize reclamation, and expiry zero is dead to existing lease consumers (`crates/custodian/src/gc.rs:2049`, `crates/custodian/src/gc.rs:2152`, `crates/core/src/metadata/pending.rs:240`, `crates/core/src/metadata/pending.rs:277`). |
| T3 Runtime | PASS | Commit sizes remain bounded; conflicts isolate their chunk and unknown outcomes authorize no deletion; both seeded race properties pass across 50 seeds (`crates/custodian/src/gc.rs:2090`, `crates/custodian/tests/gc_expired_lease_race.rs:588`, `review-dst-baseline.log:39`). |
| T4 Contribution | PASS | Independent path-based history and closed-PR file inspection find no duplicate/rejected lease fix; prerequisite PRs are merged, and contribution-artifact auditing is N/A until publish (`review-prior-art.log:3`, `review-prior-art.log:40`, `review-prior-art.log:72`, `gate-logs/T4-contribution.log:10`). |
| T5 Judgment | NEEDS-HUMAN | Authorize a narrow exception to the ban on existing-test edits: requiring a renewal to commit after reclamation contradicts the restored invariant, so preserving that assertion prevents green CI (`brief.md:70`, `crates/dst/tests/network.rs:2122`). |
| Validation — fitness-to-purpose | NEEDS-HUMAN | Decide whether this bounded fix meets the intended operational need with Reclaim still opt-in and mixed-version/late-arriving-write limitations retained; those deployment outcomes are not established by this review (`crates/server/src/cli/custodian_role.rs:173`, `docs/design/architecture/06-runtime-view.md:22`). |

The race fix is supported by independent execution, but the complete CI success criterion is unmet because an older test requires the eliminated race. No additional production defect was found. This is an advisory judgment; deterministic gates and human sign-off retain their respective authority.

Source citations above resolve within `$PDCA_TARGET`; brief, gate and reviewer-log citations resolve within this review directory. The supplied disposable target matches the patch: reverse-application checking passed, both stashes were restored, and no implementation or existing test was edited (`review-checks.log:1105`).

- **The remaining failure needs a specification decision.** `the_brink_leg_reaches_every_outcome_of_the_race` passes on the pre-fix tree (`review-dst-baseline.log:14`) and fails with the patch (`review-dst.log:258`). Its counter is incremented only when reclamation precedes an applied late renewal (`crates/dst/tests/network.rs:1854`, `crates/dst/tests/network.rs:2113`). Revoking the pinned lease makes that outcome impossible. Recommend authorizing replacement of that reachability requirement with evidence that GC wins and the renewal is refused, while retaining the timely-success and late-renewal refusal checks. The brief explicitly reserves existing-test changes for a human; this is therefore plain NEEDS-HUMAN, not an implementation iteration request. Reproduce with `RUSTFLAGS='--cfg madsim' cargo test -p wyrd-dst --test network the_brink_leg_reaches_every_outcome_of_the_race -- --exact`.
- **The safety and compatibility checks succeed.** The new plain-runner suite independently changes from 3 passed/10 failed to 13 passed. The full custodian suite reports 718 passed, zero failed, one ignored, including ledger-walk and retirement-routing regressions (`review-checks.log:3`). Both new DST properties pass with `MADSIM_TEST_NUM=50`; their reachability assertions exercise writer wins, GC wins, and both critical windows (`review-dst-baseline.log:39`, `crates/dst/tests/custodian.rs:8229`). Independent formatting, custodian Clippy with warnings denied, statics scanning, typos, docs lint and whitespace checks pass (`review-checks.log:1`, `review-checks.log:966`). The scan order remains revocation → staged protection → committed references → retirement obligations → orphan window (`crates/custodian/src/gc.rs:538`). No external service or substituted tool was needed for these executions.
- **The frozen evidence has narrower meaning than its summaries suggest.** C4-ci fails twice at the same network assertion (`gate-logs/C4-ci.log:6076`, `gate-logs/C4-ci.log:11156`), now independently reproduced. C4-diff-cov supplies no coverage result: its new regression actually passes all 13 tests (`gate-logs/C4-diff-cov.log:43`), and the later network test causes the failure (`gate-logs/C4-diff-cov.log:1215`). The batch-review log records three clean reviews (`gate-logs/T4-batch-review.log:10`); the TiKV feature log records successful real Clippy builds (`gate-logs/host-tikv.log:114`, `gate-logs/host-tikv.log:213`). These two gates were assessed from their frozen logs, not independently rerun. **T4-contribution: N/A** — publish artifacts are absent by design and the substantive audit must rerun at publish (`gate-logs/T4-contribution.log:10`). C5-mutants remains pending for the configured settled round; no mutation result is claimed (`check-gates.json:73`).

The prior-art investigation queried the affected GC path's merged history (34 commits), enumerated all 28 returned closed/unmerged PRs, and compared their changed-file lists against all eight patch paths. Only #647 (segmented maps) and #336 (DST global-state policy) intersect; neither rejects this lease fix. Direct checks confirm #559, #565 and #1273 are merged (`review-prior-art.log:3`, `review-prior-art.log:40`, `review-prior-art.log:72`).

Fitness sign-off should retain the documented opt-in restriction and consider Tier-1 disk-fault/Tier-2 kill-and-reconstruct follow-up for this durability change, as the standing rubric requests (`AGENTS.md:78`). No `INTEGRATION.md` was present in the supplied target, so its separately enumerated human-only checklist could not be inspected. Known streaming clock-recheck and late-write gaps remain outside this brief; they are not reopened as patch defects.

<!-- pdca:leaf-complete -->

### Advisory — adversary

# Adversarial review — issue 557 / gc-expired-lease-reclaim-races-publish

**Verdict:** I could not break the production fix. The patch still cannot be accepted as it
stands: the gating C4-ci red is caused by the patch, repeats every run, and cannot be cleared
within the brief's own rules. One human decision is needed.

All runs were in throwaway copies of `$PDCA_TARGET`, one patched and one at the pre-fix base.

## Needs a decision

- NEEDS-HUMAN [human] — `crates/dst/tests/network.rs:2122-2125`: **an existing test requires the
  defect this patch removes, so three of the brief's terms cannot all hold.**
  `the_brink_leg_reaches_every_outcome_of_the_race` asserts that in some seed GC deleted one of the
  object's fragments and a late renewal pinning its leases then still *applied*. Leg (e) of the
  brief forbids exactly that.
  - **Measured:** at the shipped 64 seeds the test passes on the base and fails with the patch.
    Widened to 3000 seeds, `reclaimed_first` is **807 on the base and 0 with the patch**
    (`committed` is 726 on both). It is unreachable, not rare. It is the only failing test in both
    C4-ci attempts (`gate-logs/C4-ci.log:6069`, `:11149`).
  - **Nothing else is hidden behind it.** `cargo test` stops at the first failing binary, so C4-ci
    never ran the three `wyrd-dst` binaries after `network`. I ran the whole crate with
    `--no-fail-fast` at 50 seeds: those three pass, and this is the crate's only failure.
  - **The conflict:** leg (e), "`cargo xtask ci` is green" and "no existing test may be edited to
    pass" are mutually unsatisfiable. The brief's no-edit rule rests on a trial of the
    `wyrd-custodian` tests only; it does not mention `wyrd-dst`. The brief says such a case is a
    NEEDS-HUMAN item.
  - **Another automatic rebuild will not help.** Round 1 was sent back for a `wyrd-dst` red, and
    this round is red there too. Any correct fix fails this assertion.
  - **Decision:** authorise an edit to this one test. I suggest replacing the assertion with its
    inverse (`reclaimed_first == 0`), plus a new reach check that some seed's late renewal was
    *refused* after GC had deleted a fragment, so the leg still proves it reaches the window.
    `Ledger::apply` does not record refused batches today, so that check needs a small addition.
    The same edit should correct the prose the fix makes false, at `network.rs:1695-1696` and
    `:2095-2098`.

## Gate claims that are wrong or misleading

- `check-gates.json`, C4-diff-cov: "the shipped test did not pass under llvm-cov" is wrong. The
  shipped tests passed there (`gate-logs/C4-diff-cov.log:35-41`, `:1147`). The run exited 101 on the
  same `network.rs:2122` assertion (`:1208-1215`). Diff coverage is therefore unmeasured because of
  the item above, and says nothing against the new tests.
- `check-gates.json`, C4-verify: "13 test(s) ran red" overstates it. On the base 10 failed and 3
  passed (`gate-logs/C4-verify.log:118`). The 3 are the guard legs (f), (g) and (h), which the brief
  expects to be green before and after. The red→green verdict itself holds.
- `check-gates.json`, T4 batch review: "0 blocking" is not evidence that the patch is mergeable. All
  three passes returned no findings on a patch that fails an existing DST test every time.

## Minor, no decision needed

- `crates/custodian/src/gc.rs:2104` and `:2155`: the two new operator signals are untested. With both
  removed (the `lease-changed` audit event, and the naming of a skipped `pending:07`-style key), all
  718 `wyrd-custodian` tests still pass. The second matters more: the function's doc promises the
  entry is "skipped and named", and the test at
  `crates/custodian/tests/gc_expired_lease_race.rs:660` checks only that it is left in place. The
  peer signals are asserted (`crates/custodian/tests/gc.rs:1194`, `gc_mark_sweep.rs:1378`). Worth
  adding in whichever round makes the edit above; not worth a round of its own.
- `crates/custodian/src/gc.rs:539`: by reading only, not run. The `pending:` scan now comes before the
  corrupt-record signals at `:556-585`; on the base it came after them. Under `Reclaim`, if that scan
  fails on every pass (for example, past the scan cap), the pass ends before naming any unreadable
  committed or staged record. The base named them first and then failed. The fix needs this order, so
  it is a cost to know about, not a defect.
- `crates/server/tests/custodian_gc.rs:763-764`: this comment still says the swept writer "then
  commits a chunk map over missing bytes", which is no longer true. The patch corrected the same
  sentence in `custodian_role.rs` and `server/src/custodian.rs`.

## Attempted to refute; could not

- **Red→green evidence.** The new tests drive the real `reconcile_step` and the real
  `metadata::*_leased` and `renew_pending` functions, not copies. The new DST property fails on the
  base for the stated reason and passes with the patch at 400 seeds.
- **Tests passing for the wrong reason.** Four mutants were all caught: revoked expiry of 1 instead
  of 0, a revocation with no precondition, revocation moved after the reference read, and a lost
  revocation not recorded.
- **Write skew** (a create that only *requires* the lease commits beside GC's rewrite of it). This
  would defeat the design, but the networked backends prevent it: TiKV reads preconditions with a
  locking `get_for_update` (`crates/metadata-tikv/src/lib.rs:1391`), and FDB reads them non-snapshot
  (`crates/metadata-fdb/src/lib.rs:1486-1489`). The DST model locks precondition keys too.
- **A writer that leases but does not pin.** Every production commit of leased chunks goes through a
  `_leased` variant (`crates/core/src/write.rs:319`, `:368`, `:398`).
- **A writer whose clock is far behind**, including the CLI's fixed zero: expiry 0 is refused at every
  clock reading, so it cannot pin the revoked entry again.
- **A revocation with an unknown result, or a writer's batch that lands late:** the pass ends before
  any delete, and a late batch no longer matches the rewritten entry.

<!-- pdca:leaf-complete -->

### Advisory — code-review

- NEEDS-HUMAN [human] — `crates/custodian/src/gc.rs:539` makes the existing reachability requirement at `crates/dst/tests/network.rs:2122` impossible: that assertion requires a successful late renewal after GC deletes a fragment, whereas the new revocation prevents that renewal from committing. Both frozen C4-ci attempts fail there, and C4-diff-cov stops on the same assertion. The brief explicitly prohibits editing existing tests, so a scope decision is needed to update this expectation while preserving the checks that late renewals fail the write closed.

No additional correctness bugs introduced by this diff, or actionable reuse, simplification, or efficiency findings. Reviewed the target source and frozen gate evidence; tests were not rerun. The new regression suite and both new seeded DST properties pass in the supplied logs.

<!-- pdca:leaf-complete -->

### Advisory — security-review

Assets: bulk fragments, metadata/namespace and commit integrity, pending leases; boundaries: custodian (L4) delete authority, zonal metadata/coordination (L4/L5), and D servers (§14.1–§14.2).

- No security findings in this diff. It strengthens §14.5 **Premature GC** and **Torn write / half-commit**: exact-value lease revocation precedes protection reads (`crates/custodian/src/gc.rs:538`, `crates/custodian/src/gc.rs:2049`), uncertain revocation outcomes propagate before deletion (`crates/custodian/src/gc.rs:2094`), and pending evidence remains through partial reclamation (`crates/custodian/src/gc.rs:637`). Reader grace, retirement holds, fencing admission, and the default `Defer` policy remain intact.
- The affected §14.6–§14.7 abuse-case assertions remain substantive: committed writers retain every fragment (`crates/custodian/tests/gc_expired_lease_race.rs:445`), unknown ledger commits authorize no deletion (`crates/custodian/tests/gc_expired_lease_race.rs:588`), and seeded DST checks fragment survival and reaches both race outcomes (`crates/dst/tests/custodian.rs:8186`, `crates/dst/tests/custodian.rs:8229`). No additional missing abuse-case test or threat-model mismatch identified.

Reading review only; no build or tests run. Frozen evidence reports all 13 new regression tests and both new DST properties passing. Overall C4-ci remains failed, and diff coverage is unavailable: the existing reachability assertion at `crates/dst/tests/network.rs:2122` requires deletion before a successful late renewal, an ordering the new revocation prevents. This is the recorded deterministic-gate failure, with no observed weakening of the §14.5 GC defence.

<!-- pdca:leaf-complete -->

### Finding triage — shadow mode, does not route (docs/finding-triage.md)

**Would:** rebuild — 0 IMPL P0-P2 finding\(s\); gating gate red: C4 Wyrd gate: cargo xtask ci \(fmt/clippy/build/test/deny/conformance\); 3 HUMAN finding\(s\) held for the handover.  
**Today's rule (auto-iterate, as `pdca flow` applies it) decides:** rebuild.  
**Success criterion met (model's view):** no.

| Type | Prio | Finding | Where | Source |
|---|---|---|---|---|
| HUMAN | P0 | An existing DST test, \`the\_brink\_leg\_reaches\_every\_outcome\_of\_the\_race\`, requires a renewal to commit after GC deleted a fragment, which the fix correctly forbids. So \`cargo xtask ci\` \(C4-ci, gating\) stays red, and the brief forbids editing existing tests. | crates/dst/tests/network.rs:2122 | C4 Wyrd gate \(C4-ci\); reviewer T5 Judgment; advisory adversary; advisory code-review; deferred from round 1 |
| HUMAN | P1 | On TiKV, a PUT that committed and is whole can be answered with an error when GC revokes its expired lease while the PUT's blind \`release\` is in flight. | crates/custodian/src/gc.rs:538 | advisory adversary \(deferred from round 1\); build-notes |
| HUMAN | P2 | C4 diff coverage could not be measured: the llvm-cov run exits on the same network.rs:2122 assertion, even though the new tests pass under it. | crates/dst/tests/network.rs:2122 | C4-diff-cov |
| IMPL | P3 | The two new operator signals have no assertions: the \`lease-changed\` audit event and the naming of a skipped \`pending:07\`-style key. | crates/custodian/src/gc.rs:2104 | advisory adversary |
| IMPL | P3 | Existing test comments still say a swept writer commits over missing bytes, or that GC deletes the pending entry last; the fix makes both statements false. | crates/server/tests/custodian\_gc.rs:763 | advisory adversary; build-notes |

Proposed follow-up issues (IMPL P3):

* Assert the lease-changed audit event and the skipped-key operator signal in gc\_expired\_lease\_race tests
* Update stale GC-ordering comments in custodian\_gc.rs and buffered\_lease\_renewal.rs

Notes: The production fix passes every reviewer and the adversary: the new regression goes from 10 red to 13 green, both DST properties pass up to 400 seeds, all 718 custodian tests pass, and 4 mutants were caught. The only blocker is the human decision on editing the brink test. build-notes.md contains a ready, stricter replacement diff that makes \`cargo xtask ci\` fully green in a scratch clone. Do not auto-rebuild again: patch.diff is identical to round 1, and a rebuild without that authorization fails the same way. Gate summaries mislead in two places. C4-diff-cov's 'shipped test did not pass' is wrong: the network test failed. C4-verify's '13 ran red' is really 10 red, with the 3 guard legs \(f\)–\(h\) green on both sides as the brief intends. Known cost, not a defect: under Reclaim, a pending: scan that keeps failing now ends the pass before corrupt committed or staged records are named \(gc.rs:539\). The Validation row also suggests Tier-1/Tier-2 fault follow-up for this durability change.

## 6. NEEDS-HUMAN — items the human must clear before sign-off
- [ ] T5 Judgment — Authorize a narrow exception to the ban on existing-test edits: requiring a renewal to commit after reclamation contradicts the restored invariant, so preserving that assertion prevents green CI (`brief.md:70`, `crates/dst/tests/network.rs:2122`).
- [ ] Validation — fitness-to-purpose — Decide whether this bounded fix meets the intended operational need with Reclaim still opt-in and mixed-version/late-arriving-write limitations retained; those deployment outcomes are not established by this review (`crates/server/src/cli/custodian_role.rs:173`, `docs/design/architecture/06-runtime-view.md:22`).
- [ ] `crates/dst/tests/network.rs:2122-2125`: **an existing test requires the defect this patch removes, so three of the brief's terms cannot all hold.** `the_brink_leg_reaches_every_outcome_of_the_race` asserts that in some seed GC deleted one of the object's fragments and a late renewal pinning its leases then still *applied*. Leg (e) of the brief forbids exactly that.
- [ ] `crates/custodian/src/gc.rs:539` makes the existing reachability requirement at `crates/dst/tests/network.rs:2122` impossible: that assertion requires a successful late renewal after GC deletes a fragment, whereas the new revocation prevents that renewal from committing. Both frozen C4-ci attempts fail there, and C4-diff-cov stops on the same assertion. The brief explicitly prohibits editing existing tests, so a scope decision is needed to update this expectation while preserving the checks that late renewals fail the write closed.
- [ ] C4 diff coverage: changed lines executed by the patch's tests unverifiable — the shipped test did not pass under llvm-cov, so diff coverage was not measured
- [ ] C5 surviving mutants on the bundle diff (cargo mutants --in-diff) NEVER RAN — deferred to the settled round, which did not run on this patch; `pdca run <id>` runs it
- [ ] C4 Wyrd gate: cargo xtask ci (fmt/clippy/build/test/deny/conformance) FAILED (gating) — xtask: cargo test -p wyrd-dst (--cfg madsim): exited with exit status: 101
- [ ] T5 Judgment — Authorize a narrow exception to the prohibition on editing existing tests — the old DST reachability requirement demands the very renewal-after-deletion outcome this fix forbids, preventing the required green CI; decide how to preserve older-custodian compatibility coverage (`brief.md:70`, `crates/dst/tests/network.rs:2091`, `crates/dst/tests/network.rs:2122`, `docs/design/architecture/06-runtime-view.md:22`).
- [ ] **The gating CI failure is caused by the fix, and no change to `gc.rs` that keeps the brief's invariant can clear it.** `the_brink_leg_reaches_every_outcome_of_the_race` fails at `crates/dst/tests/network.rs:2122` ("no seed's GC deleted a fragment before a late renewal landed").
- [ ] **New failure on TiKV: a PUT whose object is published and whole can now be answered with an error.** GC now writes to the `pending:` entry of every expired lease before it reads the reference set (`crates/custodian/src/gc.rs:538`, `:2090`). That includes the lease of an object that has just committed and is about to release it. The base never wrote those keys, because a referenced chunk is never reclaimed.
- [ ] `crates/custodian/src/gc.rs:539`, `crates/dst/tests/network.rs:2122`: Revoking leases before deleting fragments makes the existing `the_brink_leg_reaches_every_outcome_of_the_race` expectation incompatible with this fix. It requires a renewal to commit after GC has deleted a fragment, but the deleted chunk's revoked lease now makes that renewal conflict; consequently `reclaimed_before_late_renewal` cannot reach the required outcome. Both frozen C4-ci attempts and C4-diff-cov fail at this exact assertion (`gate-logs/C4-ci.log`, `gate-logs/C4-diff-cov.log`). This needs a scope decision because the brief explicitly prohibits editing existing tests to pass. Authorize replacing the obsolete reach expectation with coverage of renewal rejection after GC wins, while retaining coverage of late renewals and the writer's post-renewal deadline check. More seeds cannot restore an outcome the fix deliberately excludes.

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
- Iteration delta (if iterating): Auto-iterate (round 2): rebuilding for the implementation-level findings — C4 Wyrd gate: cargo xtask ci (fmt/clippy/build/test/deny/conformance) FAILED (gating) — xtask: cargo test -p wyrd-dst (--cfg madsim): exited with exit status: 101. Deferred, not addressed here: 3 finding(s) that need human judgment, held in deferred-findings.json for the human at handover — not build work
- By / date: auto-iterate / 2026-12-22

## 10. Act candidates (hints for the next Act review)
- Plan advisory: 0 finding(s); brief revised: no (plan-advisory-*.md)
- (empty is the common case)
