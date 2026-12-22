# Result — issue 1021 / bulk-delete-slash-bucket-already-refused

## 1. Spec (from brief.md)              ← Check verifies against THIS
- Defect: none left on `main`. #1021 reported that `POST /b%2Fa?delete` with a `<Delete>`
  body naming `k` answered `200` and deleted `b/a/k`, because the bulk route never checked the
  decoded bucket for `/`. On `origin/main @ 6f1e868` the bulk route refuses that request with
  `400 InvalidBucketName` before reading the body:
  `crates/gateway-s3/src/dispatch.rs:142-148` (`if bucket_name.contains('/') { return
  invalid_bucket_name(request_id); }`, placed before `delete_objects(...)` at `:149`), with the
  helper at `dispatch.rs:526-534`.
- Success criterion: the human confirms at sign-off that (a) `dispatch.rs:142-148` refuses
  a decoded bucket containing `/` on the bulk route before `delete_objects` runs, for every
  spelling of the marker, and (b) `crates/server/tests/s3_bucket_existence.rs:1101-1145`
  (`e_a_slash_in_the_decoded_bucket_is_refused_by_every_object_verb`) asserts
  `POST /photos%2Fsub?delete` → `400 InvalidBucketName` and that `photos/sub/k` survives. Then
  the tracker issue is closed with a comment naming PR #1233.
- Repo + branch target: getwyrd/wyrd @ main   (no PR opens from this bundle; the tracker
  action is the human's at sign-off)
- Scope: record that #1021 is fixed on `main` by PR #1233 and close the issue at sign-off. /
  out of scope: any code or test change. No test sends the encoded spelling
  `POST /b%2Fa?d%65lete` end to end. That is the only gap #1021's wording leaves, and it is not
  a defect: the encoded marker decodes into the same branch before the check. A test for it
  would be green before and after any change, so it cannot be a regression test. File it as a
  separate test-only issue if the maintainer wants it pinned.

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
| HUMAN | P1 | Confirm the 'likely-close' disposition: no patch was built, and issue #1021 is to be closed as already fixed on main by PR #1233. | crates/gateway-s3/src/dispatch.rs:142-148 | reviewer \(advisory review, skipped for close disposition\) NEEDS-HUMAN |

Notes: This is a close-disposition bundle, so no patch, builder, reviewer or gates ran; every gate row is 'none' and none of them gates. The success criterion is a human confirmation at sign-off, so the gates and reviewers cannot show it is met yet. Plan's evidence says it holds on origin/main @ 6f1e868 \(the check runs before delete\_objects and covers the encoded ?d%65lete spelling through DecodedQuery\). The one gap the brief names is that no end-to-end test sends POST /b%2Fa?d%65lete; the brief places it out of scope as an optional test-only follow-up. If the human wants it pinned, a suitable issue title is 'Add end-to-end test for bulk delete with encoded ?d%65lete on a slash bucket'. The only open item is the existing §6 row to confirm or override the close.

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
- By / date: Eduard Ralph / 2026-12-21

## 10. Act candidates (hints for the next Act review)
- Plan advisory: 0 finding(s); brief revised: no (plan-advisory-*.md)
- (empty is the common case)
