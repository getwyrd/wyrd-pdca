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
- T4 tikv feature compiles (crate + server selection arms): pass —     Finished `dev` profile [unoptimized + debuginfo] target(s) in 14.49s
- T5 Judgment: none — reviewer + human sign-off
- T5 judgment: → see §5.

## 5. Advisory review (artifact-only, decorrelated)
Reviewer ran without build-notes.md. Summary:

Review #1223: make S3 object verbs reject absent buckets with `NoSuchBucket` and enforce bucket existence atomically on object writes and deletes.

| Item | Verdict | Basis |
|------|---------|-------|
| C1 Spec | PASS | The required wire answers, unchanged existing-bucket behavior, and three commit-race cases are falsifiable and consistent with ADR-0046; `brief.md:16`, `brief.md:29`, `docs/design/adr/0046-bucket-model-real-namespace.md:93`. |
| C2 Reproduction (red pre-fix) | PASS | Independent execution on the stashed base compiled and produced seven assertion failures with two passing controls; the wrong success/missing-key answers reproduce the stated defect; `reviewer-red.log:278`, `reviewer-red.log:335`. |
| C3 Change | PASS | The scoped object operations now share the same exact-byte bucket precondition as multipart admission/publication, while the buffered API keeps its declared exception; `crates/core/src/metadata.rs:110`, `crates/server/src/lib.rs:363`, `crates/server/src/lib.rs:840`, `crates/core/src/multipart/complete.rs:1926`. |
| C4 Verification (red→green) | PASS | Independent restoration passes all nine regressions; the frozen full CI passes, with the local full-CI attempt limited by a missing gitlink in the synthetic snapshot rather than a patch defect; `reviewer-green.log:20`, `gate-logs/C4-ci.log:5851`, `reviewer-ci.log:4509`. |
| C5 Causal adequacy | PASS | Commit-time bucket loss prevents publication/removal, including DELETE's final attempt; tests also detect removal of the shared precondition, addressing the race itself; `crates/server/tests/s3_bucket_existence.rs:1058`, `crates/core/tests/mutation_regressions.rs:749`, `reviewer-mutants-capped.log:8`. |
| T1 Structure | PASS | Protocol-neutral error and container seams preserve the dependency direction, and one core helper owns the invariant across all committing callers; `crates/gateway-core/src/lib.rs:279`, `crates/core/src/metadata.rs:110`, `docs/design/architecture/05-building-block-view.md:137`. |
| T2 Shape | PASS | The broad file footprint follows required signature and fixture migrations; HTTP setup uses CreateBucket, retained assertions still check their original properties, and setup waits are bounded; `crates/server/tests/s3_list_objects.rs:99`, `crates/validate/tests/s3_client_roundtrip.rs:357`, `crates/server/tests/s3_gateway_cluster.rs:180`. |
| T3 Runtime | NEEDS-HUMAN | Accept the unexercised live-FDB fixture migration or require its privileged run — the configured cluster file is absent, so successful feature compilation and loopback tests do not establish three-process behavior; `reviewer-fdb-doctor.log:4`, `reviewer-features.log:182`, `crates/server/tests/consistency_run_fdb.rs:74`. |
| T4 Contribution | PASS | Prior art was checked by all 62 affected paths and reconciled with overlapping closed work; the contribution-artifact audit is N/A until its required publish rerun; `reviewer-prior-art.log:2`, `reviewer-prior-art.log:614`, `gate-logs/T4-contribution.log:10`. |
| T5 Judgment | PASS | Earlier final-retry and HEAD-oracle gaps are covered, and the deletion-fence/seeded-DST deferrals remain settled within the agreed slice; no new implementation concern was found; `crates/server/src/lib.rs:870`, `crates/server/tests/s3_bucket_existence.rs:724`, `crates/core/src/metadata.rs:111`, `brief.md:95`. |
| Validation — fitness-to-purpose | NEEDS-HUMAN | Approve the Alpha rollout policy — existing objects under unmarked bucket prefixes become unavailable through S3 until the prefixes are backfilled or the development cluster is reset; `docs/design/adr/0046-bucket-model-real-namespace.md:151`, `docs/design/architecture/06-runtime-view.md:100`. |

No new implementation defect was found. Human sign-off remains for live-FDB coverage and deployment fitness. The independent behavioral checks support the fix; the local CI limitation concerns the harness snapshot's Git metadata.

Source citations above are relative to `$PDCA_TARGET`; evidence citations are relative to this review directory. The supplied target is readable and contains the prerequisite bucket operations. Its synthetic base is `c0ae72d76c03161600090a8afc99f042762e5a43`. The patch was restored after the red leg, reverse-application validation succeeds, and no reviewer stash remains (`reviewer-target-state.log:2`, `reviewer-target-state.log:22`).

The behavioral evidence establishes both rejection and preservation:

