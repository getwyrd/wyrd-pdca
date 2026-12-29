# Result — issue 1329 / metadata-seam-multi-read-adr-delivered

## 1. Spec (from brief.md)              ← Check verifies against THIS
- Defect: nothing left to build, if the human accepts one gap (see *Verification posture*). #1329
  asked whether the metadata store interface should gain a read of
  several keys at once (`get_many`) and a precondition that a key range is empty. Its deliverable is an ADR
  that settles both, and, if accepted, conformance clauses that run on every implementation, the simulated
  stores included.
- Success criterion: each deliverable is on `main` @ `40298bb`:
  (1) `docs/design/adr/0051-multi-key-read-on-the-metadata-seam.md` (PR #1341) decides both: `get_many` is
  added, with semantics and per-backend cost, and the range precondition is not, with reasons and what
  would reopen it;
  (2) `get_many` is a required method of `MetadataStore` (`crates/traits/src/lib.rs:1848`; #1343, closed);
  (3) the shared suite, which the redb, FoundationDB and TiKV crates and the simulated stores
  (`crates/dst/tests/conformance.rs`) run, has clauses for points 1 to 4 of the ADR's contract: by
  position, one cut and current, the cap, and the value ceiling
  (`crates/metadata-conformance/src/lib.rs:2221-2226`);
  (4) point 5, "whole or `Err`" (a retry starts the whole read again at a fresh version), is tested where a
  retry exists: in unit tests of FoundationDB's read loop (`crates/metadata-fdb/src/lib.rs:2275` onward).
  redb and TiKV have no retry inside `get_many`: one read transaction, and one `batch_get` whose error ends
  the call (`crates/metadata-tikv/src/lib.rs:1181-1207`). The shared suite has no clause for it, and none
  for point 6 ("a read, not a guard");
  (5) the human accepts (4) in place of the shared clauses that the ADR promised for all six points
  (`0051-…:174-179`), or a follow-up issue owns them.
- Repo + branch target: getwyrd/wyrd @ main
- Scope: close the issue as delivered. / out of scope: the callers (#1345, #1346 closed; the rest of
  #1328 is its own bundle; #1351 is open); the allocator gap #1249, which stays open and which the ADR
  hands back to the metadata model.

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
| HUMAN | P1 | Confirm or override the 'likely-close' disposition for #1329; no patch was built, and the round is a close. | brief.md:52 | reviewer \(NEEDS-HUMAN, close disposition\) |
| HUMAN | P1 | The shared conformance suite has no clause for ADR-0051 point 5 \(whole-read retry at a fresh version\) or point 6 \(a read, not a guard\), although the ADR promises shared coverage for all six points. | crates/metadata-conformance/src/lib.rs:2221-2226 | open-items §6 \(plan-review finding\) |

Notes: This is a close with no patch, so no gate evaluated anything and the reviewer was skipped. The brief has already been revised to answer the plan-review finding: it now separates the shared suite's coverage of points 1–4 from point 5, which only FoundationDB's own unit tests cover, and it notes that point 6 has no clause at all. What remains is the human's decision. Criterion \(5\), the human accepting that gap or a follow-up issue owning it, is not yet satisfied, which is why criterion\_met is false. Facts \(1\)–\(4\) rest on Plan's reading of main @ 40298bb, and the human should confirm them at sign-off. If the gap should be closed rather than accepted, file a follow-up issue before accepting the close. The brief raises a second decision: ADR-0051 still reads 'status: Proposed', as do ADR-0044, 0045 and 0048 to 0050. If #1329 should stay open until the ADR is marked Accepted, do not accept the close.

## 6. NEEDS-HUMAN — items the human must clear before sign-off
- [x] Confirm the close disposition 'likely-close' (no patch was built). Override to a fix path (iterate-to-Do) if the close is wrong.
- [x] **The closure criterion does not establish the promised error-semantics coverage.** `brief.md:8` says “none left to build,” while `brief.md:17–21` verifies that conformance clauses exist. The tracker deliverable (`notes.json`, body) calls for “conformance clauses that run on every implementation, including the simulated stores.” On the pinned target, `docs/design/adr/0051-multi-key-read-on-the-metadata-seam.md:79–81` requires whole-read retries at a fresh version, and lines 174–179 promise conformance coverage for all six points. However, `crates/metadata-conformance/src/lib.rs:2222–2226` wires value-ceiling, positional, current, one-cut and cap checks; those checks do not force a failed read and retry. The relevant retry test exists separately in `crates/metadata-fdb/src/lib.rs:2275`, against FDB's internal retry loop, rather than in the suite every implementation runs. The brief's existence check therefore passes without resolving this discrepancy. Revise the closure evidence to distinguish shared coverage from backend-specific retry coverage, and explicitly put acceptance of that substitution—or an outstanding conformance follow-up—to human sign-off instead of claiming unconditional completion.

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
