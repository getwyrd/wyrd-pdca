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
- C4 per-fix red->green: this patch's test red pre-fix, green post-fix: pass — run-verify.sh: PASS — red without the fix, green with it (12 test(s) ran red).
- C4 diff coverage: changed lines executed by the patch's tests: pass — diff coverage 93.6% — 334 of 357 instrumentable changed lines executed (floor 80%); 357 of 747 changed lines were instru
- C5 surviving mutants on the bundle diff (cargo mutants --in-diff): pending — deferred to the settled round (rounds = "settled")

## 4. Conformance (Check — stack)
- T1 Structure: none — (no gate configured)
- T2 Shape: none — (no gate configured)
- T3 Runtime: none — (no gate configured)
- T4 batched multi-pass rubric review (3x codex, union, triaged): fail — review-branch: 2 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_1221/review-
- T4 contribution artifacts complete (user-impact opener + tracker id in both): deferred — pr-description.md not drafted yet — the substantive T4 audit of the contribution artifacts runs at publish
- T4 tikv feature compiles (crate + server selection arms): pass —     Finished `dev` profile [unoptimized + debuginfo] target(s) in 14.42s
- T5 Judgment: none — reviewer + human sign-off
- T5 judgment: → see §5.

## 5. Advisory review (artifact-only, decorrelated)
Reviewer ran without build-notes.md. Summary:

