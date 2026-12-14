# Result — issue 1223 / s3-object-verbs-bucket-existence

## 1. Spec (from brief.md)              ← Check verifies against THIS
- Defect: the object verbs ignore the bucket record. `PUT /nobucket/k` succeeds and creates
  an object in a bucket that does not exist (the commit, `crates/server/src/lib.rs:341-366`,
  carries no bucket precondition); `GET`/`HEAD /nobucket/k` answer `404 NoSuchKey`
  (`crates/gateway-s3/src/object.rs:86`, `:390-396`) instead of `NoSuchBucket`; `DELETE
  /nobucket/k` answers `204`. ADR-0046 decision 4 makes all of these `NoSuchBucket`.
- Success criterion: the NEW file `crates/server/tests/s3_bucket_existence.rs` passes, served
  in-process as #1221's test is, with buckets created by #1221's CreateBucket. Bucket names are
  ones S3 allows (`photos` exists, `no-bucket` never does). Exact status and exact S3 code on every
  answer that has a body; a HEAD answer is checked by **status and an empty body** (hyper drops a
  HEAD body, `crates/gateway-s3/src/tests.rs:968-971`, so no S3 code is on the wire to check):
  - **(A) Absent bucket.** For a bucket that was never created: `PUT /no-bucket/k` →
    `404 NoSuchBucket` and nothing is written (no dirent, no inode, no committed object under
    `no-bucket/k`, read through the store handle); `GET /no-bucket/k` and a ranged GET →
    `404 NoSuchBucket`; `HEAD /no-bucket/k` → `404`, empty body; `DELETE /no-bucket/k` →
    `404 NoSuchBucket`; `POST /no-bucket?delete` naming keys → `404 NoSuchBucket`.
  - **(B) Existing bucket, unchanged behaviour.** In `photos`: PUT → `200`, GET of an absent key →
    `404 NoSuchKey`, HEAD of an absent key → `404`, empty body, DELETE of an absent key → `204`,
    PUT/GET/DELETE round-trip.
  - **(C) The precondition is on each commit, not only a read before it.** A store wrapper (on the
    base's public `MetadataStore` trait) runs a hook just before a chosen commit; the hook removes
    `bucket:photos` through the store handle. Three commit paths, one sub-leg each, because each
    commits through its own function:
    - **(C1) PUT that creates** (`write::commit_create`, reached at `crates/server/src/lib.rs:356`):
      `PUT /photos/new` → `404 NoSuchBucket`; no dirent, no inode for `photos/new`.
    - **(C2) PUT that overwrites** (`write::commit_overwrite`, `:347`): with `photos/k` already
      written, `PUT /photos/k` with new bytes → `404 NoSuchBucket`; the dirent, the inode and the
      bytes GET would serve are the old object's, and no retirement record for the old generation
      was written.
    - **(C3) DELETE** (`metadata::unlink`, reached at `:777`; its own batch,
      `crates/core/src/metadata/ops.rs:168-200`): with `photos/k` written, `DELETE /photos/k` →
      `404 NoSuchBucket`; the dirent and inode are unchanged and no grace record or retirement
      obligation for it was written.
    An implementation that reads the record first and commits without `require` on its bytes in
    the same batch fails the sub-leg for that path.
  - **(D) Every existing suite still passes,** migrated: HTTP-level tests that write objects
    without a bucket record create one (through CreateBucket or a raw seed), and no assertion is
    weakened.
- Repo + branch target: getwyrd/wyrd @ main
- Scope: the S3 object verbs reached through the `ObjectGateway` seam — streaming PUT, GET
  (whole and ranged), HEAD, DeleteObject, and the per-key deletes of bulk `POST ?delete`
  (`crates/gateway-s3/src/bulk_delete.rs:254`) — honour the bucket record as the invariant says.
  How the bucket reaches the commit is Do's call, under one constraint: `ObjectGateway` stays free
  of S3 vocabulary (ADR-0046 decision 6). The flat `{bucket}/{key}` encoding is already a
  composition-root detail (`list_container` builds its scan prefix from it,
  `crates/server/src/lib.rs:836`). **One bucket precondition, not a second copy:** the object
  write and delete commits take their bucket precondition from the same composition multipart
  Create uses — move `require_bucket` out of `crates/core/src/multipart/create.rs:700-706` to
  where every caller reaches it, keeping its `// deferred: #511` marker on the moved helper.
  **Multipart Complete's flip is the fourth caller:** it pins the bucket by hand
  (`.require(bucket_key.to_vec(), fence.bucket_marker.clone())`,
  `crates/core/src/multipart/complete.rs:1925-1926`); route it through the moved helper too, with
  no change in behaviour (the same `require` on the same bytes; every existing Complete test
  stays green unchanged). Then #1224 adds the deletion fence in exactly one place and it covers
  object PUT, DeleteObject, multipart Create and Complete's flip. **Test migration without more copies:**
  migrate the existing HTTP-level tests that write objects without a record (in
  `crates/server/tests`, `crates/gateway-s3/src/tests*`, `crates/validate/tests`; `crates/dst`
  does not reach the S3 surface) by creating the bucket through #1221's CreateBucket over HTTP,
  never by adding another raw `bucket:{name}` writer. Where a migrated file already carries one of
  the eleven existing raw seed helpers (e.g. `crates/server/tests/s3_list_objects.rs:78-88`, the
  `s3_multipart_*.rs` files, `crates/validate/tests/smoke_loopback.rs:186-190`), replace it with
  CreateBucket where the file serves the gateway over HTTP; keep it only where the store is seeded
  before the gateway exists, and say which in `build-notes.md`. **Deferred (marker required):**
  seeded Tier-0 DST of the object paths' new bucket precondition (`AGENTS.md:203-205`,
  *Test fidelity*); the server composition root is not a `crates/dst` dependency, so this slice
  covers it with (C)'s Tokio legs only. Owner: #1226. Put `// deferred: #1226 — seeded Tier-0 DST of the bucket precondition` at the
  moved helper. Never weaken an assertion. Do not
  add a new shared test helper crate-wide: a new test file importing a helper this patch adds would
  fail to build on the base and turn the RED leg into a build error. Capability matrix rows only if
  an object row's cited answer changes. / out of scope:
  the deletion fence and DeleteBucket (#1224); multipart verb behaviour (they already pin the
  record; only the helper moves, and Complete's pin is routed through it unchanged); the inherent buffered `Gateway::put_object`
  (`crates/server/src/lib.rs:284`, used by the CLI demo and tests, not by the S3 front door) and
  the CLI's non-S3 cluster put; backfilling markers on existing deployments (ADR-0046: dev clusters
  backfill or reset).

