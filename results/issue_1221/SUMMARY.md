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
- C4 diff coverage: changed lines executed by the patch's tests: pass — diff coverage 94.8% — 403 of 425 instrumentable changed lines executed (floor 80%); 425 of 904 changed lines were instru
- C5 surviving mutants on the bundle diff (cargo mutants --in-diff): pending — deferred to the settled round (rounds = "settled")

## 4. Conformance (Check — stack)
- T1 Structure: none — (no gate configured)
- T2 Shape: none — (no gate configured)
- T3 Runtime: none — (no gate configured)
- T4 batched multi-pass rubric review (3x codex, union, triaged): pass — review-branch: 0 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_1221/review-
- T4 contribution artifacts complete (user-impact opener + tracker id in both): deferred — pr-description.md not drafted yet — the substantive T4 audit of the contribution artifacts runs at publish
- T4 tikv feature compiles (crate + server selection arms): pass —     Finished `dev` profile [unoptimized + debuginfo] target(s) in 14.35s
- T5 Judgment: none — reviewer + human sign-off
- T5 judgment: → see §5.

## 5. Advisory review (artifact-only, decorrelated)
Reviewer ran without build-notes.md. Summary:

Review #1221: implement signed S3 CreateBucket and HeadBucket over an immutable, atomically created bucket record, with matching validator behavior and architecture documentation.

| Item | Verdict | Basis |
|------|---------|-------|
| C1 Spec | PASS | The two-verb Alpha scope has observable wire responses, store invariants and explicit exclusions consistent with ADR-0046; `brief.md:17`, `docs/design/adr/0046-bucket-model-real-namespace.md:88`. |
| C2 Reproduction (red pre-fix) | PASS | Independently stashing production changes while retaining the regression test produced 14 assertion failures, including the original `400 InvalidRequest` responses; `reviewer-red.log:11`, `reviewer-red.log:145`. |
| C3 Change | PASS | The previously missing admission path now establishes the same record that head and listing consult, while duplicate creates preserve it; `crates/gateway-s3/src/dispatch.rs:158`, `crates/server/src/lib.rs:825`, `crates/server/src/lib.rs:867`. |
| C4 Verification (red→green) | PASS | Restoring the patch independently yielded 14/14 passes; the validator's 310 tests and affected-crate checks passed, corroborating the frozen CI result; `reviewer-green-restored.log:21`, `reviewer-checks.log:428`, `gate-logs/C4-ci.log:5800`. |
| C5 Causal adequacy | PASS | The atomic precondition is causally necessary: removing only `require_absent` independently produced two successful creates and failed the overlap oracle; restoration passed. No capability-probe workaround was introduced; `crates/server/src/lib.rs:839`, `reviewer-negation.log:18`. |
| T1 Structure | PASS | Container semantics remain behind the narrow gateway trait, with concrete metadata wiring at the composition root and S3 interpretation in the wire crate; `crates/gateway-core/src/lib.rs:467`, `crates/server/src/lib.rs:809`, `crates/gateway-s3/src/bucket.rs:252`. |
| T2 Shape | PASS | The change stays within the specified verbs, record, validator migration and living docs; other bucket operations remain separately scoped; `crates/validate/src/matrix.rs:332`, `docs/design/architecture/05-building-block-view.md:137`, `docs/design/architecture/06-runtime-view.md:100`. |
| T3 Runtime | PASS | Admission follows capped payload verification, and unknown commits remain errors rather than fabricated success/conflict; independent tests cover both applied and unapplied unknown outcomes; `crates/gateway-s3/src/bucket.rs:334`, `crates/server/src/lib.rs:841`, `crates/server/tests/s3_bucket_create_head.rs:901`. |
| T4 Contribution | PASS | Affected-path merged history and all 26 closed/unmerged PR file lists reveal no competing bucket implementation; the frozen batch review is clean. Contribution-artifact auditing is N/A until publish, as recorded below; `reviewer-prior-art.log:1`, `gate-logs/T4-batch-review.log:10`, `gate-logs/T4-contribution.log:10`. |
| T5 Judgment | PASS | No unresolved in-scope implementation defect was found: exact response assertions, complete response framing, monotonic overlap publication and no-record checks make the regression evidence meaningful; `crates/server/tests/s3_bucket_create_head.rs:185`, `crates/server/tests/s3_bucket_create_head.rs:655`, `crates/server/tests/s3_bucket_create_head.rs:1370`. |
| Validation — fitness-to-purpose | NEEDS-HUMAN | Confirm that this two-verb Alpha slice meets the intended client setup workflow — automated results establish the specified wire/store behavior, while acceptance of the documented compatibility contract remains a product decision; `brief.md:17`, `docs/design/architecture/06-runtime-view.md:100`. |

