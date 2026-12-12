# Result — issue 1083 / orphan-identity-cleanup-gate

## 1. Spec (from brief.md)              ← Check verifies against THIS
- Defect: decomposed instead of built as one cycle: the slice was judged to be more
  than one shippable outcome. The seams are set out in `split-proposal.md`; the
  original defect and scope are in `iteration-v9/brief.md`.
- Success criterion: the slice is decomposed, not built here — the child bundles
  issue_1175, issue_1176 each carry their own brief, and together they cover
  the goal of `iteration-v9/brief.md`. No patch lands in this bundle; each child is verified
  by its own cycle.
- Repo + branch target: getwyrd/wyrd @ main
- Scope: decomposition only: no patch, test or gate run belongs to this bundle. / out
  of scope: building any part of the original slice here — the child bundles
  carry that work.

## 2. Disposition claimed               ← sign-off confirms or overrides
- Outcome: split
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

The reviewer leaf was skipped: this bundle's Plan concluded a close / no-fix disposition (split), so there is no patch to review.

- NEEDS-HUMAN — Confirm the close disposition 'split' (no patch was built). Override to a fix path (iterate-to-Do) if the close is wrong.


## 6. NEEDS-HUMAN — items the human must clear before sign-off
- [x] Confirm the close disposition 'split' (no patch was built). Override to a fix path (iterate-to-Do) if the close is wrong.
- [x] **The cleanup is not safely one-time without child-2 active.** `brief.md:24-29,118-129,236-239` acknowledges move-created stale marks but puts child-2 (#1084) alongside this child, outside its scope; marker validity depends only on the restore generation. The target's committed repair writes and adopts a destination without clearing its existing mark (`crates/custodian/src/reconstruction.rs:1212-1226`; the repoint batch pins the root, not destination marks, `crates/core/src/metadata.rs:3577-3596`). A move away and back can therefore recreate a live stale-marked position after cleanup completes. Complete can then supersede it without refreshing that mark (`crates/core/src/multipart/complete.rs:1809-1848`), recreating the stated grace violation while the marker remains valid. Make child-2 a prerequisite for activation, or specify joint deployment and cleanup ordering; parallel development alone does not preserve the marker's invariant.
- [x] **J5's pending-only exception can release a previously blocked live `reclaiming` mark without fresh grace.** `brief.md:61-66,201-212` requires live/staged `reclaiming` marks to block, but pending-only ones to permit completion, followed by GC behaving as on the base. Start with the live-mark fixture J5 explicitly admits; run production Complete to supersede that inode. Complete installs a generation obligation without changing the mark (`crates/core/src/multipart/complete.rs:1809-1848`). The next lap now sees pending-only evidence and may open the gate. GC's `reclaiming` arm deletes immediately, checking neither grace nor the new obligation (`crates/custodian/src/gc.rs:672-679`). This contradicts J5's “after the marker, never resumed by GC without grace” promise. Add this live → Complete → pending-only transition to J5 and reconcile its safety requirement with the requested drain/GC liveness cycle; a current-reference-only blocker is insufficient.
- [x] **J3 demands incompatible outcomes for publication and records retirement.** `brief.md:54-58` says a published part awaiting the records drain blocks, then says publication permits dropping its mark, and records retirement leaves it “named by nothing.” Design also says “named by any staged record” blocks (`brief.md:215-218`). Production Complete publishes the root while installing a records-only obligation for the selected parts (`crates/core/src/multipart/complete.rs:149-157,1804-1854`): committed and staged references coexist, and removing part records does not itself remove the committed root. Define which class wins during that overlap and separate published, omitted and superseded-part fixtures. An unnamed outcome needs an explicit operation removing the committed reference; the stated sequence cannot verify all the promised verdicts.
- [x] **The declared prerequisite resolves, but its code is missing from the supplied target.** `dependency-state.json:2-5` lists #1013 as existing and COMPLETE. Nevertheless, `brief.md:116-121,184` assumes its retirement dispatch on the `main` target, whereas the actual `reconcile_step` dispatches only GC, scrub, reconstruction and rebalance (`crates/custodian/src/reconciliation.rs:138-167`), and the module list contains no retirement implementation (`crates/custodian/src/lib.rs:23-31`). `git merge-base --is-ancestor f54db83 HEAD` returned 1: the cited #1013 head is not in this base. G2/J3/J5 require production drains this checkout does not have. Revise the target/stack declaration to include the prerequisite head, or require its integration before Do; otherwise the promised tests require an undeclared second implementation.
- [x] **A reaper refusal still stops all marked GC, through an ordinary "complete, then delete" of a multipart object.** The retirement leg, including the records drain that retires a published upload's `part:`/`psum:` records, runs only inside `if reap(...)` (`crates/custodian/src/reconciliation.rs:190`). The cleanup blocks on any mark that a staged record names, whatever the mark's age (`crates/custodian/src/orphan_identity.rs:918-919`). A production `unlink` of a just-completed object writes fresh marks on positions its leftover `part:` records still name. While the reaper refuses, those records are never retired, so every lap blocks and the marker is never written. Because the marker gates the whole store, GC then reclaims no marked fragment anywhere, including plain unlink and overwrite marks. That is the outcome the D1 re-plan rejected ("Rejected (human, 2026-12-04)").
- [x] **a reaper refusal still keeps the marker from being written whenever a stale mark is staged-named.** The builder's own test shows this:
- [x] **A reaper refusal can still keep the marker unwritten for as long as it lasts, which contradicts D1's purpose.** The cleanup now runs whatever `reap()` answers (`crates/custodian/src/reconciliation.rs:216-224`). But the records drain that clears a published part's leftover `part:` records (`parts_step`, `crates/custodian/src/retirement.rs:946`) is part of the retirement leg, and that leg still runs only `if reap(...)` (`reconciliation.rs:190`). A stale mark that a leftover part record names blocks the lap (`crates/custodian/src/orphan_identity.rs:972-974`; J3b). Under a refusal, that block never clears.
- [x] C5 Causal adequacy — Assess the scheduled settled-round mutation results before accepting mutation coverage — `C5-mutants` remains pending with no log, so surviving mutants cannot be adjudicated from this round's evidence; the independent regression supports the stated cause (`check-gates.json:66`, `reviewer-red-green.log:716`).
- [x] **A reaper refusal still stops all marked GC. D1's decoupling only holds while no mark sits under a leftover `part:` record.** The cleanup now runs whatever `reap()` answered (`crates/custodian/src/reconciliation.rs:216-217`). But any mark that a staged record names blocks the lap (`crates/custodian/src/orphan_identity.rs:982-984`), and that includes fresh marks, not only stale ones. The records drain is the only thing that removes a published upload's `part:` records, and it runs inside the retirement leg, which is still behind `if reap(...)` (`reconciliation.rs:189-190`). So under a sustained refusal, that block never clears. **Concrete failing case** (production paths only, no planted marks): (1) commit a plain object with `commit_create` and publish a one-chunk upload with the production `complete_upload`; (2) make the reaper refuse, as in D1's `hold_drain(true)`; (3) delete both objects with the production inline `unlink`; (4) run 20 full passes, advancing the clock one grace window after each. **Observed:** no marker is ever written, the plain object's fragment is never reclaimed, and every lap blocks on the completed upload's `part:…:1` record. **Control** (same store, no refusal): the marker is written on step 1 and the plain fragment is reclaimed. This is the outcome the iteration-2 sign-off rejected ("a profile mismatch … stops all marked GC, plain unlink and overwrite marks included", brief *Alternatives considered*). It hits whenever the marker is not valid: at first deploy, and after every restore. The existing test `j3b_j3c_a_published_part_blocks_until_its_records_drain` already shows the mechanism: it certifies only after `hold_drain(false)` (`crates/custodian/tests/orphan_identity_cleanup.rs:1725`). Two claims are therefore unwarranted. The docs line "a refused budget profile pauses multipart retirement and nothing else" (`docs/design/architecture/06-runtime-view.md:92`; brief Production reach (d)) is not true. The docs' "clears without a human once the drain retires that part record" (same line) is true only while the reaper accepts. The docs also call the blocking case "a stale record an upload's staged parts still name", but a fresh delete mark blocks just the same. The fix needs a design decision, because it bends the brief's "named by any staged record ⇒ block" rule (J3b). Options include: run the `retire:records:` parts drain whatever the reaper answers (it writes no profile-sized multipart records); exempt `part:` records that a pending `retire:records:` obligation owes when the committed map names the same position; or state the dependency plainly in the docs and in D1.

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
- By / date: Eduard Ralph / 2026-12-08

## 10. Act candidates (hints for the next Act review)
- (empty is the common case)
