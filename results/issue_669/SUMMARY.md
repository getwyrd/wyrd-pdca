# Result — issue 669 / multipart-upload-part

## 1. Spec (from brief.md)              ← Check verifies against THIS
- Defect: decomposed instead of built as one cycle: the slice was judged to be more
  than one shippable outcome. The seams are set out in `split-proposal.md`; the
  original defect and scope are in `iteration-v2/brief.md`.
- Success criterion: the slice is decomposed, not built here — the child bundles
  issue_1192, issue_1193, issue_1194 each carry their own brief, and together they cover
  the goal of `iteration-v2/brief.md`. No patch lands in this bundle; each child is verified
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
- [x] **The placement fleet that `store_topology` builds makes any drain record either do nothing or stop all multipart uploads.** `crates/server/src/multipart.rs:482-492` builds the topology from `chunks.placement(fragments)`. No production store overrides that method, so it returns the default identity list `0..k+m` (`crates/traits/src/lib.rs:1208-1210`), and each entry gets its own made-up failure domain. Staging removes every server that has a `desired:dserver:` record before it places (`crates/core/src/multipart/stage.rs:1517-1520`). Under the default RS(6,3) (`crates/server/src/lib.rs:57`), a drain record for any id in 0..=8 leaves 8 domains for 9 fragments. The result is `Stop::Placement`, so every UploadPart in the deployment answers 500. Meanwhile single PUT ignores drain records and keeps writing to that server. A drain of any id ≥ 9 has no effect at all. This is latent today: only `custodian::desired_state::set_lifecycle` (`crates/custodian/src/desired_state.rs:143-151`) writes such records, and nothing shipped calls it. The open question is whether UploadPart should place on the real fleet, which is a scope and architecture decision, not a builder fix.
- [x] **The payload-integrity guarantee exceeds its oracle and conflicts with streaming.** `brief.md:28-30` promises “nothing is staged (ListParts unchanged),” and `brief.md:89-92` repeats that mismatched payloads stage nothing, while `brief.md:95-96` requires streaming without whole-part buffering. Core writes full chunks before reaching EOF (`crates/core/src/multipart/stage.rs:2098-2115`); `ListParts` exposes only **committed** parts (`crates/gateway-core/src/lib.rs:810`). Even the cited plain-PUT behavior checks the digest after writing temporary chunks (`crates/server/src/lib.rs:418-443`). Thus ListParts can remain unchanged while staging has occurred. Revise B and the invariant to require no part commit/replacement on mismatch, explicitly allowing tracked temporary residue; use a multi-chunk mismatch to exercise that boundary. Literal zero staging would require a different ingestion design outside the stated scope.
- [x] **The scope omits existing assertions that contradict the new behavior.** The criterion and `Test file` name only the new suite (`brief.md:17`, `:109`), while the listed scope mentions production code, docs and matrix updates (`brief.md:93-107`). On the supplied target, `crates/server/tests/s3_multipart_routing.rs:703-710` requires these three operations to return `501`; `crates/server/tests/multipart_gateway_seam.rs:109-111` invokes checks requiring their real adapter methods to return `NotImplemented` (`:159-166`, `:188-203`). Its sentinel also requires zero multipart dispatches (`:389-403`). Add explicit scope to reconcile the affected assertions on the assembled #668 base and run both existing suites alongside the new suite, retaining malformed-query and no-object-fallthrough coverage. Passing the new file alone does not resolve these incompatible contracts; do not assume #668 removes assertions for operations this child owns.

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
- By / date: Eduard Ralph / 2026-12-10

## 10. Act candidates (hints for the next Act review)
- (empty is the common case)
