# Result — issue 1221 / s3-create-head-bucket

## 1. Spec (from brief.md)              ← Check verifies against THIS
- Defect: no S3 request can create a bucket or ask whether one exists. `PUT /b` and `HEAD /b`
  fall to the bucket route's catch-all and answer `400 InvalidRequest`
  (`crates/gateway-s3/src/dispatch.rs:150-159`). Nothing in the product writes the `bucket:{name}`
  record (`crates/core/src/metadata.rs:70-76`), yet listing (`crates/server/src/lib.rs:818-830`)
  and multipart Create (`crates/core/src/multipart/create.rs:700-706`) refuse a bucket without
  one — so on a live deployment `aws s3 mb` fails and those verbs can never succeed. Today only
  tests write the record, as raw bytes (`crates/server/tests/s3_list_objects.rs:78-88`).
- Success criterion: the NEW file `crates/server/tests/s3_bucket_create_head.rs` passes, with
  the gateway served in-process through `wyrd_server::cli::serve_s3`
  (`crates/server/src/cli/s3_role.rs:437`) over `RedbMetadataStore::in_memory`
  (`crates/metadata-redb/src/lib.rs:159`) with a retained store handle, and signed requests.
  Every bucket the positive legs create has a name S3's rules allow (3–63 bytes; the test uses
  `photos` below, and other valid names where a leg needs more than one). Every answer is checked
  by **exact status and exact S3 code** (HEAD: status and an empty body, since HEAD has none):
  - **(A) Create.** `PUT /photos` (empty body) on a fresh store → `200`, and the store then holds
    a `bucket:photos` record that decodes to name `photos` and a creation time. The test reads the
    record through the store handle, not through the gateway.
  - **(B) Create again.** A second `PUT /photos` → `409 BucketAlreadyOwnedByYou`, and the
    record's bytes are unchanged (the record is immutable, ADR-0046 decision 2).
  - **(C) Concurrent create, with the overlap forced.** Two `PUT /photos` on a fresh store, served
    over a store wrapper (on the base's public `MetadataStore` trait) that holds each create's
    commit until **both** creates have read the absent record, then releases them together. Exactly
    one `200`, the other `409 BucketAlreadyOwnedByYou`, one record, and the winner's bytes are the
    record. A create that reads the record and then writes it without `require_absent` in the same
    commit answers `200` twice under this wrapper and fails the leg. Do demonstrates that red once
    (drop the `require_absent` from the create's batch, see (C) fail, restore it) and records it in
    `build-notes.md`; the patch ships without the negation.
  - **(D) Names S3 forbids.** `PUT` of a name S3's naming rules refuse (too short, e.g. `ab`; too
    long; uppercase; `_`; IP-address form; leading/trailing `-` or `.`; `..`) →
    `400 InvalidBucketName`, and no record is written.
  - **(E) Location constraint.** A `CreateBucketConfiguration` body whose `LocationConstraint` is
    the configured region → `200`; one naming another region →
    `400 IllegalLocationConstraintException`, no record written; a body that is not that XML →
    `400 MalformedXML`.
  - **(F) Unsupported options are refused, not ignored.** `PUT /photos` with
    `x-amz-bucket-object-lock-enabled: true` → `501 NotImplemented`, no record written.
  - **(G) Head.** `HEAD /photos` on an existing bucket → `200` with an empty body and an
    `x-amz-bucket-region` header naming the configured region; on an absent bucket → `404` with an
    empty body.
  - **(H) The record is the one listing reads.** After `PUT /photos` over S3 (no raw seeding),
    `GET /photos?list-type=2` → `200` with an empty listing, not `404 NoSuchBucket`.
  - **(I) The validator follows the gateway, by the #508 precedent.** `cargo xtask ci` is green
    with the `CreateBucket` and `HeadBucket` rows at `supported, not checked (#735)` and every
    validate test that pinned today's refusal migrated to the gateway's new answer (Scope lists
    them). No assertion is weakened; the refused-name coverage the retired smoke probe gave moves
    to (D).
- Repo + branch target: getwyrd/wyrd @ main
- Scope: the bucket record type (JSON per the record pattern in `crates/core/src/metadata.rs`,
  holding the name and the creation time and nothing else; encode it as
  `{"name":…,"created_millis":…}`, the shape every existing test seed already writes, e.g.
  `crates/server/tests/s3_list_objects.rs:83-85`, so seeded records decode). Create and head
  methods on `ContainerGateway` in container vocabulary only (`crates/gateway-core/src/lib.rs:444-486`;
  its doc already says they "arrive with their issues, #511", `:444-447`), with defaults that keep
  the S3 crate's own test doubles compiling as `list_container`'s does (`:479-486`). Their
  implementation on the composition-root `Gateway` (`crates/server/src/lib.rs:805-868`). In the
  S3 bucket route (`crates/gateway-s3/src/dispatch.rs:150-159`): PUT → CreateBucket, HEAD →
  HeadBucket, with the S3 naming rules, the location-constraint body and the error mapping above.
  Update the stale `#511` comments this touches (`dispatch.rs:104`, `:152`; `metadata.rs:72`).
  **Capability matrix and validator tests, by the #508 precedent** (commit `f69e011`, #668, which
  moved its rows to `Row::not_checked(…, 750, …)`): move the `CreateBucket` and `HeadBucket` rows
  (`crates/validate/src/matrix.rs:331`, `:334-340`) to `Row::not_checked(Op::…, 735, …)` —
  `supported, not checked (#735)`, #735 being the open wyrd-validate umbrella that owns checking
  them; **not** `Row::required`, which smoke would then have to prove and cannot, since it only
  probes `Unsupported` rows (`crates/validate/src/smoke.rs:965-976`). Then migrate what pinned the
  old refusal: the exact-row assertions (`crates/validate/tests/capability_matrix.rs:282-333`, the
  `served` pattern #668 added there); the row-state comment in
  `crates/validate/src/smoke/sim.rs:1113-1130` (its assertion already admits `SupportedNotChecked`);
  the `CreateBucket` and `HeadBucket` cases of the probe-answer table in
  `crates/validate/tests/s3_client_smoke_verbs.rs` (`:1168-1176`, `:1189-1196`, and any listing of
  rows near `:1216-1220`, `:5222-5243`) to the gateway's new answer; and the
  `crates/validate/tests/smoke_loopback.rs` tests that need smoke to *send* the `CreateBucket`
  probe, which it no longer will: `d_create_bucket_answered_2xx_is_unexpected_support_on_a_forbidden_name`
  (`:3767-3770`) and
  `d_a_probe_bucket_not_proved_absent_after_its_refused_create_fails_and_is_left_in_place`
  (`:3944` onward), plus any other test whose run now skips that probe. Retire each such test (the
  operation is no longer unsupported, so "2xx is unexpected support" no longer describes a fault);
  do not rewrite it to pass vacuously, and keep `s3_allows_bucket_name` (`:1373`) if anything still
  uses it. `d_delete_bucket_answered_2xx_…` (`:3772-3775`) keeps its probe until #1224 and stays
  green. List every retired or migrated test in `build-notes.md`. Do **not** add a new
  smoke check for the bucket verbs (that is #735's). Docs: the bucket verbs in
  `docs/design/architecture/06-runtime-view.md` where the S3 surface is listed.
  **Deferred (marker required):** seeded Tier-0 DST of the create's `require_absent` race
  (`AGENTS.md:203-205`, *Test fidelity*). The composition root that commits it (`crates/server`)
  is not a `crates/dst` dependency, so this slice covers the race with (C)'s Tokio forced overlap
  only. Owner: #1226. Put
  `// deferred: #1226 — seeded Tier-0 DST of the bucket create race` at the create
  commit.
  / out of scope: ListBuckets and GetBucketLocation (#1222), existence
  checks on object verbs (#1223), DeleteBucket and its fence (#1224), ACL / policy / ownership
  headers beyond refusing object lock, multi-owner `BucketAlreadyExists`.

## 2. Disposition claimed               ← sign-off confirms or overrides
- Outcome: likely-fix
- Confidence: medium
- Recommendation: (set by Do)

## 3. Correctness (Check — chain)
- C1 Spec: none — brief.md
- C2 Reproduction (red pre-fix): none — (no gate configured)
- C3 Change: none — patch.diff
- C4 Wyrd gate: cargo xtask ci (fmt/clippy/build/test/deny/conformance): pass — xtask ci: all checks passed
- C4 per-fix red->green: this patch's test red pre-fix, green post-fix: pass — run-verify.sh: PASS — red without the fix, green with it (14 test(s) ran red).
- C4 diff coverage: changed lines executed by the patch's tests: pass — diff coverage 94.2% — 358 of 380 instrumentable changed lines executed (floor 80%); 380 of 808 changed lines were instru
- C5 surviving mutants on the bundle diff (cargo mutants --in-diff): pending — deferred to the settled round (rounds = "settled")

## 4. Conformance (Check — stack)
- T1 Structure: none — (no gate configured)
- T2 Shape: none — (no gate configured)
- T3 Runtime: none — (no gate configured)
- T4 batched multi-pass rubric review (3x codex, union, triaged): fail — review-branch: 3 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_1221/review-
- T4 contribution artifacts complete (user-impact opener + tracker id in both): deferred — pr-description.md not drafted yet — the substantive T4 audit of the contribution artifacts runs at publish
- T4 tikv feature compiles (crate + server selection arms): pass —     Finished `dev` profile [unoptimized + debuginfo] target(s) in 14.51s
- T5 Judgment: none — reviewer + human sign-off
- T5 judgment: → see §5.

## 5. Advisory review (artifact-only, decorrelated)
Reviewer ran without build-notes.md. Summary:

Review of #1221, adding S3 CreateBucket and HeadBucket: the core flow passes independent red→green checks, with one implementation correction and one region-contract decision outstanding.

| Item | Verdict | Basis |
|------|---------|-------|
| C1 Spec | NEEDS-HUMAN | Decide whether explicit `LocationConstraint=us-east-1` must follow the brief's matching-region success rule or AWS's refusal rule — changing the current answer would change acceptance criterion E (`brief.md:41`, `crates/server/tests/s3_bucket_create_head.rs:1038`, `reviewer-probes.log:27`). |
| C2 Reproduction (red pre-fix) | PASS | With tracked changes stashed and the added test retained, all 14 tests compiled and failed by assertion against the original bucket refusal, independently confirming the missing functionality (`reviewer-red.log:143`, `gate-logs/C4-verify.log:78`). |
| C3 Change | PASS | The patch stays within the declared record, container seam, S3 routing, validator migration and living-doc surfaces; the unsupported-namespace defect is assessed under T5 (`brief.md:78`, `crates/server/src/lib.rs:825`, `docs/design/architecture/06-runtime-view.md:100`). |
| C4 Verification (red→green) | PASS | Restoring the patch gives 14/14 passes; all 310 validator tests also pass independently; frozen full-CI and TiKV logs show successful execution, not a missing-tool substitute (`reviewer-restored-green.log:25`, `reviewer-validator.log:415`, `gate-logs/C4-ci.log:5799`, `gate-logs/host-tikv.log:213`). |
| C5 Causal adequacy | PASS | Atomic admission fixes the missing record writer and protects immutability: removing only `require_absent` produces two successful creates, and restoring it restores the expected single winner; no capability probe masks a load-time cause (`crates/server/src/lib.rs:838`, `reviewer-negation.log:15`, `reviewer-negation-restored.log:8`). |
| T1 Structure | PASS | Protocol policy stays in the S3 adapter while persistence stays behind the container seam at the composition root, preserving dependency direction (`crates/gateway-core/src/lib.rs:462`, `crates/gateway-s3/src/bucket.rs:218`, `crates/server/src/lib.rs:809`). |
| T2 Shape | PASS | The immutable record retains the established seed format, distinguishes original bytes from re-encoding, and is documented alongside the new API surface; no dependency or workflow change is introduced (`crates/core/src/metadata.rs:85`, `docs/design/architecture/06-runtime-view.md:100`). |
| T3 Runtime | PASS | Request bodies are capped and verified before admission, and uncertain commits remain errors; existing tracked deadline and DST deferrals are settled, not new findings (`crates/gateway-s3/src/bucket.rs:280`, `crates/gateway-s3/src/multipart.rs:550`, `crates/server/src/lib.rs:841`, `crates/server/tests/s3_bucket_create_head.rs:901`). |
| T4 Contribution | FAIL | The frozen batch gate remains red: its three entries reduce to one confirmed namespace defect and the C1 contract dispute; their dispositions remain outstanding. Prior art was checked by affected path; the contribution-artifact subcheck is N/A until its mandatory publish rerun (`gate-logs/T4-batch-review.log:13`, `reviewer-prior-art.json:2`, `gate-logs/T4-contribution.log:10`). |
| T5 Judgment | NEEDS-HUMAN [impl] | Refuse the unsupported account-regional namespace before admission and add a no-record regression — silently ignoring the selector currently creates an ordinary bucket while claiming success (`crates/gateway-s3/src/bucket.rs:248`, `crates/gateway-s3/src/bucket.rs:311`, `reviewer-probes.log:9`). |
| Validation — fitness-to-purpose | NEEDS-HUMAN | Confirm this create/head slice meets the intended Alpha workflow despite ListBuckets, DeleteBucket, object-existence enforcement and automated bucket smoke checks belonging to later work — the passing in-process tests establish this slice's behavior, not acceptance of that product boundary (`brief.md:118`, `crates/validate/src/matrix.rs:332`). |

Source citations above are relative to `$PDCA_TARGET`; evidence citations are relative to this review directory. The supplied target was readable, compiled successfully, and accepted a reverse-apply check of the complete patch after all experiments. No target-state caveat applies.

The implementation correction is an unsupported option being silently accepted. Against the locally compiled gateway, an initially absent bucket returned HEAD 404; a signed create selecting `account-regional` returned 200; the subsequent HEAD returned 200 (`reviewer-probes.log:1`, `:9`, `:18`). The handler examines Object Lock but never the namespace selector before calling `create_container`. AWS defines the selector as choosing the bucket namespace, independently of ACL and object-ownership headers ([CreateBucket API](https://docs.aws.amazon.com/AmazonS3/latest/API/API_CreateBucket.html)). This is the rubric's explicit-refusal requirement, not a request to implement account-regional buckets. Refuse the unsupported selection without creating a record, and cover that property through the retained store handle. The two namespace entries in the frozen batch log describe this same defect and are counted once.

The region finding requires a contract decision rather than an unrequested implementation reversal. The local gateway returned 200 for an explicit `us-east-1` constraint (`reviewer-probes.log:27`), exactly as criterion E and its test require. AWS's example explicitly omits this constraint because it otherwise produces an error ([AWS CreateBucket example](https://docs.aws.amazon.com/code-library/latest/ug/s3_example_s3_CreateBucket_section.html)). Choose either a documented Alpha deviation or a revised criterion and regression expectation. It is not evidence that the submitted patch failed its stated tests.

Independent verification used the real Rust 1.96.1 compiler and local redb-backed gateway. `cargo test --offline --locked --manifest-path "$PDCA_TARGET/Cargo.toml" -p wyrd-server --test s3_bucket_create_head` passed, failed all 14 assertions with the fix stashed, and passed all 14 after `git stash pop`. A separate temporary removal of the create batch's precondition failed the forced-overlap test with two 200 responses; restoring the original source passed that test. `cargo test` for `wyrd-validate` passed all 310 tests. Formatting passed under the repository's pinned 1.96.0 toolchain; `typos`, docs lint, the statics scanner and chunk-format conformance also passed (`reviewer-scanners.log:3`). The default toolchain lacked rustfmt, so formatting was retried successfully with the pinned toolchain; that was a local tooling limitation, not a patch defect.

The remaining gate claims are supported by their frozen logs, not presented as independent reruns: full CI ends successfully (`gate-logs/C4-ci.log:5799`), TiKV and server feature compilation finish successfully (`gate-logs/host-tikv.log:114`, `:213`), and diff coverage is 358/380 instrumentable changed lines, 94.2%, with 428 changed lines unscored (`gate-logs/C4-diff-cov.log:1556`). The full mutation gate is scheduled for the settled round and has no completed verdict here; only the targeted negation above is independently established. The contribution-artifact check is N/A because the PR description is drafted after Check and audited again at publish (`gate-logs/T4-contribution.log:10`).

Prior art was checked against main's commit history for all 17 affected paths and against changed-file lists for all 26 closed, unmerged PRs returned by GitHub, plus the five closed CreateBucket/HeadBucket candidates. The only unmerged PR overlapping the affected paths was [#647](https://github.com/getwyrd/wyrd/pull/647), concerning segmented chunk maps; the related merged work supplies listing, validation and ADR precedents, not a prior implementation of these two bucket verbs. The path intersections and search completeness are recorded in `reviewer-prior-art.json:2`.

The recorded deferrals remain settled: ACL/grant/object-ownership and expected-owner behavior belong to #513, body deadlines to #1191, seeded bucket-race DST to #1226, and bucket smoke verification to #735 (`crates/gateway-s3/src/bucket.rs:274`, `:279`, `:351`; `crates/server/src/lib.rs:837`; `crates/validate/src/matrix.rs:332`). None is re-raised as an implementation finding. No required external dependency was left unexercised for the brief's in-process redb criterion. No `INTEGRATION.md` was supplied or found in the target, so no additional host-only checklist is claimed to have been evaluated.

<!-- pdca:leaf-complete -->

### Advisory — adversary

# Adversarial review — #1221 (CreateBucket / HeadBucket)

I tried to refute the evidence and the fix. The red→green holds. The fix holds against everything I threw at it except the two things the gating T4 review already names; I reproduced one of them and give a disposition for the other below.

## Findings

- NEEDS-HUMAN [impl] — `crates/gateway-s3/src/bucket.rs:248-274`: CreateBucket refuses Object Lock (`x-amz-bucket-object-lock-enabled`) but never reads `x-amz-bucket-namespace`, so asking for an account-regional bucket silently creates an ordinary one. **Reproduced in-process** (scratch copy of the new test, same `serve_s3` + redb harness): `PUT /nsprobe` with `x-amz-bucket-namespace: account-regional` → `200`, and `bucket:nsprobe` is written. This is the T4 gate's finding (`gate-logs/T4-batch-review.log`, `bucket.rs:248`), and it is real. The `#513` deferral at `:267-274` covers only ACL, grant and object-ownership headers, so it does not settle this one. The rubric's *Absent or unsupported entries* class and brief leg (F) ("unsupported options are refused, not ignored") both apply. The `-an` name refusal (`:89-96`) already blocks the well-formed account-regional request, so the only way through is the header plus an ordinary name, which AWS itself refuses. Fix: next to the Object Lock check, answer `501 NotImplemented` (no record) whenever the header asks for anything but the default global namespace. Add a leg to `f_unsupported_options_are_refused_not_ignored` that asserts `501` and `assert_no_record`.
- NEEDS-HUMAN [human] — `crates/gateway-s3/src/bucket.rs:288` with `crates/server/tests/s3_bucket_create_head.rs:68,1038-1040`: an explicit `<LocationConstraint>us-east-1</LocationConstraint>` on a `us-east-1` gateway answers `200` (reproduced). Real S3 refuses that body with `400 InvalidLocationConstraint`; this is the other gating T4 finding. But brief leg (E) says literally that "a `LocationConstraint` [naming] the configured region → `200`". The test's configured region is `us-east-1`, so the brief itself pins the lenient answer. This is not the rubric's silent-success class: the client asked for `us-east-1` and got it. A human has to either (a) reject the T4 finding with a recorded reason (the client's request is carried out exactly; this is a compatibility quirk, not a fault), or (b) amend (E) so that only non-`us-east-1` regions may be named explicitly. The builder cannot settle this by iterating, because (b) contradicts the brief as written. The gating T4 row stays red until one of the two is recorded.
- Low, folds into the first fix (not a separate rebuild): `crates/gateway-s3/src/bucket.rs:258-263`, the `400 InvalidArgument` arm for an Object Lock value that is neither `true` nor `false`, never runs end to end (`gate-logs/C4-diff-cov.log`: MISS `:259-263`). The unit test `object_lock_header_values` (patch `bucket.rs` tests) checks only the parser. A refactor of the arm to `Err(()) => {}` would turn `x-amz-bucket-object-lock-enabled: yes` into a silent create, and no test would go red. One more request in leg (F) closes this.

## What I tried that did not break it

- **The evidence is real.** I rebuilt the patched tree in scratch: `cargo test -p wyrd-server --test s3_bucket_create_head` → 14/14 pass. I then removed `.require_absent(key.clone())` from `create_container` (`crates/server/src/lib.rs:839`) and reran: `c_concurrent_creates_with_the_overlap_forced_admit_exactly_one` fails with `[(200, None), (200, None)]`, and the other 13 still pass. So leg (C) catches the check-then-put race through the production path (`serve_s3` → `Gateway::create_container` → redb), not through a copy. The base red in `gate-logs/C4-verify.log` is all 14 legs failing on `400 InvalidRequest`, which proves only that the route was missing. The `require_absent` red above is the one that matters, and it holds.
- **Leg (G) can now fail.** It asserts `content-length: 0`. On the base it reads `(400, Some("206"))` (C4-verify log), so the iteration-1 "HEAD body is always empty" tautology is gone.
- **Store faults.** `CommitUnknownResult` (applied and not applied) and a failing read → `500`, never `200`/`409` (`crates/server/src/lib.rs:825-846`; leg `c_a_create_or_head_…`).
- **Names and paths.** Percent-encoded names decode before the name rules apply (`dispatch.rs:108`). `PUT /photos/` creates `photos`, which is correct, since a trailing slash is the bucket's own path. `HEAD /Bad_Name` → `404`, the documented liberal-on-read behavior. Auth runs before any of this (`dispatch.rs:52-88`). The validator's copy of the name rules (`crates/validate/tests/smoke_loopback.rs:1371-1395`) matches the gateway's (`bucket.rs:61-96`), including `-an`.
- **Body parsing.** A BOM-prefixed config, an XML declaration with a comment and a processing instruction, a CDATA constraint, and a foreign XML namespace each parse to the right region: `200` on `us-east-1`. The foreign namespace is lenient but asks for nothing extra. Two Object Lock headers `false` + `true` → `501`. Re-creating an existing bucket while naming another region → `400 IllegalLocationConstraintException`, before the seam is called.
- **Out of this diff.** A wrong `Content-MD5` or `x-amz-checksum-crc32` request header is ignored (`200`). No verb in this gateway validates them (`bulk_delete.rs:195`), so that is gateway-wide behavior, not something this patch introduced. `HEAD /b?acl` → `501` with `content-length: 205` comes from the existing classifier. ACL/ownership headers and `x-amz-expected-bucket-owner` are deferred to #513, and the seeded DST of the race to #1226. Both deferrals are settled per the rubric, so I did not re-raise them.
- **Commit on the request task.** `create_container` awaits the commit on the request's own task, unlike multipart's detached tasks. Object PUT and DELETE do the same. Because the record alone says whether the bucket exists, a commit dropped when the client disconnects leaves nothing inconsistent: a later HEAD or create answers from whatever landed.

<!-- pdca:leaf-complete -->

### Advisory — code-review

- NEEDS-HUMAN [impl] — `crates/gateway-s3/src/bucket.rs:248`: CreateBucket checks Object Lock but never checks `x-amz-bucket-namespace`. An otherwise valid create requesting `account-regional` reaches `create_container` and creates an ordinary bucket, silently ignoring the requested namespace. This confirms the duplicated namespace finding in the frozen `gate-logs/T4-batch-review.log`; the ACL/ownership deferral does not cover it. Refuse unsupported namespace selections before committing and add a regression asserting the refusal and absence of a bucket record.

- NEEDS-HUMAN [human] — `crates/gateway-s3/src/bucket.rs:288` and `crates/server/tests/s3_bucket_create_head.rs:1038`: The frozen T4 review objects to accepting an explicit `LocationConstraint=us-east-1`, citing AWS's rejection of that value. However, brief criterion (E) requires a constraint matching the configured region to succeed, and this test explicitly pins that behavior with `REGION=us-east-1`. Resolve the compatibility contract: retain and document this deviation, or revise the criterion and tests to require the AWS refusal while using a non-default region for the matching-region success case. Changing only the handler would contradict the current acceptance test.

No additional correctness or reuse/simplification findings. Validation evidence was read from the frozen logs: CI passed, all 14 integration tests passed post-fix and failed pre-fix, and diff coverage was 94.2%. No builds or tests were rerun; the target was only read.

<!-- pdca:leaf-complete -->

### Advisory — security-review

Assets: metadata/namespace (bucket records) and commit integrity; boundaries: Internet → S3 gateway (L1) → metadata authority.

- No security findings in this diff. The new bucket operations retain authentication before dispatch (`crates/gateway-s3/src/dispatch.rs:52`; §14.4 Gateway/Spoofing, §14.5 External-principal impersonation). CreateBucket bounds and verifies its body before calling the storage seam (`crates/gateway-s3/src/bucket.rs:280`, `crates/gateway-s3/src/bucket.rs:311`; §14.4 Gateway/Tampering and Denial of service). Creation uses an atomic `require_absent` precondition and propagates uncertain commit outcomes as errors (`crates/server/src/lib.rs:838`; §14.5 Torn write / half-commit observable).

Abuse-case coverage asserts that malformed, truncated, oversized or incorrectly signed bodies leave no bucket record (`crates/server/tests/s3_bucket_create_head.rs:1318`), and checks concurrent creation and unknown commit outcomes (`crates/server/tests/s3_bucket_create_head.rs:851`, `crates/server/tests/s3_bucket_create_head.rs:901`; §14.6–14.7). No additional missing abuse-case test or threat-model mismatch identified within scope; recorded deferrals remain settled.

Reading review only. The supplied frozen verification log reports 14 tests passing; no build or tests were run for this review.
<!-- pdca:leaf-complete -->

### Finding triage — shadow mode, does not route (docs/finding-triage.md)

Triage unavailable this round: ModuleNotFoundError: No module named 'anthropic'

## 6. NEEDS-HUMAN — items the human must clear before sign-off
- [ ] C1 Spec — Decide whether explicit `LocationConstraint=us-east-1` must follow the brief's matching-region success rule or AWS's refusal rule — changing the current answer would change acceptance criterion E (`brief.md:41`, `crates/server/tests/s3_bucket_create_head.rs:1038`, `reviewer-probes.log:27`).
- [ ] T5 Judgment — Refuse the unsupported account-regional namespace before admission and add a no-record regression — silently ignoring the selector currently creates an ordinary bucket while claiming success (`crates/gateway-s3/src/bucket.rs:248`, `crates/gateway-s3/src/bucket.rs:311`, `reviewer-probes.log:9`).
- [ ] Validation — fitness-to-purpose — Confirm this create/head slice meets the intended Alpha workflow despite ListBuckets, DeleteBucket, object-existence enforcement and automated bucket smoke checks belonging to later work — the passing in-process tests establish this slice's behavior, not acceptance of that product boundary (`brief.md:118`, `crates/validate/src/matrix.rs:332`).
- [ ] `crates/gateway-s3/src/bucket.rs:248-274`: CreateBucket refuses Object Lock (`x-amz-bucket-object-lock-enabled`) but never reads `x-amz-bucket-namespace`, so asking for an account-regional bucket silently creates an ordinary one. **Reproduced in-process** (scratch copy of the new test, same `serve_s3` + redb harness): `PUT /nsprobe` with `x-amz-bucket-namespace: account-regional` → `200`, and `bucket:nsprobe` is written. This is the T4 gate's finding (`gate-logs/T4-batch-review.log`, `bucket.rs:248`), and it is real. The `#513` deferral at `:267-274` covers only ACL, grant and object-ownership headers, so it does not settle this one. The rubric's *Absent or unsupported entries* class and brief leg (F) ("unsupported options are refused, not ignored") both apply. The `-an` name refusal (`:89-96`) already blocks the well-formed account-regional request, so the only way through is the header plus an ordinary name, which AWS itself refuses. Fix: next to the Object Lock check, answer `501 NotImplemented` (no record) whenever the header asks for anything but the default global namespace. Add a leg to `f_unsupported_options_are_refused_not_ignored` that asserts `501` and `assert_no_record`.
- [ ] `crates/gateway-s3/src/bucket.rs:288` with `crates/server/tests/s3_bucket_create_head.rs:68,1038-1040`: an explicit `<LocationConstraint>us-east-1</LocationConstraint>` on a `us-east-1` gateway answers `200` (reproduced). Real S3 refuses that body with `400 InvalidLocationConstraint`; this is the other gating T4 finding. But brief leg (E) says literally that "a `LocationConstraint` [naming] the configured region → `200`". The test's configured region is `us-east-1`, so the brief itself pins the lenient answer. This is not the rubric's silent-success class: the client asked for `us-east-1` and got it. A human has to either (a) reject the T4 finding with a recorded reason (the client's request is carried out exactly; this is a compatibility quirk, not a fault), or (b) amend (E) so that only non-`us-east-1` regions may be named explicitly. The builder cannot settle this by iterating, because (b) contradicts the brief as written. The gating T4 row stays red until one of the two is recorded.
- [ ] `crates/gateway-s3/src/bucket.rs:248`: CreateBucket checks Object Lock but never checks `x-amz-bucket-namespace`. An otherwise valid create requesting `account-regional` reaches `create_container` and creates an ordinary bucket, silently ignoring the requested namespace. This confirms the duplicated namespace finding in the frozen `gate-logs/T4-batch-review.log`; the ACL/ownership deferral does not cover it. Refuse unsupported namespace selections before committing and add a regression asserting the refusal and absence of a bucket record.
- [ ] `crates/gateway-s3/src/bucket.rs:288` and `crates/server/tests/s3_bucket_create_head.rs:1038`: The frozen T4 review objects to accepting an explicit `LocationConstraint=us-east-1`, citing AWS's rejection of that value. However, brief criterion (E) requires a constraint matching the configured region to succeed, and this test explicitly pins that behavior with `REGION=us-east-1`. Resolve the compatibility contract: retain and document this deviation, or revise the criterion and tests to require the AWS refusal while using a non-default region for the matching-region success case. Changing only the handler would contradict the current acceptance test.
- [ ] C5 surviving mutants on the bundle diff (cargo mutants --in-diff) NEVER RAN — deferred to the settled round, which did not run on this patch; `pdca run <id>` runs it
- [ ] T4 batched multi-pass rubric review (3x codex, union, triaged) FAILED (gating) — review-branch: 3 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_1221/review-
- [ ] **The positive oracle contradicts the required naming rules.** `brief.md:23-29` requires `PUT /b` to create `bucket:b`, then return an already-owned conflict; `brief.md:30-32` requires too-short names to fail. The explicitly mandated reference validator (`brief.md:88-91`) requires 3–63 bytes at `crates/validate/tests/smoke_loopback.rs:1378`. Thus a conforming implementation cannot pass the literal positive cases, including the create-then-list case at `brief.md:42-43`. Replace the positive fixture consistently with a valid name such as `bucket-test`, including the stored key/name assertions; reserve `b` for the invalid-name case.
- [ ] **The concurrency criterion can pass without the promised atomicity.** `brief.md:28-29` asks only for two racing HTTP requests over in-memory redb, while `brief.md:51-53` promises creation under `require_absent`. Redb's `get` and `commit` execute without asynchronous suspension (`crates/metadata-redb/src/lib.rs:200-206`, `:298-324`), so the requests can execute sequentially and a faulty check-then-blind-put implementation can still produce one 200 and one 409. Require a forced overlap at the metadata boundary and an oracle that fails deterministically if the absence precondition is removed; the existing forced-commit wrapper at `crates/core/tests/multipart_create.rs:490-493` provides precedent. Also budget the seeded Tier-0 coverage required for a new concurrent path by target `AGENTS.md:203-205`; the proposed HTTP-only success criterion does not account for it.
- [ ] **The matrix update hides a validator-test migration and contradicts the explicit stay-green requirement.** `brief.md:71-74` budgets supported rows and exact-row/count assertions, while `brief.md:89-91` insists that `d_create_bucket_answered_2xx_is_unexpected_support_on_a_forbidden_name` stays green. However, `crates/validate/src/smoke.rs:969-976` skips every probe whose row is no longer `Unsupported`. That test calls the probe helper (`crates/validate/tests/smoke_loopback.rs:3768-3769`), which panics when CreateBucket never reaches the relay (`:3740-3743`). The post-refusal bucket-check test at `:3944-3954` also depends on that probe. Revise the scope to include the affected smoke tests and specify how invalid-name coverage is retained after promoting the capability; changing matrix assertions alone cannot satisfy the brief.
- [ ] C1 Spec — Decide whether an omitted location constraint uses the configured region or S3's us-east-1 default—the brief promises empty-body creation, but the choice changes behavior on non-default endpoints (brief.md:25; crates/gateway-s3/src/bucket.rs:200; review-region.log:19).
- [ ] `crates/gateway-s3/src/bucket.rs:154-198`: CreateBucket returns 200 and ignores ACL and ownership headers (one of the T4 blockers; my probe confirms it). `x-amz-acl: public-read` → `200`, record written. `x-amz-object-ownership: ObjectWriter` → `200`, record written. The brief puts these headers out of scope, but it names no tracking issue, and the rubric's *Out of scope* rule wants a decline that cites one. It also sits awkwardly next to (F), which refuses Object Lock for the same reason. A human should decide: refuse these headers with `501` like Object Lock, or decline with an issue number.
- [ ] `crates/validate/src/smoke.rs:982-989` and `:1036-1075`: the smoke tool's post-CreateBucket safety check is now dead code with no tests. That check (list the probe bucket after a refused create) only runs for a row that is declared unsupported. The only shipped profile is `PROFILES = [PRE_0_1]` (`crates/validate/src/matrix.rs:357`), and that profile no longer declares CreateBucket unsupported, so no run reaches the check. The patch retired its loopback test as the brief asked. The sim's exact-kind set (`crates/validate/src/smoke/sim.rs`, `sent`) now leaves out `ProbeBucket`, so the simulation doesn't exercise it either. The module doc at `smoke.rs:25-36` still describes every run sending a CreateBucket probe. A human should decide: delete the path, or keep it with a test-only profile that still runs it.
- [ ] `crates/gateway-s3/src/bucket.rs:216` (only `x-amz-bucket-object-lock-enabled` is checked, `:37`). The create ignores ACL, grant and ownership headers and still answers 200. I reproduced it: `PUT /probeNNN` with `x-amz-acl: public-read`, with `x-amz-grant-full-control: id=abc`, or with `x-amz-object-ownership: ObjectWriter` each gets `200` and writes a record. The client thinks the bucket is public or ObjectWriter-owned, and it is neither. This is the rubric's *silent success* class, and it is 2 of the 4 blocking T4 findings (`gate-logs/T4-batch-review.log`).
- [ ] `crates/gateway-s3/src/bucket.rs:71`. T4's other blocking finding is that S3 now reserves the `-an` suffix (account-regional namespaces), so `photos-an` would be created here. I could not check AWS's current list offline. The brief says to follow the validator's copy, `crates/validate/tests/smoke_loopback.rs:1385`, which has the same five suffixes. So the patch follows the brief.
- [ ] `crates/gateway-s3/src/bucket.rs:264` together with `:143-144`: on a non-`us-east-1` deployment, three spellings that S3 reads as `us-east-1` get two different answers. **Reproduced** on a gateway configured for `eu-west-1`:
- [ ] `crates/gateway-s3/src/bucket.rs:218-303` (CreateBucket) silently drops ACL, grant and object-ownership headers. This is the T4 gate's current blocking finding, and I reproduced it on the patched gateway:
- [ ] `crates/gateway-s3/src/bucket.rs:332-351` (HeadBucket) ignores `x-amz-expected-bucket-owner`. This is T4's third blocking item. I reproduced it: `HEAD /acl-public` with `x-amz-expected-bucket-owner: 111122223333` → `200`. The gap is not specific to this diff. No verb anywhere in `crates/gateway-s3/src` reads that header, and the single-owner Alpha deployment has no account id to compare it against. It is a gateway-wide decision, so the rubric's *Out of scope* rule points to a decline with a tracking issue, not a fix to this one verb.
- [ ] Low. Smoke's check that a refused CreateBucket created nothing (`crates/validate/src/smoke.rs:982-989`, `:1036-1076`) can no longer run under any shipped profile. `pre-0.1`, the only profile, now marks `CreateBucket` as `supported, not checked`. This diff also removed the only tests that exercised that check:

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
- Iteration delta (if iterating): Auto-iterate (round 5): rebuilding for the implementation-level findings — T5 Judgment — Refuse the unsupported account-regional namespace before admission and add a no-record regression — silently ignoring the selector currently creates an ordinary bucket while claiming success (`crates/gateway-s3/src/bucket.rs:248`, `crates/gateway-s3/src/bucket.rs:311`, `reviewer-probes.log:9`).; `crates/gateway-s3/src/bucket.rs:248-274`: CreateBucket refuses Object Lock (`x-amz-bucket-object-lock-enabled`) but never reads `x-amz-bucket-namespace`, so asking for an account-regional bucket silently creates an ordinary one. **Reproduced in-process** (scratch copy of the new test, same `serve_s3` + redb harness): `PUT /nsprobe` with `x-amz-bucket-namespace: account-regional` → `200`, and `bucket:nsprobe` is written. This is the T4 gate's finding (`gate-logs/T4-batch-review.log`, `bucket.rs:248`), and it is real. The `#513` deferral at `:267-274` covers only ACL, grant and object-ownership headers, so it does not settle this one. The rubric's *Absent or unsupported entries* class and brief leg (F) ("unsupported options are refused, not ignored") both apply. The `-an` name refusal (`:89-96`) already blocks the well-formed account-regional request, so the only way through is the header plus an ordinary name, which AWS itself refuses. Fix: next to the Object Lock check, answer `501 NotImplemented` (no record) whenever the header asks for anything but the default global namespace. Add a leg to `f_unsupported_options_are_refused_not_ignored` that asserts `501` and `assert_no_record`.; `crates/gateway-s3/src/bucket.rs:248`: CreateBucket checks Object Lock but never checks `x-amz-bucket-namespace`. An otherwise valid create requesting `account-regional` reaches `create_container` and creates an ordinary bucket, silently ignoring the requested namespace. This confirms the duplicated namespace finding in the frozen `gate-logs/T4-batch-review.log`; the ACL/ownership deferral does not cover it. Refuse unsupported namespace selections before committing and add a regression asserting the refusal and absence of a bucket record.; T4 batched multi-pass rubric review (3x codex, union, triaged) FAILED (gating) — review-branch: 3 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_1221/review-. Deferred, not addressed here: 6 finding(s) that need human judgment, held in deferred-findings.json for the human at handover — not build work
- By / date: auto-iterate / 2026-12-13

## 10. Act candidates (hints for the next Act review)
- Plan advisory: 3 finding(s); brief revised: yes (plan-advisory-*.md)
- (empty is the common case)
