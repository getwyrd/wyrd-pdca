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
- C4 per-fix red->green: this patch's test red pre-fix, green post-fix: pass — run-verify.sh: PASS — red without the fix, green with it (7 test(s) ran red).
- C4 diff coverage: changed lines executed by the patch's tests: pass — diff coverage 95.4% — 83 of 87 instrumentable changed lines executed (floor 80%); 87 of 246 changed lines were instrumen
- C5 surviving mutants on the bundle diff (cargo mutants --in-diff): pending — deferred to the settled round (rounds = "settled")

## 4. Conformance (Check — stack)
- T1 Structure: none — (no gate configured)
- T2 Shape: none — (no gate configured)
- T3 Runtime: none — (no gate configured)
- T4 batched multi-pass rubric review (3x codex, union, triaged): fail — review-branch: 1 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_1223/review-
- T4 contribution artifacts complete (user-impact opener + tracker id in both): deferred — pr-description.md not drafted yet — the substantive T4 audit of the contribution artifacts runs at publish
- T4 tikv feature compiles (crate + server selection arms): pass —     Finished `dev` profile [unoptimized + debuginfo] target(s) in 15.18s
- T5 Judgment: none — reviewer + human sign-off
- T5 judgment: → see §5.

## 5. Advisory review (artifact-only, decorrelated)
Reviewer ran without build-notes.md. Summary:

Review of #1223: make S3 object verbs reject absent buckets and pin bucket existence at each commit; one DELETE error-classification defect remains.

| Item | Verdict | Basis |
|------|---------|-------|
| C1 Spec | PASS | Absent-bucket, existing-bucket and commit-race outcomes are falsifiable and match the normative contract; `brief.md:16`, `brief.md:29`, `docs/design/adr/0046-bucket-model-real-namespace.md:93`. |
| C2 Reproduction (red pre-fix) | PASS | Independently stashing the tracked fix while retaining its new test produces six assertion failures and one passing regression guard, rather than a build error; `reviewer-red.log:74`. |
| C3 Change | PASS | The change fits the planned object-verb slice, shared multipart precondition and fixture migrations, with living wire-behavior documentation updated; `brief.md:69`, `crates/core/src/metadata.rs:104`, `docs/design/architecture/06-runtime-view.md:100`. |
| C4 Verification (red→green) | PASS | Independent restore yields 7/7 passing tests; frozen full CI passes, while the local full-CI rerun has the synthetic-target gitlink caveat detailed below; `reviewer-green-restored.log:20`, `gate-logs/C4-ci.log:5846`, `reviewer-ci.log:4691`. |
| C5 Causal adequacy | NEEDS-HUMAN [impl] | Correct the exhausted-retry classification and cover that boundary — deleting the bucket before the eighth unlink commit returns 409 OperationAborted instead of required 404 NoSuchBucket; `crates/server/src/lib.rs:840`, `crates/server/src/lib.rs:860`, `reviewer-delete-retry.log:16`. |
| T1 Structure | PASS | One shared atomic precondition serves object commits and multipart admission/publication while the gateway seam stays protocol-neutral; `crates/core/src/metadata.rs:110`, `crates/core/src/multipart/create.rs:687`, `crates/core/src/multipart/complete.rs:1926`, `crates/gateway-core/src/lib.rs:358`. |
| T2 Shape | PASS | Exact marker bytes are retained, persisted record shapes stay unchanged, and unlink/overwrite include the new condition before retirement batch budgeting; `crates/core/src/metadata.rs:130`, `crates/core/src/metadata/ops.rs:181`, `crates/core/src/metadata/ops.rs:533`. |
| T3 Runtime | PASS | PUT checks existence before polling its body, DELETE retries stay finite, and the previously unbounded new HTTP setup calls now have deadlines; `crates/server/src/lib.rs:532`, `crates/server/src/lib.rs:833`, `crates/validate/tests/s3_client_roundtrip.rs:358`, `crates/server/tests/s3_list_objects.rs:104`. |
| T4 Contribution | FAIL | The frozen deep review still has one unresolved finding, independently reproduced above; affected-path prior art is checked and reconciled, and the contribution-artifact subgate is N/A until publish; `gate-logs/T4-batch-review.log:13`, `reviewer-prior-art.log:69`, `gate-logs/T4-contribution.log:10`. |
| T5 Judgment | PASS | The atomic commit requirement addresses the cause; no load-time capability workaround was added, and the explicitly tracked fence/DST deferrals remain settled; `crates/core/src/metadata.rs:110`, `brief.md:93`, `brief.md:100`. |
| Validation — fitness-to-purpose | NEEDS-HUMAN | Approve the Alpha compatibility and legacy-data rollout — existing objects without bucket records become inaccessible until backfill or reset, so passing in-process tests alone cannot establish deployment fitness; `brief.md:101`, `docs/design/architecture/06-runtime-view.md:100`. |

