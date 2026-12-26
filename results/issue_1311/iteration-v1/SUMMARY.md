# Result — issue 1311 / vacated-mark-settlement-survives-a-crash

## 1. Spec (from brief.md)              ← Check verifies against THIS
- Defect: when a repair or evacuation moves a fragment, its commit also marks the position it
  vacates, so GC keeps the old bytes for a grace period. If the store refuses to return the mark that
  is already there, the move lands without marking the position (`crates/custodian/src/premark.rs:607`)
  and settles the mark in a second commit (`settle`, `:655`). Nothing durable says the second commit
  is still owed. So the vacated fragment can lose its grace, or never be reclaimed, when:
  - the refused mark was replaced or cleared before the move landed, and the pass stops between the
    two commits;
  - a GC pass overlaps the two commits, after the mark was replaced by an old one;
  - the mark is **still refused** when `settle` reads it (`:676`), and an operator later clears it or
    writes an old one. This needs no crash and no race: it is the ordinary repair of a damaged mark.
- Success criterion: however a move ends, the fragment it vacates keeps its whole grace, counted
  from the move, and is reclaimed after it. `crates/custodian/tests/vacated_mark_settlement.rs`
  passes, RED on the base and GREEN with the change. It drives `reconcile_step` over a wrapper on
  in-memory redb that refuses values over 100,000 bytes, for both movers (a reconstruction and a
  rebalance):
  (a) **the pass stops between the commits:** another writer replaces the refused mark with one whose
  grace is long over, or clears it, just before the move lands. Every store call after the move's
  commit then fails, until the pass has ended. The same with the move's commit landing but answering
  `CommitUnknownResult`. Later passes run on a healthy store: one millisecond before the grace ends
  the fragment is still there, and after it the fragment and its mark are gone;
  (b) **the operator repairs the mark after the pass:** the mark is still refused when the pass ends,
  and is later cleared, or replaced by an old one. Same guarantee;
  (c) **while the mark stays refused:** the move still lands, the mark is unchanged byte for byte, the
  fragment is kept however long that lasts, and the mark is named to the operator;
  (d) **the fragment moves back first:** after (a) with the mark cleared, a second move returns the
  fragment to the position before anything has settled it. GC never deletes it, past the grace
  included, and no mark is left on the position. This holds in every order under
  `ExpiredPendingPolicy::Defer`, the default, and under `Reclaim` when no GC pass overlaps the second
  move; that overlap is #1314 (Scope);
  (e) **nothing is left over:** at the end of (a), (b) and (d) the store holds no row it would not
  hold after the same move with a readable mark;
  (f) **an expired lease does not cut the grace short:** the chunk still holds an expired `pending:`
  entry and GC runs under `Reclaim`. The mark is cleared, or replaced by an old one, just before the
  move lands. A GC pass then starts, and the move's second commit lands inside it. Run it once for
  each store call the pass makes, the commit landing just before that call. Every time the fragment is
  still there one millisecond before the grace ends, and gone after it.
  Seeded simulation (`crates/dst/tests/custodian.rs`, the property at `:9393`) gains two arms: the
  pass stops between the commits, and a GC pass overlaps them, starting anywhere from before the move
  lands to after the mark is settled. Both stay under `Defer`: under `Reclaim`, a pass that starts
  before the move lands can meet #1314. Its coverage leg shows that both windows are reached.
  `cargo xtask ci` is green.
