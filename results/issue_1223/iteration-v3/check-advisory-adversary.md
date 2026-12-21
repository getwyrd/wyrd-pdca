# Adversarial review — #1223 (object verbs answer NoSuchBucket)

I tried to break the evidence, the fix, and the green verdict. The evidence holds and the fix holds for what the brief asked. I found one real behaviour regression. It needs a scope decision from a human, not a rebuild.

## Findings

- NEEDS-HUMAN [human] — **Objects written outside S3 under a first segment CreateBucket refuses can no longer be removed over S3.** The CLI put and the buffered `Gateway::put_object` (both out of scope in the brief) still write with no bucket (`crates/core/src/write.rs:390`, `crates/server/src/lib.rs:309`). The S3 DELETE now requires a bucket record first (`crates/server/src/lib.rs:840`), and so does bulk delete (`crates/gateway-s3/src/bulk_delete.rs:252`). If the key's first segment is not a legal bucket name, CreateBucket refuses it (`crates/gateway-s3/src/bucket.rs:83`, 3–63 bytes), so no record can ever be created over S3. The object is then stuck. I checked this in scratch with `gateway.put_object("ab/k", …)`, then sent the S3 requests:
  - Patched tree: `DELETE /ab/k` → `404 NoSuchBucket`, `POST /ab?delete` → `404 NoSuchBucket`, `PUT /ab` → `400 InvalidBucketName`. The dirent is still there.
  - Base: `DELETE /ab/k` → `204` and the object is gone.

  ADR-0046 accepts backfill-or-reset for objects written *before* the decision (`docs/design/adr/0046-bucket-model-real-namespace.md:151-153`). This case is different: the writer is still live after the change. The patch also edits the paragraph at `docs/design/architecture/05-building-block-view.md:141`, and that paragraph still promises "every stored key must stay exactly as deletable as it was" while naming `wyrd put --key` as a source of such keys. That sentence is now false. A human should pick one: (a) accept the stranding, reword that sentence and open a tracking issue for the CLI writer, or (b) give non-S3 keys a way out, or make the CLI put require a bucket. Under the rubric's *Out of scope* rule, (a) with an issue reference is a valid answer.

## Evidence attacks — tried, could not refute

- **Red→green, re-run on my side.** In a scratch copy I put the 10 production files back to base and kept the new test: 7 of 8 tests fail by assertion, the same 7 as `gate-logs/C4-verify.log:18-25`. With the patch, all 8 pass. Leg B is green on base, as the brief intends. The row text in `check-gates.json`, "8 test(s) ran red", overstates this: it was 7 red and 1 passing guard. That is a wording slip in the gate's summary, not a patch defect.
- **The test uses the production path, not a copy.** `crates/server/tests/s3_bucket_existence.rs:286-320` serves the real `Gateway` through `serve_s3`. The store wrapper (`:219-253`) works on the public `MetadataStore` trait, and its hook fires inside `commit()`. That is after any read the gateway makes, so an implementation that reads the record and then commits without `require` gets past the hook and fails the leg.
- **Mutation check.** I made 14 hand mutants in scratch and ran each against the new file. All 14 were caught:
  - removing the pin from the create, overwrite or unlink batch (`crates/core/src/metadata/ops.rs:62`, `:533`, `:181`) → C1, C2, C3 fail
  - dropping the conflict-to-NoSuchContainer mapping (`crates/server/src/lib.rs:384`) → C1, C2 fail
  - dropping the GET, ranged GET or HEAD bucket read (`:583`, `:679`, `:791`) → A fails. The HEAD one is caught by the seam check at `s3_bucket_existence.rs:717-743`, which closes round 2's finding.
  - dropping the post-loop check after the retries (`:870`) → C3-last fails, which closes round 2's other finding
  - dropping the bulk-delete pre-check, or either `%2F` refusal (`bulk_delete.rs:252`, `dispatch.rs:145`, `dispatch.rs:245`) → A or E fails
- **Batch size limit.** The bucket pin is added before `retirement::retire` measures the batch, and that function counts the whole batch (`crates/core/src/metadata/retirement.rs:469-472`, `:520-521`). The worst-case create batch is 158 lease guards plus 5 operations, well under `MAX_BATCH_OPS` = 500. No new over-limit batch.
- **Complete's flip.** It still requires the session and then the bucket marker, on the same bytes, now through `metadata::require_bucket` (`crates/core/src/multipart/complete.rs:1922-1926`). No change in behaviour. The single helper keeps both `deferred: #511` and `deferred: #1226` markers (`crates/core/src/metadata.rs:110-115`). Those deferrals are settled under the rubric.
- **`%2F` refusal strands nothing.** Every flat key `X/Y` can still be reached as `/X/Y`, because the gateway splits at the first `/` (`dispatch.rs:217`).
- **Keys with no `/`.** For such a key, `container()` returns `None` (`crates/server/src/lib.rs:400`, the line the coverage gate missed). S3 cannot reach that branch, because dispatch always joins `{bucket}/{key}`.
- **Await discipline in the new test.** Each exchange runs under a 30 s timeout that covers connect, write and read (`s3_bucket_existence.rs:528-540`).
- **Read-then-read race on GET and HEAD.** These read the bucket record and then the object separately, so a bucket deleted between the two reads would not be noticed. Nothing deletes bucket records until #1224, whose fence covers this, so I did not file it.

<!-- pdca:leaf-complete -->