No in-scope patch defect remains in this review. Independent red→green execution and the absence-precondition negation substantiate the fix; validator checks substantiate the capability migration; product fitness remains for human sign-off.

Source citations without an evidence-file prefix refer to the supplied `$PDCA_TARGET`, not another checkout. Its synthetic base identifies original commit `66b3c837d4964255798df6f5ade654bb1477eeaf`. The target was readable and consistent with the patch. Temporary test mutations and the production stash were restored; reverse-application checking validates the full supplied patch, and the final changed-path set is exactly its 17 files (`reviewer-restoration.log:1`).

Independent verification:

- **PASS — reproduction and causality.** `cargo test --offline --locked -p wyrd-server --test s3_bucket_create_head` passed all 14 tests initially, failed all 14 by assertion with production changes stashed, and passed all 14 after restoration. Separately removing only the bucket batch's absence precondition made the forced-overlap test observe `200`/`200` instead of `200`/`409`; the source was restored before the final green run (`reviewer-red.log:145`, `reviewer-negation.log:16`, `reviewer-green-restored.log:21`).
- **PASS — validator and static checks.** All 310 `wyrd-validate` tests passed, including migrated capability and SDK probe assertions and the retained DeleteBucket refusal checks. Five bucket unit tests and six metadata unit tests passed. Formatting and Clippy on all targets of the five affected crates passed. `xtask ci-dry-run` executed its repository guards successfully; its printed build/test commands are not counted as executed checks. The separate statics scanner passed (`reviewer-checks.log:5`, `reviewer-checks.log:430`, `reviewer-checks.log:466`, `reviewer-checks.log:567`, `reviewer-checks.log:815`, `reviewer-checks.log:834`). Docs lint, `typos` and `git diff --check` also returned zero.
- **PASS — prior art by file path.** GitHub main-history queries covered all 17 affected paths, yielding 181 distinct commits; every response fit in one page. All 26 closed/unmerged PRs had their actual changed-file lists checked, including previous filenames. Only #647 overlaps, through segmented-map work unrelated to these bucket verbs; its recorded rejection asks for smaller slices. The new bucket handler and regression file have no prior main-history commits (`reviewer-prior-art.log:1`, `reviewer-prior-art.log:336`; [#647 closure](https://github.com/getwyrd/wyrd/pull/647#issuecomment-5137104571)).

Frozen gate evidence is distinguished from those re-runs:

- **PASS — C4-ci, C4-verify, C4-diff-cov.** The captured CI output contains the completed formatting, Clippy, build, tests, dependency checks and DST stages, ending in success. The verifier records 14 assertion-red tests and 14 green tests. Coverage records 403/425 instrumentable changed lines executed, **94.8%**, with 479 additional changed lines unscored; this is not coverage of every changed line (`gate-logs/C4-ci.log:5800`, `gate-logs/C4-verify.log:10`, `gate-logs/C4-verify.log:154`, `gate-logs/C4-diff-cov.log:1522`, `gate-logs/C4-diff-cov.log:1557`). The full CI wrapper and coverage wrapper were adjudicated from these logs, not independently re-run.
- **PASS — host-tikv and T4-batch-review.** The logs show completed feature-enabled Clippy runs for the TiKV crate and server selection, and three review passes with zero findings. They do not establish a live TiKV deployment test (`gate-logs/host-tikv.log:2`, `gate-logs/host-tikv.log:213`, `gate-logs/T4-batch-review.log:10`).
- **N/A — T4-contribution.** The gate deliberately found the contribution artifacts not yet drafted; its substantive audit is owed at publish. This is neither a failed check nor a human-clearance item (`gate-logs/T4-contribution.log:10`).
- **Pending — C5-mutants.** The broader mutation survey is scheduled for the settled round and has no current result or log. No clean-survivor claim is made; C5 above rests on the independently executed, brief-required absence-precondition negation (`check-gates.json:69`, `reviewer-negation.log:16`).