- Repo + branch target: getwyrd/wyrd @ main
- Scope: the window in which a vacated fragment's grace is owed but nothing durable says so, for
  the committed movers, together with everything that may then delete the fragment or reuse the
  position. / out of scope: withholding the move when the mark is refused (#1281 rejected that: a
  damaged chunk would stay unrepaired); overwriting a mark that is still refused; the staged
  re-place's own vacated marks, which it withholds on (`reconstruction/staged.rs:350`); an in-place
  repair behind a late commit (#1100); settling the pre-marks of aborted moves (#825); a new
  `MetadataStore` operation; whether a fragment under a mark that stays unreadable should be reclaimed
  without an operator (#811 would change that rule; (c) keeps today's); a GC pass
  under `Reclaim` that deletes a fragment some move has just **placed** (#1314: it happens on the base
  with any move and any mark, so a durable settlement cannot close it); making stores refuse (#1282).

## 2. Disposition claimed               ← sign-off confirms or overrides
- Outcome: likely-fix
- Confidence: medium
- Recommendation: (set by Do)

## 3. Correctness (Check — chain)
- C1 Spec: none — brief.md
- C2 Reproduction (red pre-fix): none — (no gate configured)
- C3 Change: none — patch.diff
- C4 Wyrd gate: cargo xtask ci (fmt/clippy/build/test/deny/conformance): pass — xtask ci: all checks passed
- C4 per-fix red->green: this patch's test red pre-fix, green post-fix: pass — run-verify.sh: PASS — red without the fix, green with it (8 test(s) ran, 4 red without the fix).
- C4 diff coverage: changed lines executed by the patch's tests: pass — diff coverage 81.8% — 211 of 258 instrumentable changed lines executed (floor 80%); 258 of 1028 changed lines were instr
- C5 surviving mutants on the bundle diff (cargo mutants --in-diff): pending — deferred to the settled round (rounds = "settled")

## 4. Conformance (Check — stack)
- T1 Structure: none — (no gate configured)
- T2 Shape: none — (no gate configured)
- T3 Runtime: none — (no gate configured)
- T4 batched multi-pass rubric review (3x codex, union, triaged): fail — review-branch: only 0/3 passes produced a usable result after one retry — refusing to certify a thinner union. Re-run wh
- T4 contribution artifacts complete (user-impact opener + tracker id in both): deferred — pr-description.md not drafted yet — the substantive T4 audit of the contribution artifacts runs at publish
- T4 tikv feature compiles (crate + server selection arms): pass —     Finished `dev` profile [unoptimized + debuginfo] target(s) in 14.64s
- T5 Judgment: none — reviewer + human sign-off
- T5 judgment: → see §5.

## 5. Advisory review (artifact-only, decorrelated)
Reviewer ran without build-notes.md. Summary:

# Advisory review — NOT COMPLETED

The reviewer did not produce a verdict table (reviewer leaf failed: Command '['systemd-run', '--user', '--scope', '--quiet', '--collect', '--property', 'MemoryMax=16G', '--property', 'MemorySwapMax=0', '--property', 'ManagedOOMMemoryPressure=kill', '--', 'codex', 'exec', '--sandbox', 'workspace-write', '--skip-git-repo-check', '-m', 'gpt-6-astra', '-c', 'model_reasoning_effort=xhigh', '-c', 'sandbox_workspace_write.network_access=true', '--json']' returned non-zero exit status 1.).

<!-- pdca:leaf-status infra-empty -->

Failure class: **transient infra — safe to re-run.** The leaf exited non-zero either before emitting any work or on its own report of a transient API error (a lost connection, an overload or 5xx, a passing rate-limit rejection), and retries did not recover it — so it hit a rate limit or a transient API/network error rather than finishing its review of the diff; a sibling advisory leaf of a different family may already have covered it. See `check-review.error.log` in this bundle for the captured error.

- NEEDS-HUMAN — re-run the Check reviewer; this bundle has no advisory review and must not be accepted until one exists.

### Advisory — adversary

# Adversarial review — issue 1311

I could not break the fix inside the brief's literal scope, which is a mark the store **refuses**.
I found one case outside that wording that still loses the fragment on shipped stores, and two weak
pieces of evidence. Everything below was run in a scratch copy; the target was not modified.

## Findings

- NEEDS-HUMAN [human] — `crates/custodian/src/premark.rs:626`: **the same loss remains when the
  vacated mark is readable but does not decode.** That arm pins the mark and writes no settlement
  record, so nothing durable says the grace is owed. This is the brief's third case ("an operator
  later clears it or writes an old one … needs no crash and no race"), and unlike a refused mark it
  needs no store change (#1282) to happen.
  Failing case, run for both movers on the patched tree: seed `orphan:1:81:0` = `no mark`, make the
  move, then let the operator repair the mark, under the default `Defer`.
  Replaced by an old mark: the fragment is **gone 2 ms after the move**. Cleared: it is **still there
  after 30 graces, with no mark**. The base gives the same result, so this is not a regression.
  The brief's Invariant and Success criterion ("however a move ends") cover this case, but its Design §1
  asks for a record only for a refused mark, and its test note expects none for an undecodable one.
  Decide whether to widen this change (write the record in that arm too) or to track it as its own issue.
  If it is deferred, the new comment at `crates/custodian/src/gc.rs:933-937` needs correcting: it says
  every dereference leaves a mark, a settlement record or an obligation, and this one leaves none.

- NEEDS-HUMAN [impl] — `crates/dst/tests/custodian.rs:9917`: **the GC-overlap simulation arm does not
  detect the defect it was added for.** The brief says both new arms are red on the base. With
  production reverted I ran each arm alone, with the mark changed under the move:
  - pass stops between the commits: red, 12 of 96 runs. This arm is sound.
  - GC pass overlaps the commits: **green, 0 of 576 runs red** (every change instant under the move ×
    every GC start in 0..72 half hops, both changes).

  The two commits are only a read and a commit apart, so GC never gets from its reference read to its
  swap in between. `gc_across` and `gc_between` (`:9939-9940`) are still true, because they record only
  when the pass began and ended, so the coverage leg certifies a window the base survives.
  The coverage leg also stays green on the patched tree with `require_absent(vacated_key(..))`
  removed from `crates/custodian/src/gc.rs:780`. The seeded leg caught that removal in 4 of 8 sweeps of
  50 seeds, and in the runs I read it did so through a mark changed after the move's last read, not
  through this overlap.
  Fix: delay the answer to the move's commit in the GC walk, as `rival` already does (`:9720`). With a
  delay of 16 half hops the base went red in 56 of 288 "replaced" runs, and the patch stayed green.
  Also assert a flag that GC's swap was attempted between the two commits.

- NEEDS-HUMAN [impl] — `crates/custodian/src/gc.rs:682`, `:690`, `:691`: **no test checks what GC
  answers after settling or holding.** The brief requires that a pass which settles a mark is not
  `Satisfied` (§4), nor one that holds a fragment for a record or a fresh mark (§2.1). I disabled
  `settled.any`, `sweep.settlement_held` and `settled.waiting` all at once, and **every `wyrd-custodian`
  test still passed**. GC could therefore certify a store as converged while a grace is still owed.
  The production code looks right; only the tests are missing. `collect_at`
  (`crates/custodian/tests/vacated_mark_settlement.rs:547`) checks only that the pass answered, and the
  `Partial` at `crates/custodian/src/vacated.rs:598` is also produced by a lost intent. Assert the
  answer of a pass that only settles, one that only holds an expired-lease fragment, and one that only
  leaves a waiting record. C5-mutants is still pending, so no gate has reported this.

- NEEDS-HUMAN [human] — `gate-logs/T4-batch-review.log:10`: **the gating rubric review has not run.**
  All three codex passes and their retries failed because the login token was revoked. That is an
  environment fault and says nothing against the patch, but it is why `check-gates.json` is `fail`.
  Sign in again and re-run it before sign-off.

- Minor, no action required: `crates/custodian/src/premark.rs:645-647` reports an unreadable standing
  record as `Unsettled`. The operator text for that (`crates/custodian/src/rebalance.rs:924`,
  `crates/custodian/src/reconstruction.rs:1789`) says a GC pass will mark the bytes, but GC never
  settles such a record. The `fault` field does say it waits for a human.

## Attempted to refute, and could not

- **Red→green.** Reproduced: 4 of 8 tests in `vacated_mark_settlement` fail with production reverted,
  and all 8 pass with the fix, three runs in a row. The tests drive the real `reconcile_step`.
- **GC's guards.** Each of these changes turned a crate test red: dropping the record check from the
  swap; dropping either read in the expired-lease arm, or swapping their order; keeping the record in
  the committed pre-mark; dropping the placement precondition in `settle`; never settling in GC.
- **Schedules.** 3,000 seeds of the seeded leg passed on the patch, as did a grid of 4,320 GC-overlap
  runs with the move's answer delayed by 0 to 24 half hops.
- **Other mark writers, by reading.** I found no order in which the post-restore pass
  (`crates/custodian/src/restore.rs:865`), the orphan-identity lap or the fragment-less sweep loses a
  debt. A restored record licenses no more than a restored mark already does. #1314 is a settled
  deferral and I did not pursue it.

<!-- pdca:leaf-complete -->

### Advisory — code-review

# Advisory review — code-review — NOT COMPLETED

<!-- pdca:leaf-status infra-empty -->

Failure class: **transient infra — safe to re-run.** The leaf exited non-zero either before emitting any work or on its own report of a transient API error (a lost connection, an overload or 5xx, a passing rate-limit rejection), and retries did not recover it — so it hit a rate limit or a transient API/network error rather than finishing its review of the diff; a sibling advisory leaf of a different family may already have covered it. See `check-advisory-code-review.error.log` in this bundle for the captured error.

- NEEDS-HUMAN — advisory leaf 'code-review' did not produce findings (leaf failed: Command '['systemd-run', '--user', '--scope', '--quiet', '--collect', '--property', 'MemoryMax=8G', '--property', 'MemorySwapMax=0', '--property', 'ManagedOOMMemoryPressure=kill', '--', 'codex', 'exec', '--sandbox', 'workspace-write', '--skip-git-repo-check', '-m', 'gpt-6-astra', '-c', 'model_reasoning_effort=xhigh', '-c', 'sandbox_workspace_write.network_access=true', '--json']' returned non-zero exit status 1.); re-run it or adjudicate by hand.

### Advisory — security-review

# Advisory review — security-review — NOT COMPLETED

<!-- pdca:leaf-status infra-empty -->

Failure class: **transient infra — safe to re-run.** The leaf exited non-zero either before emitting any work or on its own report of a transient API error (a lost connection, an overload or 5xx, a passing rate-limit rejection), and retries did not recover it — so it hit a rate limit or a transient API/network error rather than finishing its review of the diff; a sibling advisory leaf of a different family may already have covered it. See `check-advisory-security-review.error.log` in this bundle for the captured error.

- NEEDS-HUMAN — advisory leaf 'security-review' did not produce findings (leaf failed: Command '['systemd-run', '--user', '--scope', '--quiet', '--collect', '--property', 'MemoryMax=4G', '--property', 'MemorySwapMax=0', '--property', 'ManagedOOMMemoryPressure=kill', '--', 'codex', 'exec', '--sandbox', 'workspace-write', '--skip-git-repo-check', '-m', 'gpt-6-astra', '-c', 'model_reasoning_effort=xhigh', '-c', 'sandbox_workspace_write.network_access=true', '--json']' returned non-zero exit status 1.); re-run it or adjudicate by hand.

### Finding triage — shadow mode, does not route (docs/finding-triage.md)

**Would:** rebuild — 2 IMPL P0-P2 finding\(s\); gating gate red: T4 batched multi-pass rubric review \(3x codex, union, triaged\); 6 HUMAN finding\(s\) held for the handover.  
**Today's rule (auto-iterate, as `pdca flow` applies it) decides:** stop-for-human.  
**Success criterion met (model's view):** no.

| Type | Prio | Finding | Where | Source |
|---|---|---|---|---|
| IMPL | P1 | The new GC-overlap simulation arm is green on the base \(0 of 576 runs red\), and its coverage flags certify a window the base survives. | crates/dst/tests/custodian.rs:9917 | advisory adversary |
| HUMAN | P1 | The gating T4 batched rubric review failed: all three codex passes and their retries failed because the login token was revoked, so nothing was reviewed. | gate-logs/T4-batch-review.log:10 | T4-batch-review gate \(also raised by the adversary\) |
| HUMAN | P1 | The Check reviewer leaf failed with transient infra, so this bundle has no advisory review and must not be accepted until one exists. | check-review.md | Check reviewer |
| HUMAN | P1 | A vacated mark that is readable but does not decode still gets no settlement record, so an operator repair loses the grace \(fragment gone 2 ms after the move\) or leaks it for ever, on shipped stores. | crates/custodian/src/premark.rs:626 | advisory adversary |
| IMPL | P2 | No test checks GC's answer after a pass that only settles, only holds an expired-lease fragment, or only leaves a waiting record; disabling all three answer paths leaves every wyrd-custodian test green. | crates/custodian/src/gc.rs:682 | advisory adversary |
| HUMAN | P2 | The advisory 'code-review' leaf failed with transient infra and produced no findings. | check-advisory-code-review.md | advisory code-review |
| HUMAN | P2 | The advisory 'security-review' leaf failed with transient infra and produced no findings. | check-advisory-security-review.md | advisory security-review |
| HUMAN | P2 | The size backstop fired: the patch touches 16 production files and 7 test files, over the 15-file threshold. | — | size backstop |
| IMPL | P3 | An unreadable standing record is reported as \`Unsettled\`, with operator text saying a GC pass will mark the bytes, although GC never settles such a record. | crates/custodian/src/rebalance.rs:924 | advisory adversary |

Proposed follow-up issues (IMPL P3):

* Correct unsettled-vacated-mark operator text for an unreadable settlement record

Notes: The core test file goes red to green, and cargo xtask ci, C4-verify and diff coverage pass. However, the criterion also requires the GC-overlap simulation arm to be red on the base and its window to be reached, which the adversary refuted, and the gating T4 review never ran. The two older §6 items, the expired-lease read order and the move-back race, are plan-review findings already resolved: the brief now fixes the read order and tests it in \(f\) under Reclaim, which the adversary confirmed by mutation, and the race is tracked as #1314 and out of scope. I left both off the list, but they still need ticking in §6. The builder reports that a second read of the brief was refused by the permission check, so its claim that the criterion is met rests on notes from a single read. C5-mutants is pending and should also catch the untested answer paths.

## 6. NEEDS-HUMAN — items the human must clear before sign-off
- [ ] leaf died of transient infra (before emitting any work, or on its own report of a transient API error — safe to re-run) — re-run the Check reviewer; this bundle has no advisory review and must not be accepted until one exists.
- [ ] `crates/custodian/src/premark.rs:626`: **the same loss remains when the vacated mark is readable but does not decode.** That arm pins the mark and writes no settlement record, so nothing durable says the grace is owed. This is the brief's third case ("an operator later clears it or writes an old one … needs no crash and no race"), and unlike a refused mark it needs no store change (#1282) to happen. Failing case, run for both movers on the patched tree: seed `orphan:1:81:0` = `no mark`, make the move, then let the operator repair the mark, under the default `Defer`. Replaced by an old mark: the fragment is **gone 2 ms after the move**. Cleared: it is **still there after 30 graces, with no mark**. The base gives the same result, so this is not a regression. The brief's Invariant and Success criterion ("however a move ends") cover this case, but its Design §1 asks for a record only for a refused mark, and its test note expects none for an undecodable one. Decide whether to widen this change (write the record in that arm too) or to track it as its own issue. If it is deferred, the new comment at `crates/custodian/src/gc.rs:933-937` needs correcting: it says every dereference leaves a mark, a settlement record or an obligation, and this one leaves none.
- [ ] `crates/dst/tests/custodian.rs:9917`: **the GC-overlap simulation arm does not detect the defect it was added for.** The brief says both new arms are red on the base. With production reverted I ran each arm alone, with the mark changed under the move:
- [ ] `crates/custodian/src/gc.rs:682`, `:690`, `:691`: **no test checks what GC answers after settling or holding.** The brief requires that a pass which settles a mark is not `Satisfied` (§4), nor one that holds a fragment for a record or a fresh mark (§2.1). I disabled `settled.any`, `sweep.settlement_held` and `settled.waiting` all at once, and **every `wyrd-custodian` test still passed**. GC could therefore certify a store as converged while a grace is still owed. The production code looks right; only the tests are missing. `collect_at` (`crates/custodian/tests/vacated_mark_settlement.rs:547`) checks only that the pass answered, and the `Partial` at `crates/custodian/src/vacated.rs:598` is also produced by a lost intent. Assert the answer of a pass that only settles, one that only holds an expired-lease fragment, and one that only leaves a waiting record. C5-mutants is still pending, so no gate has reported this.
- [ ] `gate-logs/T4-batch-review.log:10`: **the gating rubric review has not run.** All three codex passes and their retries failed because the login token was revoked. That is an environment fault and says nothing against the patch, but it is why `check-gates.json` is `fail`. Sign in again and re-run it before sign-off.
- [ ] leaf died of transient infra (before emitting any work, or on its own report of a transient API error — safe to re-run) — advisory leaf 'code-review' did not produce findings (leaf failed: Command '['systemd-run', '--user', '--scope', '--quiet', '--collect', '--property', 'MemoryMax=8G', '--property', 'MemorySwapMax=0', '--property', 'ManagedOOMMemoryPressure=kill', '--', 'codex', 'exec', '--sandbox', 'workspace-write', '--skip-git-repo-check', '-m', 'gpt-6-astra', '-c', 'model_reasoning_effort=xhigh', '-c', 'sandbox_workspace_write.network_access=true', '--json']' returned non-zero exit status 1.); re-run it or adjudicate by hand.
- [ ] leaf died of transient infra (before emitting any work, or on its own report of a transient API error — safe to re-run) — advisory leaf 'security-review' did not produce findings (leaf failed: Command '['systemd-run', '--user', '--scope', '--quiet', '--collect', '--property', 'MemoryMax=4G', '--property', 'MemorySwapMax=0', '--property', 'ManagedOOMMemoryPressure=kill', '--', 'codex', 'exec', '--sandbox', 'workspace-write', '--skip-git-repo-check', '-m', 'gpt-6-astra', '-c', 'model_reasoning_effort=xhigh', '-c', 'sandbox_workspace_write.network_access=true', '--json']' returned non-zero exit status 1.); re-run it or adjudicate by hand.
- [ ] C5 surviving mutants on the bundle diff (cargo mutants --in-diff) NEVER RAN — deferred to the settled round, which did not run on this patch; `pdca run <id>` runs it
- [ ] T4 batched multi-pass rubric review (3x codex, union, triaged) FAILED (gating) — review-branch: only 0/3 passes produced a usable result after one retry — refusing to certify a thinner union. Re-run wh
- [ ] **The expired-lease hold specifies only half of the necessary read order.** `brief.md:99-102` requires a keyed debt read after the reference set, while §3 (`brief.md:109-118`) lets settlement atomically write the fresh mark and remove the debt. On the target, GC reads its orphan window before judging individual fragments (`crates/custodian/src/gc.rs:596`, `:782`), and the expired-lease branch deletes without another mark read (`:873-912`). Consequently, a per-position debt lookup during that judgement permits: GC reads no mark; settlement writes the fresh mark and removes the debt; GC reads no debt and deletes inside grace. The cited retirement precedent explicitly requires its obligation read **before the orphan window**, too (`gc.rs:581-584`); `crates/custodian/tests/retirement_routing.rs:2237-2244` describes precisely this failed ordering. Revise §2 to specify a bounded, safe debt-to-mark handoff, and require a regression with an expired pending entry, `ExpiredPendingPolicy::Reclaim`, and settlement parked between those reads. The existing simulation selected for extension uses `Defer` (`crates/dst/tests/custodian.rs:9723`), which cannot exercise this branch.
- [ ] **The move-back guarantee includes an existing reclamation race that deleting the debt does not fix.** `brief.md:29-31` promises GC never deletes the returned fragment, §2.2 removes its debt in the return move's pre-mark commit (`:103-105`), and `:146-148` requires an argument covering every ordering with a second move. Consider an unreleased expired pending entry, a state the target explicitly admits (`crates/custodian/src/gc.rs:63-64`): GC revokes it and reads the placement while the fragment is away; the return move then pre-marks, deletes the debt as proposed, and adopts; GC subsequently reads neither debt nor mark. Its earlier reference set excludes this position, so `gc.rs:873-912` deletes the now-live fragment. Moving the debt lookup before the orphan window does not close this schedule. The flat repoint pins the inode, not the pending entry (`crates/core/src/metadata/resolve.rs:1187-1206`), and adoption consumes the destination pre-mark (`crates/custodian/src/premark.rs:592-595`), so lease revocation does not prevent that return. This is an additional protocol problem, not merely durable settlement. Explicitly decide its scope/prerequisite in the brief and require an overlapping return-move test under `Reclaim`; the sequential return case and current `Defer` simulation cannot establish the stated guarantee.
- [ ] size backstop — this slice is behaving oversized: patch touches 16 production file(s), 7 test file(s) (threshold 15 production files). Recommend answering `iterate-plan` at sign-off and authoring the split in the re-plan (`pdca split`), rather than `iterate-do`: a slice that is too big yields implementation-shaped findings every round, and splitting authors briefs, which is Plan's beat.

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
- Iteration delta (if iterating): The settlement-record design is right: keep it. No independent review has run yet (Codex login revoked), so the reviewers see this patch for the first time next round. Close these three gaps; each was reproduced at sign-off. 1. A vacated mark that is READABLE but does not decode still loses the grace (`Vacated::Undecodable` in `adopt`, `crates/custodian/src/premark.rs:626`). With the mark `no mark`, for both movers under `Defer`: replaced by an old mark after the move, the fragment is gone 2 ms after the move; cleared, it is still there after 30 graces with no mark. In that arm also write the settlement record, in the same commit, keeping the `require` on the mark's exact bytes and never rewriting the mark. This widens the brief's Design §1, which asks for a record only for a refused mark; the success criterion ("however a move ends") covers it. - Test it for both movers, replaced and cleared, in `vacated_mark_settlement.rs`: kept one millisecond before the grace ends, gone after it, no row left over. - An undecodable run now leaves the same extra row as a refused one, so adjust the row comparison in `oversized_value_readers.rs` (`a_committed_move_leaves_a_vacated_mark`). - Update the comments and design docs that say only a refused mark leaves a record, and check that the comment at `crates/custodian/src/gc.rs:933-937` is then true. 2. The GC-overlap simulation arm detects nothing of its own (`crates/dst/tests/custodian.rs:9917`). On base production code, 0 of 384 overlap runs went red with the mark changed under the move; the runs that do go red also go red with no GC pass. Delay the answer to the move's commit in the GC walk, as `rival` already does (the adversary got red on base with 16 half hops). Make the coverage leg assert that GC attempted its swap between the move's two commits, not only that the pass began and ended around them. Quote the base red of this arm, with the mark changed under the move, in `build-notes.md`. 3. No test checks what GC answers. With `settled.any`, `sweep.settlement_held` and `settled.waiting` (`crates/custodian/src/gc.rs:682`, `:690`, `:691`) all removed, every wyrd-custodian test still passes. Assert the answer of a pass that only settles a record, one that only holds an expired-lease fragment, and one that only leaves a waiting record. Minor, while there: the operator text for an unreadable settlement record (`rebalance.rs:924`, `reconstruction.rs:1789`) says a GC pass will mark the bytes, but GC never settles such a record.
- By / date: Eduard Ralph / 2026-12-25

## 10. Act candidates (hints for the next Act review)
- Plan advisory: 2 finding(s); brief revised: yes (plan-advisory-*.md)
- (empty is the common case)
