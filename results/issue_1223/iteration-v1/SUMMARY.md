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
- C4 Wyrd gate: cargo xtask ci (fmt/clippy/build/test/deny/conformance): unverifiable — gate exceeded its 7200s timeout
- C4 per-fix red->green: this patch's test red pre-fix, green post-fix: pass — run-verify.sh: PASS — red without the fix, green with it (6 test(s) ran red).
- C4 diff coverage: changed lines executed by the patch's tests: pass — diff coverage 95.1% — 77 of 81 instrumentable changed lines executed (floor 80%); 81 of 227 changed lines were instrumen
- C5 surviving mutants on the bundle diff (cargo mutants --in-diff): pending — deferred to the settled round (rounds = "settled")

## 4. Conformance (Check — stack)
- T1 Structure: none — (no gate configured)
- T2 Shape: none — (no gate configured)
- T3 Runtime: none — (no gate configured)
- T4 batched multi-pass rubric review (3x codex, union, triaged): fail — review-branch: 2 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_1223/review-
- T4 contribution artifacts complete (user-impact opener + tracker id in both): deferred — pr-description.md not drafted yet — the substantive T4 audit of the contribution artifacts runs at publish
- T4 tikv feature compiles (crate + server selection arms): pass —     Finished `dev` profile [unoptimized + debuginfo] target(s) in 15.61s
- T5 Judgment: none — reviewer + human sign-off
- T5 judgment: → see §5.

## 5. Advisory review (artifact-only, decorrelated)
Reviewer ran without build-notes.md. Summary:

Review #1223: S3 object verbs now reject absent buckets and pin bucket existence at commit; the regression proof passes, but fixture corrections remain.

| Item | Verdict | Basis |
|------|---------|-------|
| C1 Spec | PASS | Absent-bucket responses, unchanged existing-bucket behavior, and three commit races are falsifiable and match ADR-0046; `brief.md:16`, `docs/design/adr/0046-bucket-model-real-namespace.md:88`. |
| C2 Reproduction (red pre-fix) | PASS | Independently stashing the fix produced five assertion failures and one passing control, including all three commit races; `reviewer-red.log:57`, `crates/server/tests/s3_bucket_existence.rs:699`. |
| C3 Change | FAIL | Complete the required HTTP fixture migration: three served fixtures call `create_container` directly, bypassing the wire setup expressly required by `brief.md:85`; `crates/server/tests/consistency_observable.rs:65`, `crates/server/tests/consistency_workload.rs:844`, `crates/server/tests/consistency_run_fdb.rs:173`. |
| C4 Verification (red→green) | NEEDS-HUMAN | Obtain a complete successful CI verdict: independent regression and four-crate suites pass, but the frozen full gate timed out before completing tests, deny and conformance; this is incomplete evidence, not a confirmed patch defect; `reviewer-green.log:18`, `reviewer-suites.log:2504`, `gate-logs/C4-ci.log:7`. |
| C5 Causal adequacy | PASS | The cause is addressed at the atomic commit: create, overwrite and unlink require the same bucket bytes, and forced interleavings assert unchanged metadata and retirement state; `crates/core/src/metadata/ops.rs:62`, `crates/core/src/metadata/ops.rs:181`, `crates/core/src/metadata/ops.rs:533`, `crates/server/tests/s3_bucket_existence.rs:753`. |
| T1 Structure | PASS | Protocol-neutral errors preserve the gateway boundary, and S3 alone chooses the wire error; the living architecture is updated; `crates/gateway-core/src/lib.rs:279`, `crates/gateway-s3/src/error.rs:300`, `docs/design/architecture/05-building-block-view.md:137`. |
| T2 Shape | PASS | One shared precondition covers object commits and multipart admission/publication without duplicating the future fence site; `crates/core/src/metadata.rs:110`, `crates/core/src/multipart/create.rs:687`, `crates/core/src/multipart/complete.rs:1926`. |
| T3 Runtime | PASS | Missing buckets are refused before streaming data, ordinary reads consult the record, and delete retries remain bounded; independently exercised HTTP and commit-race legs pass; `crates/server/src/lib.rs:532`, `crates/server/src/lib.rs:583`, `crates/server/src/lib.rs:833`, `reviewer-green.log:11`. |
| T4 Contribution | NEEDS-HUMAN | Supply the affected-path merged and closed/rejected prior-art check: all 60 paths were inspected, but this target contains only one synthetic base commit and no remote; the referenced parent brief is absent, so earlier dispositions cannot be reconciled; `reviewer-prior-art.log:1`, `brief.md:117`. |
| T5 Judgment | NEEDS-HUMAN [impl] | Bound the new CreateBucket setup waits and finish the required HTTP migrations: setup can hang a test job, and direct fixture calls omit the promised wire path; `crates/validate/tests/s3_client_roundtrip.rs:380`, `crates/server/tests/s3_list_objects.rs:99`, `crates/server/tests/s3_gateway_cluster.rs:179`, `crates/server/tests/consistency_observable.rs:65`. |
| Validation — fitness-to-purpose | NEEDS-HUMAN | Accept the Alpha compatibility change and deployment coverage: existing development objects require bucket-marker backfill or reset, outside this patch, and the live FDB/nemesis integration was not exercised; `docs/design/adr/0046-bucket-model-real-namespace.md:151`, `reviewer-suites.log:1311`. |

