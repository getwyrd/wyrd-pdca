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
- C4 diff coverage: changed lines executed by the patch's tests: pass — diff coverage 84.3% — 86 of 102 instrumentable changed lines executed (floor 80%); 102 of 286 changed lines were instrum
- C5 surviving mutants on the bundle diff (cargo mutants --in-diff): pending — deferred to the settled round (rounds = "settled")

## 4. Conformance (Check — stack)
- T1 Structure: none — (no gate configured)
- T2 Shape: none — (no gate configured)
- T3 Runtime: none — (no gate configured)
- T4 batched multi-pass rubric review (3x codex, union, triaged): pass — review-branch: 0 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_1223/review-
- T4 contribution artifacts complete (user-impact opener + tracker id in both): deferred — pr-description.md not drafted yet — the substantive T4 audit of the contribution artifacts runs at publish
- T4 tikv feature compiles (crate + server selection arms): pass —     Finished `dev` profile [unoptimized + debuginfo] target(s) in 14.44s
- T5 Judgment: none — reviewer + human sign-off
- T5 judgment: → see §5.

## 5. Advisory review (artifact-only, decorrelated)
Reviewer ran without build-notes.md. Summary:

No implementation defect found in #1223’s enforcement of missing-bucket errors and atomic bucket preconditions for S3 object verbs; three human decisions remain.

| Item | Verdict | Basis |
|------|---------|-------|
| C1 Spec | PASS | Missing-bucket responses and commit-time atomicity have falsifiable criteria, with deletion fencing and seeded DST explicitly assigned to follow-ups; `brief.md:17`, `brief.md:30`, `crates/core/src/metadata.rs:111`. |
| C2 Reproduction (red pre-fix) | PASS | Independent pre-fix execution compiled and failed by assertion: seven failures and two passing controls, including create, overwrite and both DELETE race boundaries; `reviewer-red.log:326`. |
| C3 Change | PASS | The affected paths implement the specified invariant and necessary fixture migration; living architecture records the changed wire contract, and multipart publication retains its exact-byte pin; `crates/core/src/multipart/complete.rs:1926`, `docs/design/architecture/06-runtime-view.md:100`. |
| C4 Verification (red→green) | PASS | Independent restoration yields nine passing focused tests and 1,740 passing broader tests; the frozen full CI also completes successfully; `reviewer-green.log:20`, `reviewer-suites.log:2510`, `gate-logs/C4-ci.log:5851`. |
| C5 Causal adequacy | PASS | Atomic record preconditions prevent the actual forbidden publication/removal, including after the last DELETE retry; exact-byte and unchanged-object assertions distinguish a causal fix from an existence-only check; `crates/core/src/metadata/ops.rs:62`, `crates/core/src/metadata/ops.rs:181`, `crates/core/src/metadata/ops.rs:533`, `crates/server/src/lib.rs:870`, `crates/core/tests/mutation_regressions.rs:725`. |
| T1 Structure | PASS | The protocol-neutral object seam and one shared precondition preserve dependency direction and give the deletion-fence follow-up one enforcement site; `crates/gateway-core/src/lib.rs:358`, `crates/core/src/metadata.rs:110`, `crates/core/src/multipart/create.rs:687`. |
| T2 Shape | PASS | Missing buckets remain distinguishable from missing objects, including HEAD’s bodyless wire response; HTTP fixtures create real buckets without weakening their prior assertions; `crates/server/tests/s3_bucket_existence.rs:724`, `crates/server/tests/s3_list_objects.rs:99`, `crates/validate/tests/s3_client_roundtrip.rs:357`. |
| T3 Runtime | NEEDS-HUMAN | Accept the unexercised live-FDB fixture migration or require its privileged run — FDB-feature compilation passes, but the configured cluster file is absent and the three-process topology was not exercised; `reviewer-fdb-compile.log:248`, `reviewer-fdb-doctor.log:4`, `crates/server/tests/consistency_run_fdb.rs:74`. |
| T4 Contribution | NEEDS-HUMAN | Supply or reconcile merged and closed/rejected prior art by affected path — all 63 paths were queried, but this snapshot has only a synthetic base, no remote and no referenced parent brief; earlier dispositions cannot be established; `reviewer-prior-art.log:15`, `reviewer-prior-art.log:143`, `brief.md:117`. |
| T5 Judgment | PASS | The earlier implementation concerns are addressed: final-retry classification, observable HEAD error assertions, consistent bucket parsing and bounded setup waits; the tracked fence/DST deferrals remain settled; `crates/server/src/lib.rs:870`, `crates/server/tests/s3_bucket_existence.rs:724`, `crates/gateway-s3/src/dispatch.rs:246`, `crates/server/src/consistency_observable.rs:248`, `crates/core/src/metadata.rs:111`. |
| Validation — fitness-to-purpose | NEEDS-HUMAN | Confirm this behavior fits Alpha deployments — objects whose bucket marker is absent become inaccessible over S3 until development clusters backfill markers or reset; tests establish correctness, not deployment readiness; `docs/design/adr/0046-bucket-model-real-namespace.md:151`. |

