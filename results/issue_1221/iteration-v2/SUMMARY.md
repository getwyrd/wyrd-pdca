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
- C4 per-fix red->green: this patch's test red pre-fix, green post-fix: pass — run-verify.sh: PASS — red without the fix, green with it (11 test(s) ran red).
- C4 diff coverage: changed lines executed by the patch's tests: pass — diff coverage 92.6% — 315 of 340 instrumentable changed lines executed (floor 80%); 340 of 711 changed lines were instru
- C5 surviving mutants on the bundle diff (cargo mutants --in-diff): pending — deferred to the settled round (rounds = "settled")

## 4. Conformance (Check — stack)
- T1 Structure: none — (no gate configured)
- T2 Shape: none — (no gate configured)
- T3 Runtime: none — (no gate configured)
- T4 batched multi-pass rubric review (3x codex, union, triaged): fail — review-branch: 4 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_1221/review-
- T4 contribution artifacts complete (user-impact opener + tracker id in both): deferred — pr-description.md not drafted yet — the substantive T4 audit of the contribution artifacts runs at publish
- T4 tikv feature compiles (crate + server selection arms): pass —     Finished `dev` profile [unoptimized + debuginfo] target(s) in 14.34s
- T5 Judgment: none — reviewer + human sign-off
- T5 judgment: → see §5.

## 5. Advisory review (artifact-only, decorrelated)
Reviewer ran without build-notes.md. Summary:

Implement S3 CreateBucket and HeadBucket over immutable bucket records (#1221): the main behavior is verified, but one reserved-name defect remains.

| Item | Verdict | Basis |
|------|---------|-------|
| C1 Spec | PASS | The brief defines falsifiable status/code, persistence, forced-concurrency, and validator outcomes for the Alpha bucket workflow; ACL/ownership work is explicitly excluded (`brief.md:18`, `brief.md:118`). |
| C2 Reproduction (red pre-fix) | PASS | Independently stashing production changes while retaining the new test produced 11 assertion failures, including the original `400 InvalidRequest`, with no compilation failure (`review-rerun.log:282`, `review-rerun.log:374`). |
| C3 Change | PASS | The change stays within the requested bucket operations, record, companion seam, validator migration, and living architecture documentation (`crates/gateway-s3/src/dispatch.rs:154`, `crates/validate/src/matrix.rs:332`, `docs/design/architecture/06-runtime-view.md:99`). |
| C4 Verification (red→green) | PASS | Restoring the patch independently produced 11/11 passing tests; frozen CI is green, while the local full-CI attempt has a synthetic-checkout advisory-pin caveat, not a bucket-code failure (`review-rerun.log:430`, `gate-logs/C4-ci.log:5796`, `review-checks.log:4455`). |
| C5 Causal adequacy | PASS | The absent-record precondition addresses the missing namespace writer and competing creates directly; dropping the forwarded precondition makes the race oracle reject two `200` answers, and no optional-capability probe masks the cause (`crates/server/src/lib.rs:825`, `review-probes.log:27`). |
| T1 Structure | PASS | Container semantics remain on the narrow gateway seam and concrete metadata access stays in the composition root, preserving dependency direction (`crates/gateway-core/src/lib.rs:462`, `crates/server/src/lib.rs:825`). |
| T2 Shape | PASS | The two-field record preserves the seeded JSON shape, rejects structural extras, and correctly requires original stored bytes for future CAS comparisons (`crates/core/src/metadata.rs:85`, `crates/core/src/metadata/tests.rs:81`). |
| T3 Runtime | PASS | Body admission precedes any create and caps buffered wire data at 4,096 bytes; unknown commit outcomes propagate as errors; the documented body-deadline deferral remains settled under #1191 (`crates/gateway-s3/src/bucket.rs:25`, `crates/gateway-s3/src/bucket.rs:235`, `crates/server/src/lib.rs:841`). |
| T4 Contribution | FAIL | One distinct in-scope batch finding remains independently confirmed; the duplicate ACL/ownership findings exceed this brief, and the contribution-artifact audit is N/A until publish (`gate-logs/T4-batch-review.log:13`, `review-probes.log:4`, `brief.md:119`, `gate-logs/T4-contribution.log:10`). |
| T5 Judgment | NEEDS-HUMAN [impl] | Reject the reserved `-an` suffix and add a no-record regression—`photos-an` currently creates successfully, violating the promised S3 naming contract (`crates/gateway-s3/src/bucket.rs:71`, `review-probes.log:4`). |
| Validation — fitness-to-purpose | NEEDS-HUMAN | Accept the single-owner Alpha contract, including `409` on repeat creation and the configured-region behavior, as sufficient for the intended bucket-setup clients—automated protocol checks do not settle product fitness (`brief.md:28`, `brief.md:41`, `brief.md:118`). |

**One implementation finding: reserved account-regional names are accepted (P2).** The suffix list at `crates/gateway-s3/src/bucket.rs:71` omits `-an`. AWS restricts that suffix to the account regional namespace, whose names also require the account/region form; ordinary `photos-an` is not such a name. See [AWS general-purpose bucket naming rules](https://docs.aws.amazon.com/AmazonS3/latest/userguide/bucketnamingrules.html). An independently compiled scratch copy of the supplied integration harness, linked against the patched production libraries, sent the signed request through `serve_s3` and observed `status=200, record_present=true` (`review-probes.log:4`). The assertion expecting `400 InvalidBucketName` failed. Add the suffix to the production validator and its test-side counterpart (`crates/validate/tests/smoke_loopback.rs:1385`), and assert refusal with no persisted record. The original source files were not edited for this probe.

**The other batch-review concern is outside this slice.** The four reported blocking entries are two duplicated concerns (`gate-logs/T4-batch-review.log:13`). The naming concern above is upheld. The ACL/grant/ownership concern is declined for #1221 because the brief explicitly excludes those headers beyond Object Lock (`brief.md:119`); refer any expansion of that work back to parent #511. This advisory disposition does not change the frozen deterministic gate result.

**The race evidence is discriminating.** The independent red→green run used the supplied test unchanged against the disposable target's pre-fix base (`deceddc`, representing `66b3c837d4964255798df6f5ade654bb1477eeaf`) and restored patch (`review-rerun.log:4`, `review-rerun.log:407`). A separate scratch harness removed the create batch's preconditions immediately before forwarding it to the real redb store; the concurrent leg failed on two successes (`review-probes.log:21`). This verifies that the oracle catches a missing absence fence; it is not a claim that the builder's withheld negation record was inspected. The watch counter is now published while locked (`crates/server/tests/s3_bucket_create_head.rs:151`), response framing is checked (`crates/server/tests/s3_bucket_create_head.rs:604`), and HEAD checks require `Content-Length: 0` (`crates/server/tests/s3_bucket_create_head.rs:1201`).

**The local full-CI limitation belongs to the harness checkout.** `git ls-files -s -- .github/advisory-db` and `git ls-tree HEAD .github/advisory-db` both returned no entry. The unchanged advisory-pin test therefore failed, and the dependency audit could not start (`review-checks.log:4455`, `review-checks.log:4473`; target assertion at `xtask/tests/advisory_db.rs:67`). The patch does not touch that submodule. The frozen original-worktree log shows the exact RustSec pin fetched and all three dependency-wall invocations passing (`gate-logs/C4-ci.log:5082`, `gate-logs/C4-ci.log:5106`, `gate-logs/C4-ci.log:5125`, `gate-logs/C4-ci.log:5128`). No shim, substituted compiler, or live external service was needed for the bucket red→green test; the brief declares no external dependencies (`brief.md:124`).

**Targeted reruns passed.** The affected validator suites passed 30 capability-matrix tests, 58 client smoke-verb tests, and 51 loopback tests (`review-checks.log:5220`, `review-checks.log:5284`, `review-checks.log:5341`). All 134 S3 gateway unit tests passed (`review-checks.log:5505`), as did the bucket-record codec test (`review-checks.log:5573`). The full CI attempt completed with only the two advisory-pin-related failed steps described above (`review-checks.log:5141`); deterministic-simulation checks completed successfully.

**The remaining gate evidence is accounted for.**

- `C4-verify`: PASS, independently reproduced, 11 red → 11 green (`review-rerun.log:374`, `review-rerun.log:430`).
- `C4-diff-cov`: PASS from the frozen wrapper log, 315/340 instrumentable changed lines executed (92.6%); 340/711 changed lines were instrumentable, so this is not coverage of every changed line (`gate-logs/C4-diff-cov.log:1557`). The instance-scoped wrapper is not supplied here.
- `host-tikv`: PASS from captured real compilation of both requested feature selections; no live TiKV service claim is made (`gate-logs/host-tikv.log:2`, `gate-logs/host-tikv.log:213`).
- `T4-contribution`: N/A, because the PR description is drafted after Check and its substantive audit must rerun at publish (`gate-logs/T4-contribution.log:10`).
- `C5-mutants`: pending for the settled round, not reported as a successful scan; the supplied schedule contains no executed mutation-scan evidence (`check-gates.json:69`). The independent targeted negation above is narrower evidence.
- The seeded bucket-create DST deferral to #1226 and body-deadline deferral to #1191 remain settled, not new findings (`crates/server/src/lib.rs:837`, `crates/gateway-s3/src/bucket.rs:239`). No `INTEGRATION.md` was supplied or found under the target.

**Prior art was checked by affected path.** GitHub main-history queries covered all 17 changed paths, supplemented by closed-PR path searches and a CreateBucket search. Changed-file lists for all 26 returned closed, unmerged PRs were intersected with those paths. Only #647 overlapped; its segmented-map work did not implement CreateBucket or HeadBucket. The relevant merged work was bucket listing (#609), bulk delete (#612), and the bucket-model ADR (#593), not these operations. Query descriptions, counts, paths, and overlaps are recorded in `review-prior-art.json:1`.

Source citations above are grounded in the restored `$PDCA_TARGET`; input and evidence citations are relative to this review directory. Reverse application of `patch.diff` passed its dry-run check, and `git diff --check` passed.

<!-- pdca:leaf-complete -->

### Advisory — adversary

# Adversarial review — issue #1221 (s3: CreateBucket and HeadBucket)

I re-ran the proof in a scratch copy of `$PDCA_TARGET` (cargo 1.96, so the toolchain was available) and sent extra requests at the new route. The fix holds against everything I sent. What is left is two scope calls behind the failing T4 gate, plus two small test notes.

## What I tried and could not break

- **The red→green proof is real.** On the base (new test file only, `bucket.rs` removed, server diff reverted), `crates/server/tests/s3_bucket_create_head.rs` builds and all 11 legs fail by assertion. With the patch, all of them pass. This matches `gate-logs/C4-verify.log`. The legs drive the production path (`serve_s3` → `dispatch` → `bucket::create_bucket` → `Gateway::create_container` on redb). Nothing is mocked except the commit-holding store wrapper the brief asks for.
- **Leg (C) catches the defect it exists for.** I removed `.require_absent(key.clone())` at `crates/server/src/lib.rs:839`, and (C) failed with `left: [(200, None), (200, None)]`. I restored it and ran (C) 30 times: 30 passes, no flakes. The counter is now published under the lock (`s3_bucket_create_head.rs:149-155`), which fixes last round's out-of-order publish.
- **Last round's findings are fixed. I re-checked each over the wire:**
  - `PUT /x?metadataJournalTable`, `?abac`, `?session`, `?list-type=2` and `?prefix=a` all get `501` with no record written. `?uploads` gets `400 InvalidArgument`.
  - `<Tags>` gets `501`.
  - `EU` resolves to `eu-west-1`.
  - HEAD 200 and 404 both declare `content-length: 0`.
  - The `UNSIGNED-PAYLOAD` and `aws-chunked` bodies are parsed after de-framing.
- **Other inputs I tried, all handled correctly:**
  - XML bodies wrapped in a CDATA section, with a character entity, with a comment child, or with a byte-order mark plus XML declaration: all `200`.
  - ` us-east-1 ` with spaces around it, and lower-case `eu`: `400 IllegalLocationConstraintException`, no record.
  - Repeated object-lock headers `false` then `true`: `501`, no record.
  - `PUT /pho%74os2` creates `photos2`, and `PUT /slashy/` creates `slashy`.
- **The two naming-rule copies agree.** `crates/gateway-s3/src/bucket.rs:57-74` and `crates/validate/tests/smoke_loopback.rs:1371-1388` are the same rules, as the brief requires.
- **Not raised:**
  - A `CreateBucketConfiguration` root in a foreign XML namespace gets `200`. Namespaces are not checked anywhere else either, and it is harmless.
  - `PUT /b?x-id=PutBucketVersioning` creates the bucket. Real S3 ignores `x-id` too.
  - The pre-existing `now_millis` `unwrap_or(0)` (`crates/server/src/lib.rs:1141`) is old debt, not this diff's.
  - The unbounded body read (#1191) and the seeded Tier-0 DST (#1226, a deterministic simulation test) carry deferral markers, so they are settled.

## Findings

- NEEDS-HUMAN [human] — `crates/gateway-s3/src/bucket.rs:216` (only `x-amz-bucket-object-lock-enabled` is checked, `:37`). The create ignores ACL, grant and ownership headers and still answers 200. I reproduced it: `PUT /probeNNN` with `x-amz-acl: public-read`, with `x-amz-grant-full-control: id=abc`, or with `x-amz-object-ownership: ObjectWriter` each gets `200` and writes a record. The client thinks the bucket is public or ObjectWriter-owned, and it is neither. This is the rubric's *silent success* class, and it is 2 of the 4 blocking T4 findings (`gate-logs/T4-batch-review.log`).
  - **Why this is not a builder defect.** The brief scopes these headers out on purpose ("ACL / policy / ownership headers beyond refusing object lock", `brief.md:119-120`). The project already ignores them on object writes: I reproduced `PUT /photos/k` with `x-amz-acl: public-read` and `x-amz-server-side-encryption: aws:kms` → `200` (`crates/gateway-s3/src/dispatch.rs:219`). Another auto-iteration would either go outside the brief or fail T4 again.
  - **A human has to choose one of two:**
    - (a) Widen the scope. Refuse non-default values with `501`: any `x-amz-grant-*`, `x-amz-acl` other than `private`, and `x-amz-object-ownership` other than `BucketOwnerEnforced`. Keep the defaults accepted so clients that send `x-amz-acl: private` on mkdir still work. Ideally do the same on object PUT.
    - (b) Record a rejection with a tracking issue that covers both CreateBucket and object PUT, so the T4 finding is settled.
- NEEDS-HUMAN [human] — `crates/gateway-s3/src/bucket.rs:71`. T4's other blocking finding is that S3 now reserves the `-an` suffix (account-regional namespaces), so `photos-an` would be created here. I could not check AWS's current list offline. The brief says to follow the validator's copy, `crates/validate/tests/smoke_loopback.rs:1385`, which has the same five suffixes. So the patch follows the brief.
  - **The human call:** which source wins, the brief's pinned copy or AWS's current rules? If AWS wins, add `-an` to both lists in the same change. Changing only the gateway would break the brief's "the two must agree".
  - **Cost:** the fix itself is two lines.
- NEEDS-HUMAN [impl] — `crates/gateway-s3/src/bucket.rs:290` and `crates/server/src/lib.rs:822-824`. No test covers the create commit's error path (`gate-logs/C4-diff-cov.log`, MISS on `bucket.rs:290`). The doc comment claims that an unknown commit outcome (`CommitUnknownResult`) "propagates as the error it is" and is never reported as `Created` or `AlreadyExists` (the rubric's *Transactions* class). Today that is a plain `?`. But a refactor that maps `Err` to `AlreadyExists` (a `409`, which tells the client "nothing happened") would pass every leg.
  - **Fix:** the `Held` wrapper already intercepts every `bucket:` commit (`crates/server/tests/s3_bucket_create_head.rs:173-199`). Add a leg where it returns `Err(CommitUnknownResult)` and assert `500 InternalError` (not 200 or 409). Low severity; worth doing only if the round rebuilds anyway.
- Informational, no action needed: leg (C) rejects a correct create that skips the pre-read. I disabled the `get` at `crates/server/src/lib.rs:827`, leaving `require_absent` alone to decide, which ADR-0046 decision 4 says is enough. (B) still passed. (C) failed after the 10 s `OVERLAP_WAIT` with "the two creates did not both read the record absent" (`s3_bucket_create_head.rs:186-188`). So the test checks the read as well as the property. The brief prescribes the wrapper this way, so this is conforming. Whoever changes the create later should know the failure would be a test artifact.

## On the gate verdict

C4 ci, verify and diff-cov are green, and I confirmed each one myself. The only red gate is T4. Its four findings reduce to the two `[human]` items above, and both rest on a scope line in the brief, not on a builder slip. Neither the brief nor `check-gates.json` makes any claim my checks contradicted.

<!-- pdca:leaf-complete -->

### Advisory — code-review

- NEEDS-HUMAN [impl] — `crates/gateway-s3/src/bucket.rs:71`: The new bucket-name validator omits the reserved `-an` suffix identified in the frozen T4 evidence (`gate-logs/T4-batch-review.log`). Consequently, a name such as `photos-an` passes validation and can be created with `200`, despite belonging to the reserved account-regional namespace. Add the suffix rejection, keep the test-side naming rules aligned, and cover `400 InvalidBucketName` with no bucket record written.

No additional correctness or reuse/simplification/efficiency findings. The ACL/ownership finding in T4 is excluded because the brief explicitly places those headers outside this slice's scope. Validation evidence was read from the frozen gate logs; no gates were rerun.

<!-- pdca:leaf-complete -->

### Advisory — security-review

Assets: metadata/namespace and commit integrity; boundaries: Internet → S3 gateway (L1) → metadata store (§14.1–§14.2).

No security findings within this diff's scope. The patch expands the authenticated bucket API surface; no weakening of the modelled defences was identified.

- Authentication still precedes routing (`crates/gateway-s3/src/dispatch.rs:50`), and CreateBucket validates its query, name, options and bounded, verified body before calling the storage seam (`crates/gateway-s3/src/bucket.rs:198`, `crates/gateway-s3/src/bucket.rs:240`, `crates/gateway-s3/src/multipart.rs:550`). This preserves the relevant checks against §14.4 Gateway/Tampering and §14.5 External-principal impersonation / resource exhaustion.
- Bucket creation uses one atomic `require_absent` commit, preserves existing records and propagates store errors (`crates/server/src/lib.rs:825`, `crates/server/src/lib.rs:838`; §14.5 Torn write / half-commit observable; ADR-0046 decisions 2 and 4). The forced-overlap regression checks one winner and the stored winner's bytes (`crates/server/tests/s3_bucket_create_head.rs:800`; §14.6–§14.7).
- The new body-admission regression asserts refusal and no record for digest mismatch, truncated or malformed framing, invalid chunk signatures and an oversized body, with an exactly-at-cap positive control (`crates/server/tests/s3_bucket_create_head.rs:1098`; §14.4 Gateway/Tampering and §14.6 Abuse-case tests).

The explicit body-deadline deferral to #1191 (`crates/gateway-s3/src/bucket.rs:236`) and seeded-DST deferral to #1226 (`crates/server/src/lib.rs:837`) remain settled under the review protocol. No dependency, feature, build-script or CI-action changes widen the supply chain.

Reading-only review of the target and supplied frozen gate evidence; no builds or tests were run.
<!-- pdca:leaf-complete -->

### Finding triage — shadow mode, does not route (docs/finding-triage.md)

Triage unavailable this round: ModuleNotFoundError: No module named 'anthropic'

## 6. NEEDS-HUMAN — items the human must clear before sign-off
- [ ] T5 Judgment — Reject the reserved `-an` suffix and add a no-record regression—`photos-an` currently creates successfully, violating the promised S3 naming contract (`crates/gateway-s3/src/bucket.rs:71`, `review-probes.log:4`).
- [ ] Validation — fitness-to-purpose — Accept the single-owner Alpha contract, including `409` on repeat creation and the configured-region behavior, as sufficient for the intended bucket-setup clients—automated protocol checks do not settle product fitness (`brief.md:28`, `brief.md:41`, `brief.md:118`).
- [ ] `crates/gateway-s3/src/bucket.rs:216` (only `x-amz-bucket-object-lock-enabled` is checked, `:37`). The create ignores ACL, grant and ownership headers and still answers 200. I reproduced it: `PUT /probeNNN` with `x-amz-acl: public-read`, with `x-amz-grant-full-control: id=abc`, or with `x-amz-object-ownership: ObjectWriter` each gets `200` and writes a record. The client thinks the bucket is public or ObjectWriter-owned, and it is neither. This is the rubric's *silent success* class, and it is 2 of the 4 blocking T4 findings (`gate-logs/T4-batch-review.log`).
- [ ] `crates/gateway-s3/src/bucket.rs:71`. T4's other blocking finding is that S3 now reserves the `-an` suffix (account-regional namespaces), so `photos-an` would be created here. I could not check AWS's current list offline. The brief says to follow the validator's copy, `crates/validate/tests/smoke_loopback.rs:1385`, which has the same five suffixes. So the patch follows the brief.
- [ ] `crates/gateway-s3/src/bucket.rs:290` and `crates/server/src/lib.rs:822-824`. No test covers the create commit's error path (`gate-logs/C4-diff-cov.log`, MISS on `bucket.rs:290`). The doc comment claims that an unknown commit outcome (`CommitUnknownResult`) "propagates as the error it is" and is never reported as `Created` or `AlreadyExists` (the rubric's *Transactions* class). Today that is a plain `?`. But a refactor that maps `Err` to `AlreadyExists` (a `409`, which tells the client "nothing happened") would pass every leg.
- [ ] `crates/gateway-s3/src/bucket.rs:71`: The new bucket-name validator omits the reserved `-an` suffix identified in the frozen T4 evidence (`gate-logs/T4-batch-review.log`). Consequently, a name such as `photos-an` passes validation and can be created with `200`, despite belonging to the reserved account-regional namespace. Add the suffix rejection, keep the test-side naming rules aligned, and cover `400 InvalidBucketName` with no bucket record written.
- [ ] C5 surviving mutants on the bundle diff (cargo mutants --in-diff) NEVER RAN — deferred to the settled round, which did not run on this patch; `pdca run <id>` runs it
- [ ] T4 batched multi-pass rubric review (3x codex, union, triaged) FAILED (gating) — review-branch: 4 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_1221/review-
- [ ] **The positive oracle contradicts the required naming rules.** `brief.md:23-29` requires `PUT /b` to create `bucket:b`, then return an already-owned conflict; `brief.md:30-32` requires too-short names to fail. The explicitly mandated reference validator (`brief.md:88-91`) requires 3–63 bytes at `crates/validate/tests/smoke_loopback.rs:1378`. Thus a conforming implementation cannot pass the literal positive cases, including the create-then-list case at `brief.md:42-43`. Replace the positive fixture consistently with a valid name such as `bucket-test`, including the stored key/name assertions; reserve `b` for the invalid-name case.
- [ ] **The concurrency criterion can pass without the promised atomicity.** `brief.md:28-29` asks only for two racing HTTP requests over in-memory redb, while `brief.md:51-53` promises creation under `require_absent`. Redb's `get` and `commit` execute without asynchronous suspension (`crates/metadata-redb/src/lib.rs:200-206`, `:298-324`), so the requests can execute sequentially and a faulty check-then-blind-put implementation can still produce one 200 and one 409. Require a forced overlap at the metadata boundary and an oracle that fails deterministically if the absence precondition is removed; the existing forced-commit wrapper at `crates/core/tests/multipart_create.rs:490-493` provides precedent. Also budget the seeded Tier-0 coverage required for a new concurrent path by target `AGENTS.md:203-205`; the proposed HTTP-only success criterion does not account for it.
- [ ] **The matrix update hides a validator-test migration and contradicts the explicit stay-green requirement.** `brief.md:71-74` budgets supported rows and exact-row/count assertions, while `brief.md:89-91` insists that `d_create_bucket_answered_2xx_is_unexpected_support_on_a_forbidden_name` stays green. However, `crates/validate/src/smoke.rs:969-976` skips every probe whose row is no longer `Unsupported`. That test calls the probe helper (`crates/validate/tests/smoke_loopback.rs:3768-3769`), which panics when CreateBucket never reaches the relay (`:3740-3743`). The post-refusal bucket-check test at `:3944-3954` also depends on that probe. Revise the scope to include the affected smoke tests and specify how invalid-name coverage is retained after promoting the capability; changing matrix assertions alone cannot satisfy the brief.
- [ ] C1 Spec — Decide whether an omitted location constraint uses the configured region or S3's us-east-1 default—the brief promises empty-body creation, but the choice changes behavior on non-default endpoints (brief.md:25; crates/gateway-s3/src/bucket.rs:200; review-region.log:19).
- [ ] `crates/gateway-s3/src/bucket.rs:154-198`: CreateBucket returns 200 and ignores ACL and ownership headers (one of the T4 blockers; my probe confirms it). `x-amz-acl: public-read` → `200`, record written. `x-amz-object-ownership: ObjectWriter` → `200`, record written. The brief puts these headers out of scope, but it names no tracking issue, and the rubric's *Out of scope* rule wants a decline that cites one. It also sits awkwardly next to (F), which refuses Object Lock for the same reason. A human should decide: refuse these headers with `501` like Object Lock, or decline with an issue number.
- [ ] `crates/validate/src/smoke.rs:982-989` and `:1036-1075`: the smoke tool's post-CreateBucket safety check is now dead code with no tests. That check (list the probe bucket after a refused create) only runs for a row that is declared unsupported. The only shipped profile is `PROFILES = [PRE_0_1]` (`crates/validate/src/matrix.rs:357`), and that profile no longer declares CreateBucket unsupported, so no run reaches the check. The patch retired its loopback test as the brief asked. The sim's exact-kind set (`crates/validate/src/smoke/sim.rs`, `sent`) now leaves out `ProbeBucket`, so the simulation doesn't exercise it either. The module doc at `smoke.rs:25-36` still describes every run sending a CreateBucket probe. A human should decide: delete the path, or keep it with a test-only profile that still runs it.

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
- Iteration delta (if iterating): Auto-iterate (round 2): rebuilding for the implementation-level findings — T5 Judgment — Reject the reserved `-an` suffix and add a no-record regression—`photos-an` currently creates successfully, violating the promised S3 naming contract (`crates/gateway-s3/src/bucket.rs:71`, `review-probes.log:4`).; `crates/gateway-s3/src/bucket.rs:290` and `crates/server/src/lib.rs:822-824`. No test covers the create commit's error path (`gate-logs/C4-diff-cov.log`, MISS on `bucket.rs:290`). The doc comment claims that an unknown commit outcome (`CommitUnknownResult`) "propagates as the error it is" and is never reported as `Created` or `AlreadyExists` (the rubric's *Transactions* class). Today that is a plain `?`. But a refactor that maps `Err` to `AlreadyExists` (a `409`, which tells the client "nothing happened") would pass every leg.; `crates/gateway-s3/src/bucket.rs:71`: The new bucket-name validator omits the reserved `-an` suffix identified in the frozen T4 evidence (`gate-logs/T4-batch-review.log`). Consequently, a name such as `photos-an` passes validation and can be created with `200`, despite belonging to the reserved account-regional namespace. Add the suffix rejection, keep the test-side naming rules aligned, and cover `400 InvalidBucketName` with no bucket record written.; T4 batched multi-pass rubric review (3x codex, union, triaged) FAILED (gating) — review-branch: 4 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_1221/review-. Deferred, not addressed here: 5 finding(s) that need human judgment, held in deferred-findings.json for the human at handover — not build work
- By / date: auto-iterate / 2026-12-13

## 10. Act candidates (hints for the next Act review)
- Plan advisory: 3 finding(s); brief revised: yes (plan-advisory-*.md)
- (empty is the common case)