- `cargo test --locked -p wyrd-server --test s3_bucket_existence` compiled against the stashed base and failed seven assertions, then passed all nine tests after `git stash pop`. The hook removes the actual bucket record before forwarding the selected batch to redb; the store enforces the precondition (`crates/server/tests/s3_bucket_existence.rs:244`). Create, overwrite, and unlink checks inspect the retained metadata and retirement records. HEAD additionally checks the seam error, avoiding the indistinguishable wire-only `404` oracle (`crates/server/tests/s3_bucket_existence.rs:724`).
- The focused `cargo mutants` run used the real compiler and core test suite, with `--cap-lints true`, `--in-diff ../patch.diff`, and the filter `BucketPin::|in_bucket|require_bucket`. Four mutations were caught; the fifth is unviable because `BucketPin` does not implement `Default` (`reviewer-mutants-capped.log:3`). The initial uncapped attempt failed on mutation-induced unused-variable errors and supplies no mutation-strength evidence. This focused run does not claim completion of the full 43-candidate mutation audit: `C5-mutants` remains scheduled for the settled round (`check-gates.json:70`, `reviewer-mutants-list.log:1`).
- The existence checks implement the required namespace condition. They introduce no optional-capability probe or load-time fallback, so the C5 symptom-guard trigger does not apply. The seeded DST follow-up is explicitly tracked by #1226 and is not re-raised (`crates/core/src/metadata.rs:115`).

The gate evidence has distinct, recorded limits:

- **Full CI:** the frozen run finishes successfully, including dependency audits and DST (`gate-logs/C4-ci.log:5161`, `gate-logs/C4-ci.log:5180`, `gate-logs/C4-ci.log:5851`). The independent `cargo xtask ci` run fails the unchanged advisory-db index assertion and cannot run the dependency wall: `.github/advisory-db` is absent from both the snapshot's base tree and index, although `.gitmodules` declares it (`reviewer-target-state.log:10`, `reviewer-ci.log:4509`, `reviewer-ci.log:4527`). The patch changes none of those inputs. The completed local run records 3,012 passing tests, one failed test, and 16 ignored tests; its two failed CI steps share this missing-pin cause, and the later DST stages passed (`reviewer-ci.log:5113`, `reviewer-ci.log:5195`). The workspace test command stopped at the failing xtask integration binary, so this is not a claim that every remaining xtask/doc-test target ran locally. This is a target-state caveat, not a C4 patch failure.
- **Feature compilation:** independent `cargo clippy --locked -p wyrd-server --features fdb,tikv,etcd --tests` succeeds, including the FDB fixture's compiled body (`reviewer-features.log:159`, `reviewer-features.log:182`). The frozen TiKV gate also records successful crate/server checks (`gate-logs/host-tikv.log:2`, `gate-logs/host-tikv.log:213`). Neither proves a live backend run.
- **Diff coverage:** adjudicated from the frozen wrapper log: 86 of 90 instrumentable changed lines executed, 95.6%; 172 other changed production lines were unscored. This is execution coverage, not proof that each line is asserted (`gate-logs/C4-diff-cov.log:2693`, `gate-logs/C4-diff-cov.log:2710`). The instance-root wrapper is not part of the target checkout.
- **Batched review:** the frozen log records three clean passes and zero blocking findings (`gate-logs/T4-batch-review.log:10`). This review independently examined the implementation and migrations without reading builder notes.
- **Contribution artifacts — N/A:** the PR description is deliberately not drafted during Check; the substantive audit must rerun at publish. This deferred row requires no human clearance (`gate-logs/T4-contribution.log:10`).

The prior-art investigation is complete for the affected paths. The GitHub API returned 214 distinct commits across all 62 path histories; no path hit the 100-result cap. All 26 closed-unmerged PR file lists were intersected with the patch. Only #647 and #336 overlapped: [#647 was closed for excessive scope](https://github.com/getwyrd/wyrd/pull/647#issuecomment-5137104571), and [#336 withdrew a duplicate ADR in favor of ADR-0035](https://github.com/getwyrd/wyrd/pull/336#issuecomment-4826535816). Neither disposition rejects this bucket-precondition design. The queries, commit lists, intersections, and dispositions are retained in `reviewer-prior-art.log:1`.

The live-FDB decision concerns an actual evidence gap. `fdb-doctor` found `libfdb_c` but no readable configured cluster file, and the frozen default CI explicitly ignored the changed live scenario (`reviewer-fdb-doctor.log:3`, `gate-logs/C4-ci.log:3375`). To discharge it on a provisioned host, set `WYRD_ELLE_CLI_JAR` to the real elle-cli JAR and run `WYRD_TIER1=1 cargo xtask consistency-run` from the patched checkout. The runner creates the three-process topology; verify that CreateBucket setup completes, the workload is non-vacuous, and the generated `target/consistency-run/report.md` contains successful checker outcomes. The documented invocation and prerequisites are at `docs/design/reviews/m4-checked-consistency-run.md:138`.