No builder iteration is requested. The outstanding rows concern human validation and unavailable historical evidence, not confirmed patch defects. Source citations above resolve within the supplied `$PDCA_TARGET`; reviewer and gate logs resolve in this leaf’s cwd.

The independent execution supports the implementation verdict:

- **Red→green is reproduced.** The disposable target’s base is the synthetic commit representing `ae686165053789014ea1bfb0c284ddfca238fd03`. Stashing tracked changes while retaining the added test produced seven assertion failures; restoring them produced nine passes using `cargo test --offline -p wyrd-server --test s3_bucket_existence`. The tracked diff and added test’s SHA-256 match their original contents after restoration. Evidence: `reviewer-red.log:335`, `reviewer-green.log:20`, `reviewer-stash.log:1`.
- **Regression and structural checks pass.** `cargo test --offline -p wyrd-core -p wyrd-server -p wyrd-gateway-s3 -p wyrd-validate` completed with 1,740 passed, zero failed and one ignored live-FDB test. Formatting, docs lint, whitespace, statics, blackbox dependency isolation and conformance pass. FDB-feature test compilation and both supplied TiKV/etcd Clippy commands also pass. Evidence: `reviewer-suites.log:2510`, `reviewer-static.log:1`, `reviewer-scanners.log:2`, `reviewer-fdb-compile.log:248`, `reviewer-host-tikv.log:103`, `reviewer-host-tikv.log:195`.
- **The causal tests protect the relevant outcomes.** All three commit paths retain object/retirement state when the bucket disappears, and the final DELETE attempt has its own discriminator. HEAD also asserts the seam’s error, so a missing-key 404 cannot conceal a missing bucket check. The core tests additionally exercise alternate stored record spelling and changed marker bytes. No capability probe or fallback masks a load-time cause. Evidence: `crates/server/tests/s3_bucket_existence.rs:859`, `crates/server/tests/s3_bucket_existence.rs:898`, `crates/server/tests/s3_bucket_existence.rs:958`, `crates/server/tests/s3_bucket_existence.rs:1011`, `crates/core/tests/mutation_regressions.rs:725`.

The frozen gates have these evidentiary limits:

- **C4-ci / C4-verify / C4-diff-cov: PASS on their captured evidence.** Full CI reports 3,224 passing tests, zero failing tests and completion; verification agrees with the independent red→green. Coverage is 86/102 instrumentable changed lines (84.3%); 184 unscored lines are not evidence of execution. Instance-scoped wrappers were not invoked from the target. Evidence: `gate-logs/C4-ci.log:5851`, `gate-logs/C4-verify.log:92`, `gate-logs/C4-diff-cov.log:2722`.
- **T4-batch-review / host-tikv: PASS.** The supplied review log records three clean passes; the feature compile log completes, and its commands independently pass here. Evidence: `gate-logs/T4-batch-review.log:10`, `gate-logs/host-tikv.log:213`.
- **T4-contribution: N/A.** Publication artifacts are intentionally absent at Check; their substantive audit must rerun at publish. This is not a missing-evidence finding. Evidence: `gate-logs/T4-contribution.log:10`.
- **C5-mutants remains pending for the settled round.** This round contains no mutation-sweep log or completed result. No mutation-sweep success is claimed; the C5 judgment above rests on the inspected atomicity paths and independently executed tests.