Source citations are relative to `$PDCA_TARGET`; evidence and brief citations are relative to this review directory. The disposable target matches the patch (`reviewer-checks.log:10`), carries the prerequisite CreateBucket implementation, and has no target-state caveat. Its synthetic base identifies original commit `ae686165053789014ea1bfb0c284ddfca238fd03` (`reviewer-prior-art.log:5`).

**Builder-fixable findings**

1. **Bound the complete raw CreateBucket exchange.** `crates/validate/tests/s3_client_roundtrip.rs:380` and `:382` await connection and request transmission before the `STALL` timeout starts at `:386`. The helper is newly introduced, and its callers await fixture creation without an enclosing deadline. Wrap connection, write and response consumption in one bounded operation. This independently grounds the first batch finding against the await rule at `AGENTS.md:196`; it does not establish the cause of the frozen CI stall.
2. **Bound SDK CreateBucket setup.** The new sends at `crates/server/tests/s3_list_objects.rs:99` and `crates/server/tests/s3_gateway_cluster.rs:179` have no enclosing timeout. Their SDK configurations disable retries and stalled-stream protection and set no operation timeout (`crates/server/tests/s3_list_objects.rs:112`, `crates/server/tests/s3_gateway_cluster.rs:100`). An independent probe copied the listing fixture's client builder and used a private loopback peer that accepted the connection without replying: the SDK reported no configured timeouts and the call remained pending until the probe's 40-second observation limit (`reviewer-sdk-timeout.log:2`). Add an explicit deadline covering the whole setup request. This grounds the second batch finding with runtime evidence.
3. **Use HTTP CreateBucket for the remaining served consistency fixtures.** The three C3 sites construct the gateway and invoke `create_container` before starting its HTTP listener. They use the production seam, but do not perform the wire-level migration required by `brief.md:85`. Start the listener and create the bucket through a bounded signed HTTP request before driving the workload, preserving existing assertions. The metrics fixture's separate explanation about exact operation counts (`crates/server/tests/request_capacity_planes.rs:533`) does not explain these three consistency fixtures.

**Verification and gate evidence**

- Independent `git stash` / `git stash pop` execution kept the new test file and restored the submitted changes afterward: `cargo test --offline --locked -p wyrd-server --test s3_bucket_existence` produced **five assertion failures plus one passing control**, then **six passes**. This agrees with the frozen log, whose phrase “6 test(s) ran red” means six executed, not six failed (`reviewer-red.log:64`, `reviewer-green.log:18`, `gate-logs/C4-verify.log:70`).
- `cargo test --offline --locked -p wyrd-server -p wyrd-core -p wyrd-gateway-s3 -p wyrd-validate` completed successfully: **1,733 passed, zero failed, one ignored** across the reported test runs (`reviewer-suites.log:1`, `reviewer-suites.log:2504`). The ignored test requires a live three-process FDB cluster and a nemesis leg (`reviewer-suites.log:1311`); no live-FDB validation is claimed. The previously stalled `request_capacity_planes` binary also passed separately, **7/7**, in 0.25 seconds (`reviewer-capacity.log:15`).
- Formatting, spelling, docs lint, whitespace checking and reverse patch applicability passed independently (`reviewer-checks.log:1`). The full CI log shows successful initial scanners, formatting, clippy and build before timing out in workspace tests; it provides no completed deny/conformance verdict (`gate-logs/C4-ci.log:11`, `:322`, `:573`, `:3725`). The independent successes do not replace the missing full-gate completion or establish why that host stalled.
- Frozen diff coverage reports **77/81 instrumentable changed lines, 95.1%**, with **146 changed production lines unscored**, not complete production coverage (`gate-logs/C4-diff-cov.log:2703`). The TiKV gate log records both requested feature clippy builds finishing successfully (`gate-logs/host-tikv.log:9`, `:213`). These verdicts come from the supplied logs; the instance-scoped wrappers were not treated as missing target files.
- **T4-batch-review: FAIL, findings confirmed.** Its two unresolved findings are grounded above; no recorded rejection or tracked deferral was supplied for them (`gate-logs/T4-batch-review.log:13`).
- **T4-contribution: N/A.** The artifacts are absent by design at Check, and their substantive audit is required again at publish (`gate-logs/T4-contribution.log:10`). This is not a missing-evidence escalation.
- **C5-mutants: pending, no mutation verdict claimed.** The configured run belongs to the settled round and has no execution log in this bundle (`check-gates.json:69`). C5 above rests on the inspected atomic preconditions and independently executed regressions, not an asserted mutation pass.
- The C5 capability-probe smell-test does not fire: bucket existence is the required domain precondition, not an optional-capability workaround for an eager load-time cause. The deletion fence and seeded DST deferrals remain settled under #511/#1224 and #1226 (`crates/core/src/metadata.rs:111`, `AGENTS.md:215`). No `INTEGRATION.md` is present in the supplied target, and no additional human-only checklist was inferred.

