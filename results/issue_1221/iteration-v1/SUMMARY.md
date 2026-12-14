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
- C4 per-fix red->green: this patch's test red pre-fix, green post-fix: pass — run-verify.sh: PASS — red without the fix, green with it (8 test(s) ran red).
- C4 diff coverage: changed lines executed by the patch's tests: pass — diff coverage 86.8% — 249 of 287 instrumentable changed lines executed (floor 80%); 287 of 592 changed lines were instru
- C5 surviving mutants on the bundle diff (cargo mutants --in-diff): pending — deferred to the settled round (rounds = "settled")

## 4. Conformance (Check — stack)
- T1 Structure: none — (no gate configured)
- T2 Shape: none — (no gate configured)
- T3 Runtime: none — (no gate configured)
- T4 batched multi-pass rubric review (3x codex, union, triaged): fail — review-branch: 7 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_1221/review-
- T4 contribution artifacts complete (user-impact opener + tracker id in both): deferred — pr-description.md not drafted yet — the substantive T4 audit of the contribution artifacts runs at publish
- T4 tikv feature compiles (crate + server selection arms): pass —     Finished `dev` profile [unoptimized + debuginfo] target(s) in 14.21s
- T5 Judgment: none — reviewer + human sign-off
- T5 judgment: → see §5.

## 5. Advisory review (artifact-only, decorrelated)
Reviewer ran without build-notes.md. Summary:

Review of #1221, S3 CreateBucket and HeadBucket: the required red→green behavior is reproduced, but three builder-fixable concerns and one region-policy decision remain.

| Item | Verdict | Basis |
|------|---------|-------|
| C1 Spec | NEEDS-HUMAN | Decide whether an omitted location constraint uses the configured region or S3's us-east-1 default—the brief promises empty-body creation, but the choice changes behavior on non-default endpoints (brief.md:25; crates/gateway-s3/src/bucket.rs:200; review-region.log:19). |
| C2 Reproduction (red pre-fix) | PASS | All eight new tests fail by assertion with production changes stashed and the test retained, including the original 400 InvalidRequest response; no compilation failure substitutes for reproduction (review-red.log:89; gate-logs/C4-verify.log:15). |
| C3 Change | PASS | The patch stays within the approved Create/Head, immutable-record, validator-migration and documentation scope; the known follow-ups remain assigned (brief.md:78; crates/server/src/lib.rs:837; docs/design/architecture/06-runtime-view.md:100). |
| C4 Verification (red→green) | PASS | Restoring the patch gives eight passes, and 300 additional relevant tests plus formatting, docs, spelling and structural scanners pass independently; complete CI and coverage are supported separately by frozen logs (review-restored-green.log:19; review-validator.log:229; gate-logs/C4-ci.log:5792). |
| C5 Causal adequacy | NEEDS-HUMAN [impl] | Normalize the valid EU location alias before comparing regions—an eu-west-1 deployment rejects a request naming its own region through that alias, despite the record-creation mechanism fixing the original cause (crates/gateway-s3/src/bucket.rs:201; review-region.log:10). |
| T1 Structure | PASS | Protocol vocabulary stays in the S3 projection and metadata composition stays in the server; no new backend dependency crosses the gateway seam (crates/gateway-core/src/lib.rs:465; crates/server/src/lib.rs:825; review-blackbox.log:3). |
| T2 Shape | PASS | The change follows the existing XML/body-validation and metadata patterns and updates the living API description; independent format, spelling and documentation checks pass (crates/gateway-s3/src/bucket.rs:12; crates/gateway-s3/src/multipart.rs:545; docs/design/architecture/06-runtime-view.md:100). |
| T3 Runtime | PASS | The exercised create/head/listing paths preserve the single-writer record invariant with bounded body storage; the existing request-deadline deferral remains settled under #1191 (crates/server/src/lib.rs:839; crates/gateway-s3/src/bucket.rs:24; crates/gateway-s3/src/multipart.rs:325). |
| T4 Contribution | FAIL | Complete disposition of the surviving review findings before publication—the frozen batch is red and the target's definition of done requires findings fixed or explicitly rejected; prior-art inspection is complete and contribution-artifact checks are deferred by design (gate-logs/T4-batch-review.log:13; AGENTS.md:221; gate-logs/T4-contribution.log:10). |
| T5 Judgment | NEEDS-HUMAN [impl] | Repair the regression oracle: unordered counter publication can falsely fail the forced-overlap test, while incomplete HTTP framing checks can falsely pass truncated responses (crates/server/tests/s3_bucket_create_head.rs:136; crates/server/tests/s3_bucket_create_head.rs:425). |
| Validation — fitness-to-purpose | NEEDS-HUMAN | Confirm this first Alpha slice meets the intended client workflow—signed Create/Head and subsequent listing work locally, but product acceptance remains a human decision (brief.md:18; crates/server/tests/s3_bucket_create_head.rs:669; review-restored-green.log:19). |

Source citations above resolve within `$PDCA_TARGET` (`target/`); evidence-file citations resolve in the review directory. The disposable target represents base `66b3c837d4964255798df6f5ade654bb1477eeaf` as local commit `fb3a90d`, with the supplied patch applied. Reverse-application checking succeeds after the stash/pop cycle, and no source edits remain beyond the supplied patch. There is no stale-target or missing-toolchain caveat.

