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
- C4 per-fix red->green: this patch's test red pre-fix, green post-fix: pass — run-verify.sh: PASS — red without the fix, green with it (9 test(s) ran red).
- C4 diff coverage: changed lines executed by the patch's tests: pass — diff coverage 95.6% — 86 of 90 instrumentable changed lines executed (floor 80%); 90 of 262 changed lines were instrumen
- C5 surviving mutants on the bundle diff (cargo mutants --in-diff): pending — deferred to the settled round (rounds = "settled")

## 4. Conformance (Check — stack)
- T1 Structure: none — (no gate configured)
- T2 Shape: none — (no gate configured)
- T3 Runtime: none — (no gate configured)
- T4 batched multi-pass rubric review (3x codex, union, triaged): pass — review-branch: 0 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_1223/review-
- T4 contribution artifacts complete (user-impact opener + tracker id in both): deferred — pr-description.md not drafted yet — the substantive T4 audit of the contribution artifacts runs at publish
- T4 tikv feature compiles (crate + server selection arms): pass —     Finished `dev` profile [unoptimized + debuginfo] target(s) in 14.40s
- T5 Judgment: none — reviewer + human sign-off
- T5 judgment: → see §5.

## 5. Advisory review (artifact-only, decorrelated)
Reviewer ran without build-notes.md. Summary:

The #1223 fix enforces absent-bucket errors and commit-time bucket existence for S3 object verbs; no implementation defect was found, with live-FDB coverage and deployment suitability left for human sign-off.

| Item | Verdict | Basis |
|------|---------|-------|
| C1 Spec | PASS | Required wire responses, unchanged existing-bucket behavior, and preservation across three commit races are falsifiable and consistent with ADR-0046; `brief.md:16`, `docs/design/adr/0046-bucket-model-real-namespace.md:93`. |
| C2 Reproduction (red pre-fix) | PASS | Stashing the tracked patch while retaining the new test independently produced seven assertion failures and two passes, including erroneous successful writes/deletes; `reviewer-red.log:335`, `reviewer-rerun.log:6`. |
| C3 Change | PASS | The change covers the specified object paths and shared multipart precondition, preserves the buffered-writer exception, and updates living architecture; `crates/core/src/metadata.rs:110`, `crates/server/src/lib.rs:307`, `docs/design/architecture/06-runtime-view.md:100`. |
| C4 Verification (red→green) | PASS | Restoring the identical patch independently gives nine passing regressions; the frozen full CI gate completed successfully, with the local CI and snapshot limitations recorded below; `reviewer-green.log:20`, `gate-logs/C4-ci.log:5851`. |
| C5 Causal adequacy | PASS | Atomic record preconditions prevent the forced create, overwrite, and unlink races; the final DELETE retry and otherwise indistinguishable HEAD response have discriminating assertions; `crates/core/src/metadata/ops.rs:181`, `crates/server/tests/s3_bucket_existence.rs:724`, `crates/server/tests/s3_bucket_existence.rs:1058`. |
| T1 Structure | PASS | The protocol-neutral object seam and composition-root ownership remain intact; multipart admission and publication share the same bucket precondition; `crates/gateway-core/src/lib.rs:358`, `crates/core/src/multipart/create.rs:687`, `crates/core/src/multipart/complete.rs:1926`. |
| T2 Shape | PASS | Pins preserve the stored bytes needed for CAS, and retirement receives the batch including the bucket precondition; existing assertions are retained; `crates/core/src/metadata.rs:132`, `crates/core/src/metadata/ops.rs:533`, `crates/core/tests/mutation_regressions.rs:735`. |
| T3 Runtime | NEEDS-HUMAN | Accept the live-FDB fixture coverage gap or require its privileged run — the changed setup compiles, but its three-process topology was not exercised and the configured cluster file is absent; `crates/server/tests/consistency_run_fdb.rs:74`, `reviewer-feature-check.log:182`, `reviewer-fdb-doctor.log:4`. |
| T4 Contribution | PASS | Affected-path prior-art searches and overlapping closure dispositions reveal no conflicting rejection; the frozen three-pass review is clean, while contribution artifacts are N/A until publish; `reviewer-prior-art.log:1`, `reviewer-prior-art.log:92`, `gate-logs/T4-batch-review.log:13`, `gate-logs/T4-contribution.log:10`. |
| T5 Judgment | PASS | Prior retry, HEAD-coverage, and setup-timeout concerns are addressed; the deletion-fence and seeded-DST deferrals remain settled under their tracked issues; `crates/server/src/lib.rs:870`, `crates/validate/tests/s3_client_roundtrip.rs:357`, `crates/core/src/metadata.rs:111`. |
| Validation — fitness-to-purpose | NEEDS-HUMAN | Accept the client/deployment compatibility change — clients must create buckets before object operations, and existing development data may require bucket backfill or reset; `brief.md:99`, `docs/design/architecture/06-runtime-view.md:100`. |

