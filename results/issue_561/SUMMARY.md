# Result — issue 561 / helpers-commit-instant-already-fixed

## 1. Spec (from brief.md)              ← Check verifies against THIS
- Defect: none left. The issue says `write_new_object` and `write_new_object_placed` judge the
  commit's lease check against the time the call started, so an expired lease could never be seen. Both
  now take a clock closure and read it again for the commit: `commit_create(…, now_fn())` in
  `crates/core/src/write.rs:539` onward and `:609` onward.
- Success criterion: on `origin/main`, both helpers refuse a create whose lease lapsed by the commit
  instant. Pinned by tests already in the tree: `crates/core/tests/buffered_lease_lapse.rs`, and
  `a_lease_that_lapses_at_the_commit_instant_refuses_the_create` and
  `…_refuses_the_placed_create` in `crates/core/tests/buffered_lease_renewal.rs:758` and `:764`.
- Repo + branch target: getwyrd/wyrd @ main (no PR opens from this bundle)
- Scope: close the issue as completed / out of scope: the streaming path, which is #1276.

## 2. Disposition claimed               ← sign-off confirms or overrides
- Outcome: likely-close
- Confidence: medium
- Recommendation: (set by Do)

## 3. Correctness (Check — chain)
- C1 Spec: none — brief.md
- C2 Reproduction (red pre-fix): none — N/A — close disposition (no patch to verify)
- C3 Change: none — patch.diff
- C4 Verification (red→green): none — N/A — close disposition (no patch to verify)
- C5 Causal adequacy: none — reviewer + human sign-off

## 4. Conformance (Check — stack)
- T1 Structure: none — N/A — close disposition (no patch to verify)
- T2 Shape: none — N/A — close disposition (no patch to verify)
- T3 Runtime: none — N/A — close disposition (no patch to verify)
- T4 Contribution: none — N/A — close disposition (no patch to verify)
- T5 Judgment: none — reviewer + human sign-off
- T5 judgment: → see §5.

## 5. Advisory review (artifact-only, decorrelated)
Reviewer ran without build-notes.md. Summary:

# Advisory review — SKIPPED (close disposition)

The reviewer leaf was skipped: this bundle's Plan concluded a close / no-fix disposition (likely-close), so there is no patch to review.

- NEEDS-HUMAN — Confirm the close disposition 'likely-close' (no patch was built). Override to a fix path (iterate-to-Do) if the close is wrong.


### Finding triage — shadow mode, does not route (docs/finding-triage.md)

**Would:** stop-for-human — 1 HUMAN finding\(s\).  
**Today's rule (auto-iterate, as `pdca flow` applies it) decides:** stop-for-human.  
**Success criterion met (model's view):** no.

| Type | Prio | Finding | Where | Source |
|---|---|---|---|---|
| HUMAN | P2 | Confirm the 'likely-close' disposition for issue 561: the brief says the fix \(3130b60, PR #565\) and its commit-instant tests \(PR #1273\) are already on main, so no patch was built. | crates/core/src/write.rs:539 | check-review \(NEEDS-HUMAN\) |

Notes: This is a close bundle: no patch was built, every gate reports 'none' with 'N/A — close disposition', and the reviewer was skipped, so nothing in this round actually ran the pinning tests. criterion\_met is false because the round does not demonstrate the criterion, not because anything failed. The brief's evidence is commit 3130b60 \(PR #565\), the clock-closure re-read at write.rs:539/:609, and the tests in buffered\_lease\_lapse.rs and buffered\_lease\_renewal.rs:758/:764. Before accepting the close, the human may want to confirm those tests exist and pass on origin/main @ e343dac. The only open item is the human confirmation of the close, which is already listed in §6.

## 6. NEEDS-HUMAN — items the human must clear before sign-off
- [x] Confirm the close disposition 'likely-close' (no patch was built). Override to a fix path (iterate-to-Do) if the close is wrong.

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
- By / date: Eduard Ralph / 2026-12-27

## 10. Act candidates (hints for the next Act review)
- Plan advisory: 0 finding(s); brief revised: no (plan-advisory-*.md)
- (empty is the common case)
- The `wyrd put` clock comments cite #557 as tracking the remaining risk, but #557 is closed; update them (#561)