CreateBucket and HeadBucket (#1221): the record-backed behavior passes independent red→green verification, but two CreateBucket input cases still need implementation fixes.

| Item | Verdict | Basis |
|------|---------|-------|
| C1 Spec | PASS | The bounded Create/Head slice has falsifiable wire statuses, immutable-record and forced-overlap criteria, consistent with ADR-0046; `brief.md:18`, `docs/design/adr/0046-bucket-model-real-namespace.md:68`. |
| C2 Reproduction (red pre-fix) | PASS | With tracked production changes stashed and the added test retained, all 12 tests compiled and failed by assertion against the old refusal; `reviewer-red.log:381`, `gate-logs/C4-verify.log:15`. |
| C3 Change | PASS | The 17-file change stays within the record, container seam, S3 routing, validator migration and living-doc scope; `brief.md:78`, `crates/gateway-core/src/lib.rs:467`, `docs/design/architecture/06-runtime-view.md:100`. |
| C4 Verification (red→green) | PASS | Restoring the patch gives 12/12 passes on pinned Rust 1.96.0; independent validator and unit runs also pass, while full CI and coverage are supported by frozen logs; `reviewer-pinned-green.log:24`, `reviewer-validator.log:418`, `reviewer-unit.log:336`, `gate-logs/C4-ci.log:5797`. |
| C5 Causal adequacy | NEEDS-HUMAN [impl] | Enforce the default region when location is omitted — an eu-west-1 endpoint currently creates a record for both an empty body and a configuration with no constraint, silently accepting a different region from S3's default; `crates/gateway-s3/src/bucket.rs:264`, `reviewer-region.log:5`. |
| T1 Structure | PASS | Protocol policy stays behind the container seam and concrete storage stays at the composition root; the shared body reader avoids a second payload verifier; `crates/gateway-core/src/lib.rs:462`, `crates/server/src/lib.rs:825`, `crates/gateway-s3/src/multipart.rs:544`. |
| T2 Shape | PASS | The record retains the seeded JSON shape, documents raw-byte preconditions correctly, and the living architecture describes the new API; `crates/core/src/metadata.rs:85`, `crates/core/src/metadata/tests.rs:81`, `docs/design/architecture/06-runtime-view.md:100`. |
| T3 Runtime | PASS | Atomic admission, uncertain-commit errors and body limits have executable coverage; the display timestamp adds no lease/expiry clock, and the body deadline is already deferred to #1191; `crates/server/src/lib.rs:830`, `crates/server/tests/s3_bucket_create_head.rs:898`, `crates/server/tests/s3_bucket_create_head.rs:1235`, `crates/gateway-s3/src/bucket.rs:254`. |
| T4 Contribution | FAIL | The required multi-pass review has two grounded findings still awaiting fixes or recorded disposition; path-based prior-art review found no competing implementation, and contribution-artifact auditing is separately N/A until publish; `gate-logs/T4-batch-review.log:13`, `AGENTS.md:221`, `gate-logs/T4-contribution.log:10`. |
| T5 Judgment | NEEDS-HUMAN [impl] | Reject nonempty malformed XML before admission — Unicode trim currently treats XML-forbidden whitespace as an absent body, so the malformed-body promise is not upheld; add a regression asserting refusal and no record; `crates/gateway-s3/src/bucket.rs:118`, `gate-logs/T4-batch-review.log:13`. |
| Validation — fitness-to-purpose | NEEDS-HUMAN | Decide whether this two-verb Alpha slice meets the intended bucket-setup workflow while ListBuckets, deletion and object-existence enforcement remain separate issues — passing automated checks cannot make that product decision; `brief.md:118`, `docs/design/adr/0046-bucket-model-real-namespace.md:33`. |

The outstanding implementation findings are narrow; the atomic record-creation mechanism fixes the original missing-operation cause.

1. **Omitted location bypasses regional validation.** `location_constraint` returns `None` for an empty body and `<CreateBucketConfiguration/>`, and `create_bucket` accepts that unconditionally (`crates/gateway-s3/src/bucket.rs:116`, `crates/gateway-s3/src/bucket.rs:264`). A supplemental test compiled against the patched libraries and drove the real in-process server on `eu-west-1`: both cases answered `200`, no error code, and left a bucket record (`reviewer-region.log:2`, `reviewer-region.log:5`). S3 defines an omitted region as `us-east-1`; normalize omission before comparing with the endpoint, then cover both forms on default and non-default endpoints. [AWS CreateBucket request-body contract](https://docs.aws.amazon.com/AmazonS3/latest/API/API_CreateBucket.html).
2. **The empty-body shortcut accepts malformed nonempty input.** By source inspection, `text.trim().is_empty()` returns before `roxmltree::Document::parse`, so whitespace recognized by Rust but forbidden by XML 1.0 bypasses XML validation (`crates/gateway-s3/src/bucket.rs:118`). The frozen review names U+000B as one such case (`gate-logs/T4-batch-review.log:13`); that log contains a finding, not an executable test trace. Restrict the optional-body shortcut to the explicitly intended empty-body policy and require malformed nonempty input to return `400 MalformedXML` without a record. This finding is independently source-grounded; no separate malformed-whitespace wire test was run here.

Independent verification used the disposable target, whose local base commit describes original base `66b3c837d4964255798df6f5ade654bb1477eeaf`. The patch reverse-check succeeds after restoration; there is no stale-source caveat. Source citations above are relative to `$PDCA_TARGET`; evidence logs are in this review directory. No production fix was edited.

- **Red→green:** `git stash push` retained the added test while reverting tracked changes; all 12 tests failed by assertion, then `git stash pop` restored successfully (`reviewer-red.log:384`, `reviewer-red.log:413`). The pinned-toolchain green run passed all 12 (`reviewer-pinned-green.log:24`). Initial and restored runs on installed Rust 1.96.1 also passed; the quoted red→green comparison uses Rust 1.96.0 on both sides.
- **Concurrency oracle:** the shipped forced-overlap test passes. In a scratch copy of its store adapter, removing only the bucket absence precondition before forwarding to real redb makes the unchanged assertion fail with two `200` answers (`reviewer-negation.log:1`, `reviewer-negation.log:8`). This checks the oracle by negating the batch at the test boundary; it is not a claim that production source was mutated.
- **Validator and unit suites:** `cargo test --offline --locked -p wyrd-validate --tests` passed 310 tests across 11 test binaries; `cargo test --offline --locked -p wyrd-core -p wyrd-gateway-s3 --lib` passed 97 and 134 tests respectively (`reviewer-validator.log:418`, `reviewer-unit.log:194`, `reviewer-unit.log:334`).
- **Scanners:** formatting, documentation lint, typos, statics, blackbox dependency isolation and cargo-machete passed (`reviewer-fmt.log`, `reviewer-docs.log:1`, `reviewer-scanners.log:1`). The first offline cargo-deny attempt lacked its local advisory database, a host-state failure (`reviewer-scanners.log:19`). Fetching the database into review scratch and checking out the exact frozen CI pin `40f5be6fb12ed93fc591bf4ab23b7d793b3f2239` made the scan pass; the only policy-file alteration was the database directory (`reviewer-deny.log`).

The remaining frozen gate evidence has the following disposition; instance-root wrappers were not invoked from the target checkout.

- **C4-ci — PASS from the captured run:** the log records lint/render, guards, formatting, clippy, build, tests, dependency checks, conformance and DST, ending with all checks passed (`gate-logs/C4-ci.log:11`, `gate-logs/C4-ci.log:5076`, `gate-logs/C4-ci.log:5797`). This is not a claim of a second full `cargo xtask ci` run.
- **C4-verify — PASS, independently corroborated:** the captured run records 12 green and 12 assertion-red tests (`gate-logs/C4-verify.log:14`, `gate-logs/C4-verify.log:133`).
- **C4-diff-cov — PASS from the captured run:** 334/357 instrumentable changed lines executed, 93.6%, with 390 changed lines unscored; existing suites contribute to the measurement (`gate-logs/C4-diff-cov.log:10`, `gate-logs/C4-diff-cov.log:1555`). Coverage was not remeasured.
- **host-tikv — PASS from the captured run:** both feature-enabled clippy commands complete; this establishes compilation, not a live TiKV service exercise (`gate-logs/host-tikv.log:2`, `gate-logs/host-tikv.log:213`). The brief requires the real in-memory redb topology, which the independent tests exercised; it lists no external dependency (`brief.md:124`).
- **T4-batch-review — FAIL:** its two findings ground in the current target; the region finding also has independent runtime evidence above (`gate-logs/T4-batch-review.log:13`).
- **T4-contribution — N/A:** `pr-description.md` is absent by design at Check, and the substantive audit is owed at publish (`gate-logs/T4-contribution.log:10`). No human clearance is needed for this deferral.
- **C5-mutants — N/A this round:** the row is pending for the settled round, not an executed green result (`check-gates.json`).

Prior-art review ran by all 17 affected paths against merged history at the original base (181 distinct commits), and compared every affected path with the changed files of all 25 closed, unmerged PRs returned by the paginated repository API. Only [PR #647](https://github.com/getwyrd/wyrd/pull/647) overlaps, through segmented chunk-map work; its diff supplies no CreateBucket/HeadBucket implementation. The merged listing and multipart precedents agree with the narrow container seam and validator migration. Evidence is retained in `reviewer-priorart-history.json`, `reviewer-priorart-rejected.json` and `reviewer-priorart-647.diff`. The supplied brief's topic-only prior-art claim was not treated as sufficient by itself.

The standing rubric's tracked deferrals remain settled: seeded bucket-race DST belongs to #1226 (`crates/server/src/lib.rs:837`), and request-body deadlines to #1191 (`crates/gateway-s3/src/bucket.rs:254`). The capability-probe smell-test does not identify a load-time capability workaround: these checks validate request inputs. No `INTEGRATION.md` was present under the supplied target. This report is advisory; it does not gate acceptance.

<!-- pdca:leaf-complete -->

### Advisory — adversary

# Adversarial review — #1221 CreateBucket / HeadBucket (iteration 3)

**Evidence re-run (not a finding).** I re-ran the evidence in a scratch copy of `$PDCA_TARGET` (since deleted). As shipped, `s3_bucket_create_head` passes 12/12. It drives the production path: `serve_s3` over the real `Gateway`, on redb in memory. Then I deleted `.require_absent(key.clone())` at `crates/server/src/lib.rs:839`. Only leg (C) went red, with `left: [(200, None), (200, None)]` against `right: [(200, None), (409, Some("BucketAlreadyOwnedByYou"))]`. The base red in `gate-logs/C4-verify.log` is real too: all 12 legs fail by assertion on `400 InvalidRequest`, not by a build error. The red→green claim holds, and the forced overlap is what proves the race.

## Findings

- NEEDS-HUMAN [impl] — `crates/gateway-s3/src/bucket.rs:118` **and** `:129`: a body that is not XML creates a bucket. Rust's `str::trim()` strips every Unicode whitespace character, but XML whitespace is only space, tab, CR and LF. **Reproduced end to end:** `PUT /photos` whose body is one U+00A0 (no-break space) answers `200` and writes `bucket:…`, while the body `hello` answers `400 MalformedXML`. A unit probe of `location_constraint` gives `Ok(None)` for bodies of U+000B, U+0085, U+00A0 and U+2028. T4 named only `:118`, but the same `trim()` guards text children at `:129`: `<CreateBucketConfiguration>\u{A0}</CreateBucketConfiguration>` also gives `Ok(None)`, and the comment there says non-whitespace text is malformed. Fixing only `:118` leaves this second case open. Fix: test for XML whitespace (`' ' | '\t' | '\r' | '\n'`) at both sites. Add a leg: an NBSP-only body → `400 MalformedXML`, no record.
- NEEDS-HUMAN [human] — `crates/gateway-s3/src/bucket.rs:264` together with `:143-144`: on a non-`us-east-1` deployment, three spellings that S3 reads as `us-east-1` get two different answers. **Reproduced** on a gateway configured for `eu-west-1`:
  - empty body → `200`
  - `<CreateBucketConfiguration/>` → `200`
  - `<CreateBucketConfiguration><LocationConstraint/></CreateBucketConfiguration>` → `400 IllegalLocationConstraintException`

  AWS regional endpoints refuse all three. A lenient single-region gateway would accept all three. The brief's leg (E) only covers bodies that name a region, so which way to go is a compatibility decision, not a build slip. Whichever way is chosen, the new paragraph at `docs/design/architecture/06-runtime-view.md:100` ("must be empty or a `CreateBucketConfiguration` whose `LocationConstraint` names the gateway's configured region") must also say what a configuration with no `LocationConstraint` does. Today it is accepted in any region, and the doc doesn't mention it.
- (Informational, no action needed) `crates/gateway-s3/src/bucket.rs:131-132` and `:135`: no test runs these lines (the `C4-diff-cov` log marks them MISS). They handle whitespace between elements (a pretty-printed configuration) and a comment child. I probed the pretty-printed case and it parses correctly (`Ok(Some("eu-west-1"))`), so this is a coverage gap, not a bug. The same goes for `:245-249`: the `400 InvalidArgument` answer for an Object Lock value other than `true`/`false` has a unit test for the helper only, not for the response.

## Refutations I tried that failed

- **Percent-encoded names.** The name is decoded at `crates/gateway-s3/src/dispatch.rs:108` before the naming check at `bucket.rs:224`. `/pho%2Ftos` decodes to `pho/tos` and is refused. An uppercase name, however it is spelled, is refused too.
- **Query keys that sneak past the allowlist.** `key_outside` (`crates/gateway-s3/src/routing.rs:108`) works on decoded keys, so `%61bac` is refused and `x%2Did` is allowed, as SigV4 signs them. Denylisted keys still get `501` from the classifier first.
- **A race inside the test's own overlap barrier** (the iteration-1 finding). The fix holds: `crates/server/tests/s3_bucket_create_head.rs:186` publishes the count while holding the lock, so the count only grows.
- **A truncated response passing the test's parser** (the iteration-1 finding). The fix holds: `parse_response` (`:652`) requires `Content-Length` to equal the bytes received, and `decode_chunked` (`:729`) checks every chunk delimiter and the final CRLF.
- **A `CommitUnknownResult` reported as `409`.** `crates/server/src/lib.rs:841` passes the error up with `?`. The test at `:898` covers both the applied and not-applied cases (`500`, and then HEAD agrees with the record), plus a failed read.
- **Weakened validator assertions.** I found none. The kind-coverage assertion beside `crates/validate/src/smoke/sim.rs:929` now checks the exact set of request kinds instead of a count of 10, which is stricter. The no-body-row tests moved to the `CHECKED` profile rather than being deleted. The two retired smoke tests are the ones the brief named.
- **A production gateway falling back to the trait defaults** (`crates/gateway-core/src/lib.rs:479-493`). Only test doubles use the defaults. The one production implementation (`crates/server/src/lib.rs:809`) overrides both `create_container` and `head_container`.

<!-- pdca:leaf-complete -->

### Advisory — code-review

- NEEDS-HUMAN [impl] — `crates/gateway-s3/src/bucket.rs:118`: The empty-body shortcut uses Unicode-wide `trim()`, so some nonempty bodies containing characters forbidden by XML bypass XML parsing and reach bucket creation. This contradicts the promised `400 MalformedXML` refusal and no-write behavior. Restrict the shortcut to the intended empty-body policy and validate all other input. Add a regression asserting `MalformedXML` and no bucket record. The frozen T4 finding is confirmed by this control flow.

- NEEDS-HUMAN [impl] — `crates/gateway-s3/src/bucket.rs:264`: `Ok(None)` skips the region comparison entirely, so an empty body or configuration omitting `LocationConstraint` creates successfully on a non-default regional endpoint. The S3 omission rule documented in the frozen T4 evidence defaults to `us-east-1`; this currently behaves differently from an empty `LocationConstraint`, which the parser normalizes to that region. Normalize omission before comparing with the configured region, and cover both omitted forms on a non-default endpoint with `400 IllegalLocationConstraintException` and no record written.

No additional actionable reuse, simplification, or efficiency findings.

<!-- pdca:leaf-complete -->

### Advisory — security-review

Assets: metadata/namespace and commit-point integrity (§14.1); boundaries: Internet → S3 gateway (L1) → metadata/commit authority (§14.2).

No security findings. No weakening of the modelled defences or adverse security effect was identified in this diff.

Authentication still precedes routing (`crates/gateway-s3/src/dispatch.rs:50`; §14.5 External-principal impersonation). CreateBucket validates names and query keys, refuses Object Lock, and bounds and verifies the body before writing (`crates/gateway-s3/src/bucket.rs:216`, `crates/gateway-s3/src/bucket.rs:258`; §14.4 Gateway/Tampering and Denial of service). Creation preserves the atomic `require_absent` fence and propagates uncertain outcomes (`crates/server/src/lib.rs:838`; §14.5 Torn write / half-commit observable).

Abuse cases assert that damaged, incomplete or oversized bodies create no record (`crates/server/tests/s3_bucket_create_head.rs:1235`; §14.6). Concurrent creation and uncertain commits are also covered (`crates/server/tests/s3_bucket_create_head.rs:848`, `crates/server/tests/s3_bucket_create_head.rs:898`; §14.7 Torn write / atomicity). Existing deferrals #1191 and #1226 remain settled.

Reading-only review; no builds or tests run. Frozen C4 evidence reports all 12 new integration tests passing. The two frozen T4 XML/region conformance findings establish no additional security-defence weakening.
<!-- pdca:leaf-complete -->

### Finding triage — shadow mode, does not route (docs/finding-triage.md)

Triage unavailable this round: ModuleNotFoundError: No module named 'anthropic'

## 6. NEEDS-HUMAN — items the human must clear before sign-off
- [ ] C5 Causal adequacy — Enforce the default region when location is omitted — an eu-west-1 endpoint currently creates a record for both an empty body and a configuration with no constraint, silently accepting a different region from S3's default; `crates/gateway-s3/src/bucket.rs:264`, `reviewer-region.log:5`.
- [ ] T5 Judgment — Reject nonempty malformed XML before admission — Unicode trim currently treats XML-forbidden whitespace as an absent body, so the malformed-body promise is not upheld; add a regression asserting refusal and no record; `crates/gateway-s3/src/bucket.rs:118`, `gate-logs/T4-batch-review.log:13`.
- [ ] Validation — fitness-to-purpose — Decide whether this two-verb Alpha slice meets the intended bucket-setup workflow while ListBuckets, deletion and object-existence enforcement remain separate issues — passing automated checks cannot make that product decision; `brief.md:118`, `docs/design/adr/0046-bucket-model-real-namespace.md:33`.
- [ ] `crates/gateway-s3/src/bucket.rs:118` **and** `:129`: a body that is not XML creates a bucket. Rust's `str::trim()` strips every Unicode whitespace character, but XML whitespace is only space, tab, CR and LF. **Reproduced end to end:** `PUT /photos` whose body is one U+00A0 (no-break space) answers `200` and writes `bucket:…`, while the body `hello` answers `400 MalformedXML`. A unit probe of `location_constraint` gives `Ok(None)` for bodies of U+000B, U+0085, U+00A0 and U+2028. T4 named only `:118`, but the same `trim()` guards text children at `:129`: `<CreateBucketConfiguration>\u{A0}</CreateBucketConfiguration>` also gives `Ok(None)`, and the comment there says non-whitespace text is malformed. Fixing only `:118` leaves this second case open. Fix: test for XML whitespace (`' ' | '\t' | '\r' | '\n'`) at both sites. Add a leg: an NBSP-only body → `400 MalformedXML`, no record.
- [ ] `crates/gateway-s3/src/bucket.rs:264` together with `:143-144`: on a non-`us-east-1` deployment, three spellings that S3 reads as `us-east-1` get two different answers. **Reproduced** on a gateway configured for `eu-west-1`:
- [ ] `crates/gateway-s3/src/bucket.rs:118`: The empty-body shortcut uses Unicode-wide `trim()`, so some nonempty bodies containing characters forbidden by XML bypass XML parsing and reach bucket creation. This contradicts the promised `400 MalformedXML` refusal and no-write behavior. Restrict the shortcut to the intended empty-body policy and validate all other input. Add a regression asserting `MalformedXML` and no bucket record. The frozen T4 finding is confirmed by this control flow.
- [ ] `crates/gateway-s3/src/bucket.rs:264`: `Ok(None)` skips the region comparison entirely, so an empty body or configuration omitting `LocationConstraint` creates successfully on a non-default regional endpoint. The S3 omission rule documented in the frozen T4 evidence defaults to `us-east-1`; this currently behaves differently from an empty `LocationConstraint`, which the parser normalizes to that region. Normalize omission before comparing with the configured region, and cover both omitted forms on a non-default endpoint with `400 IllegalLocationConstraintException` and no record written.
- [ ] C5 surviving mutants on the bundle diff (cargo mutants --in-diff) NEVER RAN — deferred to the settled round, which did not run on this patch; `pdca run <id>` runs it
- [ ] T4 batched multi-pass rubric review (3x codex, union, triaged) FAILED (gating) — review-branch: 2 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_1221/review-
- [ ] **The positive oracle contradicts the required naming rules.** `brief.md:23-29` requires `PUT /b` to create `bucket:b`, then return an already-owned conflict; `brief.md:30-32` requires too-short names to fail. The explicitly mandated reference validator (`brief.md:88-91`) requires 3–63 bytes at `crates/validate/tests/smoke_loopback.rs:1378`. Thus a conforming implementation cannot pass the literal positive cases, including the create-then-list case at `brief.md:42-43`. Replace the positive fixture consistently with a valid name such as `bucket-test`, including the stored key/name assertions; reserve `b` for the invalid-name case.
- [ ] **The concurrency criterion can pass without the promised atomicity.** `brief.md:28-29` asks only for two racing HTTP requests over in-memory redb, while `brief.md:51-53` promises creation under `require_absent`. Redb's `get` and `commit` execute without asynchronous suspension (`crates/metadata-redb/src/lib.rs:200-206`, `:298-324`), so the requests can execute sequentially and a faulty check-then-blind-put implementation can still produce one 200 and one 409. Require a forced overlap at the metadata boundary and an oracle that fails deterministically if the absence precondition is removed; the existing forced-commit wrapper at `crates/core/tests/multipart_create.rs:490-493` provides precedent. Also budget the seeded Tier-0 coverage required for a new concurrent path by target `AGENTS.md:203-205`; the proposed HTTP-only success criterion does not account for it.
- [ ] **The matrix update hides a validator-test migration and contradicts the explicit stay-green requirement.** `brief.md:71-74` budgets supported rows and exact-row/count assertions, while `brief.md:89-91` insists that `d_create_bucket_answered_2xx_is_unexpected_support_on_a_forbidden_name` stays green. However, `crates/validate/src/smoke.rs:969-976` skips every probe whose row is no longer `Unsupported`. That test calls the probe helper (`crates/validate/tests/smoke_loopback.rs:3768-3769`), which panics when CreateBucket never reaches the relay (`:3740-3743`). The post-refusal bucket-check test at `:3944-3954` also depends on that probe. Revise the scope to include the affected smoke tests and specify how invalid-name coverage is retained after promoting the capability; changing matrix assertions alone cannot satisfy the brief.
- [ ] C1 Spec — Decide whether an omitted location constraint uses the configured region or S3's us-east-1 default—the brief promises empty-body creation, but the choice changes behavior on non-default endpoints (brief.md:25; crates/gateway-s3/src/bucket.rs:200; review-region.log:19).
- [ ] `crates/gateway-s3/src/bucket.rs:154-198`: CreateBucket returns 200 and ignores ACL and ownership headers (one of the T4 blockers; my probe confirms it). `x-amz-acl: public-read` → `200`, record written. `x-amz-object-ownership: ObjectWriter` → `200`, record written. The brief puts these headers out of scope, but it names no tracking issue, and the rubric's *Out of scope* rule wants a decline that cites one. It also sits awkwardly next to (F), which refuses Object Lock for the same reason. A human should decide: refuse these headers with `501` like Object Lock, or decline with an issue number.
- [ ] `crates/validate/src/smoke.rs:982-989` and `:1036-1075`: the smoke tool's post-CreateBucket safety check is now dead code with no tests. That check (list the probe bucket after a refused create) only runs for a row that is declared unsupported. The only shipped profile is `PROFILES = [PRE_0_1]` (`crates/validate/src/matrix.rs:357`), and that profile no longer declares CreateBucket unsupported, so no run reaches the check. The patch retired its loopback test as the brief asked. The sim's exact-kind set (`crates/validate/src/smoke/sim.rs`, `sent`) now leaves out `ProbeBucket`, so the simulation doesn't exercise it either. The module doc at `smoke.rs:25-36` still describes every run sending a CreateBucket probe. A human should decide: delete the path, or keep it with a test-only profile that still runs it.
- [ ] `crates/gateway-s3/src/bucket.rs:216` (only `x-amz-bucket-object-lock-enabled` is checked, `:37`). The create ignores ACL, grant and ownership headers and still answers 200. I reproduced it: `PUT /probeNNN` with `x-amz-acl: public-read`, with `x-amz-grant-full-control: id=abc`, or with `x-amz-object-ownership: ObjectWriter` each gets `200` and writes a record. The client thinks the bucket is public or ObjectWriter-owned, and it is neither. This is the rubric's *silent success* class, and it is 2 of the 4 blocking T4 findings (`gate-logs/T4-batch-review.log`).
- [ ] `crates/gateway-s3/src/bucket.rs:71`. T4's other blocking finding is that S3 now reserves the `-an` suffix (account-regional namespaces), so `photos-an` would be created here. I could not check AWS's current list offline. The brief says to follow the validator's copy, `crates/validate/tests/smoke_loopback.rs:1385`, which has the same five suffixes. So the patch follows the brief.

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
- Iteration delta (if iterating): Auto-iterate (round 3): rebuilding for the implementation-level findings — C5 Causal adequacy — Enforce the default region when location is omitted — an eu-west-1 endpoint currently creates a record for both an empty body and a configuration with no constraint, silently accepting a different region from S3's default; `crates/gateway-s3/src/bucket.rs:264`, `reviewer-region.log:5`.; T5 Judgment — Reject nonempty malformed XML before admission — Unicode trim currently treats XML-forbidden whitespace as an absent body, so the malformed-body promise is not upheld; add a regression asserting refusal and no record; `crates/gateway-s3/src/bucket.rs:118`, `gate-logs/T4-batch-review.log:13`.; `crates/gateway-s3/src/bucket.rs:118` **and** `:129`: a body that is not XML creates a bucket. Rust's `str::trim()` strips every Unicode whitespace character, but XML whitespace is only space, tab, CR and LF. **Reproduced end to end:** `PUT /photos` whose body is one U+00A0 (no-break space) answers `200` and writes `bucket:…`, while the body `hello` answers `400 MalformedXML`. A unit probe of `location_constraint` gives `Ok(None)` for bodies of U+000B, U+0085, U+00A0 and U+2028. T4 named only `:118`, but the same `trim()` guards text children at `:129`: `<CreateBucketConfiguration>\u{A0}</CreateBucketConfiguration>` also gives `Ok(None)`, and the comment there says non-whitespace text is malformed. Fixing only `:118` leaves this second case open. Fix: test for XML whitespace (`' ' | '\t' | '\r' | '\n'`) at both sites. Add a leg: an NBSP-only body → `400 MalformedXML`, no record.; `crates/gateway-s3/src/bucket.rs:118`: The empty-body shortcut uses Unicode-wide `trim()`, so some nonempty bodies containing characters forbidden by XML bypass XML parsing and reach bucket creation. This contradicts the promised `400 MalformedXML` refusal and no-write behavior. Restrict the shortcut to the intended empty-body policy and validate all other input. Add a regression asserting `MalformedXML` and no bucket record. The frozen T4 finding is confirmed by this control flow.; `crates/gateway-s3/src/bucket.rs:264`: `Ok(None)` skips the region comparison entirely, so an empty body or configuration omitting `LocationConstraint` creates successfully on a non-default regional endpoint. The S3 omission rule documented in the frozen T4 evidence defaults to `us-east-1`; this currently behaves differently from an empty `LocationConstraint`, which the parser normalizes to that region. Normalize omission before comparing with the configured region, and cover both omitted forms on a non-default endpoint with `400 IllegalLocationConstraintException` and no record written.; T4 batched multi-pass rubric review (3x codex, union, triaged) FAILED (gating) — review-branch: 2 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_1221/review-. Deferred, not addressed here: 4 finding(s) that need human judgment, held in deferred-findings.json for the human at handover — not build work
- By / date: auto-iterate / 2026-12-13

## 10. Act candidates (hints for the next Act review)
- Plan advisory: 3 finding(s); brief revised: yes (plan-advisory-*.md)
- (empty is the common case)