## 2. Disposition claimed               ← sign-off confirms or overrides
- Outcome: likely-fix
- Confidence: medium
- Recommendation: (set by Do)

## 3. Correctness (Check — chain)
- C1 Spec: none — brief.md
- C2 Reproduction (red pre-fix): none — (no gate configured)
- C3 Change: none — patch.diff
- C4 Wyrd gate: cargo xtask ci (fmt/clippy/build/test/deny/conformance): pass — xtask ci: all checks passed
- C4 per-fix red->green: this patch's test red pre-fix, green post-fix: pass — run-verify.sh: PASS — red without the fix, green with it (8 test(s) ran red).
- C4 diff coverage: changed lines executed by the patch's tests: pass — diff coverage 95.6% — 86 of 90 instrumentable changed lines executed (floor 80%); 90 of 254 changed lines were instrumen
- C5 surviving mutants on the bundle diff (cargo mutants --in-diff): fail — mutants-in-diff: PARTIAL — budget of 1800s reached; 28 of 43 mutants reported, 4 missed. The nightly full sweep covers t

## 4. Conformance (Check — stack)
- T1 Structure: none — (no gate configured)
- T2 Shape: none — (no gate configured)
- T3 Runtime: none — (no gate configured)
- T4 batched multi-pass rubric review (3x codex, union, triaged): pass — review-branch: 0 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_1223/review-
- T4 contribution artifacts complete (user-impact opener + tracker id in both): deferred — pr-description.md not drafted yet — the substantive T4 audit of the contribution artifacts runs at publish
- T4 tikv feature compiles (crate + server selection arms): pass —     Finished `dev` profile [unoptimized + debuginfo] target(s) in 14.36s
- T5 Judgment: none — reviewer + human sign-off
- T5 judgment: → see §5.