The live-FDB decision remains substantive despite successful compilation. `fdb-doctor` found the real client library but could not read the configured cluster file; Docker, Java and the Elle jar are available (`reviewer-live-environment.log:1`). This is a host/topology coverage caveat, not a C4 patch failure. On a host authorized for the privileged throwaway topology, run `WYRD_TIER1=1 cargo xtask consistency-run` from the patched checkout. It provisions the three-process cluster itself; require successful CreateBucket setup, non-vacuous workload evidence and the final checked-consistency verdict, not merely a skipped or compiled test (`xtask/src/consistency_run_runner.rs:480`). No privileged topology was provisioned by this artifact-only leaf.

The affected-path prior-art investigation cannot establish merged or closed/rejected dispositions from one synthetic commit. Supply the parent triage evidence or reconcile those paths against repository/PR history; the contribution-artifact deferral does not settle that separate question. The supplied tree also contains no `INTEGRATION.md`, so no additional §4 human-only taxonomy could be inspected (`reviewer-prior-art.log:143`).

<!-- pdca:leaf-complete -->

### Advisory — adversary

# Adversarial review: #1223 (object verbs answer NoSuchBucket for an absent bucket)

**Verdict: I could not refute the fix.** I re-ran the red and green legs myself, ran two probes against the real composition root, and tried the attacks listed below. None broke the invariant. Nothing here needs a human decision. The three notes at the end are informational.

## Evidence re-run

- `crates/server/tests/s3_bucket_existence.rs` passes 9 of 9 on a scratch copy of the patched tree. With every changed `crates/*/src` file put back to its base version and the test kept, 7 tests fail by **assertion**, not by a build error: (A) PUT answers `200`, GET `NoSuchKey`, DELETE `204`; (C1) and (C2) `200`; (C3) and (C3, last attempt) `204`; (E) GET `/photos%2Fsub/k` `200`. The two (B) regression guards pass, as the brief expects. This matches `gate-logs/C4-verify.log`.
- The test uses the production path. It serves the gateway through `serve_s3` (`crates/server/tests/s3_bucket_existence.rs:288-322`) over the real `Gateway` and redb, and sends signed HTTP requests. The (C) hook sits inside `MetadataStore::commit` (`:221-256`). It removes the record after any read the gateway makes before calling commit, so only a `require` inside the same batch can make (C1) to (C3) pass. The `fired` checks (`:877`, `:922`, `:985`, `:1070`) rule out a leg that never reached its commit. The HEAD case cannot pass vacuously either: `:719-745` asserts at the seam that `head_object("no-bucket/k")` fails, where an absent key answers `Ok(None)`.

## Refutation attempts that failed

