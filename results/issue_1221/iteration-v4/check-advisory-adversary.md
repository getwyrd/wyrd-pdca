# Adversarial review — #1221 (CreateBucket and HeadBucket)

**Verdict: I could not break the core fix.** The bucket record is written once under `require_absent`, the race test really goes red without that precondition, and every refusal I tried left no record behind. What remains are three scope questions. The first is the reason the T4 gate is red right now.

## Attempts to refute that failed

- **The red→green proof holds up.** I rebuilt the patched tree in scratch. `crates/server/tests/s3_bucket_create_head.rs` passes, 14/14. The C4-verify log shows all 14 tests failing on the base through assertions (`400 InvalidRequest`), not through a build error.
- **The (C) negation is real.** I removed `.require_absent(key.clone())` at `crates/server/src/lib.rs:839` and re-ran the test. Leg (C) fails at `s3_bucket_create_head.rs:866` with `[(200, None), (200, None)]`. I then put the line back.
- **Wrong designs would still fail the tests.** From reading the hold wrapper (`s3_bucket_create_head.rs:207-240`):
  - A process-local mutex used instead of `require_absent` fails. The second create never reads, the hold times out, and `overlap_forced` goes false.
  - Mapping `Conflict` to `Created` fails, because both creates get `200`.
  - Mapping `CommitUnknownResult` to `409` fails, because the leg at `:901` expects `500`.
  - Returning still-framed or emptied bytes from `read_intact_body` fails. The payload-mode leg at `:1159` expects `IllegalLocationConstraintException`, but framed bytes give `MalformedXML` and empty bytes give `200`.
- **`Conflict` can only mean the record exists.** The batch carries a single precondition. `crates/traits/src/lib.rs:1461-1474` limits `Conflict` to a lost precondition and never uses it for an unknown result.
- **The two copies of the naming rules agree.** The gateway's `s3_allows_bucket_name` (`crates/gateway-s3/src/bucket.rs`) and the validator's copy (`crates/validate/tests/smoke_loopback.rs:1371`) match exactly, including the `-an` suffix.
- **Live probes against the patched gateway** either fail closed or match S3:
  - `PUT /slash/` creates `slash`.
  - A body that starts with an XML declaration creates the bucket.
  - Object Lock sent as `false` and then `true` gets `501`.
  - A percent-encoded `/` in the name gets `InvalidBucketName`.
  - A constraint padded with XML whitespace (`<LocationConstraint>\n us-east-1\n</LocationConstraint>`) gets `400 IllegalLocationConstraintException`. That fails closed, but the message calls the request "another region than this endpoint's, us-east-1", which is confusing. I know of no SDK that pads the value, so I am not filing it.

## Findings

- NEEDS-HUMAN [human] — `crates/gateway-s3/src/bucket.rs:218-303` (CreateBucket) silently drops ACL, grant and object-ownership headers. This is the T4 gate's current blocking finding, and I reproduced it on the patched gateway:
  - `PUT /grant-all` with `x-amz-grant-read: uri="http://acs.amazonaws.com/groups/global/AllUsers"` → `200`. The record is written and the bucket is not public.
  - `x-amz-acl: public-read` → `200`.
  - `x-amz-object-ownership: ObjectWriter` → `200`.

  The brief puts "ACL / policy / ownership headers beyond refusing object lock" out of scope. Leg (F), though, is titled "Unsupported options are refused, not ignored", and the rubric's *Absent or unsupported entries* class says "never silent success". A human has to choose between them. My suggestion is to refuse these headers in this PR, since it is cheap. Answer `501 NotImplemented` before the commit, next to the Object Lock check at `bucket.rs:248`, for:
  - any `x-amz-grant-*` header;
  - `x-amz-acl` with any value other than `private`;
  - `x-amz-object-ownership` with any value other than `BucketOwnerEnforced`.

  `private` and `BucketOwnerEnforced` are S3's defaults, and SDKs send them when asked for the default, so those two must stay accepted. If the decision is "not this PR", record a decline with a tracking issue so T4 stops raising it again.

- NEEDS-HUMAN [human] — `crates/gateway-s3/src/bucket.rs:332-351` (HeadBucket) ignores `x-amz-expected-bucket-owner`. This is T4's third blocking item. I reproduced it: `HEAD /acl-public` with `x-amz-expected-bucket-owner: 111122223333` → `200`. The gap is not specific to this diff. No verb anywhere in `crates/gateway-s3/src` reads that header, and the single-owner Alpha deployment has no account id to compare it against. It is a gateway-wide decision, so the rubric's *Out of scope* rule points to a decline with a tracking issue, not a fix to this one verb.

- NEEDS-HUMAN [human] — Low. Smoke's check that a refused CreateBucket created nothing (`crates/validate/src/smoke.rs:982-989`, `:1036-1076`) can no longer run under any shipped profile. `pre-0.1`, the only profile, now marks `CreateBucket` as `supported, not checked`. This diff also removed the only tests that exercised that check:
  - the retired test `d_a_probe_bucket_not_proved_absent_after_its_refused_create_fails_and_is_left_in_place`;
  - the sim's `ProbeBucket` fault kind (`crates/validate/src/smoke/sim.rs:926-946`).

  The brief ordered that retirement, so the builder did nothing wrong. Still, shipped code now has no test. Two descriptions also still say a run sends this probe: `crates/validate/src/smoke.rs:25-35` and `docs/design/architecture/05-building-block-view.md:309` ("the probe bucket is recorded before the `CreateBucket` probe…"). Decide whether #735 removes the code path and that text, or keeps a test against a profile that still marks the row unsupported.

No implementation defect for the builder to fix by iterating: I found no failing input in the create or head logic beyond the scope questions above.

<!-- pdca:leaf-complete -->