**The remaining implementation finding is the final DELETE retry.** At `crates/server/src/lib.rs:860`, missing-bucket classification depends on the next loop iteration. After seven preceding conflicts, removing `bucket:photos` immediately before attempt eight makes the atomic unlink conflict, but the loop ends at `crates/server/src/lib.rs:865` with `GatewayError::Conflict`. The client therefore receives a retryable concurrency error even though the bucket is absent. Reclassify the terminal conflict using current bucket existence and add a regression at this retry boundary. The existing test removes the bucket before the first unlink (`crates/server/tests/s3_bucket_existence.rs:825`), so it does not exercise exhaustion.

An isolated diagnostic crate uses the reviewed production library unchanged. Its store wrapper forces seven earlier conflicts through redb's precondition evaluator, then invokes the original bucket-removal hook before the eighth commit. It confirms the bucket is absent, the hook fired once, the dirent/inode are unchanged and no retirement records appeared; the expected 404 assertion then fails on the actual 409 (`reviewer-delete-retry.log:13`). Reproduce from this report's directory:

```sh
TMPDIR="$PWD/pdca-reviewer-1223-tmp" CARGO_TARGET_DIR="$PWD/target/target" cargo test --offline --manifest-path pdca-reviewer-1223-probe/Cargo.toml --test delete_retry c3_a_delete -- --nocapture
```

**Verification supports the prescribed cases, with one target-state caveat.** The independent red→green run used synthetic base `e50650c` (source base `ae686165053789014ea1bfb0c284ddfca238fd03`); the tracked patch and new regression file were restored byte-for-byte, and a reverse-apply check of `patch.diff` passes (`reviewer-integrity.log:76`). Source citations above are relative to `$PDCA_TARGET`; evidence citations are relative to this report's directory.

The local full-CI run completed with exit 1: its two failures both stem from the omitted gitlink (`reviewer-ci.log:5377`). Format, clippy, build, application suites, conformance, statics, dependency-usage checks and the DST suite passed; Cargo stopped the remaining xtask/doc-test sequence at the pin assertion. The advisory audit could not run because `.github/advisory-db` is absent from both the synthetic base and its index, with no change to that path in the patch (`reviewer-target-caveat.log:1`). This causes the unchanged advisory-db test and pin check to fail (`reviewer-ci.log:4691`, `reviewer-ci.log:4709`); it is a harness limitation, not a patch defect. The frozen log explicitly shows the real pin, successful default/all-feature dependency audits, and completed CI (`gate-logs/C4-ci.log:5133`, `gate-logs/C4-ci.log:5156`, `gate-logs/C4-ci.log:5175`, `gate-logs/C4-ci.log:5846`).

The remaining evidence is bounded as follows:

- **Feature compilation: PASS.** Independently reran both TiKV clippy commands from the host gate and compiled the changed FDB consistency test with its real feature enabled (`reviewer-tikv-check.log:184`, `reviewer-fdb-check.log:90`). No live TiKV/FDB topology or privileged consistency run is claimed; the FDB runtime test is explicitly off-Check (`crates/server/tests/consistency_run_fdb.rs:50`).
- **Diff coverage: PASS from frozen evidence.** The instance-scoped wrapper is not part of this target; its captured output shows 83/87 instrumentable changed lines covered (95.4%), 159 unscored lines, and 2,031 tests run (`gate-logs/C4-diff-cov.log:2688`, `gate-logs/C4-diff-cov.log:2705`). This does not establish coverage of the retry boundary above.
- **Prior art: PASS.** Queried recent merged-main commits for all 61 affected paths and checked actual changed-file lists for all 26 returned closed/unmerged PRs. The overlapping [#647 closure](https://github.com/getwyrd/wyrd/pull/647#issuecomment-5137104571) required a smaller change; [#336's withdrawal](https://github.com/getwyrd/wyrd/pull/336#issuecomment-4826535816) recognized already-merged ADR-0035. Neither rejects this bucket-existence slice (`reviewer-prior-art.log:68`).
- **T4 contribution artifacts: N/A.** They are drafted after Check; the frozen gate explicitly defers its substantive audit to the mandatory publish rerun (`gate-logs/T4-contribution.log:10`).
- **C5 mutants: pending.** The manifest schedules this non-gating scan for the settled round; no mutation result is claimed (`check-gates.json:69`).

<!-- pdca:leaf-complete -->

### Advisory — adversary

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

### Advisory — code-review

- NEEDS-HUMAN [impl] — `crates/server/src/lib.rs:840`: **DELETE misclassifies bucket disappearance on its final retry.** After seven unlink conflicts, removing the bucket immediately before the eighth commit makes its new bucket precondition fail. If the dirent remains, the loop exits and returns `GatewayError::Conflict` at `crates/server/src/lib.rs:865`, producing `409 OperationAborted` instead of `404 NoSuchBucket`. Bucket classification currently depends on a next iteration that never runs. Recheck the bucket after the final conflict, following the PUT path's post-conflict classification at `crates/server/src/lib.rs:384`. Add a regression that forces seven earlier conflicts and removes the bucket before the eighth commit, asserting `NoSuchBucket` and unchanged object/retirement records; the current hook at `crates/server/tests/s3_bucket_existence.rs:825` only exercises removal before the first matching commit. Confirmed by source inspection and consistent with the frozen T4 review evidence.

No additional correctness or actionable reuse, simplification, or efficiency findings. Reviewed the read-only target and frozen gate evidence; tests were not rerun.

<!-- pdca:leaf-complete -->

### Advisory — security-review

Assets: metadata/namespace, commit point, stored fragments and pending/orphan retirement state. Boundaries: Internet → S3 gateway (L1) → zonal metadata (L4), and metadata → custodian GC.

No security findings. This diff strengthens bucket-existence enforcement; no weakening of the reviewed threat-model defences was found.

- Commit atomicity and reader-safe reclamation remain intact: bucket pins join the existing lease, inode and retirement preconditions in the same batch (`crates/core/src/metadata/ops.rs:62`, `crates/core/src/metadata/ops.rs:181`, `crates/core/src/metadata/ops.rs:533`). Multipart Complete retains its exact-byte pin through the shared helper (`crates/core/src/multipart/complete.rs:1926`). Threat model: §14.5 Torn write / half-commit observable; §14.5 Premature GC.
- Authentication still precedes routing, and the added decoded-slash guards reject ambiguous bucket identities before object access (`crates/gateway-s3/src/dispatch.rs:52`, `crates/gateway-s3/src/dispatch.rs:145`, `crates/gateway-s3/src/dispatch.rs:245`). Bucket-read failures propagate as errors; they never grant access (`crates/server/src/lib.rs:407`). Threat model: §14.2 Gateway boundary; §14.4 Gateway tampering.
- Abuse assertions remain substantive: forced bucket-removal races check that creates, overwrites and deletes leave protected state unchanged (`crates/server/tests/s3_bucket_existence.rs:705`, `crates/server/tests/s3_bucket_existence.rs:744`, `crates/server/tests/s3_bucket_existence.rs:804`); the concurrent-reader regression still requires byte-identical data after deletion (`crates/server/tests/s3_http_wire.rs:453`). Seeded bucket-precondition DST is explicitly deferred to #1226 (`crates/core/src/metadata.rs:115`), a settled deferral. Threat model: §14.6–§14.7.

No dependency, build-script or CI-action changes. Reading-only review; no builds or tests run. Frozen C4 evidence reports the seven bucket-existence tests and the existing lease, GC and multipart regressions passing.
<!-- pdca:leaf-complete -->

### Finding triage — shadow mode, does not route (docs/finding-triage.md)

Triage unavailable this round: ModuleNotFoundError: No module named 'anthropic'

## 6. NEEDS-HUMAN — items the human must clear before sign-off
- [ ] C5 Causal adequacy — Correct the exhausted-retry classification and cover that boundary — deleting the bucket before the eighth unlink commit returns 409 OperationAborted instead of required 404 NoSuchBucket; `crates/server/src/lib.rs:840`, `crates/server/src/lib.rs:860`, `reviewer-delete-retry.log:16`.
- [ ] Validation — fitness-to-purpose — Approve the Alpha compatibility and legacy-data rollout — existing objects without bucket records become inaccessible until backfill or reset, so passing in-process tests alone cannot establish deployment fitness; `brief.md:101`, `docs/design/architecture/06-runtime-view.md:100`.
- [ ] `crates/server/src/lib.rs:834-865`: when a DELETE's bucket record is removed just before its **last** retry, the answer is `409 OperationAborted`, not `404 NoSuchBucket`. I reproduced this in scratch with a store wrapper. It answers `Conflict` to the first 7 unlink commits (standing in for racing overwrites) and removes `bucket:photos` just before the 8th. Result: `delete_object("photos/k")` made 8 attempts and returned `GatewayError::Conflict`. The object was kept, so only the answer is wrong. The comment at `:835-838` ("answers it on the next attempt's read") is false for the last attempt. Fix: after the loop, read `self.container(key)` and return `NoSuchContainer` if the record is gone, as `commit_written` already does at `:384`. This is the T4 blocker in `gate-logs/T4-batch-review.log`, and I confirm it is real. No production path removes a bucket record until #1224, so it cannot happen today. It becomes reachable then, and the gate blocks on it now.
- [ ] `crates/server/src/lib.rs:791`: no test fails if HEAD's bucket read is removed. In a scratch mutant with that line removed, all 7 tests in `s3_bucket_existence.rs` still pass, and so does every other `wyrd-server` and `wyrd-gateway-s3` test target. The HEAD legs (`crates/server/tests/s3_bucket_existence.rs:643`, `:869`) check only `404` plus an empty body, and a missing key gives that answer too. So "HEAD names a missing bucket as missing" can break while the suite stays green: the rubric's *Absent or unsupported entries* class. The C4 diff-coverage gate counts the line as executed, but nothing asserts on it. A seam-level assertion that uses only base symbols catches it: build a `Gateway` and assert `head_object("no-bucket/k").await.is_err()`. That is red on the base, which answers `Ok(None)`. My scratch probe of exactly this went red under the mutant and green on the patch. The C5 mutants gate, deferred to the settled round, would probably flag it too.
- [ ] `crates/server/src/lib.rs:840`: **DELETE misclassifies bucket disappearance on its final retry.** After seven unlink conflicts, removing the bucket immediately before the eighth commit makes its new bucket precondition fail. If the dirent remains, the loop exits and returns `GatewayError::Conflict` at `crates/server/src/lib.rs:865`, producing `409 OperationAborted` instead of `404 NoSuchBucket`. Bucket classification currently depends on a next iteration that never runs. Recheck the bucket after the final conflict, following the PUT path's post-conflict classification at `crates/server/src/lib.rs:384`. Add a regression that forces seven earlier conflicts and removes the bucket before the eighth commit, asserting `NoSuchBucket` and unchanged object/retirement records; the current hook at `crates/server/tests/s3_bucket_existence.rs:825` only exercises removal before the first matching commit. Confirmed by source inspection and consistent with the frozen T4 review evidence.
- [ ] C5 surviving mutants on the bundle diff (cargo mutants --in-diff) NEVER RAN — deferred to the settled round, which did not run on this patch; `pdca run <id>` runs it
- [ ] T4 batched multi-pass rubric review (3x codex, union, triaged) FAILED (gating) — review-branch: 1 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_1223/review-
- [ ] **HEAD's exact-code criterion has no specified observable.** `brief.md:18-25` requires an exact S3 code on every answer, including bodyless HEAD responses distinguishing `NoSuchBucket` from `NoSuchKey`. The target places the code only in XML (`crates/gateway-s3/src/error.rs:53-61`); its HEAD handling uses that response (`crates/gateway-s3/src/object.rs:184-185`), and its tests explicitly document that hyper suppresses HEAD bodies (`crates/gateway-s3/src/tests.rs:968-971`). Both errors can therefore look like a bodyless HTTP 404. Revise the criterion to assert HTTP status and an empty body for HEAD, and specify a separate internal error-mapping check if the exact classification must be proved.
- [ ] **The race criterion does not prove the promised delete fence.** `brief.md:26-30` requires only a PUT race, while `brief.md:39-42` promises a precondition on every committing write and delete. Delete has its own commit path: `crates/server/src/lib.rs:777` calls `metadata::unlink`, whose batch deletes the dirent/inode and commits separately (`crates/core/src/metadata/ops.rs:168-200`). An implementation with a fenced PUT but only a preliminary bucket read for DELETE can satisfy the stated cases. Add a deterministic marker-removal race at the delete commit and assert the object and retirement metadata remain unchanged. Also explicitly exercise both PUT creation and overwrite: they use distinct commit functions (`crates/server/src/lib.rs:347`, `:356`), whereas C does not require both.
- [ ] **The promised single site for #1224 overlooks multipart completion.** `brief.md:59-63` says sharing Create's `require_bucket` with object writes/deletes lets #1224 add the deletion fence “in exactly one place”; `brief.md:75-76` limits multipart work to moving that helper. However, multipart Complete independently adds its bucket precondition to the publication batch at `crates/core/src/multipart/complete.rs:1923-1926`, without calling Create's helper. Moving only the named helper leaves this publication path outside the promised consolidation. Either explicitly include Complete's call-site consolidation without changing its behavior, or narrow the single-site claim and identify Complete as an additional #1224 integration point.
- [ ] **C4-ci is `unverifiable` (gating), and its hang did not reproduce here.** The log (`gate-logs/C4-ci.log:3725-3734`) stalls in `request_capacity_planes.rs`. Five tests ran "over 60 seconds" until the 7200 s limit, and three of them are gRPC D-server capacity tests this patch does not touch (`the_capacity_plane_reports_*`). In my scratch build the same binary passes 7/7 in 0.25 s, and so does the whole `wyrd-server` suite. The one changed test there (`request_capacity_planes.rs:529-545`, in-process `create_container`) is fine. This looks like a host or environment stall, not a defect. Re-run the gate before sign-off. I did not run the CI stages after the tests (deny, machete, conformance, docs render).

## 7. Proven / not proven
- Proven by which oracle: gates overall = fail (stub oracles).
- Unproven / needs manual run: anything flagged in §6.

## 8. Ready-to-ship attachments
- patch.diff
- tracker-comment.md     (ALWAYS, every tracker item)
- build-notes.md         (builder rationale — for the human, not the reviewer)

## 9. Check sign-off                     ← human completes Check here
- Disposition confirmed / overridden:
- Outcome: iterated-to-Do
- Iteration delta (if iterating): Auto-iterate (round 2): rebuilding for the implementation-level findings — C5 Causal adequacy — Correct the exhausted-retry classification and cover that boundary — deleting the bucket before the eighth unlink commit returns 409 OperationAborted instead of required 404 NoSuchBucket; `crates/server/src/lib.rs:840`, `crates/server/src/lib.rs:860`, `reviewer-delete-retry.log:16`.; `crates/server/src/lib.rs:834-865`: when a DELETE's bucket record is removed just before its **last** retry, the answer is `409 OperationAborted`, not `404 NoSuchBucket`. I reproduced this in scratch with a store wrapper. It answers `Conflict` to the first 7 unlink commits (standing in for racing overwrites) and removes `bucket:photos` just before the 8th. Result: `delete_object("photos/k")` made 8 attempts and returned `GatewayError::Conflict`. The object was kept, so only the answer is wrong. The comment at `:835-838` ("answers it on the next attempt's read") is false for the last attempt. Fix: after the loop, read `self.container(key)` and return `NoSuchContainer` if the record is gone, as `commit_written` already does at `:384`. This is the T4 blocker in `gate-logs/T4-batch-review.log`, and I confirm it is real. No production path removes a bucket record until #1224, so it cannot happen today. It becomes reachable then, and the gate blocks on it now.; `crates/server/src/lib.rs:791`: no test fails if HEAD's bucket read is removed. In a scratch mutant with that line removed, all 7 tests in `s3_bucket_existence.rs` still pass, and so does every other `wyrd-server` and `wyrd-gateway-s3` test target. The HEAD legs (`crates/server/tests/s3_bucket_existence.rs:643`, `:869`) check only `404` plus an empty body, and a missing key gives that answer too. So "HEAD names a missing bucket as missing" can break while the suite stays green: the rubric's *Absent or unsupported entries* class. The C4 diff-coverage gate counts the line as executed, but nothing asserts on it. A seam-level assertion that uses only base symbols catches it: build a `Gateway` and assert `head_object("no-bucket/k").await.is_err()`. That is red on the base, which answers `Ok(None)`. My scratch probe of exactly this went red under the mutant and green on the patch. The C5 mutants gate, deferred to the settled round, would probably flag it too.; `crates/server/src/lib.rs:840`: **DELETE misclassifies bucket disappearance on its final retry.** After seven unlink conflicts, removing the bucket immediately before the eighth commit makes its new bucket precondition fail. If the dirent remains, the loop exits and returns `GatewayError::Conflict` at `crates/server/src/lib.rs:865`, producing `409 OperationAborted` instead of `404 NoSuchBucket`. Bucket classification currently depends on a next iteration that never runs. Recheck the bucket after the final conflict, following the PUT path's post-conflict classification at `crates/server/src/lib.rs:384`. Add a regression that forces seven earlier conflicts and removes the bucket before the eighth commit, asserting `NoSuchBucket` and unchanged object/retirement records; the current hook at `crates/server/tests/s3_bucket_existence.rs:825` only exercises removal before the first matching commit. Confirmed by source inspection and consistent with the frozen T4 review evidence.; T4 batched multi-pass rubric review (3x codex, union, triaged) FAILED (gating) — review-branch: 1 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_1223/review-. Deferred, not addressed here: 3 finding(s) that need human judgment, held in deferred-findings.json for the human at handover — not build work
- By / date: auto-iterate / 2026-12-13

## 10. Act candidates (hints for the next Act review)
- Plan advisory: 3 finding(s); brief revised: yes (plan-advisory-*.md)
- (empty is the common case)