- **Bucket removed during a bulk delete.** Probe: `photos/k1` and `photos/k2` written, record removed just before k1's unlink commit, then `POST /photos?delete` for both. Answer: `200` with a per-key `<Error><Code>NoSuchBucket</Code>` row for each key, and both dirents still present. This matches the claim at `crates/gateway-s3/src/bulk_delete.rs:247-251`.
- **Getting around the `%2F` refusal with a query string.** The check at `crates/gateway-s3/src/dispatch.rs:245` runs after `query_route_response`. That function (`dispatch.rs:444-480`) only answers 501/400, multipart or GetBucketLocation, and never calls an object verb. Benign GET params return `None` from `classify_query` and reach the check. No bypass.
- **The extra precondition pushing a batch over its limit.** `in_bucket` adds the `require` before `retire`/`inline_fits` measure the batch (`crates/core/src/metadata/ops.rs:181`, `crates/core/src/metadata/retirement.rs:320`), and the same holds for the overwrite batch (`ops.rs:533`). The extra operation is counted.
- **Misclassifying a lost commit.** Flipping `bucket.is_some() &&` to `||` at `crates/server/src/lib.rs:384` turns a lost commit in an existing bucket into `NoSuchBucket`, and `b_a_put_that_loses_its_commit_in_an_existing_bucket_is_a_conflict` catches that. The check after the loop at `lib.rs:870` is pinned from both sides by the two halves of `c3_a_delete_whose_bucket_goes_before_its_last_attempt_removes_nothing` (all attempts lost → `409`; bucket gone before the last → `404`).
- **DELETE where the bucket goes and a racing DELETE removes the object first.** The re-resolve at `lib.rs:857` finds no dirent and answers `204`. That answer is valid at a moment before the record went (the object was already gone), so it is not a wrong answer.
- **Other `ObjectGateway` implementations bound by the new trait contract (`crates/gateway-core/src/lib.rs:357-366`).** `Gateway` (`crates/server/src/lib.rs:494`) is the only one outside tests.
- **Weakened assertions in the migration (D).** Every removed test line is a signature change (new `None` argument) or a raw-seed helper replaced by an HTTP CreateBucket. No assertion was dropped. The new CreateBucket setup calls are now under a timeout (`crates/server/tests/s3_list_objects.rs:103-106`, `crates/server/tests/s3_gateway_cluster.rs:179-186`, `crates/server/src/consistency_observable.rs:246-249`).
- **FDB fixture (`crates/server/tests/consistency_run_fdb.rs:180-195`).** I could not run it here (no cluster); it is already a deferred human item from earlier rounds. Reading it, there is one gateway per run on a fresh per-process key prefix (`:159`) and one CreateBucket, so a second create cannot answer `409` and fail setup.

## Notes (informational, not NEEDS-HUMAN)

- **The doc's "re-created bucket answers 409" holds only if the new record's bytes differ.** The record is `{name, created_millis}` (`crates/core/src/metadata.rs:95-101`, stamped at `crates/server/src/lib.rs:906`). A delete and re-create in the same wall-clock millisecond, or after the clock steps back, writes the same bytes. A probe that removed the record and wrote back the same bytes just before a PUT's commit got `200`, with the object published into the "new" bucket. `docs/design/architecture/06-runtime-view.md:100` says such a PUT answers `409 OperationAborted`. This cannot happen today, because nothing deletes a bucket record before #1224, and the deletion fence is already deferred at `crates/core/src/metadata.rs:111-114`. It is a design input for #1224's fence: the fence, not `created_millis`, has to tell one life of a bucket from the next.
- **Gate wording.** `gate-logs/C4-verify.log:92` says "9 test(s) ran red", but 7 failed and 2 (the (B) guards) passed on the base, as the brief intends. This is the harness's count, not a problem with the patch.
- **False coverage MISS.** `gate-logs/C4-diff-cov.log` marks `crates/server/src/consistency_observable.rs:246-257` (`create_bucket`) as never run. I ran `consistency_observable` (4 pass) and `consistency_workload` (18 pass). Both call it, and their PUTs would answer `404 NoSuchBucket` without it, so the helper does run.

<!-- pdca:leaf-complete -->

### Advisory — code-review

No findings on either advisory lens: no introduced correctness bugs or actionable reuse, simplification, or efficiency issues found.

Reviewed the shared bucket precondition (`crates/core/src/metadata.rs:110`), object commit and retry handling (`crates/server/src/lib.rs:352`, `crates/server/src/lib.rs:830`), bulk-delete routing, and test migrations. The HEAD seam assertion and final DELETE retry regression cover the earlier gaps (`crates/server/tests/s3_bucket_existence.rs:724`, `crates/server/tests/s3_bucket_existence.rs:1011`).

Validation used the frozen gate evidence; tests were not rerun. CI passed, and the new HTTP suite passed all nine tests; reverting production changes produced seven assertion failures with two controls passing. All 177 diff hunks matched the read-only target source.

<!-- pdca:leaf-complete -->

### Advisory — security-review

Assets: metadata/namespace, commit point, stored-object integrity and pending/retirement records; boundaries: Internet → S3 gateway (L1) → metadata (L4), with custodian GC lifetime protections affected indirectly (§14.1–§14.2).