<!-- pdca:leaf-complete -->

### Advisory — adversary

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

### Advisory — code-review

- NEEDS-HUMAN [impl] — `crates/validate/tests/s3_client_roundtrip.rs:380`: The new CreateBucket helper awaits `TcpStream::connect` and `write_all` before entering its `STALL` timeout. A stall in either step bypasses the intended setup deadline, contrary to the bounded-external-await rubric. Bound the whole exchange, or reuse this file's existing deadline-configured `client(addr)` with `Probe::CreateBucket` to avoid duplicating signing, transport and response handling. Confirmed against the source and `gate-logs/T4-batch-review.log`.
- NEEDS-HUMAN [impl] — `crates/server/tests/s3_list_objects.rs:103` and `crates/server/tests/s3_gateway_cluster.rs:183`: The newly added SDK CreateBucket requests have no enclosing timeout; their client builders disable stalled-stream protection and configure no operation deadline. A stalled response can therefore hang fixture setup instead of failing within a test budget. Wrap these sends in a finite timeout or configure explicit operation deadlines. These are the new calls identified in `gate-logs/T4-batch-review.log`, not a request to repair unrelated existing awaits.

No additional production correctness bugs or material reuse/simplification/efficiency findings identified in this diff. Source review and frozen evidence only; no builds were rerun. The focused six-test suite passes, with five expected assertion failures and one passing regression guard in the RED run. Full-suite validation remains incomplete: `C4-ci` timed out after 7,200 seconds in `request_capacity_planes`; the available evidence does not establish that this patch caused that hang.

<!-- pdca:leaf-complete -->

### Advisory — security-review

Assets: metadata/namespace, commit integrity, fragment lifetime and pending leases (§14.1). Boundaries: external S3 clients → gateway L1 → metadata commit authority; existing retirement/GC handoff (§14.2).

- No security findings in this diff. Bucket checks strengthen fail-closed namespace handling: PUT checks before consuming the body (`crates/server/src/lib.rs:532`), and create, overwrite and unlink add the bucket condition to their existing atomic batches without removing lease guards or retirement evidence (`crates/core/src/metadata/ops.rs:62`, `crates/core/src/metadata/ops.rs:533`, `crates/core/src/metadata/ops.rs:181`). This preserves §14.5 “Torn write / half-commit observable” and “Premature GC” mitigations (ADR-0015, ADR-0011; bucket semantics: ADR-0046 decision 4).
- Abuse-case assertions remain intact: the forced-interleaving tests verify that bucket removal prevents create, overwrite and delete, preserving prior metadata and avoiding retirement of the old generation (`crates/server/tests/s3_bucket_existence.rs:699`, `crates/server/tests/s3_bucket_existence.rs:738`, `crates/server/tests/s3_bucket_existence.rs:798`; §14.6–§14.7 atomicity and premature GC). Seeded DST coverage is explicitly deferred to #1226 (`crates/core/src/metadata.rs:115`), as authorized by the brief; this is not a new finding.

Read-only review; no builds or tests run. Frozen evidence reports all six new tests passing, with five failing by assertion before the fix, and existing lease and multipart regressions passing in the coverage run. Full CI timed out, so complete-suite success is unverified. No diff-induced threat-model update is needed.
<!-- pdca:leaf-complete -->

### Finding triage — shadow mode, does not route (docs/finding-triage.md)

Triage unavailable this round: ModuleNotFoundError: No module named 'anthropic'