## 5. Advisory review (artifact-only, decorrelated)
Reviewer ran without build-notes.md. Summary:

Review of #1223: make S3 object verbs reject absent buckets and require bucket existence atomically when publishing or deleting objects.

No confirmed implementation defect remains; the independent red→green and targeted mutation reruns support the fix. Affected-path prior-art reconciliation and fitness-to-purpose remain human decisions.

| Item | Verdict | Basis |
|------|---------|-------|
| C1 Spec | PASS | Required statuses, unchanged existing-bucket behavior, and preservation of records during three commit races are explicit and falsifiable; `brief.md:16`, `brief.md:29`, `docs/design/adr/0046-bucket-model-real-namespace.md:93`. |
| C2 Reproduction (red pre-fix) | PASS | With the tracked patch stashed and the new test retained, seven tests fail by assertion and the existing-bucket regression passes; `reviewer-red-green.log:16`, `reviewer-red-green.log:87`. |
| C3 Change | PASS | The requested object-verb scope and HTTP fixture migrations are covered, multipart admission/publication retain their preconditions, and the changed public behavior is documented; `crates/core/src/multipart/complete.rs:1926`, `crates/server/tests/s3_list_objects.rs:99`, `docs/design/architecture/05-building-block-view.md:137`. |
| C4 Verification (red→green) | PASS | Restoring the patch gives eight passing tests independently; the frozen full CI completes successfully, and the FDB-only migrated helper also compiles under pinned-toolchain clippy; `reviewer-red-green.log:181`, `gate-logs/C4-ci.log:5847`, `reviewer-fdb-pinned.log:282`. |
| C5 Causal adequacy | PASS | Commit-time bucket removal preserves the old object and retirement state, including DELETE's final attempt; all four frozen mutation survivors are caught by the integration suite, supporting the actual invariant rather than a symptom guard; `crates/server/tests/s3_bucket_existence.rs:1005`, `reviewer-mutants-confirm.log:3`. |
| T1 Structure | PASS | Protocol-independent container semantics and one shared precondition keep dependency direction intact across object and multipart commits; `crates/gateway-core/src/lib.rs:358`, `crates/core/src/metadata.rs:110`, `crates/core/src/multipart/create.rs:687`. |
| T2 Shape | PASS | The broad file footprint follows required signature and fixture migration; existing assertions are retained, formatting and docs lint pass, and all 61 postimages match the supplied patch; `patch.diff:1`, `reviewer-docs.log:1`, `reviewer-target-integrity.log:64`. |
| T3 Runtime | PASS | Real loopback/redb tests exercise the missing-bucket responses and lost-commit cases; refusal precedes PUT body polling and DELETE retry exhaustion remains bounded; `crates/server/src/lib.rs:531`, `crates/server/src/lib.rs:833`, `crates/server/src/lib.rs:870`, `reviewer-red-green.log:181`. |
| T4 Contribution | NEEDS-HUMAN | Supply or reconcile the affected-path merged and closed/rejected prior-art check — all 61 paths were queried, but this snapshot has one synthetic commit, no remote, and no parent brief, so previous dispositions cannot be established; `reviewer-prior-art.log:1`, `reviewer-prior-art.log:195`, `brief.md:117`. |
| T5 Judgment | PASS | Earlier final-retry classification, HEAD assertion sensitivity, bucket-path consistency, and setup-deadline concerns are addressed; no new scope or root-cause decision is needed, and tracked deferrals remain settled; `crates/server/src/lib.rs:870`, `crates/server/tests/s3_bucket_existence.rs:722`, `crates/gateway-s3/src/dispatch.rs:245`, `crates/validate/tests/s3_client_roundtrip.rs:357`, `crates/core/src/metadata.rs:115`. |
| Validation — fitness-to-purpose | NEEDS-HUMAN | Confirm that these missing-bucket semantics and the documented handling of pre-existing unmarked objects meet the intended Alpha client workflows — automated correctness evidence does not settle operational fitness; `brief.md:54`, `brief.md:103`, `docs/design/adr/0046-bucket-model-real-namespace.md:151`. |

The independent evidence supports the behavioral and atomicity claims:

- **Red→green is reproduced, not inferred.** `cargo +stable test --offline --locked -p wyrd-server --test s3_bucket_existence` ran against the disposable target with tracked changes stashed and then restored. Red: 1 passed, 7 assertion failures; green: 8 passed. The compiler was Rust 1.96.1 (`reviewer-red-green.log:2`). The target's synthetic base records upstream base `ae686165053789014ea1bfb0c284ddfca238fd03` (`reviewer-prior-art.log:6`); CreateBucket already works there. All patched files were restored and checked against the patch's postimage hashes (`reviewer-target-integrity.log:64`).
- **The mutation survivors do not establish weak assertions in this patch.** The frozen sweep reports 28 of 43 mutants before its budget expires, including four survivors (`gate-logs/C5-mutants.log:41`). Independently rerunning those exact four with the server integration target explicitly included and `--cap-lints=true` yields four caught mutants, each compiling and then failing assertions (`reviewer-mutants-confirm.log:7`). The initial local invocation omitted the server package despite the test-package option, and a subsequent invocation made three mutants unviable through unused-variable lint errors; neither result was counted as a test kill. This resolves the four reported survivors, not the 15 mutants the frozen sweep did not report.
- **Local checks and frozen gates have distinct evidence boundaries.** Independent `cargo +1.96.0 fmt --all -- --check`, docs lint, xtask conformance, and xtask statics pass (`reviewer-format.log`, `reviewer-docs.log:1`, `reviewer-conformance.log:15`, `reviewer-statics.log:7`). `cargo +1.96.0 clippy --offline --locked -p wyrd-server --features fdb --test consistency_run_fdb` passes (`reviewer-fdb-pinned.log:282`); the initial stable-toolchain attempt lacked clippy, which the installed pinned toolchain resolved. The live FDB nemesis test was not run and is explicitly outside Check (`crates/server/tests/consistency_run_fdb.rs:49`). The required in-process proof uses the real redb backend and demonstrates the forbidden outcomes on the base, without a substitute compiler or service shim.

The instance-scoped gate wrappers are not present in the disposable target. Their available frozen logs establish these additional results; I did not claim independent reruns of the full wrappers:

- **C4-ci: PASS.** Full workspace checks, dependency audits, conformance, statics and DST complete; `gate-logs/C4-ci.log:5157`, `gate-logs/C4-ci.log:5180`, `gate-logs/C4-ci.log:5847`.
- **C4-verify: PASS.** The detailed result is seven failed assertions among eight tests on the base and eight passing tests with the fix, consistent with the independent rerun; `gate-logs/C4-verify.log:14`, `gate-logs/C4-verify.log:89`. The footer's “8 test(s) ran red” counts executed tests, not eight failures.
- **C4-diff-cov: PASS within its stated boundary.** 86/90 instrumentable changed lines execute (95.6%); 164 changed lines are unscored, so this is not 95.6% of all changed production lines; `gate-logs/C4-diff-cov.log:2706`.
- **T4-batch-review: PASS.** Three recorded passes report no findings; `gate-logs/T4-batch-review.log:10`.
- **host-tikv: PASS for compilation.** TiKV and server TiKV/etcd feature checks complete; this does not assert live TiKV execution; `gate-logs/host-tikv.log:2`, `gate-logs/host-tikv.log:213`.
- **T4-contribution: N/A.** Publication artifacts are intentionally absent at Check; their substantive audit must rerun at publish. This deferred row is not a missing-evidence finding; `gate-logs/T4-contribution.log:10`.

The deletion-fence and seeded Tier-0 DST follow-ups remain settled under the stated scope and rubric; their markers are retained at `crates/core/src/metadata.rs:111` and `crates/core/src/metadata.rs:115`. No deferred finding is reopened here.

<!-- pdca:leaf-complete -->

### Advisory — adversary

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

### Advisory — code-review

- No correctness findings introduced by this diff. Reviewed the bucket preconditions and retirement batches (`crates/core/src/metadata/ops.rs:62`, `crates/core/src/metadata/ops.rs:181`, `crates/core/src/metadata/ops.rs:533`), DELETE's final-retry classification (`crates/server/src/lib.rs:870`), and the HEAD and retry-boundary regression assertions (`crates/server/tests/s3_bucket_existence.rs:722`, `crates/server/tests/s3_bucket_existence.rs:1005`).
- No actionable reuse, simplification, or efficiency findings. The common bucket precondition is centralized at `crates/core/src/metadata.rs:110` and reused by multipart Complete at `crates/core/src/multipart/complete.rs:1926`.

