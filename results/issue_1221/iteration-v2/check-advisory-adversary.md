# Adversarial review — issue #1221 (s3: CreateBucket and HeadBucket)

I re-ran the proof in a scratch copy of `$PDCA_TARGET` (cargo 1.96, so the toolchain was available) and sent extra requests at the new route. The fix holds against everything I sent. What is left is two scope calls behind the failing T4 gate, plus two small test notes.

## What I tried and could not break

- **The red→green proof is real.** On the base (new test file only, `bucket.rs` removed, server diff reverted), `crates/server/tests/s3_bucket_create_head.rs` builds and all 11 legs fail by assertion. With the patch, all of them pass. This matches `gate-logs/C4-verify.log`. The legs drive the production path (`serve_s3` → `dispatch` → `bucket::create_bucket` → `Gateway::create_container` on redb). Nothing is mocked except the commit-holding store wrapper the brief asks for.
- **Leg (C) catches the defect it exists for.** I removed `.require_absent(key.clone())` at `crates/server/src/lib.rs:839`, and (C) failed with `left: [(200, None), (200, None)]`. I restored it and ran (C) 30 times: 30 passes, no flakes. The counter is now published under the lock (`s3_bucket_create_head.rs:149-155`), which fixes last round's out-of-order publish.
- **Last round's findings are fixed. I re-checked each over the wire:**
  - `PUT /x?metadataJournalTable`, `?abac`, `?session`, `?list-type=2` and `?prefix=a` all get `501` with no record written. `?uploads` gets `400 InvalidArgument`.
  - `<Tags>` gets `501`.
  - `EU` resolves to `eu-west-1`.
  - HEAD 200 and 404 both declare `content-length: 0`.
  - The `UNSIGNED-PAYLOAD` and `aws-chunked` bodies are parsed after de-framing.
- **Other inputs I tried, all handled correctly:**
  - XML bodies wrapped in a CDATA section, with a character entity, with a comment child, or with a byte-order mark plus XML declaration: all `200`.
  - ` us-east-1 ` with spaces around it, and lower-case `eu`: `400 IllegalLocationConstraintException`, no record.
  - Repeated object-lock headers `false` then `true`: `501`, no record.
  - `PUT /pho%74os2` creates `photos2`, and `PUT /slashy/` creates `slashy`.
- **The two naming-rule copies agree.** `crates/gateway-s3/src/bucket.rs:57-74` and `crates/validate/tests/smoke_loopback.rs:1371-1388` are the same rules, as the brief requires.
- **Not raised:**
  - A `CreateBucketConfiguration` root in a foreign XML namespace gets `200`. Namespaces are not checked anywhere else either, and it is harmless.
  - `PUT /b?x-id=PutBucketVersioning` creates the bucket. Real S3 ignores `x-id` too.
  - The pre-existing `now_millis` `unwrap_or(0)` (`crates/server/src/lib.rs:1141`) is old debt, not this diff's.
  - The unbounded body read (#1191) and the seeded Tier-0 DST (#1226, a deterministic simulation test) carry deferral markers, so they are settled.

## Findings

- NEEDS-HUMAN [human] — `crates/gateway-s3/src/bucket.rs:216` (only `x-amz-bucket-object-lock-enabled` is checked, `:37`). The create ignores ACL, grant and ownership headers and still answers 200. I reproduced it: `PUT /probeNNN` with `x-amz-acl: public-read`, with `x-amz-grant-full-control: id=abc`, or with `x-amz-object-ownership: ObjectWriter` each gets `200` and writes a record. The client thinks the bucket is public or ObjectWriter-owned, and it is neither. This is the rubric's *silent success* class, and it is 2 of the 4 blocking T4 findings (`gate-logs/T4-batch-review.log`).
  - **Why this is not a builder defect.** The brief scopes these headers out on purpose ("ACL / policy / ownership headers beyond refusing object lock", `brief.md:119-120`). The project already ignores them on object writes: I reproduced `PUT /photos/k` with `x-amz-acl: public-read` and `x-amz-server-side-encryption: aws:kms` → `200` (`crates/gateway-s3/src/dispatch.rs:219`). Another auto-iteration would either go outside the brief or fail T4 again.
  - **A human has to choose one of two:**
    - (a) Widen the scope. Refuse non-default values with `501`: any `x-amz-grant-*`, `x-amz-acl` other than `private`, and `x-amz-object-ownership` other than `BucketOwnerEnforced`. Keep the defaults accepted so clients that send `x-amz-acl: private` on mkdir still work. Ideally do the same on object PUT.
    - (b) Record a rejection with a tracking issue that covers both CreateBucket and object PUT, so the T4 finding is settled.
- NEEDS-HUMAN [human] — `crates/gateway-s3/src/bucket.rs:71`. T4's other blocking finding is that S3 now reserves the `-an` suffix (account-regional namespaces), so `photos-an` would be created here. I could not check AWS's current list offline. The brief says to follow the validator's copy, `crates/validate/tests/smoke_loopback.rs:1385`, which has the same five suffixes. So the patch follows the brief.
  - **The human call:** which source wins, the brief's pinned copy or AWS's current rules? If AWS wins, add `-an` to both lists in the same change. Changing only the gateway would break the brief's "the two must agree".
  - **Cost:** the fix itself is two lines.
- NEEDS-HUMAN [impl] — `crates/gateway-s3/src/bucket.rs:290` and `crates/server/src/lib.rs:822-824`. No test covers the create commit's error path (`gate-logs/C4-diff-cov.log`, MISS on `bucket.rs:290`). The doc comment claims that an unknown commit outcome (`CommitUnknownResult`) "propagates as the error it is" and is never reported as `Created` or `AlreadyExists` (the rubric's *Transactions* class). Today that is a plain `?`. But a refactor that maps `Err` to `AlreadyExists` (a `409`, which tells the client "nothing happened") would pass every leg.
  - **Fix:** the `Held` wrapper already intercepts every `bucket:` commit (`crates/server/tests/s3_bucket_create_head.rs:173-199`). Add a leg where it returns `Err(CommitUnknownResult)` and assert `500 InternalError` (not 200 or 409). Low severity; worth doing only if the round rebuilds anyway.
- Informational, no action needed: leg (C) rejects a correct create that skips the pre-read. I disabled the `get` at `crates/server/src/lib.rs:827`, leaving `require_absent` alone to decide, which ADR-0046 decision 4 says is enough. (B) still passed. (C) failed after the 10 s `OVERLAP_WAIT` with "the two creates did not both read the record absent" (`s3_bucket_create_head.rs:186-188`). So the test checks the read as well as the property. The brief prescribes the wrapper this way, so this is conforming. Whoever changes the create later should know the failure would be a test artifact.

## On the gate verdict

C4 ci, verify and diff-cov are green, and I confirmed each one myself. The only red gate is T4. Its four findings reduce to the two `[human]` items above, and both rest on a scope line in the brief, not on a builder slip. Neither the brief nor `check-gates.json` makes any claim my checks contradicted.

<!-- pdca:leaf-complete -->