## 6. NEEDS-HUMAN — items the human must clear before sign-off
- [ ] C4 Verification (red→green) — Obtain a complete successful CI verdict: independent regression and four-crate suites pass, but the frozen full gate timed out before completing tests, deny and conformance; this is incomplete evidence, not a confirmed patch defect; `reviewer-green.log:18`, `reviewer-suites.log:2504`, `gate-logs/C4-ci.log:7`.
- [ ] T4 Contribution — Supply the affected-path merged and closed/rejected prior-art check: all 60 paths were inspected, but this target contains only one synthetic base commit and no remote; the referenced parent brief is absent, so earlier dispositions cannot be reconciled; `reviewer-prior-art.log:1`, `brief.md:117`.
- [ ] T5 Judgment — Bound the new CreateBucket setup waits and finish the required HTTP migrations: setup can hang a test job, and direct fixture calls omit the promised wire path; `crates/validate/tests/s3_client_roundtrip.rs:380`, `crates/server/tests/s3_list_objects.rs:99`, `crates/server/tests/s3_gateway_cluster.rs:179`, `crates/server/tests/consistency_observable.rs:65`.
- [ ] Validation — fitness-to-purpose — Accept the Alpha compatibility change and deployment coverage: existing development objects require bucket-marker backfill or reset, outside this patch, and the live FDB/nemesis integration was not exercised; `docs/design/adr/0046-bucket-model-real-namespace.md:151`, `reviewer-suites.log:1311`.
- [ ] **C4-ci is `unverifiable` (gating), and its hang did not reproduce here.** The log (`gate-logs/C4-ci.log:3725-3734`) stalls in `request_capacity_planes.rs`. Five tests ran "over 60 seconds" until the 7200 s limit, and three of them are gRPC D-server capacity tests this patch does not touch (`the_capacity_plane_reports_*`). In my scratch build the same binary passes 7/7 in 0.25 s, and so does the whole `wyrd-server` suite. The one changed test there (`request_capacity_planes.rs:529-545`, in-process `create_container`) is fine. This looks like a host or environment stall, not a defect. Re-run the gate before sign-off. I did not run the CI stages after the tests (deny, machete, conformance, docs render).
- [ ] **Bulk delete and single-object verbs now check different buckets when the bucket name contains `%2F`.** The bulk pre-check reads the bucket named in the URL (`crates/gateway-s3/src/bulk_delete.rs:252`, `head_container(bucket)`). The object verbs read the key's first segment (`crates/server/src/lib.rs:397-399`, `key.split_once('/')`). Only PUT refuses a decoded `/` in the bucket (`crates/gateway-s3/src/dispatch.rs:269`). Concrete case, run in scratch with `photos` created and `photos/sub/k` stored:
- [ ] `crates/validate/tests/s3_client_roundtrip.rs:380`: The new CreateBucket helper awaits `TcpStream::connect` and `write_all` before entering its `STALL` timeout. A stall in either step bypasses the intended setup deadline, contrary to the bounded-external-await rubric. Bound the whole exchange, or reuse this file's existing deadline-configured `client(addr)` with `Probe::CreateBucket` to avoid duplicating signing, transport and response handling. Confirmed against the source and `gate-logs/T4-batch-review.log`.
- [ ] `crates/server/tests/s3_list_objects.rs:103` and `crates/server/tests/s3_gateway_cluster.rs:183`: The newly added SDK CreateBucket requests have no enclosing timeout; their client builders disable stalled-stream protection and configure no operation deadline. A stalled response can therefore hang fixture setup instead of failing within a test budget. Wrap these sends in a finite timeout or configure explicit operation deadlines. These are the new calls identified in `gate-logs/T4-batch-review.log`, not a request to repair unrelated existing awaits.
- [ ] C4 Wyrd gate: cargo xtask ci (fmt/clippy/build/test/deny/conformance) unverifiable — gate exceeded its 7200s timeout
- [ ] C5 surviving mutants on the bundle diff (cargo mutants --in-diff) NEVER RAN — deferred to the settled round, which did not run on this patch; `pdca run <id>` runs it
- [ ] T4 batched multi-pass rubric review (3x codex, union, triaged) FAILED (gating) — review-branch: 2 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_1223/review-
- [ ] **HEAD's exact-code criterion has no specified observable.** `brief.md:18-25` requires an exact S3 code on every answer, including bodyless HEAD responses distinguishing `NoSuchBucket` from `NoSuchKey`. The target places the code only in XML (`crates/gateway-s3/src/error.rs:53-61`); its HEAD handling uses that response (`crates/gateway-s3/src/object.rs:184-185`), and its tests explicitly document that hyper suppresses HEAD bodies (`crates/gateway-s3/src/tests.rs:968-971`). Both errors can therefore look like a bodyless HTTP 404. Revise the criterion to assert HTTP status and an empty body for HEAD, and specify a separate internal error-mapping check if the exact classification must be proved.
- [ ] **The race criterion does not prove the promised delete fence.** `brief.md:26-30` requires only a PUT race, while `brief.md:39-42` promises a precondition on every committing write and delete. Delete has its own commit path: `crates/server/src/lib.rs:777` calls `metadata::unlink`, whose batch deletes the dirent/inode and commits separately (`crates/core/src/metadata/ops.rs:168-200`). An implementation with a fenced PUT but only a preliminary bucket read for DELETE can satisfy the stated cases. Add a deterministic marker-removal race at the delete commit and assert the object and retirement metadata remain unchanged. Also explicitly exercise both PUT creation and overwrite: they use distinct commit functions (`crates/server/src/lib.rs:347`, `:356`), whereas C does not require both.
- [ ] **The promised single site for #1224 overlooks multipart completion.** `brief.md:59-63` says sharing Create's `require_bucket` with object writes/deletes lets #1224 add the deletion fence “in exactly one place”; `brief.md:75-76` limits multipart work to moving that helper. However, multipart Complete independently adds its bucket precondition to the publication batch at `crates/core/src/multipart/complete.rs:1923-1926`, without calling Create's helper. Moving only the named helper leaves this publication path outside the promised consolidation. Either explicitly include Complete's call-site consolidation without changing its behavior, or narrow the single-site claim and identify Complete as an additional #1224 integration point.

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
- Iteration delta (if iterating): Auto-iterate (round 1): rebuilding for the implementation-level findings — C4 Verification (red→green) — Obtain a complete successful CI verdict: independent regression and four-crate suites pass, but the frozen full gate timed out before completing tests, deny and conformance; this is incomplete evidence, not a confirmed patch defect; `reviewer-green.log:18`, `reviewer-suites.log:2504`, `gate-logs/C4-ci.log:7`.; T4 Contribution — Supply the affected-path merged and closed/rejected prior-art check: all 60 paths were inspected, but this target contains only one synthetic base commit and no remote; the referenced parent brief is absent, so earlier dispositions cannot be reconciled; `reviewer-prior-art.log:1`, `brief.md:117`.; T5 Judgment — Bound the new CreateBucket setup waits and finish the required HTTP migrations: setup can hang a test job, and direct fixture calls omit the promised wire path; `crates/validate/tests/s3_client_roundtrip.rs:380`, `crates/server/tests/s3_list_objects.rs:99`, `crates/server/tests/s3_gateway_cluster.rs:179`, `crates/server/tests/consistency_observable.rs:65`.; **Bulk delete and single-object verbs now check different buckets when the bucket name contains `%2F`.** The bulk pre-check reads the bucket named in the URL (`crates/gateway-s3/src/bulk_delete.rs:252`, `head_container(bucket)`). The object verbs read the key's first segment (`crates/server/src/lib.rs:397-399`, `key.split_once('/')`). Only PUT refuses a decoded `/` in the bucket (`crates/gateway-s3/src/dispatch.rs:269`). Concrete case, run in scratch with `photos` created and `photos/sub/k` stored:; `crates/validate/tests/s3_client_roundtrip.rs:380`: The new CreateBucket helper awaits `TcpStream::connect` and `write_all` before entering its `STALL` timeout. A stall in either step bypasses the intended setup deadline, contrary to the bounded-external-await rubric. Bound the whole exchange, or reuse this file's existing deadline-configured `client(addr)` with `Probe::CreateBucket` to avoid duplicating signing, transport and response handling. Confirmed against the source and `gate-logs/T4-batch-review.log`.; `crates/server/tests/s3_list_objects.rs:103` and `crates/server/tests/s3_gateway_cluster.rs:183`: The newly added SDK CreateBucket requests have no enclosing timeout; their client builders disable stalled-stream protection and configure no operation deadline. A stalled response can therefore hang fixture setup instead of failing within a test budget. Wrap these sends in a finite timeout or configure explicit operation deadlines. These are the new calls identified in `gate-logs/T4-batch-review.log`, not a request to repair unrelated existing awaits.; T4 batched multi-pass rubric review (3x codex, union, triaged) FAILED (gating) — review-branch: 2 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_1223/review-. Deferred, not addressed here: 4 finding(s) that need human judgment, held in deferred-findings.json for the human at handover — not build work
- By / date: auto-iterate / 2026-12-13

## 10. Act candidates (hints for the next Act review)
- Plan advisory: 3 finding(s); brief revised: yes (plan-advisory-*.md)
- (empty is the common case)
