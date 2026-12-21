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
- C4 diff coverage: changed lines executed by the patch's tests: pass — diff coverage 94.2% — 358 of 380 instrumentable changed lines executed (floor 80%); 380 of 796 changed lines were instru
- C5 surviving mutants on the bundle diff (cargo mutants --in-diff): pending — deferred to the settled round (rounds = "settled")

## 4. Conformance (Check — stack)
- T1 Structure: none — (no gate configured)
- T2 Shape: none — (no gate configured)
- T3 Runtime: none — (no gate configured)
- T4 batched multi-pass rubric review (3x codex, union, triaged): fail — review-branch: 3 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_1221/review-
- T4 contribution artifacts complete (user-impact opener + tracker id in both): deferred — pr-description.md not drafted yet — the substantive T4 audit of the contribution artifacts runs at publish
- T4 tikv feature compiles (crate + server selection arms): pass —     Finished `dev` profile [unoptimized + debuginfo] target(s) in 14.58s
- T5 Judgment: none — reviewer + human sign-off
- T5 judgment: → see §5.

## 5. Advisory review (artifact-only, decorrelated)
Reviewer ran without build-notes.md. Summary:

Review #1221: implement record-backed S3 CreateBucket and HeadBucket; the scoped behavior passes review, with the frozen review’s scope disposition and fitness-to-purpose still requiring human judgment.

| Item | Verdict | Basis |
|------|---------|-------|
| C1 Spec | PASS | The acceptance contract is falsifiable and consistent with immutable, single-owner bucket records; exclusions and the race-test obligation are explicit (`brief.md:25`, `brief.md:112`; `docs/design/adr/0046-bucket-model-real-namespace.md:88`). |
| C2 Reproduction (red pre-fix) | PASS | Retaining the identical regression test while stashing production changes produced 14 assertion failures, including the original `400 InvalidRequest` response; compilation succeeded (`review-red.log:143`; `crates/server/tests/s3_bucket_create_head.rs:799`). |
| C3 Change | PASS | The changes stay within the record, container seam, S3 handlers, validator migration and living documentation required by the brief; all 17 restored file blobs match the supplied patch (`crates/server/src/lib.rs:825`, `crates/validate/src/matrix.rs:332`, `docs/design/architecture/06-runtime-view.md:100`). |
| C4 Verification (red→green) | PASS | Restoring the patch produced 14 passes; affected validator suites and feature compilation also passed independently; full CI is supported by the frozen green log, with the local gitlink caveat below (`review-green-restored.log:25`, `review-ci.log:4075`, `gate-logs/C4-ci.log:5799`). |
| C5 Causal adequacy | PASS | The concurrency oracle detects the actual missing admission precondition: removing only `require_absent` produces two successful creates, and restoring it passes; no capability probe masks a load-time cause (`crates/server/src/lib.rs:838`, `review-race-negation.log:14`, `review-race-restored.log:8`). |
| T1 Structure | PASS | Protocol policy remains in S3, storage composition remains in the server, and the companion seam preserves container vocabulary without widening ObjectGateway (`crates/gateway-core/src/lib.rs:462`, `crates/gateway-s3/src/bucket.rs:218`, `crates/server/src/lib.rs:825`). |
| T2 Shape | PASS | Record encoding preserves the established seed shape and documents exact-byte preconditions correctly; the new persisted fields and operations are documented in the living architecture (`crates/core/src/metadata.rs:85`, `crates/core/src/metadata/tests.rs:81`, `docs/design/architecture/06-runtime-view.md:100`). |
| T3 Runtime | PASS | The exercised body modes, size boundary and uncertain commit outcomes prevent false success; creation time owns no expiry lifecycle, and the request-body deadline deferral remains settled under #1191 (`crates/server/tests/s3_bucket_create_head.rs:901`, `crates/server/tests/s3_bucket_create_head.rs:1318`, `crates/gateway-s3/src/bucket.rs:268`). |
| T4 Contribution | NEEDS-HUMAN | Record the disposition of the frozen ownership-header findings or explicitly reopen scope — the batch review remains red, while the brief excludes those headers and the rubric requires out-of-scope findings to leave this PR (`gate-logs/T4-batch-review.log:13`, `brief.md:120`, `AGENTS.md:219`). |
| T5 Judgment | PASS | The prior implementation findings are addressed with effective regression checks, and path-based merged-history plus closed-work inspection found no competing bucket-verb implementation; the seeded DST deferral remains settled under #1226 (`crates/server/tests/s3_bucket_create_head.rs:185`, `crates/server/tests/s3_bucket_create_head.rs:1080`, `crates/server/tests/s3_bucket_create_head.rs:1130`, `review-prior-art.log:2`). |
| Validation — fitness-to-purpose | NEEDS-HUMAN | Confirm that this single-owner create/head slice meets the intended Alpha workflows within its explicit exclusions — the signed in-process acceptance contract is exercised, while product acceptance remains the human’s decision (`brief.md:18`, `brief.md:118`; `crates/server/tests/s3_bucket_create_head.rs:1418`). |