Source citations resolve under `$PDCA_TARGET` (`target/`); evidence citations resolve in this review directory. The supplied patch reverse-checks cleanly against the target. Stash/pop restored both the tracked patch and the new regression test byte-for-byte; the synthetic base identity is recorded in `reviewer-rerun.log:2`.

The functional evidence exercises real signed HTTP against the redb-backed gateway, including removal immediately before each commit. Core regressions additionally check stored-byte identity, lost preconditions, and unchanged retirement records. The bucket checks enforce the domain invariant; they do not introduce a capability probe around a load-time side effect. The explicit `#1226` DST deferral is not reopened.

The verification limits are specific:

- The first independent `cargo xtask ci` run reached the metrics suite after the documentation checks, repository guards, formatting, clippy, build, and earlier tests. Six metrics tests stalled beyond 60 seconds, so I interrupted that run (`reviewer-ci.log:3544`). The exact same test executable then passed all seven tests in 0.22 seconds (`reviewer-capacity-exact.log:11`); this does not establish a patch defect or a complete independent CI pass.
- The subsequent workspace test run passed 2,881 tests, with 14 ignored, then failed solely because the disposable snapshot omits the advisory-database gitlink (`reviewer-workspace-tests.log:4132`, `xtask/tests/advisory_db.rs:65`). That repository-index assertion is outside this patch; it is a target-state caveat, not a C4 patch defect. The metrics suite also passed in this workspace rerun (`reviewer-workspace-tests.log:3156`).
- Independent conformance and statics scans pass (`reviewer-scanners.log:4`, `reviewer-scanners.log:9`), as does `cargo clippy -p wyrd-server --features fdb,tikv,etcd --tests` (`reviewer-feature-check.log:182`). The snapshot lacks the advisory-database gitlink (`reviewer-scanners.log:11`); the completed pinned dependency audit and DST evidence come from `gate-logs/C4-ci.log:5135` and `gate-logs/C4-ci.log:5436`.
- The frozen coverage log reports 86/90 instrumentable changed lines executed, 172 changed lines unscored, and 2,036 tests run; it does not prove assertions for every changed line (`gate-logs/C4-diff-cov.log:2710`). The TiKV gate records actual compilation (`gate-logs/host-tikv.log:213`). `C5-mutants` is pending for the settled round, with no current mutation verdict claimed (`check-gates.json:69`). **T4-contribution: N/A** — the PR description is drafted later, and the substantive audit reruns at publish (`gate-logs/T4-contribution.log:10`).

The prior-art check queried the latest five main-history commits for each of all 62 affected paths and compared all 26 returned closed/unmerged PRs by their actual changed filenames. The two overlapping closures were #647 (split an oversized segmented-map change) and #336 (duplicate of merged ADR-0035), neither a rejection of bucket-existence enforcement. Queries, paths, and closure comments are preserved in `reviewer-prior-art.json` and `reviewer-prior-art.log:1`.

For the remaining FDB decision, the frozen default suite explicitly ignores the live test (`gate-logs/C4-ci.log:3375`). On a disposable privileged integration host with Docker, a JVM, `unzip`, `libfdb_c`, and elle-cli 0.1.9, run `WYRD_ELLE_CLI_JAR=/path/to/elle-cli-0.1.9-standalone.jar WYRD_TIER1=1 cargo xtask consistency-run`; the runner provisions its three-process cluster. Confirm bucket setup succeeds, the workload reaches its non-vacuity checks, and the resulting consistency report passes. These are the repository's documented steps (`docs/design/reviews/m4-checked-consistency-run.md:137`).