The tracked deferrals remain settled: seeded bucket-race DST belongs to #1226, request-body deadlines to #1191, and ACL/ownership-header handling to #513. They are not re-raised as patch defects (`crates/server/src/lib.rs:837`, `crates/gateway-s3/src/bucket.rs:328`, `crates/gateway-s3/src/bucket.rs:333`, `crates/gateway-s3/src/bucket.rs:411`). The brief names no external dependency, and the specified in-process redb topology was actually exercised, including a demonstrated race failure when its protection was removed. No `INTEGRATION.md` was present in the supplied target.

<!-- pdca:leaf-complete -->

### Advisory — adversary

# Adversarial review — #1221 (CreateBucket / HeadBucket), iteration 6

**Bottom line:** I could not break the production fix. I re-ran the evidence and it holds, including the red leg that matters most. Two findings remain: one cheap test gap the builder can close, and one S3-compatibility choice that the brief made and a human should confirm.

## Evidence re-run (not refutations)

- `crates/server/tests/s3_bucket_create_head.rs`: green re-run on a scratch copy of `$PDCA_TARGET`. All 14 legs pass, matching `gate-logs/C4-verify.log`. The test goes through the production path: `serve_s3` → `dispatch` → `bucket::create_bucket` → `Gateway::create_container` over redb. It is not a parallel copy of that code.
- `crates/server/src/lib.rs:839`: red leg for (C), reproduced by me. I removed `.require_absent(key.clone())` and only `c_concurrent_creates_with_the_overlap_forced_admit_exactly_one` failed, at `s3_bucket_create_head.rs:866`, with `left: [(200, None), (200, None)]`. The other 13 legs stayed green. So the forced overlap in the `Held` wrapper really does make the race happen, and the precondition is what decides it.
- `gate-logs/C4-verify.log`: the C4 red is weaker than it looks. All 14 reds come from the missing route (`400 InvalidRequest`), so that gate alone proves none of the leg-specific properties. The C5 mutants gate is still `pending`. My hand-applied mutants filled part of that gap, and every one except the `Location` mutant below was killed.

## Findings

- NEEDS-HUMAN [impl] — `crates/gateway-s3/src/bucket.rs:375-377`: no test checks the `Location` header. The runtime doc promises it (`docs/design/architecture/06-runtime-view.md:100`: "exactly one answers `200`, with the bucket's `Location`"). **Mutant that survives (run):** I changed the header name from `location` to `x-adversary-not-location`, and all 14 legs of `s3_bucket_create_head` plus all 135 `wyrd-gateway-s3` lib tests still passed. The trait defaults have the same problem. The `create_container` default (`crates/gateway-core/src/lib.rs:479-484`) exists to be "an explicit refusal, never a silent success", but nothing pins it. The same goes for the `head_container` default (`:490-492`) and the `Unsupported` → `501` arm (`bucket.rs:386-390`); `gate-logs/C4-diff-cov.log` marks all of them MISS. If the default were changed to `Ok(ContainerCreateAnswer::Created)`, every test would still pass, and that is exactly the rubric's *silent success* class. **Fix:** in leg (A), assert `reply.header("location") == Some("/photos")`. Add one `gateway-s3` unit test over a test double that keeps the defaults: `PUT /b` → `501 NotImplemented` and `HEAD /b` → `404`.
- NEEDS-HUMAN [human] — `crates/gateway-s3/src/bucket.rs:380-385`: re-creating a bucket you own answers `409 BucketAlreadyOwnedByYou` in every region, including `us-east-1`. That is Wyrd's default region (`crates/server/src/cli.rs:87`). AWS answers `200 OK` in `us-east-1` for legacy compatibility. **Reproduced:** on a `us-east-1` gateway, a second `PUT /photos` gives `409`. So a script that runs `aws s3 mb s3://photos` on every start (with `set -e`) works against AWS `us-east-1` but fails against a default Wyrd deployment. This is the brief's own choice (leg (B), ADR-0046 decision 4), so it is not a builder defect. But `06-runtime-view.md:100` documents a different deliberate `us-east-1` deviation (an explicit `us-east-1` constraint is served) and says nothing about this one. A human should decide: keep `409` and document the deviation, or match the AWS `us-east-1` behaviour.

