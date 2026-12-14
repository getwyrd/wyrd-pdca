# Adversarial review — #1221 (CreateBucket / HeadBucket), iteration 6

**Bottom line:** I could not break the production fix. I re-ran the evidence and it holds, including the red leg that matters most. Two findings remain: one cheap test gap the builder can close, and one S3-compatibility choice that the brief made and a human should confirm.

## Evidence re-run (not refutations)

- `crates/server/tests/s3_bucket_create_head.rs`: green re-run on a scratch copy of `$PDCA_TARGET`. All 14 legs pass, matching `gate-logs/C4-verify.log`. The test goes through the production path: `serve_s3` → `dispatch` → `bucket::create_bucket` → `Gateway::create_container` over redb. It is not a parallel copy of that code.
- `crates/server/src/lib.rs:839`: red leg for (C), reproduced by me. I removed `.require_absent(key.clone())` and only `c_concurrent_creates_with_the_overlap_forced_admit_exactly_one` failed, at `s3_bucket_create_head.rs:866`, with `left: [(200, None), (200, None)]`. The other 13 legs stayed green. So the forced overlap in the `Held` wrapper really does make the race happen, and the precondition is what decides it.
- `gate-logs/C4-verify.log`: the C4 red is weaker than it looks. All 14 reds come from the missing route (`400 InvalidRequest`), so that gate alone proves none of the leg-specific properties. The C5 mutants gate is still `pending`. My hand-applied mutants filled part of that gap, and every one except the `Location` mutant below was killed.

## Findings

- NEEDS-HUMAN [impl] — `crates/gateway-s3/src/bucket.rs:375-377`: no test checks the `Location` header. The runtime doc promises it (`docs/design/architecture/06-runtime-view.md:100`: "exactly one answers `200`, with the bucket's `Location`"). **Mutant that survives (run):** I changed the header name from `location` to `x-adversary-not-location`, and all 14 legs of `s3_bucket_create_head` plus all 135 `wyrd-gateway-s3` lib tests still passed. The trait defaults have the same problem. The `create_container` default (`crates/gateway-core/src/lib.rs:479-484`) exists to be "an explicit refusal, never a silent success", but nothing pins it. The same goes for the `head_container` default (`:490-492`) and the `Unsupported` → `501` arm (`bucket.rs:386-390`); `gate-logs/C4-diff-cov.log` marks all of them MISS. If the default were changed to `Ok(ContainerCreateAnswer::Created)`, every test would still pass, and that is exactly the rubric's *silent success* class. **Fix:** in leg (A), assert `reply.header("location") == Some("/photos")`. Add one `gateway-s3` unit test over a test double that keeps the defaults: `PUT /b` → `501 NotImplemented` and `HEAD /b` → `404`.
- NEEDS-HUMAN [human] — `crates/gateway-s3/src/bucket.rs:380-385`: re-creating a bucket you own answers `409 BucketAlreadyOwnedByYou` in every region, including `us-east-1`. That is Wyrd's default region (`crates/server/src/cli.rs:87`). AWS answers `200 OK` in `us-east-1` for legacy compatibility. **Reproduced:** on a `us-east-1` gateway, a second `PUT /photos` gives `409`. So a script that runs `aws s3 mb s3://photos` on every start (with `set -e`) works against AWS `us-east-1` but fails against a default Wyrd deployment. This is the brief's own choice (leg (B), ADR-0046 decision 4), so it is not a builder defect. But `06-runtime-view.md:100` documents a different deliberate `us-east-1` deviation (an explicit `us-east-1` constraint is served) and says nothing about this one. A human should decide: keep `409` and document the deviation, or match the AWS `us-east-1` behaviour.

## Refutation attempts that failed (the fix held)

- **Concurrency contract:** `crates/traits/src/lib.rs:1460-1474` says `Conflict` means only that a precondition was lost. The only condition in the batch is on the bucket key, so mapping `Conflict` to `AlreadyExists` (`crates/server/src/lib.rs:844`) cannot hide a dropped write. `CommitUnknownResult` propagates as `500` and is tested both applied and not applied.
- **Spelling of the record:** multipart Create and Complete check the record's bytes as read (`crates/core/src/multipart/create.rs:705`, `complete.rs:1926`). They never re-encode it, so the record's exact JSON spelling cannot break them.
- **Edge inputs (scratch probe test, live gateway):**
  - `PUT /photos/` creates `bucket:photos` with `Location: /photos`, and `HEAD /photos/` gives `200`.
  - A DOCTYPE/entity body gives `MalformedXML`.
  - A BOM before the configuration is accepted, which is harmless.
  - A pretty-printed `<LocationConstraint>` value with whitespace inside is refused (`IllegalLocationConstraintException`) and writes no record.
  - `x-amz-bucket-object-lock-enabled: TRUE` gives `501`.
  - `PUT /photos?uploads` gives `400 InvalidArgument` and writes no record.
  - `HEAD /ab` gives `404` with `content-length: 0`.
- **Query allowlist:** I looked for real clients the `x-id`-only allowlist would break. Presigned query auth is not supported at all (`crates/gateway-s3/src/sigv4.rs:20`), and empty query segments are dropped (`routing.rs` `DecodedQuery::decode`).
- **Foreign XML namespace:** a `CreateBucketConfiguration` in a non-S3 namespace is accepted. That is the crate's documented local-name convention (`crates/gateway-s3/src/bulk_delete.rs:326`), not a new leniency.
- **`aws-chunked` length:** the body's decoded length is held to `x-amz-decoded-content-length` (`crates/gateway-s3/src/streaming.rs:415`), so the bytes this verb now parses cannot be shorter or longer than declared.
- **Naming rules:** the gateway's rules (`bucket.rs:75-110`) match the validator's test-side copy (`crates/validate/tests/smoke_loopback.rs:1370-1395`) token for token, `-an` included.
- **Validate migration:** no assertion was weakened. The no-body HEAD-row checks moved to `CHECKED`'s `HeadBucket` row (`capability_matrix.rs`, `no_body_row`). The two retired smoke tests are deleted, not rewritten to pass vacuously. `gate-logs/C4-ci.log` shows `capability_matrix`, `s3_client_smoke_verbs`, `smoke_loopback` and the new test all ran under `xtask ci: all checks passed`.
- **Already settled:** I did not re-raise the deferred items: seeded Tier-0 DST (`// deferred: #1226`, `crates/server/src/lib.rs`), the body-read deadline (`// deferred: #1191`, `bucket.rs:333`), and ACL / ownership headers (`// deferred: #513`, `bucket.rs:328`, `:411`).

<!-- pdca:leaf-complete -->
