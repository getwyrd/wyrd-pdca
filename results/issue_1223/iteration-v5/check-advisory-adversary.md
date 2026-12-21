# Adversarial review — #1223 (object verbs answer NoSuchBucket for an absent bucket)

**Verdict: could not refute.** I re-ran the red→green proof myself and checked that the (C) legs fail when the fix is weakened. Then I tried to find an input that breaks the fix. Nothing held up. I raise no NEEDS-HUMAN items.

## Evidence, re-run (scratch copy of `$PDCA_TARGET`, toolchain 1.96.0)

- `crates/server/tests/s3_bucket_existence.rs` with the patch applied: **9/9 pass**. With every tracked change reverted and only the new test kept: **7 fail, 2 pass**. All 7 fail by assertion at `s3_bucket_existence.rs:474`, with the same left/right values as `gate-logs/C4-verify.log:41-73` (PUT `200`, GET `NoSuchKey`, DELETE `204`, `%2F` GET `200`). The 2 that pass are the (B) guards, which the brief requires to pass on the base too. The test drives the production path: the real `Gateway` served through `serve_s3`, with signed raw HTTP and a store wrapper that only forwards calls, refuses commits, or deletes the bucket record (`s3_bucket_existence.rs:221-255`). It does not re-implement anything in parallel.
- **The (C) legs have teeth.** I made `in_bucket` ignore the pin (`crates/core/src/metadata/ops.rs:559` → `Some(_bucket) => batch`). That models "read the record first, commit without `require`". C1, C2 and both C3 legs then fail (4/9 red; PUT `200`, DELETE `204` where `404 NoSuchBucket` is expected). So a fix that only reads the record before the commit fails the test, as the brief demands.
- **The classification guard is covered.** I dropped `bucket.is_some() &&` at `crates/server/src/lib.rs:384` and ran the full `wyrd-server` suite. It is killed by `crates/server/tests/gateway_lease_expiry.rs:142`: a buffered PUT of a key in no bucket that loses its commit must still say "concurrent writer". I had expected this mutant to survive, so I'm withdrawing that candidate.

## Refutation attempts that failed

- **Batch budget pushed over by the extra `require`.** No. The routing budget counts the whole batch, bucket pin included: `crates/core/src/metadata/retirement.rs:468-473` (`inline_fits` counts `batch_ops(batch)`) and `:520-521` (`install` measures the built batch). At the edge, an unlink or overwrite that used to fit inline now routes to an obligation, or is refused as `OverBudget`. That is correct accounting, not a silent overflow.
- **"A PUT is refused before its body is read" (06-runtime-view).** All three payload forms (aws-chunked, signed, unsigned) go to `put_object_streaming` as a stream (`crates/gateway-s3/src/dispatch.rs:347-396`). The bucket read at `crates/server/src/lib.rs:532` runs before `HashingSource` polls the body. The claim holds.
- **Different buckets for bulk delete vs. object verbs via `%2F`** (the iteration-1 finding). Closed. `/` in the decoded bucket is refused for bulk delete (`dispatch.rs:145`), GET/HEAD/DELETE (`:245`) and PUT (`:286`). So `head_container(bucket)` (`bulk_delete.rs:252`) and the per-key `container()` split (`lib.rs:397-399`) always read the same `bucket:{name}` key. Nothing is left unreachable: any flat key `b/a/k` is still reachable as `/b/a/k` (`routing.rs:357-363`).
- **DELETE whose bucket goes before its last retry** (the iteration-2 blocker). Fixed: the read after the loop at `lib.rs:870` returns `NoSuchContainer`, and the test at `s3_bucket_existence.rs:1011` covers it (it fails on the base with `204`).
- **HEAD's bucket read not pinned by any test** (the iteration-2 finding). Closed: the (A) leg asserts at the seam that HEAD fails, with the same `GatewayError` as DELETE (`s3_bucket_existence.rs:724-745`). Removing `lib.rs:791` would make HEAD answer `Ok(None)` and fail there.
- **Multipart Complete changed by the move.** No. `crates/core/src/multipart/complete.rs:1926` adds the same `require(bucket_key, fence.bucket_marker)` in the same position after the session `require`. The `// deferred: #511` marker moved with the helper (`crates/core/src/metadata.rs:111`), and the #1226 DST marker sits beside it (`:115`). Both are settled deferrals per the rubric.
- **GET/HEAD reading the record without a precondition.** By design. ADR-0046 decision 4 makes reads a plain read (`lib.rs:583`, `:679`, `:791`). Only commits carry `require`, and every object commit on the S3 path does (`lib.rs:532`→`:384`, `:840`→`:841`).
- **Bucket deleted and re-created between DELETE retries**, so a later attempt pins the new record. This can't happen today: no DeleteBucket exists until #1224, and #1224 owns the fence that keeps a non-empty bucket from going away. Out of scope here.

## Claims I think are overstated (no action for the builder)

- `check-gates.json` C4-verify evidence reads "**9 test(s) ran red**". The log says `2 passed; 7 failed` on the base (`gate-logs/C4-verify.log:91`), and my re-run agrees. The proof is still valid, because the 2 passing tests are the (B) guards the brief requires to stay green on the base. The wording comes from the harness script and overstates the count; it is not a patch defect.

## Housekeeping note

- While checking that `$PDCA_TARGET` matches `patch.diff` (it does, byte for byte apart from `index` lines), I ran `git add -N .` in the target. That marked `crates/server/tests/s3_bucket_existence.rs` as intent-to-add in the target's index. I reverted it straight away (`git reset -q -- <that file>`). `git status` is back to 61 modified files plus that one untracked file, with nothing staged. I removed all my scratch files under `$PDCA_SCRATCH`.

<!-- pdca:leaf-complete -->
