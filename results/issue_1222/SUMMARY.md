# Result — issue 1222 / s3-list-buckets-location

## 1. Spec (from brief.md)              ← Check verifies against THIS
- Defect: `GET /` (ListBuckets) answers `400 InvalidRequest` (the root path fails the
  object-path guard, `crates/gateway-s3/src/dispatch.rs:162-169`), and `GET /b?location`
  (GetBucketLocation) answers `501 NotImplemented` because `location` is on the subresource
  denylist (`crates/gateway-s3/src/routing.rs:24`). `aws s3 ls` and `aws s3api list-buckets` fail;
  SDKs that look up a bucket's region before use fail.
- Success criterion: the NEW file `crates/server/tests/s3_bucket_list_location.rs` passes,
  served as #1221's test is (`wyrd_server::cli::serve_s3`, `crates/server/src/cli/s3_role.rs:437`,
  over `RedbMetadataStore::in_memory`), with buckets created by #1221's CreateBucket over S3.
  Every bucket name is one S3's rules allow (3–63 bytes; #1221 refuses others). Exact status and
  exact S3 code on every answer:
  - **(A) ListBuckets.** With buckets `ccc`, `aaa`, `bbb` created in that order: `GET /` → `200`
    with a `ListAllMyBucketsResult` whose `Buckets` are exactly `aaa`, `bbb`, `ccc` in that order,
    each with a `CreationDate` taken from its record, and an `Owner` element that is the same on
    every call. With no buckets: `200` and an empty `Buckets`.
  - **(B) Only buckets.** Objects and multipart sessions in the store never appear as buckets, and
    two buckets where one name is a prefix of the other (`abc` and `abcd`) list both, once each.
  - **(C) Paging parameters are never silently ignored.** `GET /?max-buckets=1` over three
    buckets either answers one bucket plus a `ContinuationToken` that resumes without loss or
    repetition, or is refused `501 NotImplemented` naming the parameter. Answering all three is a
    failure. The same holds for `continuation-token`.
  - **(D) GetBucketLocation.** `GET /aaa?location` on an existing bucket → `200` with a
    `LocationConstraint` naming the configured region (rendered empty when the region is
    `us-east-1`, as S3 does); on an absent bucket → `404 NoSuchBucket`. A percent-encoded key
    (`?%6Cocation`) is the same request and gets the same answer.
  - **(E) The other subresources stay refused** (regression guard, green on the base too).
    `GET /aaa?acl`, `?policy`, `?versioning` still answer `501 NotImplemented`, never a location
    document or a listing.
  - **(F) `location` never outranks another selector.** `location` routes to GetBucketLocation
    only when no other operation-selecting key is present, decided in the shared classifier
    (`classify_query`, `crates/gateway-s3/src/routing.rs:159-174`), whose order puts every
    denylisted key first. So: `GET /aaa?location&acl` (and `?acl&location`, and either key
    percent-encoded, e.g. `?location&%61cl`) → `501 NotImplemented`, as the denylist answers
    today; `GET /aaa?location&uploads` → `400 InvalidArgument`, the classifier's answer to a
    key set no single operation takes (`crates/gateway-s3/src/dispatch.rs:421-422`) — never a
    location document and never an uploads listing; `PUT`/`DELETE /aaa?location` and
    `GET /aaa/k?location` (an object path) → `501 NotImplemented` as today. No answer in (F) is a
    location document.