## Refutation attempts that failed (the fix held)

- **Concurrency contract:** `crates/traits/src/lib.rs:1460-1474` says `Conflict` means only that a precondition was lost. The only condition in the batch is on the bucket key, so mapping `Conflict` to `AlreadyExists` (`crates/server/src/lib.rs:844`) cannot hide a dropped write. `CommitUnknownResult` propagates as `500` and is tested both applied and not applied.
- **Spelling of the record:** multipart Create and Complete check the record's bytes as read (`crates/core/src/multipart/create.rs:705`, `complete.rs:1926`). They never re-encode it, so the record's exact JSON spelling cannot break them.
- **Edge inputs (scratch probe test, live gateway):**
  - `PUT /photos/` creates `bucket:photos` with `Location: /photos`, and `HEAD /photos/` gives `200`.
  - A DOCTYPE/entity body gives `MalformedXML`.
  - A BOM before the configuration is accepted, which is harmless.
  - A pretty-printed `<LocationConstraint>` value with whitespace inside is refused (`IllegalLocationConstraintException`) and writes no record.
  - `x-amz-bucket-object-lock-enabled: TRUE` gives `501`.
  - `PUT /photos?uploads` gives `400 InvalidArgument` and writes no record.
  - `HEAD /ab` gives `404` with `content-length: 0`.
- **Query allowlist:** I looked for real clients the `x-id`-only allowlist would break. Presigned query auth is not supported at all (`crates/gateway-s3/src/sigv4.rs:20`), and empty query segments are dropped (`routing.rs` `DecodedQuery::decode`).
- **Foreign XML namespace:** a `CreateBucketConfiguration` in a non-S3 namespace is accepted. That is the crate's documented local-name convention (`crates/gateway-s3/src/bulk_delete.rs:326`), not a new leniency.
- **`aws-chunked` length:** the body's decoded length is held to `x-amz-decoded-content-length` (`crates/gateway-s3/src/streaming.rs:415`), so the bytes this verb now parses cannot be shorter or longer than declared.
- **Naming rules:** the gateway's rules (`bucket.rs:75-110`) match the validator's test-side copy (`crates/validate/tests/smoke_loopback.rs:1370-1395`) token for token, `-an` included.
- **Validate migration:** no assertion was weakened. The no-body HEAD-row checks moved to `CHECKED`'s `HeadBucket` row (`capability_matrix.rs`, `no_body_row`). The two retired smoke tests are deleted, not rewritten to pass vacuously. `gate-logs/C4-ci.log` shows `capability_matrix`, `s3_client_smoke_verbs`, `smoke_loopback` and the new test all ran under `xtask ci: all checks passed`.
- **Already settled:** I did not re-raise the deferred items: seeded Tier-0 DST (`// deferred: #1226`, `crates/server/src/lib.rs`), the body-read deadline (`// deferred: #1191`, `bucket.rs:333`), and ACL / ownership headers (`// deferred: #513`, `bucket.rs:328`, `:411`).

<!-- pdca:leaf-complete -->

### Advisory — code-review

No findings on either advisory lens: introduced correctness bugs or actionable reuse, simplification, and efficiency improvements.

Reviewed the diff against the read-only target source and frozen gate evidence, respecting the stated scope and recorded deferrals. The evidence reports passing CI, 14 integration tests passing with the fix and failing by assertion without it, and 94.8% instrumentable diff coverage. Tests were not rerun.

<!-- pdca:leaf-complete -->

### Advisory — security-review

Assets: metadata/namespace (bucket records) and commit integrity; boundaries: Internet → S3 gateway (L1), gateway → metadata store (§14.1–§14.2).