**Three implementation concerns remain.**

- **P2 — A valid location alias is rejected.** With the actual patched CLI serving redb/local storage in `eu-west-1`, a signed create naming `eu-west-1` returned 200, while one naming `EU` returned 400 `IllegalLocationConstraintException` (`review-region.log:1`, `review-region.log:10`). The parser preserves the string and the handler compares it literally (`crates/gateway-s3/src/bucket.rs:108`, `crates/gateway-s3/src/bucket.rs:201`). Normalize the alias and cover it on a non-default configured region. AWS documents `EU` as `eu-west-1` in its [CreateBucketConfiguration reference](https://docs.aws.amazon.com/AmazonS3/latest/API/API_CreateBucketConfiguration.html).
- **P2 — The overlap oracle can time out after both reads occurred.** The counter increments under the mutex, but its publication occurs after unlocking (`crates/server/tests/s3_bucket_create_head.rs:131`). Two workers can publish count 2 and then count 1. A waiting commit then observes 1 indefinitely until the ten-second timeout marks `overlap_forced` false (`crates/server/tests/s3_bucket_create_head.rs:165`). Publish under the same lock or otherwise make publication monotonic. This is a source-grounded scheduling defect; the ordinary local runs passed, and no intermittent failure is claimed.
- **P2 — The response oracle does not establish a complete response.** `parse_response` exits on the zero-sized chunk before validating the terminal framing and takes every remaining byte without checking declared Content-Length (`crates/server/tests/s3_bucket_create_head.rs:425`, `crates/server/tests/s3_bucket_create_head.rs:432`). Status/code and listing-field assertions can therefore accept incomplete responses. Enforce framing with the appropriate HEAD exception, preferably using an existing strict response reader, and cover incomplete responses. This follows the explicit protocol-input rubric (`AGENTS.md:176`).

**The omitted-region result needs a scope decision.** The same live `eu-west-1` gateway accepted an empty-body create (`review-region.log:19`). AWS defines omission as `us-east-1`, but the brief's create criterion and new architecture description explicitly permit an empty body without limiting the configured region (`brief.md:25`; `docs/design/architecture/06-runtime-view.md:100`). Decide whether the Alpha behavior is an intentional compatibility difference or whether region-default validation belongs in this slice. This is C1's decision, not an asserted implementation failure against an unambiguous requirement.

**The seven batch entries reduce to three defects and the decision above.** The two counter-publication entries describe the same defect. Decline the ACL/ownership-header entry for this PR: the #1221 brief explicitly excludes that surface (`brief.md:118`); broader bucket work belongs to #511. The body-deadline entry is settled by #1191, whose existing marker explicitly covers every route except UploadPart (`crates/gateway-s3/src/multipart.rs:325`; `AGENTS.md:215`). Seeded bucket-race DST remains settled under #1226 (`crates/server/src/lib.rs:837`). No capability probe or guard masks an eager/load-time cause: atomic `require_absent` addresses the creation race directly.

**Verification supports the stated behaviors, with clear limits.** Independent runs used the real Rust toolchain, not a shim:

- `cargo test --offline --locked -p wyrd-server --test s3_bucket_create_head`: 8 assertion failures with production stashed, then 8 passes after restoration (`review-red.log:89`; `review-restored-green.log:19`).
- `cargo test --offline --locked -p wyrd-validate --lib --test capability_matrix --test s3_client_smoke_verbs --test smoke_loopback`: 27 + 30 + 58 + 51 passes (`review-validator.log:72`, `review-validator.log:108`, `review-validator.log:172`, `review-validator.log:229`).
- Gateway library tests: 133 passes; the bucket-record round-trip test: 1 pass (`review-gateway.log:160`; `review-record.log:92`).
- `cargo fmt --all -- --check`, docs lint, `typos`, `xtask statics`, `xtask blackbox-guard`, and `git diff --check`: pass (`review-format.log`, `review-docs.log:1`, `review-typos.log`, `review-statics.log:3`, `review-blackbox.log:3`).

The full instance-scoped gate wrappers were adjudicated from their frozen output; they were not independently rerun. `C4-ci` is **PASS** on its recorded full checks (`gate-logs/C4-ci.log:5792`). `C4-verify` is **PASS**, also independently reproduced. `C4-diff-cov` is **PASS** at 249/287 instrumentable changed lines, 86.8%; 305 changed lines were unscored, so this is not coverage of every changed line (`gate-logs/C4-diff-cov.log:1575`). `host-tikv` is **PASS** for the recorded feature compilations, not a live TiKV integration test (`gate-logs/host-tikv.log:2`, `gate-logs/host-tikv.log:213`). `T4-batch-review` remains **FAIL**, with dispositions above. `T4-contribution` is **N/A**: publication artifacts are absent by design and the substantive audit reruns at publish (`gate-logs/T4-contribution.log:10`). `C5-mutants` has no current-round verdict: it is pending until the settled round (`check-gates.json:69`); no mutation pass is claimed. In particular, the supplied logs do not document the brief's separate removal-of-`require_absent` experiment, and the independent stash test is not a substitute for that experiment. The brief declares no external dependencies, and the required in-process redb topology was exercised (`brief.md:124`).

**Prior art was checked by affected file path.** GitHub commit histories at the real base were queried for all 16 affected paths; each returned fewer than the 100-entry page limit. Closed/unmerged PR search returned 26 candidates, and their changed-file lists were intersected with all affected paths. Only closed, unmerged [PR #647](https://github.com/getwyrd/wyrd/pull/647) overlapped; its subject is segmented chunk maps, not bucket creation. Related merged work includes listing [#609](https://github.com/getwyrd/wyrd/pull/609), bulk delete [#612](https://github.com/getwyrd/wyrd/pull/612), and validator work [#1031](https://github.com/getwyrd/wyrd/pull/1031) / [#1042](https://github.com/getwyrd/wyrd/pull/1042). No previous CreateBucket/HeadBucket implementation or rejected equivalent was found. Query URLs, commit summaries and file intersections are retained in `review-prior-art.json:1`.

<!-- pdca:leaf-complete -->

### Advisory — adversary

# Adversarial review — #1221 (s3: CreateBucket and HeadBucket)

**Verdict: partly refuted.** The red→green evidence holds. The `require_absent` race proof
holds too: I reproduced it myself. But the new `PUT /{bucket}` route creates a bucket for S3
bucket-configuration requests it doesn't recognise, and returns 200 for them. That goes against
the brief's own rule (F), "unsupported options are refused, not ignored". It's a builder fix.

How I re-ran things: I copied `$PDCA_TARGET` (with the patch applied) into a scratch dir, ran
`cargo test -p wyrd-server --test s3_bucket_create_head` with extra probe tests added, then
deleted the copy.

## Findings

- NEEDS-HUMAN [impl] — `crates/gateway-s3/src/dispatch.rs:153-168`: an S3 bucket-config PUT the denylist doesn't name creates the bucket and answers 200. The comment at `:155-156` says "a query this route serves no operation for was refused by the classifier above". That's wrong. `classify_query` only refuses the read-side denylist at `crates/gateway-s3/src/routing.rs:15-55`, and every other query key falls through to `create_bucket`. **Concrete failing case (reproduced):** on a fresh store, `PUT /photos?metadataJournalTable` (S3's UpdateBucketMetadataJournalTableConfiguration) → `200`, and `bucket:photos` is written. `?metadataInventoryTable` and `?abac` behave the same. Denylisted keys (`?acl`, `?versioning`) correctly get `501` and no record. So the client thinks its configuration call succeeded, but what actually happened is a bucket was created that it never asked for. That is the rubric's *Absent or unsupported entries* class: silent success. Fix: the PUT arm is a write, so check the query against an allowlist, not the denylist. Refuse any key except the benign ones SDKs add (`x-id`) with `501 NotImplemented`. Correct the comment, and add a leg (`PUT /photos?metadataJournalTable` → 501, no record).

- NEEDS-HUMAN [impl] — `crates/gateway-s3/src/multipart.rs:578` and `:582-589`: no test runs the shared body reader's changed arms. The diff-cov log marks both MISS. CreateBucket is the first caller of `read_intact_body` that actually parses the bytes it returns. Before this patch the `aws-chunked` arm threw the decoded content away; now it collects and returns it, and that new collection code has never run. No test covers a CreateBucket sent with `x-amz-content-sha256: UNSIGNED-PAYLOAD` (what SDKs send when they skip payload signing over HTTPS) or as `aws-chunked`, carrying a `CreateBucketConfiguration`. A bug that returned the still-framed bytes would answer `MalformedXML` and nothing would notice. Add one leg per payload mode, with an other-region constraint expecting `400 IllegalLocationConstraintException`. That proves the de-framed bytes were the ones parsed.

- NEEDS-HUMAN [impl] — `crates/server/tests/s3_bucket_create_head.rs:652`, `:659`, `:663`: the three "HEAD has no body" assertions can never fail. The HTTP layer never sends a body on a HEAD response, so the test's parser always sees an empty one. Probe result: `HEAD /photos?acl` → `501` with `content-length: 205` (an XML error document), yet `body_len=0`. So leg (G) can't tell the brief's empty 404 apart from a 404 that carries an S3 error document, which is exactly what the base answered. Assert on the `content-length` header instead. The fixed 200 and 404 send `content-length: 0`, so that assertion would be real.

- NEEDS-HUMAN [impl] — `crates/core/src/metadata.rs:85-87`: the doc comment overclaims round-trip identity. It says "a record that decodes re-encodes to the same bytes", and `:80-82` ties that to `WriteBatch::require` preconditions. `deny_unknown_fields` does not deliver it. serde accepts any field order and any whitespace, so `{"created_millis":1,"name":"photos"}` and `{ "name": "photos", "created_millis": 1 }` both decode and re-encode to different bytes. The test at `crates/core/src/metadata/tests.rs:81` only covers the canonical form. If a later object write (#1223) trusts this comment and requires `encode(&decoded)` rather than the bytes it read, then a hand-seeded or restored record would make every write to that bucket conflict, permanently. This is the rubric's *Serialization identity* class. Reword the comment: a precondition must name the bytes as read, and re-encoding gives the same bytes only for this encoder's own output.

- NEEDS-HUMAN [impl] — `crates/gateway-s3/src/bucket.rs:75`: a well-formed body with an option the gateway doesn't support gets the wrong error code. `UNSUPPORTED_CONFIG_FIELDS` lists only `Location` and `Bucket`, but S3's `CreateBucketConfiguration` also has `<Tags>`. A well-formed `<CreateBucketConfiguration><LocationConstraint>us-east-1</LocationConstraint><Tags>…</Tags></CreateBucketConfiguration>` gets `400 MalformedXML` (reproduced). The request is still refused, so nothing is silently accepted. But `ConfigError::Unsupported`'s own doc (`:67-69`) says a well-formed option this gateway doesn't implement should get `501`, naming the option. Low; it's a one-word fix.

- NEEDS-HUMAN [human] — `crates/gateway-s3/src/bucket.rs:154-198`: CreateBucket returns 200 and ignores ACL and ownership headers (one of the T4 blockers; my probe confirms it). `x-amz-acl: public-read` → `200`, record written. `x-amz-object-ownership: ObjectWriter` → `200`, record written. The brief puts these headers out of scope, but it names no tracking issue, and the rubric's *Out of scope* rule wants a decline that cites one. It also sits awkwardly next to (F), which refuses Object Lock for the same reason. A human should decide: refuse these headers with `501` like Object Lock, or decline with an issue number.

- NEEDS-HUMAN [human] — `crates/validate/src/smoke.rs:982-989` and `:1036-1075`: the smoke tool's post-CreateBucket safety check is now dead code with no tests. That check (list the probe bucket after a refused create) only runs for a row that is declared unsupported. The only shipped profile is `PROFILES = [PRE_0_1]` (`crates/validate/src/matrix.rs:357`), and that profile no longer declares CreateBucket unsupported, so no run reaches the check. The patch retired its loopback test as the brief asked. The sim's exact-kind set (`crates/validate/src/smoke/sim.rs`, `sent`) now leaves out `ProbeBucket`, so the simulation doesn't exercise it either. The module doc at `smoke.rs:25-36` still describes every run sending a CreateBucket probe. A human should decide: delete the path, or keep it with a test-only profile that still runs it.

## Where the T4 batch review over- or under-reached

- **Omitted `LocationConstraint` (`bucket.rs:200`): not warranted, in my view.** `sigv4::verify` at `dispatch.rs:51-57` checks the request's signing region (its credential scope) against `state.config.region`. AWS SDKs only leave the constraint out when their region is `us-east-1`, so on a gateway configured for another region they get `403` before the body is ever read. An empty body only reaches this code from a client already set up for the gateway's one region.
- **Watch publish ordering (`s3_bucket_create_head.rs:128-136`): real in principle, low impact.** `send_replace` runs after the mutex is released, so the watch can end up holding 1 after holding 2. But the only result is a false red after `OVERLAP_WAIT` (`:56`, 10 s), never a false green. 300 of 300 local runs of leg (C) passed. Cheap fix: publish while still holding the lock.
- **Test response parser ignoring `Content-Length` (`:395`): not blocking.** The status comes from the response head, and the request sends `connection: close`, so the test reads to EOF. A cut-off body can't change any status the legs assert.
- **No deadline on the body read (`bucket.rs:194`):** the patch reuses the same unbounded `buffer_capped` (`crates/gateway-s3/src/bulk_delete.rs:79-90`) that bulk delete and the multipart session verbs already use. Fixing it only here would leave the code inconsistent. Better tracked as one gateway-wide issue (human's call).

## What I tried and couldn't refute

- **Red→green:** `gate-logs/C4-verify.log` shows all 8 legs red on the base, each failing an assertion on `400 InvalidRequest` (not a build error), and all 8 green with the fix. The tests run the real code path, `serve_s3` → `Gateway` → redb, not a copy of it.
- **(C) proves `require_absent`:** I removed `.require_absent(key.clone())` at `crates/server/src/lib.rs:839`. Leg (C) failed 3 of 3 runs with `[(200, None), (200, None)]`. With it restored, 300 of 300 runs passed. The store wrapper really does force both creates to read before either commits.
- **`CommitUnknownResult`:** `create_container` (`crates/server/src/lib.rs:825-846`) passes the error up with `?` instead of turning it into `Conflict`/`AlreadyExists`. That's correct as written, though no test covers it (`bucket.rs:244` is a MISS).
- **Naming rules:** the gateway's `s3_allows_bucket_name` has the same logic as the validator's (`crates/validate/tests/smoke_loopback.rs:1371-1388`). A percent-decoded `/`, NUL or invalid UTF-8 all get `InvalidBucketName`.
- **Pretty-printed body:** with an XML declaration and whitespace text nodes it gets `200`. `x-amz-bucket-object-lock-enabled: false` gets `200`.
- **Clock and docs:** `created_millis` comes from the one access-layer wall-clock source (`now_millis`, `crates/server/src/lib.rs:1132`) and decides nothing. Both living architecture docs are updated. The seeded Tier-0 DST gap is deferred with a marker to #1226, so I treated it as settled.

<!-- pdca:leaf-complete -->

### Advisory — code-review

- NEEDS-HUMAN [impl] — `crates/server/tests/s3_bucket_create_head.rs:136`: The overlap barrier can publish its read count out of order. One worker can increment to 1 and release the mutex, another increment to 2 and publish 2, then the first publish 1. Its subsequent commit waits for a count that will never increase again, times out, and marks `overlap_forced` false despite both reads having observed absence. Publish while holding the counter's mutex, or make the watch update monotonic, so the concurrency regression test cannot fail because of its own race.

- NEEDS-HUMAN [impl] — `crates/server/tests/s3_bucket_create_head.rs:425` and `crates/server/tests/s3_bucket_create_head.rs:433`: The new response parser accepts incomplete HTTP responses: it stops at the zero chunk without checking the terminal CRLF, skips data-chunk delimiters without validating them, and never checks `Content-Length`. A truncated response containing the expected S3 code, or a prematurely closed successful response, can therefore satisfy the assertions. Share/adapt the stricter parser already in `crates/server/tests/s3_multipart_sessions.rs:700`, preserving its HEAD handling and complete-framing checks.

No additional reuse or efficiency findings. These findings come from source inspection; validation uses the supplied frozen gate evidence, without rerunning builds. ACL/ownership handling is explicitly outside this brief, and request-body deadlines are already deferred to #1191 (`crates/gateway-s3/src/multipart.rs:325`).

<!-- pdca:leaf-complete -->

### Advisory — security-review

Assets: metadata/namespace and commit integrity; boundaries: Internet → S3 gateway (L1) → metadata store (L4).

- NEEDS-HUMAN [impl] — Missing CreateBucket body-admission abuse coverage (`crates/gateway-s3/src/bucket.rs:194`, `crates/server/tests/s3_bucket_create_head.rs:593`; threat model §14.4 Gateway/Tampering and §14.6 Abuse-case tests). The new tests send correctly signed, completely framed bodies; their malformed-XML cases do not assert that failed payload verification, transport truncation or the 4,096-byte cap prevents bucket creation. Existing shared-helper coverage exercises multipart Create/Abort only (`crates/server/tests/s3_multipart_sessions.rs:1599`). Add CreateBucket regression cases asserting refusal and an absent bucket record for each of those body failures. The implementation currently checks before committing, but these tests would catch that ordering or the new route’s verification being bypassed.

No concrete weakening of the implementation’s defences was identified. Review was read-only, using target source and frozen gate evidence; no builds or tests were run.
<!-- pdca:leaf-complete -->

### Finding triage — shadow mode, does not route (docs/finding-triage.md)

Triage unavailable this round: ModuleNotFoundError: No module named 'anthropic'

## 6. NEEDS-HUMAN — items the human must clear before sign-off
- [ ] C1 Spec — Decide whether an omitted location constraint uses the configured region or S3's us-east-1 default—the brief promises empty-body creation, but the choice changes behavior on non-default endpoints (brief.md:25; crates/gateway-s3/src/bucket.rs:200; review-region.log:19).
- [ ] C5 Causal adequacy — Normalize the valid EU location alias before comparing regions—an eu-west-1 deployment rejects a request naming its own region through that alias, despite the record-creation mechanism fixing the original cause (crates/gateway-s3/src/bucket.rs:201; review-region.log:10).
- [ ] T5 Judgment — Repair the regression oracle: unordered counter publication can falsely fail the forced-overlap test, while incomplete HTTP framing checks can falsely pass truncated responses (crates/server/tests/s3_bucket_create_head.rs:136; crates/server/tests/s3_bucket_create_head.rs:425).
- [ ] Validation — fitness-to-purpose — Confirm this first Alpha slice meets the intended client workflow—signed Create/Head and subsequent listing work locally, but product acceptance remains a human decision (brief.md:18; crates/server/tests/s3_bucket_create_head.rs:669; review-restored-green.log:19).
- [ ] `crates/gateway-s3/src/dispatch.rs:153-168`: an S3 bucket-config PUT the denylist doesn't name creates the bucket and answers 200. The comment at `:155-156` says "a query this route serves no operation for was refused by the classifier above". That's wrong. `classify_query` only refuses the read-side denylist at `crates/gateway-s3/src/routing.rs:15-55`, and every other query key falls through to `create_bucket`. **Concrete failing case (reproduced):** on a fresh store, `PUT /photos?metadataJournalTable` (S3's UpdateBucketMetadataJournalTableConfiguration) → `200`, and `bucket:photos` is written. `?metadataInventoryTable` and `?abac` behave the same. Denylisted keys (`?acl`, `?versioning`) correctly get `501` and no record. So the client thinks its configuration call succeeded, but what actually happened is a bucket was created that it never asked for. That is the rubric's *Absent or unsupported entries* class: silent success. Fix: the PUT arm is a write, so check the query against an allowlist, not the denylist. Refuse any key except the benign ones SDKs add (`x-id`) with `501 NotImplemented`. Correct the comment, and add a leg (`PUT /photos?metadataJournalTable` → 501, no record).
- [ ] `crates/gateway-s3/src/multipart.rs:578` and `:582-589`: no test runs the shared body reader's changed arms. The diff-cov log marks both MISS. CreateBucket is the first caller of `read_intact_body` that actually parses the bytes it returns. Before this patch the `aws-chunked` arm threw the decoded content away; now it collects and returns it, and that new collection code has never run. No test covers a CreateBucket sent with `x-amz-content-sha256: UNSIGNED-PAYLOAD` (what SDKs send when they skip payload signing over HTTPS) or as `aws-chunked`, carrying a `CreateBucketConfiguration`. A bug that returned the still-framed bytes would answer `MalformedXML` and nothing would notice. Add one leg per payload mode, with an other-region constraint expecting `400 IllegalLocationConstraintException`. That proves the de-framed bytes were the ones parsed.
- [ ] `crates/server/tests/s3_bucket_create_head.rs:652`, `:659`, `:663`: the three "HEAD has no body" assertions can never fail. The HTTP layer never sends a body on a HEAD response, so the test's parser always sees an empty one. Probe result: `HEAD /photos?acl` → `501` with `content-length: 205` (an XML error document), yet `body_len=0`. So leg (G) can't tell the brief's empty 404 apart from a 404 that carries an S3 error document, which is exactly what the base answered. Assert on the `content-length` header instead. The fixed 200 and 404 send `content-length: 0`, so that assertion would be real.
- [ ] `crates/core/src/metadata.rs:85-87`: the doc comment overclaims round-trip identity. It says "a record that decodes re-encodes to the same bytes", and `:80-82` ties that to `WriteBatch::require` preconditions. `deny_unknown_fields` does not deliver it. serde accepts any field order and any whitespace, so `{"created_millis":1,"name":"photos"}` and `{ "name": "photos", "created_millis": 1 }` both decode and re-encode to different bytes. The test at `crates/core/src/metadata/tests.rs:81` only covers the canonical form. If a later object write (#1223) trusts this comment and requires `encode(&decoded)` rather than the bytes it read, then a hand-seeded or restored record would make every write to that bucket conflict, permanently. This is the rubric's *Serialization identity* class. Reword the comment: a precondition must name the bytes as read, and re-encoding gives the same bytes only for this encoder's own output.
- [ ] `crates/gateway-s3/src/bucket.rs:75`: a well-formed body with an option the gateway doesn't support gets the wrong error code. `UNSUPPORTED_CONFIG_FIELDS` lists only `Location` and `Bucket`, but S3's `CreateBucketConfiguration` also has `<Tags>`. A well-formed `<CreateBucketConfiguration><LocationConstraint>us-east-1</LocationConstraint><Tags>…</Tags></CreateBucketConfiguration>` gets `400 MalformedXML` (reproduced). The request is still refused, so nothing is silently accepted. But `ConfigError::Unsupported`'s own doc (`:67-69`) says a well-formed option this gateway doesn't implement should get `501`, naming the option. Low; it's a one-word fix.
- [ ] `crates/gateway-s3/src/bucket.rs:154-198`: CreateBucket returns 200 and ignores ACL and ownership headers (one of the T4 blockers; my probe confirms it). `x-amz-acl: public-read` → `200`, record written. `x-amz-object-ownership: ObjectWriter` → `200`, record written. The brief puts these headers out of scope, but it names no tracking issue, and the rubric's *Out of scope* rule wants a decline that cites one. It also sits awkwardly next to (F), which refuses Object Lock for the same reason. A human should decide: refuse these headers with `501` like Object Lock, or decline with an issue number.
- [ ] `crates/validate/src/smoke.rs:982-989` and `:1036-1075`: the smoke tool's post-CreateBucket safety check is now dead code with no tests. That check (list the probe bucket after a refused create) only runs for a row that is declared unsupported. The only shipped profile is `PROFILES = [PRE_0_1]` (`crates/validate/src/matrix.rs:357`), and that profile no longer declares CreateBucket unsupported, so no run reaches the check. The patch retired its loopback test as the brief asked. The sim's exact-kind set (`crates/validate/src/smoke/sim.rs`, `sent`) now leaves out `ProbeBucket`, so the simulation doesn't exercise it either. The module doc at `smoke.rs:25-36` still describes every run sending a CreateBucket probe. A human should decide: delete the path, or keep it with a test-only profile that still runs it.
- [ ] `crates/server/tests/s3_bucket_create_head.rs:136`: The overlap barrier can publish its read count out of order. One worker can increment to 1 and release the mutex, another increment to 2 and publish 2, then the first publish 1. Its subsequent commit waits for a count that will never increase again, times out, and marks `overlap_forced` false despite both reads having observed absence. Publish while holding the counter's mutex, or make the watch update monotonic, so the concurrency regression test cannot fail because of its own race.
- [ ] `crates/server/tests/s3_bucket_create_head.rs:425` and `crates/server/tests/s3_bucket_create_head.rs:433`: The new response parser accepts incomplete HTTP responses: it stops at the zero chunk without checking the terminal CRLF, skips data-chunk delimiters without validating them, and never checks `Content-Length`. A truncated response containing the expected S3 code, or a prematurely closed successful response, can therefore satisfy the assertions. Share/adapt the stricter parser already in `crates/server/tests/s3_multipart_sessions.rs:700`, preserving its HEAD handling and complete-framing checks.
- [ ] Missing CreateBucket body-admission abuse coverage (`crates/gateway-s3/src/bucket.rs:194`, `crates/server/tests/s3_bucket_create_head.rs:593`; threat model §14.4 Gateway/Tampering and §14.6 Abuse-case tests). The new tests send correctly signed, completely framed bodies; their malformed-XML cases do not assert that failed payload verification, transport truncation or the 4,096-byte cap prevents bucket creation. Existing shared-helper coverage exercises multipart Create/Abort only (`crates/server/tests/s3_multipart_sessions.rs:1599`). Add CreateBucket regression cases asserting refusal and an absent bucket record for each of those body failures. The implementation currently checks before committing, but these tests would catch that ordering or the new route’s verification being bypassed.
- [ ] C5 surviving mutants on the bundle diff (cargo mutants --in-diff) NEVER RAN — deferred to the settled round, which did not run on this patch; `pdca run <id>` runs it
- [ ] T4 batched multi-pass rubric review (3x codex, union, triaged) FAILED (gating) — review-branch: 7 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_1221/review-
- [ ] **The positive oracle contradicts the required naming rules.** `brief.md:23-29` requires `PUT /b` to create `bucket:b`, then return an already-owned conflict; `brief.md:30-32` requires too-short names to fail. The explicitly mandated reference validator (`brief.md:88-91`) requires 3–63 bytes at `crates/validate/tests/smoke_loopback.rs:1378`. Thus a conforming implementation cannot pass the literal positive cases, including the create-then-list case at `brief.md:42-43`. Replace the positive fixture consistently with a valid name such as `bucket-test`, including the stored key/name assertions; reserve `b` for the invalid-name case.
- [ ] **The concurrency criterion can pass without the promised atomicity.** `brief.md:28-29` asks only for two racing HTTP requests over in-memory redb, while `brief.md:51-53` promises creation under `require_absent`. Redb's `get` and `commit` execute without asynchronous suspension (`crates/metadata-redb/src/lib.rs:200-206`, `:298-324`), so the requests can execute sequentially and a faulty check-then-blind-put implementation can still produce one 200 and one 409. Require a forced overlap at the metadata boundary and an oracle that fails deterministically if the absence precondition is removed; the existing forced-commit wrapper at `crates/core/tests/multipart_create.rs:490-493` provides precedent. Also budget the seeded Tier-0 coverage required for a new concurrent path by target `AGENTS.md:203-205`; the proposed HTTP-only success criterion does not account for it.
- [ ] **The matrix update hides a validator-test migration and contradicts the explicit stay-green requirement.** `brief.md:71-74` budgets supported rows and exact-row/count assertions, while `brief.md:89-91` insists that `d_create_bucket_answered_2xx_is_unexpected_support_on_a_forbidden_name` stays green. However, `crates/validate/src/smoke.rs:969-976` skips every probe whose row is no longer `Unsupported`. That test calls the probe helper (`crates/validate/tests/smoke_loopback.rs:3768-3769`), which panics when CreateBucket never reaches the relay (`:3740-3743`). The post-refusal bucket-check test at `:3944-3954` also depends on that probe. Revise the scope to include the affected smoke tests and specify how invalid-name coverage is retained after promoting the capability; changing matrix assertions alone cannot satisfy the brief.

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
- Iteration delta (if iterating): Auto-iterate (round 1): rebuilding for the implementation-level findings — C5 Causal adequacy — Normalize the valid EU location alias before comparing regions—an eu-west-1 deployment rejects a request naming its own region through that alias, despite the record-creation mechanism fixing the original cause (crates/gateway-s3/src/bucket.rs:201; review-region.log:10).; T5 Judgment — Repair the regression oracle: unordered counter publication can falsely fail the forced-overlap test, while incomplete HTTP framing checks can falsely pass truncated responses (crates/server/tests/s3_bucket_create_head.rs:136; crates/server/tests/s3_bucket_create_head.rs:425).; `crates/gateway-s3/src/dispatch.rs:153-168`: an S3 bucket-config PUT the denylist doesn't name creates the bucket and answers 200. The comment at `:155-156` says "a query this route serves no operation for was refused by the classifier above". That's wrong. `classify_query` only refuses the read-side denylist at `crates/gateway-s3/src/routing.rs:15-55`, and every other query key falls through to `create_bucket`. **Concrete failing case (reproduced):** on a fresh store, `PUT /photos?metadataJournalTable` (S3's UpdateBucketMetadataJournalTableConfiguration) → `200`, and `bucket:photos` is written. `?metadataInventoryTable` and `?abac` behave the same. Denylisted keys (`?acl`, `?versioning`) correctly get `501` and no record. So the client thinks its configuration call succeeded, but what actually happened is a bucket was created that it never asked for. That is the rubric's *Absent or unsupported entries* class: silent success. Fix: the PUT arm is a write, so check the query against an allowlist, not the denylist. Refuse any key except the benign ones SDKs add (`x-id`) with `501 NotImplemented`. Correct the comment, and add a leg (`PUT /photos?metadataJournalTable` → 501, no record).; `crates/gateway-s3/src/multipart.rs:578` and `:582-589`: no test runs the shared body reader's changed arms. The diff-cov log marks both MISS. CreateBucket is the first caller of `read_intact_body` that actually parses the bytes it returns. Before this patch the `aws-chunked` arm threw the decoded content away; now it collects and returns it, and that new collection code has never run. No test covers a CreateBucket sent with `x-amz-content-sha256: UNSIGNED-PAYLOAD` (what SDKs send when they skip payload signing over HTTPS) or as `aws-chunked`, carrying a `CreateBucketConfiguration`. A bug that returned the still-framed bytes would answer `MalformedXML` and nothing would notice. Add one leg per payload mode, with an other-region constraint expecting `400 IllegalLocationConstraintException`. That proves the de-framed bytes were the ones parsed.; `crates/server/tests/s3_bucket_create_head.rs:652`, `:659`, `:663`: the three "HEAD has no body" assertions can never fail. The HTTP layer never sends a body on a HEAD response, so the test's parser always sees an empty one. Probe result: `HEAD /photos?acl` → `501` with `content-length: 205` (an XML error document), yet `body_len=0`. So leg (G) can't tell the brief's empty 404 apart from a 404 that carries an S3 error document, which is exactly what the base answered. Assert on the `content-length` header instead. The fixed 200 and 404 send `content-length: 0`, so that assertion would be real.; `crates/core/src/metadata.rs:85-87`: the doc comment overclaims round-trip identity. It says "a record that decodes re-encodes to the same bytes", and `:80-82` ties that to `WriteBatch::require` preconditions. `deny_unknown_fields` does not deliver it. serde accepts any field order and any whitespace, so `{"created_millis":1,"name":"photos"}` and `{ "name": "photos", "created_millis": 1 }` both decode and re-encode to different bytes. The test at `crates/core/src/metadata/tests.rs:81` only covers the canonical form. If a later object write (#1223) trusts this comment and requires `encode(&decoded)` rather than the bytes it read, then a hand-seeded or restored record would make every write to that bucket conflict, permanently. This is the rubric's *Serialization identity* class. Reword the comment: a precondition must name the bytes as read, and re-encoding gives the same bytes only for this encoder's own output.; `crates/gateway-s3/src/bucket.rs:75`: a well-formed body with an option the gateway doesn't support gets the wrong error code. `UNSUPPORTED_CONFIG_FIELDS` lists only `Location` and `Bucket`, but S3's `CreateBucketConfiguration` also has `<Tags>`. A well-formed `<CreateBucketConfiguration><LocationConstraint>us-east-1</LocationConstraint><Tags>…</Tags></CreateBucketConfiguration>` gets `400 MalformedXML` (reproduced). The request is still refused, so nothing is silently accepted. But `ConfigError::Unsupported`'s own doc (`:67-69`) says a well-formed option this gateway doesn't implement should get `501`, naming the option. Low; it's a one-word fix.; `crates/server/tests/s3_bucket_create_head.rs:136`: The overlap barrier can publish its read count out of order. One worker can increment to 1 and release the mutex, another increment to 2 and publish 2, then the first publish 1. Its subsequent commit waits for a count that will never increase again, times out, and marks `overlap_forced` false despite both reads having observed absence. Publish while holding the counter's mutex, or make the watch update monotonic, so the concurrency regression test cannot fail because of its own race.; `crates/server/tests/s3_bucket_create_head.rs:425` and `crates/server/tests/s3_bucket_create_head.rs:433`: The new response parser accepts incomplete HTTP responses: it stops at the zero chunk without checking the terminal CRLF, skips data-chunk delimiters without validating them, and never checks `Content-Length`. A truncated response containing the expected S3 code, or a prematurely closed successful response, can therefore satisfy the assertions. Share/adapt the stricter parser already in `crates/server/tests/s3_multipart_sessions.rs:700`, preserving its HEAD handling and complete-framing checks.; Missing CreateBucket body-admission abuse coverage (`crates/gateway-s3/src/bucket.rs:194`, `crates/server/tests/s3_bucket_create_head.rs:593`; threat model §14.4 Gateway/Tampering and §14.6 Abuse-case tests). The new tests send correctly signed, completely framed bodies; their malformed-XML cases do not assert that failed payload verification, transport truncation or the 4,096-byte cap prevents bucket creation. Existing shared-helper coverage exercises multipart Create/Abort only (`crates/server/tests/s3_multipart_sessions.rs:1599`). Add CreateBucket regression cases asserting refusal and an absent bucket record for each of those body failures. The implementation currently checks before committing, but these tests would catch that ordering or the new route’s verification being bypassed.; T4 batched multi-pass rubric review (3x codex, union, triaged) FAILED (gating) — review-branch: 7 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_1221/review-. Deferred, not addressed here: 6 finding(s) that need human judgment, held in deferred-findings.json for the human at handover — not build work
- By / date: auto-iterate / 2026-12-13

## 10. Act candidates (hints for the next Act review)
- Plan advisory: 3 finding(s); brief revised: yes (plan-advisory-*.md)
- (empty is the common case)