Source citations above are relative to `$PDCA_TARGET`; brief, patch and evidence citations are relative to the reviewer directory. The supplied target was usable for compilation and independent red→green verification. No implementation changes remain from the review experiments.

The scoped implementation has no newly identified builder-fixable defect. The remaining batch-review dispute is a scope decision:

- The two CreateBucket findings in `gate-logs/T4-batch-review.log:13` describe the same ACL/grant/ownership-header concern. Inspection confirms that the handler checks Object Lock and does not implement those other options (`crates/gateway-s3/src/bucket.rs:248`). Decline their addition to this slice under `brief.md:120`; refer their disposition to the existing bucket-operations parent [#511](https://github.com/getwyrd/wyrd/issues/511) and S3 scope epic [#513](https://github.com/getwyrd/wyrd/issues/513).
- The HeadBucket expected-owner finding likewise concerns an excluded ownership header: the dispatch passes no headers to this handler (`crates/gateway-s3/src/dispatch.rs:170`). Record its out-of-scope disposition under #511, or explicitly revise the plan before requiring it here. The frozen batch gate remains failed; this advisory report does not override it.
- The existing request-body deadline (#1191), seeded bucket-race DST (#1226), and validator bucket-verb coverage (#735) deferrals remain settled. They are not new findings (`crates/gateway-s3/src/bucket.rs:268`, `crates/server/src/lib.rs:837`, `crates/validate/src/matrix.rs:332`).

Independent verification used the actual Rust toolchain and in-process redb store. `cargo test --offline -p wyrd-server --test s3_bucket_create_head` passed 14 tests, failed all 14 by assertion with production changes stashed and the test retained, then passed all 14 after restoration. Removing just the create batch’s absence precondition made the overlap leg fail with `(200, 200)` instead of `(200, 409)`; restoration passed. The validator suites passed 30 capability-matrix tests, 58 client smoke-verb tests and 51 loopback smoke tests (`review-ci.log:4075`, `review-ci.log:4301`, `review-ci.log:4376`). Both TiKV feature-check commands passed (`review-host-tikv.log:208`).

The full local CI rerun has a target-copy caveat, not a patch defect. The synthetic base has no `.github/advisory-db` gitlink in either HEAD or the index; the unchanged test requiring that entry fails, and the advisory audit cannot obtain its pin (`review-ci.log:4456`, `review-ci.log:4475`; `xtask/tests/advisory_db.rs:65`). Neither the gitlink nor `.gitmodules` is changed by this patch. The frozen gate log actually fetched and checked the pinned database and finished green (`gate-logs/C4-ci.log:5083`, `gate-logs/C4-ci.log:5799`). The rerun finished with exactly two gate failures caused by that missing entry (the index test and advisory-pin step); the seeded DST suite passed 63 tests with one ignored (`review-ci.log:5063`, `review-ci.log:5143`). The local run must not be described as fully green.

The remaining gate evidence is accounted for explicitly:

- **C4-diff-cov: PASS from frozen evidence.** The instance-scoped wrapper was not re-run here. Its captured output reports 358/380 instrumentable changed lines executed (94.2%); 416 changed lines are unscored. This is not a claim of complete branch coverage (`gate-logs/C4-diff-cov.log:1556`).
- **T4-contribution: N/A.** The gate found `pr-description.md` absent by design; the substantive contribution audit is owed at publish, where it must re-run (`gate-logs/T4-contribution.log:10`).
- **C5-mutants: pending, no green claimed.** The broad mutation sweep is scheduled for the settled round, not reported as executed in this bundle (`check-gates.json:69`). The independently killed `require_absent` mutation supplies the brief’s specific causal check.
- **Prior art: PASS.** Queried merged history for all 17 exact affected paths and compared all 26 returned closed/unmerged PR file lists. Only #647 overlaps, through segmented chunk-map work unrelated to these bucket verbs. Counts, commit titles and file intersections are retained in `review-prior-art.json`; the compact result is `review-prior-art.log:2`.

<!-- pdca:leaf-complete -->

### Advisory — adversary

# Adversarial review — #1221 (CreateBucket and HeadBucket)

**Verdict: I could not break the core fix.** The bucket record is written once under `require_absent`, the race test really goes red without that precondition, and every refusal I tried left no record behind. What remains are three scope questions. The first is the reason the T4 gate is red right now.

## Attempts to refute that failed

- **The red→green proof holds up.** I rebuilt the patched tree in scratch. `crates/server/tests/s3_bucket_create_head.rs` passes, 14/14. The C4-verify log shows all 14 tests failing on the base through assertions (`400 InvalidRequest`), not through a build error.
- **The (C) negation is real.** I removed `.require_absent(key.clone())` at `crates/server/src/lib.rs:839` and re-ran the test. Leg (C) fails at `s3_bucket_create_head.rs:866` with `[(200, None), (200, None)]`. I then put the line back.
- **Wrong designs would still fail the tests.** From reading the hold wrapper (`s3_bucket_create_head.rs:207-240`):
  - A process-local mutex used instead of `require_absent` fails. The second create never reads, the hold times out, and `overlap_forced` goes false.
  - Mapping `Conflict` to `Created` fails, because both creates get `200`.
  - Mapping `CommitUnknownResult` to `409` fails, because the leg at `:901` expects `500`.
  - Returning still-framed or emptied bytes from `read_intact_body` fails. The payload-mode leg at `:1159` expects `IllegalLocationConstraintException`, but framed bytes give `MalformedXML` and empty bytes give `200`.
- **`Conflict` can only mean the record exists.** The batch carries a single precondition. `crates/traits/src/lib.rs:1461-1474` limits `Conflict` to a lost precondition and never uses it for an unknown result.
- **The two copies of the naming rules agree.** The gateway's `s3_allows_bucket_name` (`crates/gateway-s3/src/bucket.rs`) and the validator's copy (`crates/validate/tests/smoke_loopback.rs:1371`) match exactly, including the `-an` suffix.
- **Live probes against the patched gateway** either fail closed or match S3:
  - `PUT /slash/` creates `slash`.
  - A body that starts with an XML declaration creates the bucket.
  - Object Lock sent as `false` and then `true` gets `501`.
  - A percent-encoded `/` in the name gets `InvalidBucketName`.
  - A constraint padded with XML whitespace (`<LocationConstraint>\n us-east-1\n</LocationConstraint>`) gets `400 IllegalLocationConstraintException`. That fails closed, but the message calls the request "another region than this endpoint's, us-east-1", which is confusing. I know of no SDK that pads the value, so I am not filing it.

## Findings

- NEEDS-HUMAN [human] — `crates/gateway-s3/src/bucket.rs:218-303` (CreateBucket) silently drops ACL, grant and object-ownership headers. This is the T4 gate's current blocking finding, and I reproduced it on the patched gateway:
  - `PUT /grant-all` with `x-amz-grant-read: uri="http://acs.amazonaws.com/groups/global/AllUsers"` → `200`. The record is written and the bucket is not public.
  - `x-amz-acl: public-read` → `200`.
  - `x-amz-object-ownership: ObjectWriter` → `200`.

  The brief puts "ACL / policy / ownership headers beyond refusing object lock" out of scope. Leg (F), though, is titled "Unsupported options are refused, not ignored", and the rubric's *Absent or unsupported entries* class says "never silent success". A human has to choose between them. My suggestion is to refuse these headers in this PR, since it is cheap. Answer `501 NotImplemented` before the commit, next to the Object Lock check at `bucket.rs:248`, for:
  - any `x-amz-grant-*` header;
  - `x-amz-acl` with any value other than `private`;
  - `x-amz-object-ownership` with any value other than `BucketOwnerEnforced`.

  `private` and `BucketOwnerEnforced` are S3's defaults, and SDKs send them when asked for the default, so those two must stay accepted. If the decision is "not this PR", record a decline with a tracking issue so T4 stops raising it again.

- NEEDS-HUMAN [human] — `crates/gateway-s3/src/bucket.rs:332-351` (HeadBucket) ignores `x-amz-expected-bucket-owner`. This is T4's third blocking item. I reproduced it: `HEAD /acl-public` with `x-amz-expected-bucket-owner: 111122223333` → `200`. The gap is not specific to this diff. No verb anywhere in `crates/gateway-s3/src` reads that header, and the single-owner Alpha deployment has no account id to compare it against. It is a gateway-wide decision, so the rubric's *Out of scope* rule points to a decline with a tracking issue, not a fix to this one verb.

- NEEDS-HUMAN [human] — Low. Smoke's check that a refused CreateBucket created nothing (`crates/validate/src/smoke.rs:982-989`, `:1036-1076`) can no longer run under any shipped profile. `pre-0.1`, the only profile, now marks `CreateBucket` as `supported, not checked`. This diff also removed the only tests that exercised that check:
  - the retired test `d_a_probe_bucket_not_proved_absent_after_its_refused_create_fails_and_is_left_in_place`;
  - the sim's `ProbeBucket` fault kind (`crates/validate/src/smoke/sim.rs:926-946`).

  The brief ordered that retirement, so the builder did nothing wrong. Still, shipped code now has no test. Two descriptions also still say a run sends this probe: `crates/validate/src/smoke.rs:25-35` and `docs/design/architecture/05-building-block-view.md:309` ("the probe bucket is recorded before the `CreateBucket` probe…"). Decide whether #735 removes the code path and that text, or keeps a test against a profile that still marks the row unsupported.

No implementation defect for the builder to fix by iterating: I found no failing input in the create or head logic beyond the scope questions above.

<!-- pdca:leaf-complete -->

### Advisory — code-review

No in-scope findings on either lens: correctness bugs introduced by this diff, or actionable reuse, simplification, and efficiency issues.

Reviewed the patch against the target source and frozen gate evidence; tests were not rerun. CI, red/green verification, diff coverage, and the TiKV feature check passed in that evidence.

The frozen T4 review remains failed on ACL/ownership handling at `crates/gateway-s3/src/bucket.rs:248` and `crates/gateway-s3/src/bucket.rs:340`. The brief explicitly excludes ACL/policy/ownership headers beyond Object Lock, so those findings are not raised again here. This advisory does not override the gate result.

<!-- pdca:leaf-complete -->

### Advisory — security-review

Assets: namespace metadata (bucket records) and commit integrity; boundaries: Internet → S3 gateway (L1) → metadata commit authority.

No diff-scoped security findings. The new bucket operations expand the authenticated API without an identified weakening of the modeled defences within this issue's stated Alpha scope.

- Authentication still precedes routing (`crates/gateway-s3/src/dispatch.rs:50`). Creation validates the name and query, refuses Object Lock, and verifies the capped body before calling the storage seam (`crates/gateway-s3/src/bucket.rs:230`, `crates/gateway-s3/src/bucket.rs:272`). The abuse cases assert that digest/signature failures, broken framing and oversized bodies create no record (`crates/server/tests/s3_bucket_create_head.rs:1318`). These preserve §14.4 Gateway/Spoofing and Tampering and §14.6 abuse-case expectations.
- Creation retains an atomic `require_absent` precondition and propagates uncertain commit outcomes (`crates/server/src/lib.rs:825`). Forced-overlap and backend-failure tests preserve the single-winner and fail-closed assertions (`crates/server/tests/s3_bucket_create_head.rs:851`, `crates/server/tests/s3_bucket_create_head.rs:901`), consistent with §14.5 Torn write / half-commit observable and ADR-0046 decisions 2 and 4.

The recorded body-deadline (#1191) and seeded-DST (#1226) deferrals are not re-raised. The frozen T4 ACL/ownership-header findings concern behavior explicitly excluded from this #511 child’s scope; they are not added as in-scope security findings.

Reviewed target source and supplied frozen gate evidence only; no builds or tests were run. This advisory does not override the recorded gate results.

<!-- pdca:leaf-complete -->

### Finding triage — shadow mode, does not route (docs/finding-triage.md)

Triage unavailable this round: ModuleNotFoundError: No module named 'anthropic'

## 6. NEEDS-HUMAN — items the human must clear before sign-off
- [ ] T4 Contribution — Record the disposition of the frozen ownership-header findings or explicitly reopen scope — the batch review remains red, while the brief excludes those headers and the rubric requires out-of-scope findings to leave this PR (`gate-logs/T4-batch-review.log:13`, `brief.md:120`, `AGENTS.md:219`).
- [ ] Validation — fitness-to-purpose — Confirm that this single-owner create/head slice meets the intended Alpha workflows within its explicit exclusions — the signed in-process acceptance contract is exercised, while product acceptance remains the human’s decision (`brief.md:18`, `brief.md:118`; `crates/server/tests/s3_bucket_create_head.rs:1418`).
- [ ] `crates/gateway-s3/src/bucket.rs:218-303` (CreateBucket) silently drops ACL, grant and object-ownership headers. This is the T4 gate's current blocking finding, and I reproduced it on the patched gateway:
- [ ] `crates/gateway-s3/src/bucket.rs:332-351` (HeadBucket) ignores `x-amz-expected-bucket-owner`. This is T4's third blocking item. I reproduced it: `HEAD /acl-public` with `x-amz-expected-bucket-owner: 111122223333` → `200`. The gap is not specific to this diff. No verb anywhere in `crates/gateway-s3/src` reads that header, and the single-owner Alpha deployment has no account id to compare it against. It is a gateway-wide decision, so the rubric's *Out of scope* rule points to a decline with a tracking issue, not a fix to this one verb.
- [ ] Low. Smoke's check that a refused CreateBucket created nothing (`crates/validate/src/smoke.rs:982-989`, `:1036-1076`) can no longer run under any shipped profile. `pre-0.1`, the only profile, now marks `CreateBucket` as `supported, not checked`. This diff also removed the only tests that exercised that check:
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
- Iteration delta (if iterating): Auto-iterate (round 4): rebuilding for the implementation-level findings — T4 Contribution — Record the disposition of the frozen ownership-header findings or explicitly reopen scope — the batch review remains red, while the brief excludes those headers and the rubric requires out-of-scope findings to leave this PR (`gate-logs/T4-batch-review.log:13`, `brief.md:120`, `AGENTS.md:219`).; T4 batched multi-pass rubric review (3x codex, union, triaged) FAILED (gating) — review-branch: 3 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_1221/review-. Deferred, not addressed here: 6 finding(s) that need human judgment, held in deferred-findings.json for the human at handover — not build work
- By / date: auto-iterate / 2026-12-13

## 10. Act candidates (hints for the next Act review)
- Plan advisory: 3 finding(s); brief revised: yes (plan-advisory-*.md)
- (empty is the common case)