No security findings. This diff strengthens bucket-existence enforcement; no weakened defence or newly inaccurate threat-model boundary was identified.

- Atomicity and reader safety remain intact: bucket pins join the existing create, overwrite and unlink batches, retaining lease guards and atomic retirement evidence (`crates/core/src/metadata/ops.rs:62`, `crates/core/src/metadata/ops.rs:181`, `crates/core/src/metadata/ops.rs:533`). Multipart Create and Complete retain their exact-byte preconditions through the shared helper (`crates/core/src/multipart/create.rs:687`, `crates/core/src/multipart/complete.rs:1926`). Rubric: §14.5 Torn write / half-commit observable and Premature GC; ADR-0015, ADR-0011 and ADR-0046.
- Gateway checks remain fail-closed: authentication precedes dispatch; decoded-slash bucket aliases are rejected; bulk-delete integrity and parsing checks still precede deletion (`crates/gateway-s3/src/dispatch.rs:54`, `crates/gateway-s3/src/dispatch.rs:145`, `crates/gateway-s3/src/dispatch.rs:245`, `crates/gateway-s3/src/bulk_delete.rs:180`). Rubric: §14.4 Gateway tampering and §14.5 External-principal impersonation. No dependency, unsafe-code, credential-handling or transport changes widen exposure.
- Abuse-case assertions remain substantive: rejected commits preserve objects and create no retirement evidence; HEAD distinguishes a missing container at the seam (`crates/server/tests/s3_bucket_existence.rs:724`, `crates/server/tests/s3_bucket_existence.rs:898`, `crates/server/tests/s3_bucket_existence.rs:1011`). Frozen `C4-ci.log` reports all nine bucket-existence tests and the CI gate passing. Seeded bucket-precondition DST remains explicitly deferred to #1226 (`crates/core/src/metadata.rs:115`), not a new finding (§14.6–§14.7).

Reading review only; no build or test suite was run.
<!-- pdca:leaf-complete -->

### Finding triage — shadow mode, does not route (docs/finding-triage.md)

Triage unavailable this round: ModuleNotFoundError: No module named 'anthropic'