<!-- pdca:leaf-complete -->

### Advisory — adversary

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

### Advisory — code-review

No findings on either advisory lens.

- Correctness: no introduced defect identified in the bucket checks, atomic commit preconditions, conflict classification, or fixture migrations. The final DELETE retry rechecks bucket existence (`crates/server/src/lib.rs:870`), and the regressions distinguish missing-bucket HEAD errors and exercise bucket removal before the last DELETE commit (`crates/server/tests/s3_bucket_existence.rs:724`, `crates/server/tests/s3_bucket_existence.rs:1059`).
- Reuse, simplification, and efficiency: no actionable finding. The shared bucket precondition preserves the exact stored bytes (`crates/core/src/metadata.rs:110`), and multipart Complete uses that same helper (`crates/core/src/multipart/complete.rs:1926`).

All 176 diff hunks across 62 files match the read-only target. Validation relied on the supplied frozen CI, red-to-green, coverage, and review logs; no builds were rerun. Settled deferrals were not reopened.

<!-- pdca:leaf-complete -->

### Advisory — security-review

Assets and boundaries touched: metadata/namespace, commit point, stored object bytes and their lease/retirement protection; Internet → L1 S3 gateway → zonal metadata, and the metadata → custodian GC handoff.

- No security findings. Bucket preconditions strengthen namespace integrity while preserving lease guards, atomic publication and reader-safe retirement (`crates/core/src/metadata/ops.rs:62`, `crates/core/src/metadata/ops.rs:181`, `crates/core/src/metadata/ops.rs:533`; §14.5 Torn write / half-commit observable and Premature GC; ADR-0015, ADR-0011, ADR-0046 decision 4). The shared helper preserves multipart's exact-byte precondition (`crates/core/src/multipart/complete.rs:1926`).
- The gateway retains authentication before routing, rejects decoded bucket separators, and propagates bucket-read failures without proceeding (`crates/gateway-s3/src/dispatch.rs:54`, `crates/gateway-s3/src/dispatch.rs:245`, `crates/gateway-s3/src/bulk_delete.rs:252`, `crates/core/src/metadata.rs:132`; §14.2 Gateway boundary, §14.4 Gateway tampering, §14.5 External-principal impersonation). No new secret disclosure, unsafe code, dependency or CI-action exposure was found.
- Abuse-case assertions remain intact. Added regressions check that a lost bucket precondition leaves objects and retirement evidence unchanged, including DELETE's final retry, and that bucket aliases are refused (`crates/server/tests/s3_bucket_existence.rs:859`, `crates/server/tests/s3_bucket_existence.rs:898`, `crates/server/tests/s3_bucket_existence.rs:1011`, `crates/server/tests/s3_bucket_existence.rs:1105`; §14.6–§14.7). Seeded bucket-precondition DST remains explicitly deferred to #1226 (`crates/core/src/metadata.rs:115`), not a new finding.

Read-only review against the target's threat model, SECURITY.md and relevant ADRs. Frozen gate evidence reports passing CI and all nine bucket-existence tests. No build or test suite was run for this review.
<!-- pdca:leaf-complete -->

### Finding triage — shadow mode, does not route (docs/finding-triage.md)

Triage unavailable this round: ModuleNotFoundError: No module named 'anthropic'

## 6. NEEDS-HUMAN — items the human must clear before sign-off
- [ ] T3 Runtime — Accept the unexercised live-FDB fixture migration or require its privileged run — the configured cluster file is absent, so successful feature compilation and loopback tests do not establish three-process behavior; `reviewer-fdb-doctor.log:4`, `reviewer-features.log:182`, `crates/server/tests/consistency_run_fdb.rs:74`.
- [ ] Validation — fitness-to-purpose — Approve the Alpha rollout policy — existing objects under unmarked bucket prefixes become unavailable through S3 until the prefixes are backfilled or the development cluster is reset; `docs/design/adr/0046-bucket-model-real-namespace.md:151`, `docs/design/architecture/06-runtime-view.md:100`.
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
- Iteration delta (if iterating): Auto-iterate (round 5): rebuilding for the implementation-level findings — T3 Runtime — Accept the unexercised live-FDB fixture migration or require its privileged run — the configured cluster file is absent, so successful feature compilation and loopback tests do not establish three-process behavior; `reviewer-fdb-doctor.log:4`, `reviewer-features.log:182`, `crates/server/tests/consistency_run_fdb.rs:74`.. Deferred, not addressed here: 3 finding(s) that need human judgment, held in deferred-findings.json for the human at handover — not build work
- By / date: auto-iterate / 2026-12-13

## 10. Act candidates (hints for the next Act review)
- Plan advisory: 3 finding(s); brief revised: yes (plan-advisory-*.md)
- (empty is the common case)
