# Result — issue 1182 / older-custodian-after-certification-is-forbidden

## 1. Spec (from brief.md)              ← Check verifies against THIS
- Defect: the issue describes a custodian one release older taking over after a newer one has certified
  the orphan-identity cleanup. The older one leaves stale marks, nothing walks the ledger again, and GC can
  then reclaim a fragment inside a reader's grace. It asks for a decision among release ordering, a runbook
  step, or at least naming the limit in the docs. The limit has been set and named since: until the first
  production release **no** older custodian may run on such a store.
- Success criterion: the sequence is outside what the project supports, and the docs say so, on `main`
  @ `40298bb`: architecture section 8.7 (`docs/design/architecture/08-crosscutting-concepts.md:95`) says
  that until the first production release no custodian older than the settlement record (#1311) may run on a
  store once one may exist: "no rolling upgrade, no rollback". `crates/custodian/src/vacated.rs:43-52`
  repeats it and cites ADR-0050 decision 7. An older custodian that still has the fault of the issue's
  step 3 (before #1175) is also older than #1311, so the rule covers it on every such store.
  And the last part of the issue's "Done when" is met: `crates/custodian/src/orphan_identity.rs` on `main`
  no longer calls an older custodian's marks a one-time population without naming the rollback case. At
  `40298bb` it still does (`:171-172`). The correction ships with #1181, so this part holds only once
  #1181's PR has **merged**.
- Repo + branch target: getwyrd/wyrd @ main
- Scope: close the issue as settled by the later rule. / out of scope: rolling upgrades and rollbacks
  after the first production release, which ADR-0050 (Proposed) governs; the comment above (#1181).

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

**Would:** stop-for-human — 2 HUMAN finding\(s\).  
**Today's rule (auto-iterate, as `pdca flow` applies it) decides:** stop-for-human.  
**Success criterion met (model's view):** no.

| Type | Prio | Finding | Where | Source |
|---|---|---|---|---|
| HUMAN | P1 | The human must confirm or override the 'likely-close' disposition, since no patch was built and no reviewer ran. | — | check-review.md \(reviewer NEEDS-HUMAN\) / §6 open items |
| HUMAN | P1 | Part of the success criterion is not yet met: the corrected 'one-time population' sentence must be on main via #1181's merged PR, or the human must waive that part explicitly. | crates/custodian/src/orphan\_identity.rs:171-172 | §6 open items \(plan-review finding\) |

Notes: This is a close bundle: no patch exists, every gate is 'none' \(not configured, not unverifiable\), and the reviewer was skipped, so nothing automated tested the claim that the rule covers the case. The brief was already revised in response to the plan-review finding. The documentation correction is now part of the success criterion, and sign-off must check it on main. The §6 item cites older brief line numbers, but its substance is handled by the revision. What remains open is the actual state of #1181. Before accepting, run \`git -C &lt;checkout&gt; fetch\`, then \`git -C &lt;checkout&gt; grep -n "one-time" origin/main -- crates/custodian/src/orphan\_identity.rs\`. Accept only if the sentence is corrected, or give an explicit written waiver. If #1181 is dropped, keep this issue open. Also weigh the brief's falsifiability conditions: whether a rollback before the first production release is ever meant to be supported, and whether stores where no settlement record can exist yet matter.

## 6. NEEDS-HUMAN — items the human must clear before sign-off
- [x] Confirm the close disposition 'likely-close' (no patch was built). Override to a fix path (iterate-to-Do) if the close is wrong.
- [x] **Closure can precede a required documentation correction.** `notes.json:1` (“Done when”) requires that the docs “no longer describe an older custodian's marks as a one-time population without naming the rollback case.” At the target revision, `crates/custodian/src/orphan_identity.rs:171-172` still makes that claim. `brief.md:23-25,28-35` assigns the correction to #1181, excludes it from this bundle, declares no external dependencies, and says only to keep this issue open if #1181 is *dropped*. An active but unmerged #1181 therefore leaves the stated success criterion satisfied while the tracker's completion requirement is not. Neither #1181's record nor `dependency-state.json` is supplied, so its promised scope and state cannot be verified. Revise the brief to declare #1181 as a closure prerequisite and require evidence that the correction has landed on `main` before closing, or explicitly seek a human waiver of this completion requirement.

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
- By / date: Eduard Ralph / 2026-12-28

## 10. Act candidates (hints for the next Act review)
- Plan advisory: 1 finding(s); brief revised: yes (plan-advisory-*.md)
- (empty is the common case)
