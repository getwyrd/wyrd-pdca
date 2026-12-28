# Result — issue 1209 / aws-chunked-trailing-bytes-duplicate

## 1. Spec (from brief.md)              ← Check verifies against THIS
- Defect: none left. The issue says the `aws-chunked` decoder stops at the final chunk without
  looking for more bytes. It was filed against `2b91da2`, a branch that did not have #1192 yet. The
  decoder now reads the transport to its end after the final chunk and refuses any extra byte
  (`expect_transport_end`, `crates/gateway-s3/src/streaming.rs:474-480`).
- Success criterion: on `origin/main`, a signed `aws-chunked` body with bytes after its final chunk is
  answered `400 InvalidRequest` and commits nothing. Pinned for PutObject by
  `bytes_after_the_terminating_chunk_are_refused_and_nothing_is_written`
  (`crates/server/tests/s3_aws_chunked_body_end.rs:368`) and for UploadPart by
  `crates/server/tests/s3_multipart_parts.rs:1898-1930`. Create and Abort, the two verbs the issue
  names, run the same decoder over the buffered body (`verify_intact`,
  `crates/gateway-s3/src/multipart.rs`) before they call the store. They have no test of their own for
  this case.
- Repo + branch target: getwyrd/wyrd @ main (no PR opens from this bundle)
- Scope: close the issue as a duplicate / out of scope: a request-body deadline, which is #1191.

## 2. Disposition claimed               ← sign-off confirms or overrides
- Outcome: duplicate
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

The reviewer leaf was skipped: this bundle's Plan concluded a close / no-fix disposition (duplicate), so there is no patch to review.

- NEEDS-HUMAN — Confirm the close disposition 'duplicate' (no patch was built). Override to a fix path (iterate-to-Do) if the close is wrong.


### Finding triage — shadow mode, does not route (docs/finding-triage.md)

**Would:** stop-for-human — 1 HUMAN finding\(s\).  
**Today's rule (auto-iterate, as `pdca flow` applies it) decides:** stop-for-human.  
**Success criterion met (model's view):** yes.

| Type | Prio | Finding | Where | Source |
|---|---|---|---|---|
| HUMAN | P1 | Confirm the close disposition 'duplicate' of #1192 \(no patch was built\), or override to a fix path \(iterate-to-Do\) if the close is wrong. | crates/gateway-s3/src/streaming.rs:474-480 | check-review \(advisory reviewer, skipped for close disposition\) |

Notes: No gate or reviewer actually ran this round: every C/T row is 'none', and the review was skipped for the close disposition. The criterion is judged met only on the brief's cited evidence: on origin/main the PutObject test \(s3\_aws\_chunked\_body\_end.rs:368\) and the UploadPart test \(s3\_multipart\_parts.rs:1898-1930\) pin the 400 InvalidRequest refusal. The brief itself says CreateMultipartUpload and AbortMultipartUpload, the two verbs the issue names, have no test of their own for trailing bytes. They rely on the shared decoder through verify\_intact. If you confirm the close, consider a follow-up issue adding those two tests. The request-body deadline is out of scope and tracked as #1191.

## 6. NEEDS-HUMAN — items the human must clear before sign-off
- [x] Confirm the close disposition 'duplicate' (no patch was built). Override to a fix path (iterate-to-Do) if the close is wrong.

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
- Add a test that Create and Abort refuse bytes after the final aws-chunked chunk (#1209)