<!-- pdca:leaf-complete -->

### Advisory — adversary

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

### Advisory — code-review

- No introduced correctness findings: the object commits retain their atomic bucket precondition (`crates/core/src/metadata/ops.rs:62`, `crates/core/src/metadata/ops.rs:181`, `crates/core/src/metadata/ops.rs:530`), and the DELETE retry boundary and HEAD distinction have regression assertions (`crates/server/tests/s3_bucket_existence.rs:1011`, `crates/server/tests/s3_bucket_existence.rs:724`).
- No actionable reuse, simplification, or efficiency findings: object commits and multipart admission/publication share `require_bucket` (`crates/core/src/metadata.rs:110`, `crates/core/src/multipart/create.rs:687`, `crates/core/src/multipart/complete.rs:1926`).

Reviewed the supplied diff against the read-only target and frozen gate evidence. CI and the nine-test regression suite passed in that evidence; tests were not rerun here.

<!-- pdca:leaf-complete -->

### Advisory — security-review

Assets: metadata/namespace, commit point, stored fragments and lease/orphan state; boundaries: external clients → S3 gateway (L1) → zonal metadata (L4), plus reader/GC coordination.

No security findings. The diff strengthens bucket-existence enforcement without an identified weakening of the target threat model's defences.

- Bucket pins join the existing atomic create, overwrite and unlink batches; lease guards and retirement evidence remain intact (`crates/core/src/metadata/ops.rs:62`, `crates/core/src/metadata/ops.rs:181`, `crates/core/src/metadata/ops.rs:533`). Multipart Complete retains the same exact-byte precondition through the shared helper (`crates/core/src/multipart/complete.rs:1926`). This preserves §14.5 Torn write / half-commit observable and Premature GC mitigations (ADR-0015, ADR-0011).
- Authentication still precedes routing, and bulk-delete body verification still precedes deletion. Decoded bucket slashes are now rejected consistently (`crates/gateway-s3/src/dispatch.rs:52`, `crates/gateway-s3/src/dispatch.rs:145`, `crates/gateway-s3/src/dispatch.rs:245`, `crates/gateway-s3/src/bulk_delete.rs:183`): §14.4 Gateway tampering and §14.5 External-principal impersonation / Cross-tenant read or traversal. No dependency, unsafe-code, TLS, credential-handling or logging expansion appears in the diff.
- Regression assertions cover refused publication/removal without retirement side effects and rejection of bucket aliases (`crates/server/tests/s3_bucket_existence.rs:859`, `crates/server/tests/s3_bucket_existence.rs:898`, `crates/server/tests/s3_bucket_existence.rs:1011`, `crates/server/tests/s3_bucket_existence.rs:1105`), supporting §14.6–§14.7. Existing atomicity, lease and GC assertions are preserved. Seeded bucket-precondition DST remains explicitly deferred to #1226 (`crates/core/src/metadata.rs:115`), not a new finding.

Reading review only: inspected target source and frozen gate evidence; no builds or tests run. The frozen CI and red→green gates report passing results. No threat-model wording update is required by this diff.
<!-- pdca:leaf-complete -->

### Finding triage — shadow mode, does not route (docs/finding-triage.md)

Triage unavailable this round: ModuleNotFoundError: No module named 'anthropic'