## 6. NEEDS-HUMAN — items the human must clear before sign-off
- [x] T3 Runtime — Accept the unexercised live-FDB fixture migration or require its privileged run — FDB-feature compilation passes, but the configured cluster file is absent and the three-process topology was not exercised; `reviewer-fdb-compile.log:248`, `reviewer-fdb-doctor.log:4`, `crates/server/tests/consistency_run_fdb.rs:74`.
- [x] T4 Contribution — Supply or reconcile merged and closed/rejected prior art by affected path — all 63 paths were queried, but this snapshot has only a synthetic base, no remote and no referenced parent brief; earlier dispositions cannot be established; `reviewer-prior-art.log:15`, `reviewer-prior-art.log:143`, `brief.md:117`.
- [x] Validation — fitness-to-purpose — Confirm this behavior fits Alpha deployments — objects whose bucket marker is absent become inaccessible over S3 until development clusters backfill markers or reset; tests establish correctness, not deployment readiness; `docs/design/adr/0046-bucket-model-real-namespace.md:151`.
- [x] C5 surviving mutants on the bundle diff (cargo mutants --in-diff) NEVER RAN — deferred to the settled round, which did not run on this patch; `pdca run <id>` runs it
- [x] **HEAD's exact-code criterion has no specified observable.** `brief.md:18-25` requires an exact S3 code on every answer, including bodyless HEAD responses distinguishing `NoSuchBucket` from `NoSuchKey`. The target places the code only in XML (`crates/gateway-s3/src/error.rs:53-61`); its HEAD handling uses that response (`crates/gateway-s3/src/object.rs:184-185`), and its tests explicitly document that hyper suppresses HEAD bodies (`crates/gateway-s3/src/tests.rs:968-971`). Both errors can therefore look like a bodyless HTTP 404. Revise the criterion to assert HTTP status and an empty body for HEAD, and specify a separate internal error-mapping check if the exact classification must be proved.
- [x] **The race criterion does not prove the promised delete fence.** `brief.md:26-30` requires only a PUT race, while `brief.md:39-42` promises a precondition on every committing write and delete. Delete has its own commit path: `crates/server/src/lib.rs:777` calls `metadata::unlink`, whose batch deletes the dirent/inode and commits separately (`crates/core/src/metadata/ops.rs:168-200`). An implementation with a fenced PUT but only a preliminary bucket read for DELETE can satisfy the stated cases. Add a deterministic marker-removal race at the delete commit and assert the object and retirement metadata remain unchanged. Also explicitly exercise both PUT creation and overwrite: they use distinct commit functions (`crates/server/src/lib.rs:347`, `:356`), whereas C does not require both.
- [x] **The promised single site for #1224 overlooks multipart completion.** `brief.md:59-63` says sharing Create's `require_bucket` with object writes/deletes lets #1224 add the deletion fence “in exactly one place”; `brief.md:75-76` limits multipart work to moving that helper. However, multipart Complete independently adds its bucket precondition to the publication batch at `crates/core/src/multipart/complete.rs:1923-1926`, without calling Create's helper. Moving only the named helper leaves this publication path outside the promised consolidation. Either explicitly include Complete's call-site consolidation without changing its behavior, or narrow the single-site claim and identify Complete as an additional #1224 integration point.
- [x] size backstop — this slice is behaving oversized: patch touches 15 production file(s), 48 test file(s) (threshold 15 production files). Recommend answering `iterate-plan` at sign-off and authoring the split in the re-plan (`pdca split`), rather than `iterate-do`: a slice that is too big yields implementation-shaped findings every round, and splitting authors briefs, which is Plan's beat.
- [x] **C4-ci is `unverifiable` (gating), and its hang did not reproduce here.** The log (`gate-logs/C4-ci.log:3725-3734`) stalls in `request_capacity_planes.rs`. Five tests ran "over 60 seconds" until the 7200 s limit, and three of them are gRPC D-server capacity tests this patch does not touch (`the_capacity_plane_reports_*`). In my scratch build the same binary passes 7/7 in 0.25 s, and so does the whole `wyrd-server` suite. The one changed test there (`request_capacity_planes.rs:529-545`, in-process `create_container`) is fine. This looks like a host or environment stall, not a defect. Re-run the gate before sign-off. I did not run the CI stages after the tests (deny, machete, conformance, docs render).
- [x] **Objects written outside S3 under a first segment CreateBucket refuses can no longer be removed over S3.** The CLI put and the buffered `Gateway::put_object` (both out of scope in the brief) still write with no bucket (`crates/core/src/write.rs:390`, `crates/server/src/lib.rs:309`). The S3 DELETE now requires a bucket record first (`crates/server/src/lib.rs:840`), and so does bulk delete (`crates/gateway-s3/src/bulk_delete.rs:252`). If the key's first segment is not a legal bucket name, CreateBucket refuses it (`crates/gateway-s3/src/bucket.rs:83`, 3–63 bytes), so no record can ever be created over S3. The object is then stuck. I checked this in scratch with `gateway.put_object("ab/k", …)`, then sent the S3 requests:

## 7. Proven / not proven
- Proven by which oracle: gates overall = pass (stub oracles).
- Unproven / needs manual run: anything flagged in §6.

## 8. Ready-to-ship attachments
- patch.diff
- tracker-comment.md     (ALWAYS, every tracker item)
- build-notes.md         (builder rationale — for the human, not the reviewer)

## 9. Check sign-off                     ← human completes Check here
- Disposition confirmed / overridden:
- Outcome: merged-wider
- Iteration delta (if iterating):
- By / date: Eduard Ralph / 2026-12-13

## 10. Act candidates (hints for the next Act review)
- Plan advisory: 3 finding(s); brief revised: yes (plan-advisory-*.md)
- (empty is the common case)
- Follow-up (#1223 sign-off): objects written outside S3 (CLI / buffered put) under a first segment that is not a legal bucket name can no longer be deleted over S3 — make those writers require a bucket, or keep such keys deletable.
