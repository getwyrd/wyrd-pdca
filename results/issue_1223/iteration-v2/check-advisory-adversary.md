# Adversarial review — #1223 (S3 object verbs answer NoSuchBucket)

I re-ran the proof in scratch (cargo 1.96.0, on a copy of `$PDCA_TARGET`):

- **Green:** `cargo test -p wyrd-server --test s3_bucket_existence` on the patched tree: 7/7 pass.
- **Red:** the same test with only the ten production files reverted (their hunks applied in reverse): 6 fail by assertion (PUT `200`, GET `NoSuchKey`, DELETE `204`, C1–C3, E), and (B) passes as designed. This matches `gate-logs/C4-verify.log`.
- **"Read first, commit without `require`" mutant** (`crates/core/src/metadata/ops.rs:559` changed to `Some(_) => batch`): C1, C2 and C3 go red; A, B and E stay green. So the (C) legs do exercise the production commit path, and they catch the wrong implementation the brief names.

## Findings

- NEEDS-HUMAN [impl] — `crates/server/src/lib.rs:834-865`: when a DELETE's bucket record is removed just before its **last** retry, the answer is `409 OperationAborted`, not `404 NoSuchBucket`. I reproduced this in scratch with a store wrapper. It answers `Conflict` to the first 7 unlink commits (standing in for racing overwrites) and removes `bucket:photos` just before the 8th. Result: `delete_object("photos/k")` made 8 attempts and returned `GatewayError::Conflict`. The object was kept, so only the answer is wrong. The comment at `:835-838` ("answers it on the next attempt's read") is false for the last attempt. Fix: after the loop, read `self.container(key)` and return `NoSuchContainer` if the record is gone, as `commit_written` already does at `:384`. This is the T4 blocker in `gate-logs/T4-batch-review.log`, and I confirm it is real. No production path removes a bucket record until #1224, so it cannot happen today. It becomes reachable then, and the gate blocks on it now.

- NEEDS-HUMAN [impl] — `crates/server/src/lib.rs:791`: no test fails if HEAD's bucket read is removed. In a scratch mutant with that line removed, all 7 tests in `s3_bucket_existence.rs` still pass, and so does every other `wyrd-server` and `wyrd-gateway-s3` test target. The HEAD legs (`crates/server/tests/s3_bucket_existence.rs:643`, `:869`) check only `404` plus an empty body, and a missing key gives that answer too. So "HEAD names a missing bucket as missing" can break while the suite stays green: the rubric's *Absent or unsupported entries* class. The C4 diff-coverage gate counts the line as executed, but nothing asserts on it. A seam-level assertion that uses only base symbols catches it: build a `Gateway` and assert `head_object("no-bucket/k").await.is_err()`. That is red on the base, which answers `Ok(None)`. My scratch probe of exactly this went red under the mutant and green on the patch. The C5 mutants gate, deferred to the settled round, would probably flag it too.

- `check-gates.json` C4-verify row: it says "7 test(s) ran red", but on the base 6 failed and (B) passed, which is what the brief intends for a regression guard. This is a wording issue in the gate output, not a defect in the patch.

## Refutation attempts that failed

- **Batch budget:** the extra `require` is counted by `batch_ops`/`batch_bytes` in `inline_fits` (`crates/core/src/metadata/retirement.rs:468-472`) and `install` (`:507-521`). The largest single PUT (158 chunks) builds a 163-op create batch against `MAX_BATCH_OPS` = 500, so there is no overflow at the boundary.
- **Unpinned writers:** every commit on the S3 path passes a pin (`crates/server/src/lib.rs:363`, `:373`, `:840`). `None` is passed only by the buffered and CLI writers (`crates/core/src/write.rs:390`, `:428`; `crates/server/src/lib.rs:309`), which the brief puts out of scope.
- **Ranged GET:** it goes through the server's `get_object_range` override (`crates/gateway-s3/src/object.rs:55-57` → `crates/server/src/lib.rs:679`), and (A)'s ranged leg checks it.
- **`%2F` alias:** last round's split between bulk delete and the single-object verbs is closed. Bulk delete (`crates/gateway-s3/src/dispatch.rs:145`) and GET/HEAD/DELETE (`:245`) now refuse a decoded `/` in the bucket name, and (E) is red on the base.
- **Multipart Complete:** the same two `require`s in the same order (`crates/core/src/multipart/complete.rs:1923-1926`), so behaviour is unchanged.
- **Test migration:** no assertion was removed. The changes are `None` arguments, reformatting, and raw seeds replaced by CreateBucket. Last round's unbounded setup waits are now bounded (`crates/server/tests/s3_list_objects.rs:104`, `crates/server/tests/s3_gateway_cluster.rs:180-186`, `crates/validate/tests/s3_client_roundtrip.rs:357-371`). The `smoke_loopback.rs` client already has a 60 s operation deadline (`crates/validate/tests/smoke_loopback.rs:265`).
- **Error plane:** `NoSuchContainer` maps to `404` and is logged at `warn`, not `error` (`crates/gateway-s3/src/error.rs:122-160`).
- **Deferrals:** `// deferred: #511` and `// deferred: #1226` are present at `crates/core/src/metadata.rs:111` and `:115`. These count as settled and are not re-raised. The same goes for the edge case where a bucket deleted and re-created within one millisecond has byte-identical pinned bytes; that belongs to #1224's deletion fence.

**Overall:** I could not refute the main claim. The commit-time precondition is real, it is in the same batch, and the test proves it. What remains is two small [impl] items: the last-retry DELETE answer, and the untested HEAD bucket read.

<!-- pdca:leaf-complete -->