## 6. NEEDS-HUMAN — items the human must clear before sign-off
- [ ] T3 Runtime — Accept the live-FDB fixture coverage gap or require its privileged run — the changed setup compiles, but its three-process topology was not exercised and the configured cluster file is absent; `crates/server/tests/consistency_run_fdb.rs:74`, `reviewer-feature-check.log:182`, `reviewer-fdb-doctor.log:4`.
- [ ] Validation — fitness-to-purpose — Accept the client/deployment compatibility change — clients must create buckets before object operations, and existing development data may require bucket backfill or reset; `brief.md:99`, `docs/design/architecture/06-runtime-view.md:100`.
- [ ] C5 surviving mutants on the bundle diff (cargo mutants --in-diff) NEVER RAN — deferred to the settled round, which did not run on this patch; `pdca run <id>` runs it
- [ ] **HEAD's exact-code criterion has no specified observable.** `brief.md:18-25` requires an exact S3 code on every answer, including bodyless HEAD responses distinguishing `NoSuchBucket` from `NoSuchKey`. The target places the code only in XML (`crates/gateway-s3/src/error.rs:53-61`); its HEAD handling uses that response (`crates/gateway-s3/src/object.rs:184-185`), and its tests explicitly document that hyper suppresses HEAD bodies (`crates/gateway-s3/src/tests.rs:968-971`). Both errors can therefore look like a bodyless HTTP 404. Revise the criterion to assert HTTP status and an empty body for HEAD, and specify a separate internal error-mapping check if the exact classification must be proved.
- [ ] **The race criterion does not prove the promised delete fence.** `brief.md:26-30` requires only a PUT race, while `brief.md:39-42` promises a precondition on every committing write and delete. Delete has its own commit path: `crates/server/src/lib.rs:777` calls `metadata::unlink`, whose batch deletes the dirent/inode and commits separately (`crates/core/src/metadata/ops.rs:168-200`). An implementation with a fenced PUT but only a preliminary bucket read for DELETE can satisfy the stated cases. Add a deterministic marker-removal race at the delete commit and assert the object and retirement metadata remain unchanged. Also explicitly exercise both PUT creation and overwrite: they use distinct commit functions (`crates/server/src/lib.rs:347`, `:356`), whereas C does not require both.
- [ ] **The promised single site for #1224 overlooks multipart completion.** `brief.md:59-63` says sharing Create's `require_bucket` with object writes/deletes lets #1224 add the deletion fence “in exactly one place”; `brief.md:75-76` limits multipart work to moving that helper. However, multipart Complete independently adds its bucket precondition to the publication batch at `crates/core/src/multipart/complete.rs:1923-1926`, without calling Create's helper. Moving only the named helper leaves this publication path outside the promised consolidation. Either explicitly include Complete's call-site consolidation without changing its behavior, or narrow the single-site claim and identify Complete as an additional #1224 integration point.
- [ ] **C4-ci is `unverifiable` (gating), and its hang did not reproduce here.** The log (`gate-logs/C4-ci.log:3725-3734`) stalls in `request_capacity_planes.rs`. Five tests ran "over 60 seconds" until the 7200 s limit, and three of them are gRPC D-server capacity tests this patch does not touch (`the_capacity_plane_reports_*`). In my scratch build the same binary passes 7/7 in 0.25 s, and so does the whole `wyrd-server` suite. The one changed test there (`request_capacity_planes.rs:529-545`, in-process `create_container`) is fine. This looks like a host or environment stall, not a defect. Re-run the gate before sign-off. I did not run the CI stages after the tests (deny, machete, conformance, docs render).
- [ ] **Objects written outside S3 under a first segment CreateBucket refuses can no longer be removed over S3.** The CLI put and the buffered `Gateway::put_object` (both out of scope in the brief) still write with no bucket (`crates/core/src/write.rs:390`, `crates/server/src/lib.rs:309`). The S3 DELETE now requires a bucket record first (`crates/server/src/lib.rs:840`), and so does bulk delete (`crates/gateway-s3/src/bulk_delete.rs:252`). If the key's first segment is not a legal bucket name, CreateBucket refuses it (`crates/gateway-s3/src/bucket.rs:83`, 3–63 bytes), so no record can ever be created over S3. The object is then stuck. I checked this in scratch with `gateway.put_object("ab/k", …)`, then sent the S3 requests:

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
- Iteration delta (if iterating): Auto-iterate (round 4): rebuilding for the implementation-level findings — T3 Runtime — Accept the live-FDB fixture coverage gap or require its privileged run — the changed setup compiles, but its three-process topology was not exercised and the configured cluster file is absent; `crates/server/tests/consistency_run_fdb.rs:74`, `reviewer-feature-check.log:182`, `reviewer-fdb-doctor.log:4`.. Deferred, not addressed here: 3 finding(s) that need human judgment, held in deferred-findings.json for the human at handover — not build work
- By / date: auto-iterate / 2026-12-13

## 10. Act candidates (hints for the next Act review)
- Plan advisory: 3 finding(s); brief revised: yes (plan-advisory-*.md)
- (empty is the common case)
