# Brief — issue 511 / s3-bucket-operations

> The Plan artifact for #511 as a whole. **This bundle is split along the S3 verbs** (the human's
> call, 2026-12-13) into four children — see `split-proposal.md`; each child is the brief Do builds.
> This parent brief records the whole scope the children add up to. Line numbers are getwyrd/wyrd @
> `origin/main` `6a34d54`.

- **Slug:** s3-bucket-operations
- **Track:** alpha
- **Kind:** enhancement
- **Defect:** the S3 gateway has no bucket lifecycle. Every bucket-scoped method other than GET
  (listing) and `POST ?delete` answers `400 InvalidRequest` (`crates/gateway-s3/src/dispatch.rs:150-159`),
  the root path `/` (ListBuckets) answers the same (`dispatch.rs:162-169`), and `GET /b?location`
  is refused `501` by the subresource denylist (`crates/gateway-s3/src/routing.rs:24`). Nothing in
  the product writes the `bucket:{name}` record (`crates/core/src/metadata.rs:70-76`), yet listing
  (`crates/server/src/lib.rs:818-830`) and multipart Create (`crates/core/src/multipart/create.rs:700-706`)
  already require it — so on a live deployment no stock client can create the bucket those verbs
  need. Object PUT/GET/HEAD/DELETE never consult the record (`crates/server/src/lib.rs:341-366`,
  `:732-745`, `:772-800`).
- **Success criterion:** all four children of `split-proposal.md` are accepted; together they make
  `aws s3 mb s3://b`, `aws s3api head-bucket`, `aws s3api list-buckets`, `aws s3api
  get-bucket-location` and `aws s3 rb s3://b` behave as S3 does, object verbs answer `NoSuchBucket`
  for an absent bucket, and DeleteBucket can never leave an object or upload in a deleted bucket.
  Each child's own criterion is binding for that child.
- **Falsifiability:** per child (see each child brief): in-process, assertion-red tests against the
  real `Gateway` served through `wyrd_server::cli::serve_s3` (`crates/server/src/cli/s3_role.rs:437`)
  over `RedbMetadataStore::in_memory` (`crates/metadata-redb/src/lib.rs:159`). The base answers
  `400`/`501` or the wrong code to every request the children add, so each RED is an assertion
  failure.
- **Invariant to restore:** the bucket record is the single authority on bucket existence
  (ADR-0046 decision 1, `docs/design/adr/0046-bucket-model-real-namespace.md`): every S3 verb that
  names a bucket answers by it, and no write can leave an object, a session or an upload published
  under a bucket whose record is absent or being deleted (ADR-0046 decisions 4 and 5).
- **Repo + branch target:** getwyrd/wyrd @ main
- **Ordering note:** Plan-cap override: the human (2026-12-13, this session) put 511 and its
  split children in over the alpha cap at 6/6 (PLANNED 1098 670; BUILT 508 625 633;
  AWAITING_SIGNOFF selftest). Children chain 1 → 2, 1 → 3 → 4: see `split-proposal.md`.
- **Surfaces:** data
- **Difficulty:** high
- **Scope:** the five bucket verbs of the issue (CreateBucket, HeadBucket, ListBuckets,
  GetBucketLocation, DeleteBucket) through the protocol-neutral `ContainerGateway` seam
  (`crates/gateway-core/src/lib.rs:444-486`, ADR-0046 decision 6), plus the bucket-existence and
  deletion-fence preconditions on the object and multipart writes (ADR-0046 decisions 4–5,
  including the hand-written pin in multipart Complete's flip, `crates/core/src/multipart/complete.rs:1924-1926`,
  per the #1008 follow-up comment on #511). Split into four children along the verbs. / out of
  scope: bucket ACLs, policy, versioning, lifecycle, object lock, CORS and every other bucket
  subresource (they stay `501`); multi-owner semantics (`BucketAlreadyExists` for another owner's
  bucket); a paging contract on the container list (ADR-0046's second [OPEN] item, #507/#262);
  promoting buckets to namespace containers (ADR-0046 decision 3).
- **Repro instruction:** on `origin/main`, serve the gateway and send `PUT /b`, `HEAD /b`,
  `DELETE /b` (each `400 InvalidRequest`), `GET /` (`400`), `GET /b?location` (`501`).
- **External dependencies:** none
- **Test file:** per child — `crates/server/tests/s3_bucket_create_head.rs`,
  `crates/server/tests/s3_bucket_list_location.rs`, `crates/server/tests/s3_bucket_existence.rs`,
  `crates/server/tests/s3_bucket_delete.rs` (all new files).
- **Citations expected:** Do must cite path:line on the target branch for every change.
- **Prior-art check (triage cycles):** searched getwyrd/wyrd PRs (merged/open/closed) for `511` and
  by path (`crates/gateway-s3/src/dispatch.rs`, `crates/gateway-core/src/lib.rs`,
  `crates/core/src/metadata.rs`): no PR implements a bucket verb. Related, merged: #593 (ADR-0046,
  the design), #609 (bucket listing, reads the record), #908 / #1050 (multipart Create and
  Complete, pin the record). No closed or rejected attempt.
- **Disposition hint:** likely-fix

## STOP discipline

Draft only until Check sign-off. Pushing to a feature/draft branch and opening a
draft PR MAY happen during the cycle (useful for CI feedback). The PR MUST NOT be
marked ready before sign-off accepts.
