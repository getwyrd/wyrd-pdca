# Brief — issue 1182 / older-custodian-after-certification-is-forbidden

> **No code ships from this bundle.** The rule that rules the failing sequence out was written after the
> issue was filed. The brief records why, so that sign-off can close it.

- **Slug:** older-custodian-after-certification-is-forbidden
- **Track:** alpha
- **Defect:** the issue describes a custodian one release older taking over after a newer one has certified
  the orphan-identity cleanup. The older one leaves stale marks, nothing walks the ledger again, and GC can
  then reclaim a fragment inside a reader's grace. It asks for a decision among release ordering, a runbook
  step, or at least naming the limit in the docs. The limit has been set and named since: until the first
  production release **no** older custodian may run on such a store.
- **Success criterion:** the sequence is outside what the project supports, and the docs say so, on `main`
  @ `40298bb`: architecture section 8.7 (`docs/design/architecture/08-crosscutting-concepts.md:95`) says
  that until the first production release no custodian older than the settlement record (#1311) may run on a
  store once one may exist: "no rolling upgrade, no rollback". `crates/custodian/src/vacated.rs:43-52`
  repeats it and cites ADR-0050 decision 7. An older custodian that still has the fault of the issue's
  step 3 (before #1175) is also older than #1311, so the rule covers it on every such store.
  And the last part of the issue's "Done when" is met: `crates/custodian/src/orphan_identity.rs` on `main`
  no longer calls an older custodian's marks a one-time population without naming the rollback case. At
  `40298bb` it still does (`:171-172`). The correction ships with #1181, so this part holds only once
  #1181's PR has **merged**.
- **Falsifiability:** the close is wrong if the project means to support a custodian rollback before the
  first production release, or if a store on which no settlement record can exist yet matters: section 8.7
  forbids the older custodian only "once one may exist". No gate evaluates this.
- **Repo + branch target:** getwyrd/wyrd @ main
- **Depends on:** 1181
- **Ordering note:** one stale comment remains: `crates/custodian/src/orphan_identity.rs:171-172` still
  calls an older custodian's marks a one-time population. #1181's brief carries that correction, in the
  same crate, and this issue's "Done when" asks for it, so #1181 comes first. A close brief does not count towards the intake cap.
- **Surfaces:** data
- **Difficulty:** low
- **Scope:** close the issue as settled by the later rule. / out of scope: rolling upgrades and rollbacks
  after the first production release, which ADR-0050 (Proposed) governs; the comment above (#1181).
- **Repro instruction:** not reproduced. Read section 8.7 and `vacated.rs:43-52`, then the issue's steps 2
  and 3.
- **External dependencies:** none
- **Test file:** none, no code ships
- **Verification posture:** a close with no production change. The human confirms at sign-off that the rule
  covers the case, and that the corrected sentence is on `main`: `git -C <checkout> fetch`, then
  `git -C <checkout> grep -n "one-time" origin/main -- crates/custodian/src/orphan_identity.rs`. `Depends on`
  only orders the two bundles in a run, and does not wait for the merge. So until the sentence is on `main`,
  do not accept this close, unless the human waives that part in so many words. If #1181 is dropped, keep
  this issue open for the comment.
- **Citations expected:** none beyond the above
- **Prior-art check (triage cycles):** by path: #1175 and #1176 (merged as PRs #1177 and #1178) are the
  change the issue is about; #1311 brought the rule.
- **Disposition hint:** likely-close

## STOP discipline

Nothing to build and nothing to publish. The tracker action is the human's.

Plan-review response (2026-12-28): the finding holds; brief revised. The documentation part of "Done when" is now part of the
success criterion, `Depends on: 1181` puts this bundle after it, and sign-off checks the sentence on `main`
before accepting. **For the human:** the new `Depends on` changes the order of the batch. Without a merge
of #1181 in between, this close has to wait or needs your waiver.