- No new security findings or identified weakening of a defence. SigV4 still precedes routing (`crates/gateway-s3/src/dispatch.rs:50`), and CreateBucket checks options and verifies its bounded, complete body before committing (`crates/gateway-s3/src/bucket.rs:264`, `crates/gateway-s3/src/bucket.rs:334`, `crates/gateway-s3/src/multipart.rs:544`; §14.4 Gateway/Tampering, §14.5 External-principal impersonation and Write-path DoS). Creation preserves the immutable record through an atomic absence precondition and propagates storage errors (`crates/server/src/lib.rs:838`; §14.5 Torn write / half-commit observable).
- Abuse-case assertions remain substantive: concurrent creates admit one winner, unknown commit outcomes remain errors, and damaged, truncated, incorrectly signed or oversized bodies leave no bucket record (`crates/server/tests/s3_bucket_create_head.rs:851`, `crates/server/tests/s3_bucket_create_head.rs:901`, `crates/server/tests/s3_bucket_create_head.rs:1318`; §14.6–§14.7). No additional missing abuse-case test identified within the agreed scope. Existing deferrals #513, #1191 and #1226 are not reopened.

Reading-only review of the patch, target threat model, SECURITY.md, relevant ADRs and frozen gate evidence. The supplied C4 log records all 14 bucket integration tests passing; no builds or tests were run for this review. No dependency, CI supply-chain or threat-model wording change is needed for an identified security finding.
<!-- pdca:leaf-complete -->

### Finding triage — shadow mode, does not route (docs/finding-triage.md)

Triage unavailable this round: ModuleNotFoundError: No module named 'anthropic'