- Repo + branch target: getwyrd/wyrd @ main
- Scope: a list method on `ContainerGateway` in container vocabulary (beside #1221's create
  and head, `crates/gateway-core/src/lib.rs:444-486`) and its composition-root implementation
  (`crates/server/src/lib.rs:805-868`): one scan of the `bucket:` prefix, decoded with #1221's
  record type, sorted by name, complete-or-`Err` under `SCAN_CAP` as `list_container` is
  (`:818-868`). In the S3 crate: route `GET /` to ListBuckets, and `GET /b?location` to
  GetBucketLocation by a route the shared classifier returns, so the denylist keeps priority as
  (F) states — **not** a `location` shortcut ahead of `classify_query` like bulk delete's
  (`crates/gateway-s3/src/dispatch.rs:107-127`), which has to re-check every other key by hand to
  stay safe. `location` must still refuse on object paths and on other methods. The two XML
  documents. **Capability matrix and validator tests, as #1221 does them:** move the `ListBuckets`
  and `GetBucketLocation` rows (`crates/validate/src/matrix.rs:326-330`, `:333`) to
  `Row::not_checked(Op::…, 735, …)` — `supported, not checked (#735)`, never `Row::required` (smoke
  only probes `Unsupported` rows, `crates/validate/src/smoke.rs:965-976`, so nothing would prove
  a required row, and `crates/validate/src/smoke/sim.rs:1113-1130` would fail); update the
  exact-row assertions (`crates/validate/tests/capability_matrix.rs:282-333`) and the
  `ListBuckets` and `GetBucketLocation` cases of the probe-answer table in
  `crates/validate/tests/s3_client_smoke_verbs.rs` (`:1160-1167`, `:1188`, and the row listings
  near `:1216-1220`, `:5204-5221`) to the gateway's new answer; retire, never weaken, any test
  that needs smoke to send a probe it no longer sends, and list them in `build-notes.md`. No new
  smoke check (that is #735's). / out of scope: CreateBucket / HeadBucket
  (#1221), existence on object verbs (#1223), DeleteBucket (#1224), a paging contract on the
  seam (ADR-0046's second [OPEN] item, #507/#262), the `bucket-region` and `prefix` ListBuckets
  filters unless they fall out at no cost.

## 2. Disposition claimed               ← sign-off confirms or overrides
- Outcome: likely-fix
- Confidence: medium
- Recommendation: (set by Do)

## 3. Correctness (Check — chain)
- C1 Spec: none — brief.md
- C2 Reproduction (red pre-fix): none — (no gate configured)
- C3 Change: none — patch.diff
- C4 Wyrd gate: cargo xtask ci (fmt/clippy/build/test/deny/conformance): pass — xtask ci: all checks passed
- C4 per-fix red->green: this patch's test red pre-fix, green post-fix: pass — run-verify.sh: PASS — red without the fix, green with it (19 test(s) ran red).
- C4 diff coverage: changed lines executed by the patch's tests: pass — diff coverage 98.0% — 337 of 344 instrumentable changed lines executed (floor 80%); 344 of 675 changed lines were instru
- C5 surviving mutants on the bundle diff (cargo mutants --in-diff): fail — mutants-in-diff: PARTIAL — budget of 1800s reached; 62 of 65 mutants reported, 8 missed. The nightly full sweep covers t

## 4. Conformance (Check — stack)
- T1 Structure: none — (no gate configured)
- T2 Shape: none — (no gate configured)
- T3 Runtime: none — (no gate configured)
- T4 batched multi-pass rubric review (3x codex, union, triaged): pass — review-branch: 0 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_1222/review-
- T4 contribution artifacts complete (user-impact opener + tracker id in both): deferred — pr-description.md not drafted yet — the substantive T4 audit of the contribution artifacts runs at publish
- T4 tikv feature compiles (crate + server selection arms): pass —     Finished `dev` profile [unoptimized + debuginfo] target(s) in 14.40s
- T5 Judgment: none — reviewer + human sign-off
- T5 judgment: → see §5.

## 5. Advisory review (artifact-only, decorrelated)
Reviewer ran without build-notes.md. Summary:

Review of #1222, adding S3 ListBuckets and GetBucketLocation: no implementation defect found; fitness-to-purpose remains for human sign-off.

| Item | Verdict | Basis |
|------|---------|-------|
| C1 Spec | PASS | The requested bucket set, region answers, paging behavior and selector precedence are falsifiable on the #1221 base, with no external service required; `brief.md:16`, `brief.md:38`, `brief.md:96`. |
| C2 Reproduction (red pre-fix) | PASS | Independently removing the tracked patch while retaining the new test produces assertion failures in 18 tests, with one whole-test regression guard passing; this is behavioral red, not a build failure; `review-red.log:175`. |
| C3 Change | PASS | The new reads satisfy the specified success/error responses without allowing location to override another selector or bypass authentication; `crates/gateway-s3/src/dispatch.rs:54`, `crates/gateway-s3/src/routing.rs:228`, `review-restored-green.log:28`. |
| C4 Verification (red→green) | PASS | Restoring the identical patch independently gives 19/19 green, and the gateway and validator suites also pass; the frozen full CI log reaches its successful conclusion; `review-restored-green.log:28`, `review-validator-tests.log:577`, `gate-logs/C4-ci.log:5832`. |
| C5 Causal adequacy | PASS | The missing operations are supplied at the existing namespace/routing seams; successful truncated pages have resumable bounded tokens, and unreadable records fail explicitly; no capability probe masks a load-time cause; `crates/server/src/lib.rs:868`, `crates/gateway-s3/src/bucket.rs:490`, `crates/gateway-s3/src/bucket.rs:666`. |
| T1 Structure | PASS | Container vocabulary remains on the narrow gateway trait, metadata access stays at the composition root, and the S3 layer owns wire policy; `crates/gateway-core/src/lib.rs:507`, `crates/server/src/lib.rs:868`, `crates/gateway-s3/src/bucket.rs:613`. |
| T2 Shape | PASS | Shared numeric/XML helpers preserve existing conventions, and both living architecture views describe the new API and limits; `crates/gateway-s3/src/bucket.rs:464`, `crates/gateway-s3/src/bucket.rs:555`, `docs/design/architecture/05-building-block-view.md:137`, `docs/design/architecture/06-runtime-view.md:102`. |
| T3 Runtime | PASS | Each request performs the specified bounded metadata read/scan, propagates failure, and adds no mutation, lifecycle clock or background worker; the per-page full scan remains the explicit Alpha tradeoff; `crates/server/src/lib.rs:869`, `crates/gateway-s3/src/bucket.rs:662`, `crates/gateway-s3/src/bucket.rs:716`. |
| T4 Contribution | PASS | Affected-path merged-history checks and actual file inventories for 26 closed, unmerged PRs found no competing implementation; the contribution-artifact audit is N/A until its mandatory publish rerun; `review-prior-art.log:5`, `review-prior-art.log:21`, `gate-logs/T4-contribution.log:10`. |
| T5 Judgment | PASS | Prior implementation concerns are addressed with discriminating boundary/error tests, bounded SDK operations and authentication-before-read assertions; the validator's deferred #735 work remains correctly declared rather than claimed checked; `crates/server/tests/s3_bucket_list_location.rs:282`, `crates/server/tests/s3_bucket_list_location.rs:1179`, `crates/server/tests/s3_bucket_list_location.rs:1568`, `crates/validate/src/matrix.rs:328`. |
| Validation — fitness-to-purpose | NEEDS-HUMAN | Accept the Alpha client contract and operating limits — real SDK loopback checks pass, but whether a fixed owner, whole scans bounded by SCAN_CAP, refused filters and deferred validator checks meet deployment needs is the sign-off decision; `crates/server/tests/s3_bucket_list_location.rs:872`, `crates/server/tests/s3_bucket_list_location.rs:1390`, `docs/design/architecture/06-runtime-view.md:102`. |

Source citations above are relative to `$PDCA_TARGET`; evidence-log and brief citations are relative to this review directory. The supplied target represents base `43cf44596cab8e0531a06fb99dc7a2b372abb197`, including #1221, with this patch applied. Reverse-application checking succeeded, and the tracked diff and added-test checksum were unchanged after stash/pop. There is no stale-target compile caveat.

Independent execution confirms the red→green transition. With `TMPDIR` and `CARGO_TARGET_DIR` inside this review directory, I ran `cargo test --offline --locked -p wyrd-server --test s3_bucket_list_location`, stashed the tracked changes while keeping the added test, reran it, restored the changes, and reran it again. The base compiled and returned the expected 400/501 failures; the restored patch passed all 19 tests. The mixed-selector test reports seven failing rows out of 22 on the base, separating changed behavior from its 15 already-correct refusal cases (`review-red.log:138`). The authentication test's refusal assertions pass on the base; its final positive ListBuckets control is what makes that whole test red.

The independent broader checks also pass: 142 gateway unit tests, 310 validator tests, clippy on all targets of the four affected crates with warnings denied, formatting, spelling, docs lint, and rendering/link-auditing all 100 documentation pages (`review-gateway-tests.log:229`, `review-validator-tests.log:586`, `review-clippy.log:1`, `review-render.log:3`). The new end-to-end suite exercises a real in-memory redb gateway and stock Rust AWS SDK, including reverse-ordered scan results, a 10,002-bucket pagination case, 1,024/1,025/50,000-byte stored-name boundaries, metadata read failures, and 24 refused authentication cases. These are executable tests, not a code-read substitute for a missing tool or service (`crates/server/tests/s3_bucket_list_location.rs:176`, `crates/server/tests/s3_bucket_list_location.rs:1130`, `crates/server/tests/s3_bucket_list_location.rs:1179`, `crates/server/tests/s3_bucket_list_location.rs:1573`).

The frozen gates support their stated outcomes, with the following limits:

- **C4-ci: PASS from captured execution.** The log includes fmt, clippy, build, workspace tests, dependency scans, repository guards and DST, ending successfully (`gate-logs/C4-ci.log:5832`). The instance wrapper is outside this bundle; the synthetic target also lacks the advisory-db gitlink required to repeat the complete CI command unchanged. This does not invalidate the original completed run or indicate a patch defect.
- **C4-verify: PASS, independently reproduced.** Its actual counts are 18 failed and one passed before the fix, then 19 passed with it (`gate-logs/C4-verify.log:185`, `review-red.log:175`, `review-restored-green.log:28`).
- **C4-diff-cov: PASS from captured execution.** It measures 337/344 instrumentable changed lines (98.0%); 331 additional changed lines are unscored. This is not a claim that every changed line ran (`gate-logs/C4-diff-cov.log:607`, `gate-logs/C4-diff-cov.log:627`).
- **C5-mutants: partial, non-green, non-gating.** The run stops at its budget after reporting 62/65 mutants, with eight missed (`gate-logs/C5-mutants.log:76`). Those misses concern query-value handling, the two response handlers, default-region selection, root GET dispatch and service-query refusal. The separate server suite explicitly asserts these behaviors (`crates/server/tests/s3_bucket_list_location.rs:1060`, `crates/server/tests/s3_bucket_list_location.rs:1288`, `crates/server/tests/s3_bucket_list_location.rs:1353`, `crates/server/tests/s3_bucket_list_location.rs:1378`); the mutation log does not establish that it exercised those assertions for each mutant. I do not claim an independently completed mutation sweep or newly killed mutants, and found no additional patch defect from the survivors.
- **T4-batch-review: PASS from captured execution.** Three completed passes report no findings (`gate-logs/T4-batch-review.log:10`). **host-tikv: PASS from captured compilation**, for both metadata-tikv and the server selection arms; this does not claim a live TiKV integration run (`gate-logs/host-tikv.log:114`, `gate-logs/host-tikv.log:213`).
- **T4-contribution: N/A.** The PR description is intentionally drafted after Check; the substantive artifact audit remains owed to the mandatory publish rerun (`gate-logs/T4-contribution.log:10`). No human clearance is required for this deferral.

Prior art is now checked beyond the parent-level assertion. I queried merged history for every affected path and inspected the changed-file lists of all 26 returned closed, unmerged PRs. The only overlap, [PR #647](https://github.com/getwyrd/wyrd/pull/647), concerns segmented object reads rather than these bucket operations; its two overlapping patches were inspected. Operation-name searches found the earlier architecture, refactoring and validator work, not an earlier implementation (`review-prior-art.log:49`). Remote main trails the #1221 integration present in this target, so its lack of `bucket.rs` history is expected for this stacked base.

<!-- pdca:leaf-complete -->

### Advisory — adversary

# Adversarial review — #1222 (ListBuckets and GetBucketLocation)

**Verdict: I tried to refute the fix and could not.** I found no input that breaks the brief's success criterion, (A) through (F). The red→green evidence holds up. One small slip is listed below. It does not justify another rebuild on its own.

## Evidence (red→green)

- The red→green proof is real and runs the production path. `gate-logs/C4-verify.log` shows the new file red on the base with production reverted: 18 tests failed, each by assertion (`400 InvalidRequest` on `GET /`, `501` on `?location`), never by a build error. With the fix all 19 pass. The test drives `serve_s3` over a real `Gateway` on redb (`crates/server/tests/s3_bucket_list_location.rs:234-269`), and every bucket is created through #1221's CreateBucket. The store wrapper returns `bucket:` scans in **reverse** order (`:184-186`), so the sort in `crates/server/src/lib.rs:868` is what gets tested, not the store's luck. The test's date helper `rfc3339` (`:606`) copies production's `iso8601` (`crates/gateway-s3/src/listing.rs:32`). The SDK leg checks the date on its own, through the SDK's parser (`:893-903`), so a shared bug would still show.
- The check-gates claim "19 test(s) ran red" (C4-verify row) overstates the evidence. The RED leg in `gate-logs/C4-verify.log` reads `1 passed; 18 failed`. The passing test is `e_other_subresources_stay_refused`, the (E) guard, which the brief expects to be green on the base. The wording comes from the harness, not the patch, and the proof stands. Two side notes: (G) is described as a regression guard (`s3_bucket_list_location.rs:33-36`), but it is red on the base because its last part expects a signed `GET /` to answer `200` (`:1595`). And the (F) test mixes 15 guard rows with 7 rows that tell base from fix, so on the base the guard rows show up only in the failure message ("7 of 22 rows answered wrong"). Neither weakens the proof.
- The T4 batch review's "0 blocking" (`gate-logs/T4-batch-review.log:10-12`) is weak evidence. Each of the three passes used only about 1.4k–2.8k reasoning tokens on a diff of about 2.9k lines. That is no reason to doubt the fix, but it should not count as a second independent check.

## Finding

- `crates/gateway-s3/src/bucket.rs:563` (`unlistable_bucket`) and `crates/server/src/lib.rs:877-879` (the "record under … names the bucket …" error) put the **whole** stored name, and in the second case the whole raw key too, into an error. `record_gateway_error` logs that error twice, as `error` and as `cause_chain` (`crates/gateway-s3/src/error.rs:144-145`, `:155-156`). The diff sets a log bound for exactly this case, `LOGGED_NAME_CHARS = 64` (`bucket.rs:573`, "never the whole of a name that may run to megabytes"), but applies it only to `unresumable_page` (`:580-583`). A concrete case: restore a record `bucket:<"\u{1}" + 1 MiB of "a">`. Every `GET /` then correctly answers `500`, and also writes over 2 MiB of log, because Debug escaping expands each control character and the name is logged twice. A record whose key and name disagree, each 1 MiB, gives about 4 MiB per request. Only authenticated clients can trigger it, and only on a store that already holds a bad record, so the severity is low. The fix is to apply the same 64-character cut to both messages. I am not tagging this NEEDS-HUMAN because it does not justify a rebuild on its own. Fold it into the next change that touches these lines.

## Refutation attempts that failed (where I looked, so the next reviewer can skip them)

- **`location` jumping the classifier (F).** `classify_query` checks the denylist first, then multipart keys (`routing.rs:248`, giving `400`), then `list-type` (`400`), then an allowlist of `{location, x-id}` (`routing.rs:72`, `:239`, giving `501` naming the key). Every key is decoded once, as SigV4 decodes it. I found no key set that reaches `QueryRoute::Location` with another selector beside it. Other methods, object paths and `/` all fall to `Unsupported("location")` (`:245`). Bulk delete refuses `location` by name.
- **Behaviour change I checked and accept.** On an object path, `?location&partNumber=1` (and `PUT /aaa?location&uploads`) now answer `400 InvalidArgument` (`routing.rs:248`), where the base answered `501`. Both are still refusals and never a location document. (F) only pins the bare `GET /aaa/k?location`, which still answers `501`.
- **Paging (C) and the invariant.** Paging resumes strictly after a name (`bucket.rs:522`), and the sort uses the same byte order as the comparison. The empty name and names over 1,024 bytes never get a token: a page that would end on one is refused `500`, and a page that ends the listing is served. A token alone gets a 10,000 page (tested with 10,002 buckets). A forged token for a name over 1,024 bytes is `400`. Tokens built from non-S3 names can contain `+` or `/`. The query decoder leaves a literal `+` alone (`routing.rs:411-429`), and base64 decoding is strict (`checksum.rs:178-210`), so a client that mangles a token gets `400`, never a listing from the top. S3-valid names (`[a-z0-9.-]`) can never produce `+` or `/` in base64 anyway.
- **(B) only buckets.** `bucket_key` (`crates/core/src/metadata.rs:75`) is the only writer under the `bucket:` prefix, so the scan can catch nothing else. `abc`/`abcd` and a real multipart session are tested.
- **(D) region.** CreateBucket refuses any region other than the configured one (`bucket.rs:353-363`), so "configured region" and "the bucket's region" cannot differ. A failing `get` gives `500`, never `404` (`s3_bucket_list_location.rs:1412`).
- **The `list_containers` default returning `Ok(vec![])`** (`crates/gateway-core/src/lib.rs:516-518`) could be a silent success. The only production implementer overrides it (`crates/server/src/lib.rs:809`, `:868`), and the default matches `head_container`'s `false`. Not a defect.
- **Out of scope, existed before this patch.** The `gw!` citations the patch relabels (`crates/validate/src/matrix.rs:331`, `:342`) point at `crates/gateway-s3/src/lib.rs:1797-1826`, but that file has 585 lines. #1221 did the same. Not this diff's problem.

I made no scratch checkouts or builds. The frozen gate logs were enough to judge every gate, so I left nothing behind to clean up.

<!-- pdca:leaf-complete -->

### Advisory — code-review

No findings. The diff is clean on both advisory lenses: introduced correctness bugs and actionable reuse, simplification, or efficiency issues.

Reviewed the patch against the read-only target source, including routing precedence, pagination boundaries, XML rendering, metadata errors, authentication ordering, test assertions, and validator migration. Frozen evidence reports full CI passing, all 19 integration tests passing, and 98.0% instrumented diff coverage. Tests were not rerun in this leaf.

<!-- pdca:leaf-complete -->

### Advisory — security-review

Assets: bucket namespace metadata and credential-protected access (§14.1); boundaries: external clients → S3 gateway (L1) → metadata/container seam (§14.2), within ADR-0046's single-owner Alpha deployment.

No findings. No weakened defence or adverse security effect identified in this diff.

- Authentication still precedes both new routes (`crates/gateway-s3/src/dispatch.rs:54`). The new abuse-case test asserts unsigned, malformed, unknown-key, wrong-secret, altered-request and stale requests return `403`, disclose no bucket document and perform no bucket-record read (`crates/server/tests/s3_bucket_list_location.rs:1568`). This preserves §14.5 External-principal impersonation and supplies §14.6 abuse-case coverage.
- The new reads retain the metadata boundary: listing uses the capped scan and rejects mismatched records (`crates/server/src/lib.rs:868`); continuation tokens are bounded before decoding (`crates/gateway-s3/src/bucket.rs:501`); XML-invalid names and backend failures produce errors. Ambiguous selectors remain refused, including on bulk delete (`crates/gateway-s3/src/routing.rs:209`, `crates/gateway-s3/src/routing.rs:346`). No weakening of §14.2 boundary validation or §14.4 gateway disclosure/tampering defences was found.

No dependency, build-script, CI-action, unsafe-code, transport, cryptographic, lease or GC changes. The single-owner scope remains consistent with ADR-0046; no diff-induced threat-model update is needed.

Reading review only; no build or tests run. Frozen `gate-logs/C4-ci.log` reports all 19 new integration tests passing, including the authentication abuse case.
<!-- pdca:leaf-complete -->

### Finding triage — shadow mode, does not route (docs/finding-triage.md)

Triage unavailable this round: ModuleNotFoundError: No module named 'anthropic'

## 6. NEEDS-HUMAN — items the human must clear before sign-off
- [x] Validation — fitness-to-purpose — Accept the Alpha client contract and operating limits — real SDK loopback checks pass, but whether a fixed owner, whole scans bounded by SCAN_CAP, refused filters and deferred validator checks meet deployment needs is the sign-off decision; `crates/server/tests/s3_bucket_list_location.rs:872`, `crates/server/tests/s3_bucket_list_location.rs:1390`, `docs/design/architecture/06-runtime-view.md:102`.
- [x] **The promised RED result contradicts criterion E.** `brief.md:35-38` says “every leg fails by assertion,” but E (`brief.md:33-34`) requires the existing `501 NotImplemented` refusals for `acl`, `policy`, and `versioning`. Those keys already appear in the denylist (`crates/gateway-s3/src/routing.rs:15-55`), which wins before ordinary bucket dispatch (`crates/gateway-s3/src/dispatch.rs:138`). E is a preservation check, not a RED discriminator. Revise the brief to identify which positive tests must fail on the #1221 base and which regression checks must already pass; record those counts separately.
- [x] **“Move … to supported” leaves a consequential scope decision unresolved.** `brief.md:60-62` budgets matrix rows and their exact-row assertions only. The matrix has two distinct success-side states: `Required` and `SupportedNotChecked { issue }` (`crates/validate/src/matrix.rs:95-105`). Selecting `Required` would leave these operations unexercised because smoke sends their probes only for `Unsupported` rows (`crates/validate/src/smoke.rs:965-976`), and would fail the simulation's explicit row-state assertion (`crates/validate/src/smoke/sim.rs:1113-1130`). Select `SupportedNotChecked` with a concrete follow-up issue in the brief, or explicitly budget the additional validator implementation and acceptance checks. A row edit alone cannot make these operations verified support.
- [x] **The location exception omits the existing mixed-query routing constraint.** `brief.md:58-59` allows bucket GET `location`, while E tests other subresources only on their own (`brief.md:33-34`). A location shortcut ahead of classification could satisfy these examples while returning a location document for a request that also carries a refused selector. The source explicitly documents this interception problem and checks every other selector before its existing bulk-delete shortcut (`crates/gateway-s3/src/dispatch.rs:113-125`); the shared classifier gives denied selectors priority (`crates/gateway-s3/src/routing.rs:159-174`). Revise the brief to preserve that priority when exempting `location`, define mixed location/multipart behavior, and require assertions for combined selectors, including percent-encoded keys. The current single-selector examples do not verify that preservation.
- [x] **Without `max-buckets`, the page size has no limit below `SCAN_CAP`.**
- [x] **The C4-ci gate is "unverifiable" (it timed out), not red.**
- [x] **ListBuckets with no paging parameters returns every bucket in one response, up to `SCAN_CAP` (1,048,576, `crates/traits/src/lib.rs:286`).** When neither `max-buckets` nor `continuation-token` is sent, `crates/gateway-s3/src/bucket.rs:665` leaves `max` as `None`, so `bucket_page` (`:526`) returns the whole set. I probed this through `serve_s3` with 100,000 bucket records. A bare `GET /` gave one `200` of 14.1 MB with 100,000 `<Bucket>` entries and no token, in 0.44 s, and the AWS SDK's unpaged `list_buckets()` read all 100,000. At `SCAN_CAP` that is roughly 150 MB in one response. CreateBucket here has no bucket quota, so any signed caller can push the count that high. The comment at `bucket.rs:605-606` says this is "as S3 answers an unpaginated ListBuckets". That holds only up to 10,000: S3 never returns more than 10,000 buckets in one response, and it refuses unpaginated ListBuckets for accounts allowed more than 10,000 buckets. This doesn't break the brief's invariant, since a whole answer is complete and needs no token, and `docs/design/architecture/06-runtime-view.md:102` documents it ("one with neither gets the whole list"). So it is a scope decision: keep it, refuse unpaged requests above 10,000 as S3 does, or track it as follow-up. If you keep it, correct the S3-parity claim in the comment.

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
- Follow-up: refuse unpaged ListBuckets above 10,000 buckets, as S3 does (#1222 returns up to SCAN_CAP).
- Follow-up: cut bucket names to 64 chars in `unlistable_bucket` and the server's name/key mismatch error (#1222 adversary).
