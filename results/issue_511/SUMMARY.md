# Result — issue 511 / s3-bucket-operations

## 1. Spec (from brief.md)              ← Check verifies against THIS
- Defect: the S3 gateway has no bucket lifecycle. Every bucket-scoped method other than GET
  (listing) and `POST ?delete` answers `400 InvalidRequest` (`crates/gateway-s3/src/dispatch.rs:150-159`),
  the root path `/` (ListBuckets) answers the same (`dispatch.rs:162-169`), and `GET /b?location`
  is refused `501` by the subresource denylist (`crates/gateway-s3/src/routing.rs:24`). Nothing in
  the product writes the `bucket:{name}` record (`crates/core/src/metadata.rs:70-76`), yet listing
  (`crates/server/src/lib.rs:818-830`) and multipart Create (`crates/core/src/multipart/create.rs:700-706`)
  already require it — so on a live deployment no stock client can create the bucket those verbs
  need. Object PUT/GET/HEAD/DELETE never consult the record (`crates/server/src/lib.rs:341-366`,
  `:732-745`, `:772-800`).
- Success criterion: all four children of `split-proposal.md` are accepted; together they make
  `aws s3 mb s3://b`, `aws s3api head-bucket`, `aws s3api list-buckets`, `aws s3api
  get-bucket-location` and `aws s3 rb s3://b` behave as S3 does, object verbs answer `NoSuchBucket`
  for an absent bucket, and DeleteBucket can never leave an object or upload in a deleted bucket.
  Each child's own criterion is binding for that child.
- Repo + branch target: getwyrd/wyrd @ main
- Scope: the five bucket verbs of the issue (CreateBucket, HeadBucket, ListBuckets,
  GetBucketLocation, DeleteBucket) through the protocol-neutral `ContainerGateway` seam
  (`crates/gateway-core/src/lib.rs:444-486`, ADR-0046 decision 6), plus the bucket-existence and
  deletion-fence preconditions on the object and multipart writes (ADR-0046 decisions 4–5,
  including the hand-written pin in multipart Complete's flip, `crates/core/src/multipart/complete.rs:1924-1926`,
  per the #1008 follow-up comment on #511). Split into four children along the verbs. / out of
  scope: bucket ACLs, policy, versioning, lifecycle, object lock, CORS and every other bucket
  subresource (they stay `501`); multi-owner semantics (`BucketAlreadyExists` for another owner's
  bucket); a paging contract on the container list (ADR-0046's second [OPEN] item, #507/#262);
  promoting buckets to namespace containers (ADR-0046 decision 3).

## 2. Disposition claimed               ← sign-off confirms or overrides
- Outcome: likely-fix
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


### Finding triage — shadow mode, does not route (docs/finding-triage.md)

Triage unavailable this round: ModuleNotFoundError: No module named 'anthropic'

## 6. NEEDS-HUMAN — items the human must clear before sign-off
- [x] Confirm the close disposition 'split' (no patch was built). Override to a fix path (iterate-to-Do) if the close is wrong.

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
- By / date: Eduard Ralph / 2026-12-13

## 10. Act candidates (hints for the next Act review)
- (empty is the common case)
