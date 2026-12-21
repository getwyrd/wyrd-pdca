# Adversarial review — #1223 (object verbs answer NoSuchBucket for an absent bucket)

**Verdict: I could not refute the core fix.** I re-ran the evidence myself and attacked the fix from several directions. One small new inconsistency turned up (a `%2F` in the bucket name). The gating CI timeout looks environmental, not caused by this patch.

## Evidence re-run (scratch copy of `$PDCA_TARGET`, toolchain 1.96.0)

- **Red→green reproduced.** With the 9 production files put back to base (`git show HEAD:`), `crates/server/tests/s3_bucket_existence.rs` gives 5 failed and 1 passed. (B) passes on base by design. Every failure is at the status/code assertion `s3_bucket_existence.rs:402` (`200`/`204`/`NoSuchKey` vs `404 NoSuchBucket`). With the patch: 6/6 pass.
- **The (C) legs test the commit precondition, not just the read before it.** I built a half-fix: `in_bucket` (`crates/core/src/metadata/ops.rs:557`) made to ignore the pin, so the existence read stays but the commit has no `require`. Result: (A) and (B) pass, and C1, C2 and C3 all fail (`200`/`200`/`204` instead of `404`). This is the case the brief said must fail, and it does.
- **The test drives production code.** It goes through `wyrd_server::cli::serve_s3` over a real `Gateway` on redb. The hook wrapper (`s3_bucket_existence.rs:170-190`) deletes `bucket:photos` through the inner store and then forwards the real batch. Each leg also asserts `fired() == 1` (e.g. `:716-720`), so a leg cannot pass because the hook never fired. C1 and C2 pick their commit by the exact dirent/inode key, and C3 by the dirent delete.
- **(D) holds for `wyrd-server`.** No gate actually ran the `s3_*` server tests: C4-ci hung before reaching them, and C4-diff-cov only ran other crates plus the new file. I ran `cargo test -p wyrd-server --tests --no-fail-fast`: **66 test binaries, 0 failures**. That includes every migrated `s3_*.rs`, `s3_multipart_*.rs`, `s3_key_length_limit.rs` and `write_path.rs`. `lint_docs.py` and `typos` are also clean.

## Findings

- NEEDS-HUMAN [human] — **C4-ci is `unverifiable` (gating), and its hang did not reproduce here.** The log (`gate-logs/C4-ci.log:3725-3734`) stalls in `request_capacity_planes.rs`. Five tests ran "over 60 seconds" until the 7200 s limit, and three of them are gRPC D-server capacity tests this patch does not touch (`the_capacity_plane_reports_*`). In my scratch build the same binary passes 7/7 in 0.25 s, and so does the whole `wyrd-server` suite. The one changed test there (`request_capacity_planes.rs:529-545`, in-process `create_container`) is fine. This looks like a host or environment stall, not a defect. Re-run the gate before sign-off. I did not run the CI stages after the tests (deny, machete, conformance, docs render).
- NEEDS-HUMAN [impl] — **Bulk delete and single-object verbs now check different buckets when the bucket name contains `%2F`.** The bulk pre-check reads the bucket named in the URL (`crates/gateway-s3/src/bulk_delete.rs:252`, `head_container(bucket)`). The object verbs read the key's first segment (`crates/server/src/lib.rs:397-399`, `key.split_once('/')`). Only PUT refuses a decoded `/` in the bucket (`crates/gateway-s3/src/dispatch.rs:269`). Concrete case, run in scratch with `photos` created and `photos/sub/k` stored:
  - `POST /photos%2Fsub?delete` with `<Key>k</Key>` → `404 NoSuchBucket`.
  - `GET /photos%2Fsub/k` → `200` and the bytes.
  - `DELETE /photos%2Fsub/k` → `204`, and the object is gone.

  So a bucket with no record (`photos/sub`, which no S3 name allows) gets `NoSuchBucket` from one verb, and a read plus a delete from the others. Before this patch both paths deleted the object, so the split is new here. The underlying alias is older than this patch, and the stored-state invariant holds (the object really is in `photos`), so severity is low. Either refuse a decoded `/` in the bucket for GET/HEAD/DELETE the way PUT does, or decline it with an issue reference as routing scope.

## Refutation attempts that failed (no finding)

- **Batch budget.** The bucket `require` is added before `retirement::retire` sizes the batch, so `inline_fits` counts it (`retirement.rs:468-473`). A create is 5 fixed ops plus at most `MAX_MAP_CHUNKS` = 158 lease guards, well under `MAX_BATCH_OPS` = 500.
- **Multipart Create and Complete.** Both now call `metadata::require_bucket` (`create.rs:687`, `complete.rs:1926`). The precondition is the same, on the same bytes, in the same order (session first, then bucket), so behaviour is unchanged. The `// deferred: #511` and `// deferred: #1226` markers sit on the moved helper (`crates/core/src/metadata.rs:110-117`).
- **DELETE retry loop** (`crates/server/src/lib.rs:839-866`). When the bucket goes before the commit, unlink returns `Conflict`. The key still resolves, so the loop retries, and the next attempt's `container_pin` answers `NoSuchContainer`. C3 exercises exactly this path. If a racing delete also removed the key, the answer is `204`, which is a valid order of events.
- **Other callers of the trait verbs.** The only production caller outside the S3 crate is `cli/demo.rs:17-18`, which uses the inherent buffered `put_object`/`get_object` (out of scope; passes `None`). No CLI path loses access to objects it wrote without a bucket.
- **PUT ordering.** `container_pin` runs after `admit_single_put` and before the body is polled (`lib.rs:532`). (A) asserts no `pending:` lease was written, which proves the refusal comes before the data phase.
- **Capability matrix.** The object rows (`crates/validate/src/matrix.rs:291-306`) cite happy-path answers in an existing bucket, which do not change, so no row update was needed.

## Notes (not NEEDS-HUMAN)

- I don't contest T4's two blocking findings (unbounded CreateBucket awaits in `s3_list_objects.rs:98-104`, `s3_gateway_cluster.rs:181-186`, and the connect/write half of `s3_client_roundtrip.rs:380-384`). They follow the rubric's await rule. However, the same files already contain about a dozen unbounded SDK `.send().await` calls (e.g. `s3_list_objects.rs:148,283,320…`), so bounding only the new lines leaves each file inconsistent.
- Raw seeds remain in HTTP-serving files the patch did not touch. For example, `s3_multipart_parts.rs:2397` seeds `OTHER_BUCKET` after the gateway is serving. The brief's "replace it with CreateBucket" rule applies to "a migrated file", and these files were not migrated, so whether this conforms depends on how the brief is read. `build-notes.md` (withheld from me) is where the builder should say which.
- C4-verify's summary line ("6 test(s) ran red") overstates its own log: the red leg was 5 failed, 1 passed. This is a wording issue in the harness script, not in the fix.

<!-- pdca:leaf-complete -->