Validation used source inspection and the frozen gate evidence: full CI passed; the new suite passed all eight tests, with seven assertion failures and one passing regression control before the fix. Gates were not rerun, and the target source was not modified.

<!-- pdca:leaf-complete -->

### Advisory — security-review

Assets: metadata/namespace, commit point, object bytes and pending/orphan records (§14.1); boundaries: Internet → gateway (L1) → metadata commit authority (§14.2).

No security findings. The diff strengthens bucket-existence enforcement without weakening a defence in the target threat model.

- Atomicity and reader-safe reclamation remain intact: bucket pins join the existing create, unlink and overwrite batches, retaining lease guards and atomic retirement evidence (`crates/core/src/metadata/ops.rs:62`, `crates/core/src/metadata/ops.rs:181`, `crates/core/src/metadata/ops.rs:533`). Multipart Complete retains its exact-byte bucket precondition through the shared helper (`crates/core/src/multipart/complete.rs:1926`). Rubric: §14.5 Torn write / half-commit observable and Premature GC; ADR-0015, ADR-0011, ADR-0046.
- Input handling remains fail-closed: SigV4 verification still precedes routing (`crates/gateway-s3/src/dispatch.rs:52`); decoded bucket separators are rejected before object access (`crates/gateway-s3/src/dispatch.rs:245`); bulk deletion retains body-integrity validation before its new existence check and destructive fan-out (`crates/gateway-s3/src/bulk_delete.rs:180`, `crates/gateway-s3/src/bulk_delete.rs:252`). Rubric: §14.4 Gateway tampering and §14.5 External-principal impersonation / Cross-tenant read or traversal. This does not establish tenant isolation beyond the existing Alpha model.
- Regression assertions preserve the relevant §14.6–14.7 atomicity and premature-GC protections: rejected overwrites and deletes leave the original records intact and create no retirement evidence (`crates/server/tests/s3_bucket_existence.rs:873`, `crates/server/tests/s3_bucket_existence.rs:936`, `crates/server/tests/s3_bucket_existence.rs:1022`). Existing abuse-case assertions are retained. The seeded bucket-precondition DST follow-up is explicitly deferred to #1226 (`crates/core/src/metadata.rs:115`), not a new finding.

No dependency, build-script, CI-action, credential, logging or transport changes widen the security surface. Read-only review; no builds or tests run. Frozen evidence reports all eight new tests passing and the full CI gate passing (`gate-logs/C4-verify.log`, `gate-logs/C4-ci.log`).
<!-- pdca:leaf-complete -->

### Finding triage — shadow mode, does not route (docs/finding-triage.md)

Triage unavailable this round: ModuleNotFoundError: No module named 'anthropic'