## 6. NEEDS-HUMAN — items the human must clear before sign-off
- [x] Validation — fitness-to-purpose — Confirm that this two-verb Alpha slice meets the intended client setup workflow — automated results establish the specified wire/store behavior, while acceptance of the documented compatibility contract remains a product decision; `brief.md:17`, `docs/design/architecture/06-runtime-view.md:100`.
- [x] `crates/gateway-s3/src/bucket.rs:375-377`: no test checks the `Location` header. The runtime doc promises it (`docs/design/architecture/06-runtime-view.md:100`: "exactly one answers `200`, with the bucket's `Location`"). **Mutant that survives (run):** I changed the header name from `location` to `x-adversary-not-location`, and all 14 legs of `s3_bucket_create_head` plus all 135 `wyrd-gateway-s3` lib tests still passed. The trait defaults have the same problem. The `create_container` default (`crates/gateway-core/src/lib.rs:479-484`) exists to be "an explicit refusal, never a silent success", but nothing pins it. The same goes for the `head_container` default (`:490-492`) and the `Unsupported` → `501` arm (`bucket.rs:386-390`); `gate-logs/C4-diff-cov.log` marks all of them MISS. If the default were changed to `Ok(ContainerCreateAnswer::Created)`, every test would still pass, and that is exactly the rubric's *silent success* class. **Fix:** in leg (A), assert `reply.header("location") == Some("/photos")`. Add one `gateway-s3` unit test over a test double that keeps the defaults: `PUT /b` → `501 NotImplemented` and `HEAD /b` → `404`.
- [x] `crates/gateway-s3/src/bucket.rs:380-385`: re-creating a bucket you own answers `409 BucketAlreadyOwnedByYou` in every region, including `us-east-1`. That is Wyrd's default region (`crates/server/src/cli.rs:87`). AWS answers `200 OK` in `us-east-1` for legacy compatibility. **Reproduced:** on a `us-east-1` gateway, a second `PUT /photos` gives `409`. So a script that runs `aws s3 mb s3://photos` on every start (with `set -e`) works against AWS `us-east-1` but fails against a default Wyrd deployment. This is the brief's own choice (leg (B), ADR-0046 decision 4), so it is not a builder defect. But `06-runtime-view.md:100` documents a different deliberate `us-east-1` deviation (an explicit `us-east-1` constraint is served) and says nothing about this one. A human should decide: keep `409` and document the deviation, or match the AWS `us-east-1` behaviour.
- [x] C5 surviving mutants on the bundle diff (cargo mutants --in-diff) NEVER RAN — deferred to the settled round, which did not run on this patch; `pdca run <id>` runs it
- [x] **The positive oracle contradicts the required naming rules.** `brief.md:23-29` requires `PUT /b` to create `bucket:b`, then return an already-owned conflict; `brief.md:30-32` requires too-short names to fail. The explicitly mandated reference validator (`brief.md:88-91`) requires 3–63 bytes at `crates/validate/tests/smoke_loopback.rs:1378`. Thus a conforming implementation cannot pass the literal positive cases, including the create-then-list case at `brief.md:42-43`. Replace the positive fixture consistently with a valid name such as `bucket-test`, including the stored key/name assertions; reserve `b` for the invalid-name case.
- [x] **The concurrency criterion can pass without the promised atomicity.** `brief.md:28-29` asks only for two racing HTTP requests over in-memory redb, while `brief.md:51-53` promises creation under `require_absent`. Redb's `get` and `commit` execute without asynchronous suspension (`crates/metadata-redb/src/lib.rs:200-206`, `:298-324`), so the requests can execute sequentially and a faulty check-then-blind-put implementation can still produce one 200 and one 409. Require a forced overlap at the metadata boundary and an oracle that fails deterministically if the absence precondition is removed; the existing forced-commit wrapper at `crates/core/tests/multipart_create.rs:490-493` provides precedent. Also budget the seeded Tier-0 coverage required for a new concurrent path by target `AGENTS.md:203-205`; the proposed HTTP-only success criterion does not account for it.
- [x] **The matrix update hides a validator-test migration and contradicts the explicit stay-green requirement.** `brief.md:71-74` budgets supported rows and exact-row/count assertions, while `brief.md:89-91` insists that `d_create_bucket_answered_2xx_is_unexpected_support_on_a_forbidden_name` stays green. However, `crates/validate/src/smoke.rs:969-976` skips every probe whose row is no longer `Unsupported`. That test calls the probe helper (`crates/validate/tests/smoke_loopback.rs:3768-3769`), which panics when CreateBucket never reaches the relay (`:3740-3743`). The post-refusal bucket-check test at `:3944-3954` also depends on that probe. Revise the scope to include the affected smoke tests and specify how invalid-name coverage is retained after promoting the capability; changing matrix assertions alone cannot satisfy the brief.
- [x] C1 Spec — Decide whether an omitted location constraint uses the configured region or S3's us-east-1 default—the brief promises empty-body creation, but the choice changes behavior on non-default endpoints (brief.md:25; crates/gateway-s3/src/bucket.rs:200; review-region.log:19).
- [x] `crates/gateway-s3/src/bucket.rs:154-198`: CreateBucket returns 200 and ignores ACL and ownership headers (one of the T4 blockers; my probe confirms it). `x-amz-acl: public-read` → `200`, record written. `x-amz-object-ownership: ObjectWriter` → `200`, record written. The brief puts these headers out of scope, but it names no tracking issue, and the rubric's *Out of scope* rule wants a decline that cites one. It also sits awkwardly next to (F), which refuses Object Lock for the same reason. A human should decide: refuse these headers with `501` like Object Lock, or decline with an issue number.
- [x] `crates/validate/src/smoke.rs:982-989` and `:1036-1075`: the smoke tool's post-CreateBucket safety check is now dead code with no tests. That check (list the probe bucket after a refused create) only runs for a row that is declared unsupported. The only shipped profile is `PROFILES = [PRE_0_1]` (`crates/validate/src/matrix.rs:357`), and that profile no longer declares CreateBucket unsupported, so no run reaches the check. The patch retired its loopback test as the brief asked. The sim's exact-kind set (`crates/validate/src/smoke/sim.rs`, `sent`) now leaves out `ProbeBucket`, so the simulation doesn't exercise it either. The module doc at `smoke.rs:25-36` still describes every run sending a CreateBucket probe. A human should decide: delete the path, or keep it with a test-only profile that still runs it.
- [x] `crates/gateway-s3/src/bucket.rs:216` (only `x-amz-bucket-object-lock-enabled` is checked, `:37`). The create ignores ACL, grant and ownership headers and still answers 200. I reproduced it: `PUT /probeNNN` with `x-amz-acl: public-read`, with `x-amz-grant-full-control: id=abc`, or with `x-amz-object-ownership: ObjectWriter` each gets `200` and writes a record. The client thinks the bucket is public or ObjectWriter-owned, and it is neither. This is the rubric's *silent success* class, and it is 2 of the 4 blocking T4 findings (`gate-logs/T4-batch-review.log`).
- [x] `crates/gateway-s3/src/bucket.rs:71`. T4's other blocking finding is that S3 now reserves the `-an` suffix (account-regional namespaces), so `photos-an` would be created here. I could not check AWS's current list offline. The brief says to follow the validator's copy, `crates/validate/tests/smoke_loopback.rs:1385`, which has the same five suffixes. So the patch follows the brief.
- [x] `crates/gateway-s3/src/bucket.rs:264` together with `:143-144`: on a non-`us-east-1` deployment, three spellings that S3 reads as `us-east-1` get two different answers. **Reproduced** on a gateway configured for `eu-west-1`:
- [x] `crates/gateway-s3/src/bucket.rs:218-303` (CreateBucket) silently drops ACL, grant and object-ownership headers. This is the T4 gate's current blocking finding, and I reproduced it on the patched gateway:
- [x] `crates/gateway-s3/src/bucket.rs:332-351` (HeadBucket) ignores `x-amz-expected-bucket-owner`. This is T4's third blocking item. I reproduced it: `HEAD /acl-public` with `x-amz-expected-bucket-owner: 111122223333` → `200`. The gap is not specific to this diff. No verb anywhere in `crates/gateway-s3/src` reads that header, and the single-owner Alpha deployment has no account id to compare it against. It is a gateway-wide decision, so the rubric's *Out of scope* rule points to a decline with a tracking issue, not a fix to this one verb.
- [x] Low. Smoke's check that a refused CreateBucket created nothing (`crates/validate/src/smoke.rs:982-989`, `:1036-1076`) can no longer run under any shipped profile. `pre-0.1`, the only profile, now marks `CreateBucket` as `supported, not checked`. This diff also removed the only tests that exercised that check:
- [x] C1 Spec — Decide whether explicit `LocationConstraint=us-east-1` must follow the brief's matching-region success rule or AWS's refusal rule — changing the current answer would change acceptance criterion E (`brief.md:41`, `crates/server/tests/s3_bucket_create_head.rs:1038`, `reviewer-probes.log:27`).
- [x] `crates/gateway-s3/src/bucket.rs:288` with `crates/server/tests/s3_bucket_create_head.rs:68,1038-1040`: an explicit `<LocationConstraint>us-east-1</LocationConstraint>` on a `us-east-1` gateway answers `200` (reproduced). Real S3 refuses that body with `400 InvalidLocationConstraint`; this is the other gating T4 finding. But brief leg (E) says literally that "a `LocationConstraint` [naming] the configured region → `200`". The test's configured region is `us-east-1`, so the brief itself pins the lenient answer. This is not the rubric's silent-success class: the client asked for `us-east-1` and got it. A human has to either (a) reject the T4 finding with a recorded reason (the client's request is carried out exactly; this is a compatibility quirk, not a fault), or (b) amend (E) so that only non-`us-east-1` regions may be named explicitly. The builder cannot settle this by iterating, because (b) contradicts the brief as written. The gating T4 row stays red until one of the two is recorded.
- [x] `crates/gateway-s3/src/bucket.rs:288` and `crates/server/tests/s3_bucket_create_head.rs:1038`: The frozen T4 review objects to accepting an explicit `LocationConstraint=us-east-1`, citing AWS's rejection of that value. However, brief criterion (E) requires a constraint matching the configured region to succeed, and this test explicitly pins that behavior with `REGION=us-east-1`. Resolve the compatibility contract: retain and document this deviation, or revise the criterion and tests to require the AWS refusal while using a non-default region for the matching-region success case. Changing only the handler would contradict the current acceptance test.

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
- Follow-up (#1221): test the CreateBucket `Location` header and the gateway trait defaults (`create_container` → 501, `head_container` → 404); Location mutant survives today.
- Follow-up (#1221): smoke post-CreateBucket safety check (`smoke.rs:982-989`, `:1036-1075`) is dead under every shipped profile; delete it or keep it behind a test-only profile, and fix the stale module doc.
- Follow-up (#1221): document that re-creating an owned bucket answers 409 in us-east-1 too (AWS answers 200 there).
