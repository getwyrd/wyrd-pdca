# Adversarial review — #1223 (object verbs answer NoSuchBucket), iteration 4

**Verdict: could not refute.** I re-ran the red→green proof, ran two mutants that target the
fix's core claims, probed one path the new test does not cover, and checked the precondition
on every metadata backend. Everything held. No NEEDS-HUMAN items.

## Evidence re-run

- **Red→green reproduced independently** in a scratch copy of `$PDCA_TARGET`.
  With the fix, `cargo test -p wyrd-server --test s3_bucket_existence` passes 9/9. With
  `crates/{core,gateway-core,gateway-s3,server}/src` reverted to base and the test kept, 7 fail
  by assertion (no build error) at `crates/server/tests/s3_bucket_existence.rs:474`
  (`200`/`204`/`NoSuchKey` where `NoSuchBucket` is expected), and the two (B) guards stay green.
  This matches `gate-logs/C4-verify.log`. The test drives the production path:
  `serve_s3` over the real `Gateway` (`s3_bucket_existence.rs:288-322`), not a copy of it.
- **"Read first, commit without `require`" is caught on all three commit paths.** I turned
  `require_bucket` (`crates/core/src/metadata.rs:110`) into a no-op. C1, C2 and both C3 legs then
  fail (`200`/`204` instead of `404 NoSuchBucket`), and A/B/E stay green. So the (C) legs prove
  the precondition is in the commit itself, as the brief asks.
- **The lost-commit guard is covered.** I dropped `bucket.is_some() &&` from
  `crates/server/src/lib.rs:384`, which would let the buffered PUT name a missing container on a
  plain conflict. That mutant is killed by an existing test,
  `crates/server/tests/gateway_lease_expiry.rs:142`, which expects "concurrent writer".
- **HEAD cannot pass for the wrong reason.** On the wire a HEAD shows only `404`, the same for a
  missing key and a missing bucket. The seam check at `s3_bucket_existence.rs:723-745` requires
  HEAD to fail with the same `GatewayError` as DELETE, without naming the new variant, so it
  still builds on the base.

## Attacks on the fix that did not land

- **Bucket removed partway through a bulk delete** (`crates/gateway-s3/src/bulk_delete.rs:252`
  checks once; each key's delete then pins on its own). This is not covered by the new test, so
  I probed it in scratch: `photos` holds `k1` and `k2`, and the hook removes `bucket:photos` just
  before the first unlink commit. Result: `200` with a `NoSuchBucket` `<Error>` row for each key,
  both dirents kept, and no grace record or retirement obligation written. `<Quiet>` mode behaves
  the same way. Correct.
- **Backends other than redb.** The (C) legs run only on redb. The pin depends on
  `require(key, bytes)` being a `Conflict` once the key is deleted. redb
  (`crates/metadata-redb/src/lib.rs:304-312`), FDB (`crates/metadata-fdb/src/lib.rs:1485-1497`)
  and TiKV (`crates/metadata-tikv/src/lib.rs:1386-1399`) all evaluate `Some(expected)` as
  `current == Some(expected)`, so an absent key conflicts on all three. A side note, not this
  diff's debt: the shared contract `contract_require_value_gates`
  (`crates/metadata-conformance/src/lib.rs:88`) only tests a stale value on a key that exists.
  It never tests a key that has been deleted, which is the case this feature (and multipart
  Create before it) relies on.
- **Batch budget.** The extra `require` could push an overwrite or unlink batch over
  `MAX_BATCH_OPS`/`MAX_BATCH_BYTES` without being counted. It is counted: `in_bucket` runs first
  (`crates/core/src/metadata/ops.rs:181`, `:533`), and `retirement::retire` measures the whole
  batch (`crates/core/src/metadata/retirement.rs:469-472`, `:521`). At the exact limit, an
  overwrite is now refused cleanly with `OverBudget`, never sent over budget.
- **A `/` in the decoded bucket strands an object.** `dispatch.rs:245` now refuses
  `/b%2Fa/k` on GET, HEAD and DELETE. The same flat object stays reachable as `/b/a/k`. Only PUT
  enforces the key-length limit, so the longer key `a/k` does not block reads or deletes. No
  stranding.
- **Races in the DELETE retry loop** (`crates/server/src/lib.rs:840-873`). Bucket removed before
  attempt 1, before attempt N, or before the last attempt (the iteration-2 defect): each answers
  `NoSuchBucket` and removes nothing (the C3 legs, plus the post-loop re-read at `:870`). A
  conflict caused by a racing DELETE that already removed the dirent still answers `204`, which
  is consistent with the bucket existing at some point during the request.
- **Error classification.** `NoSuchContainer` maps to `404 NoSuchBucket`
  (`crates/gateway-s3/src/error.rs` `classify`). It is logged as a 4xx `warn`, not an `error`,
  and `wyrd_traits::classify` gives it `Terminal`, the same class as `Conflict`. It does not
  pollute the 5xx alerting plane.

## Claims in the gate record that are slightly overstated (informational, no action needed on the patch)

- `check-gates.json` C4-verify `path_line` says "9 test(s) ran red". The red leg in
  `gate-logs/C4-verify.log` shows **7 failed, 2 passed**. The two (B) tests are green on the base
  by design. The proof is sound; the gate's count is wrong.
- `gate-logs/C4-diff-cov.log` lists `crates/gateway-s3/src/bulk_delete.rs:262` as MISS. That is
  the arm where reading the bucket record itself fails (a backend fault, answered as a
  whole-request error). It is unexercised, but it uses the same `gateway_error_response` as every
  other verb, so the risk is low.
- The deletion-fence half of ADR-0046 decision 4 (`require_absent` on the fence) and the seeded
  Tier-0 DST are deferred with in-code markers (`crates/core/src/metadata.rs:111-115`, owners
  #511/#1224 and #1226). Per the rubric those are settled, and I did not count them against the
  fix.

<!-- pdca:leaf-complete -->