## 6. NEEDS-HUMAN — items the human must clear before sign-off
- [ ] T4 Contribution — Supply or reconcile the affected-path merged and closed/rejected prior-art check — all 61 paths were queried, but this snapshot has one synthetic commit, no remote, and no parent brief, so previous dispositions cannot be established; `reviewer-prior-art.log:1`, `reviewer-prior-art.log:195`, `brief.md:117`.
- [ ] Validation — fitness-to-purpose — Confirm that these missing-bucket semantics and the documented handling of pre-existing unmarked objects meet the intended Alpha client workflows — automated correctness evidence does not settle operational fitness; `brief.md:54`, `brief.md:103`, `docs/design/adr/0046-bucket-model-real-namespace.md:151`.
- [ ] **Objects written outside S3 under a first segment CreateBucket refuses can no longer be removed over S3.** The CLI put and the buffered `Gateway::put_object` (both out of scope in the brief) still write with no bucket (`crates/core/src/write.rs:390`, `crates/server/src/lib.rs:309`). The S3 DELETE now requires a bucket record first (`crates/server/src/lib.rs:840`), and so does bulk delete (`crates/gateway-s3/src/bulk_delete.rs:252`). If the key's first segment is not a legal bucket name, CreateBucket refuses it (`crates/gateway-s3/src/bucket.rs:83`, 3–63 bytes), so no record can ever be created over S3. The object is then stuck. I checked this in scratch with `gateway.put_object("ab/k", …)`, then sent the S3 requests:
- [ ] **HEAD's exact-code criterion has no specified observable.** `brief.md:18-25` requires an exact S3 code on every answer, including bodyless HEAD responses distinguishing `NoSuchBucket` from `NoSuchKey`. The target places the code only in XML (`crates/gateway-s3/src/error.rs:53-61`); its HEAD handling uses that response (`crates/gateway-s3/src/object.rs:184-185`), and its tests explicitly document that hyper suppresses HEAD bodies (`crates/gateway-s3/src/tests.rs:968-971`). Both errors can therefore look like a bodyless HTTP 404. Revise the criterion to assert HTTP status and an empty body for HEAD, and specify a separate internal error-mapping check if the exact classification must be proved.
- [ ] **The race criterion does not prove the promised delete fence.** `brief.md:26-30` requires only a PUT race, while `brief.md:39-42` promises a precondition on every committing write and delete. Delete has its own commit path: `crates/server/src/lib.rs:777` calls `metadata::unlink`, whose batch deletes the dirent/inode and commits separately (`crates/core/src/metadata/ops.rs:168-200`). An implementation with a fenced PUT but only a preliminary bucket read for DELETE can satisfy the stated cases. Add a deterministic marker-removal race at the delete commit and assert the object and retirement metadata remain unchanged. Also explicitly exercise both PUT creation and overwrite: they use distinct commit functions (`crates/server/src/lib.rs:347`, `:356`), whereas C does not require both.
- [ ] **The promised single site for #1224 overlooks multipart completion.** `brief.md:59-63` says sharing Create's `require_bucket` with object writes/deletes lets #1224 add the deletion fence “in exactly one place”; `brief.md:75-76` limits multipart work to moving that helper. However, multipart Complete independently adds its bucket precondition to the publication batch at `crates/core/src/multipart/complete.rs:1923-1926`, without calling Create's helper. Moving only the named helper leaves this publication path outside the promised consolidation. Either explicitly include Complete's call-site consolidation without changing its behavior, or narrow the single-site claim and identify Complete as an additional #1224 integration point.
- [ ] **C4-ci is `unverifiable` (gating), and its hang did not reproduce here.** The log (`gate-logs/C4-ci.log:3725-3734`) stalls in `request_capacity_planes.rs`. Five tests ran "over 60 seconds" until the 7200 s limit, and three of them are gRPC D-server capacity tests this patch does not touch (`the_capacity_plane_reports_*`). In my scratch build the same binary passes 7/7 in 0.25 s, and so does the whole `wyrd-server` suite. The one changed test there (`request_capacity_planes.rs:529-545`, in-process `create_container`) is fine. This looks like a host or environment stall, not a defect. Re-run the gate before sign-off. I did not run the CI stages after the tests (deny, machete, conformance, docs render).

## 7. Proven / not proven
- Proven by which oracle: gates overall = pass (stub oracles).
- Unproven / needs manual run: anything flagged in §6.

## 8. Ready-to-ship attachments
- patch.diff
- tracker-comment.md     (ALWAYS, every tracker item)
- build-notes.md         (builder rationale — for the human, not the reviewer)

## 9. Check sign-off                     ← human completes Check here
- Disposition confirmed / overridden:
- Outcome: iterated-to-Do
- Iteration delta (if iterating): Auto-iterate (round 3): rebuilding for the implementation-level findings — T4 Contribution — Supply or reconcile the affected-path merged and closed/rejected prior-art check — all 61 paths were queried, but this snapshot has one synthetic commit, no remote, and no parent brief, so previous dispositions cannot be established; `reviewer-prior-art.log:1`, `reviewer-prior-art.log:195`, `brief.md:117`.. Deferred, not addressed here: 4 finding(s) that need human judgment, held in deferred-findings.json for the human at handover — not build work
- By / date: auto-iterate / 2026-12-13

## 10. Act candidates (hints for the next Act review)
- Plan advisory: 3 finding(s); brief revised: yes (plan-advisory-*.md)
- (empty is the common case)
