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
- C4 per-fix red->green: this patch's test red pre-fix, green post-fix: pass — run-verify.sh: PASS — red without the fix, green with it (17 test(s) ran red).
- C4 diff coverage: changed lines executed by the patch's tests: pass — diff coverage 97.4% — 258 of 265 instrumentable changed lines executed (floor 80%); 265 of 530 changed lines were instru
- C5 surviving mutants on the bundle diff (cargo mutants --in-diff): pending — deferred to the settled round (rounds = "settled")

## 4. Conformance (Check — stack)
- T1 Structure: none — (no gate configured)
- T2 Shape: none — (no gate configured)
- T3 Runtime: none — (no gate configured)
- T4 batched multi-pass rubric review (3x codex, union, triaged): fail — review-branch: 2 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_1222/review-
- T4 contribution artifacts complete (user-impact opener + tracker id in both): deferred — pr-description.md not drafted yet — the substantive T4 audit of the contribution artifacts runs at publish
- T4 tikv feature compiles (crate + server selection arms): pass —     Finished `dev` profile [unoptimized + debuginfo] target(s) in 14.61s
- T5 Judgment: none — reviewer + human sign-off
- T5 judgment: → see §5.

## 5. Advisory review (artifact-only, decorrelated)
Reviewer ran without build-notes.md. Summary:

Review #1222 — S3 ListBuckets and GetBucketLocation: one reproduced pagination defect remains despite the supplied tests passing.

| Item | Verdict | Basis |
|------|---------|-------|
| C1 Spec | PASS | Exact bucket membership, paging, region responses and selector precedence are falsifiable requirements; `brief.md:21`, `brief.md:38`, `brief.md:58`. |
| C2 Reproduction (red pre-fix) | PASS | Reverting the tracked patch produces 16 assertion failures and one passing regression guard, with no build failure; `review-red.log:154`. |
| C3 Change | PASS | The patch stays within container enumeration, the two S3 read operations, validator alignment and living documentation; `crates/server/src/lib.rs:868`, `crates/validate/src/matrix.rs:328`, `docs/design/architecture/06-runtime-view.md:102`. |
| C4 Verification (red→green) | PASS | Independent restore yields 17/17 passing tests; frozen full CI passes, while the local CI retry encounters the snapshot's missing advisory gitlink, not a patch defect; `review-green-restored.log:26`, `gate-logs/C4-ci.log:5828`, `review-ci.log:4673`. |
| C5 Causal adequacy | NEEDS-HUMAN [impl] | Fix F1 so every successful truncated page can be resumed — an accepted long stored name produces a cursor the SDK cannot send, stranding later buckets; `crates/gateway-s3/src/bucket.rs:509`, `review-probe.log:3`. |
| T1 Structure | PASS | Storage ownership remains at the composition root and the gateway seam stays protocol-neutral, as ADR-0046 requires; `crates/gateway-core/src/lib.rs:507`, `crates/server/src/lib.rs:868`. |
| T2 Shape | PASS | Shared query classification preserves operation precedence, and record/XML failures remain explicit rather than silently dropping buckets; `crates/gateway-s3/src/routing.rs:214`, `crates/server/src/lib.rs:873`, `crates/gateway-s3/src/bucket.rs:615`. |
| T3 Runtime | FAIL | F1 violates the paging contract in the real SDK: replaying the emitted 66,668-byte token panics with `InvalidUri(TooLong)`; `crates/gateway-s3/src/bucket.rs:477`, `review-probe.log:6`. |
| T4 Contribution | FAIL | The batch review's two reports describe the same confirmed F1; affected-path prior art is checked, and the publication-artifact audit is deferred by design; `gate-logs/T4-batch-review.log:13`, `review-prior-art.md:2`, `gate-logs/T4-contribution.log:10`. |
| T5 Judgment | PASS | Prior selector, SDK-timeout and location-read-error concerns are addressed with discriminating coverage; no optional-capability probe or load-time symptom guard was added; `crates/gateway-s3/src/routing.rs:239`, `crates/server/tests/s3_bucket_list_location.rs:258`, `crates/server/tests/s3_bucket_list_location.rs:1161`. |
| Validation — fitness-to-purpose | NEEDS-HUMAN | Decide whether the resulting Alpha CLI/SDK behavior meets the intended workflows after F1 is corrected — automated interoperability does not replace product acceptance of the documented owner, filter and scan-limit behavior; `brief.md:11`, `docs/design/architecture/06-runtime-view.md:102`. |

**F1 — A successful page can issue an unusable continuation token (P2).** A restored bucket record with a 50,000-byte XML-safe name is accepted by the real redb-backed store and the new enumeration path. When it ends a truncated page, `encode_bucket_token` expands the name without a transport bound (`crates/gateway-s3/src/bucket.rs:477`, `crates/gateway-s3/src/bucket.rs:509`). The name check only rejects empty or XML-unrepresentable names (`crates/gateway-s3/src/bucket.rs:523`). S3 CreateBucket's naming limit does not protect records written outside that front door; the native creation seam also lacks that limit (`crates/server/src/lib.rs:825`).

The independent probe runs the supplied `serve_s3` harness against the actual patched libraries, with two stored names: the long name and `zzz`. A page of one succeeds and carries a 66,668-byte token. Asking the stock AWS SDK for the next page panics during URI construction, so `zzz` cannot be reached by following that successful response (`review-probe.log:3`, `review-probe.log:6`). This confirms the frozen batch finding once, rather than counting its two duplicate reports as separate defects.

Issue a bounded cursor, or explicitly refuse a page whose cursor cannot fit a replay request, accounting for percent-encoding and request-target overhead. Add a transport-level regression that follows the emitted token; do not silently omit the bucket. The saved probe is `review-probe.rs:1299`, runnable from this directory as `TMPDIR="$PWD" ./review-probe --exact reviewer_long_stored_name_has_replayable_cursor --nocapture`. Production sources were not edited.

**Verification supports the normal paths but does not discharge F1.** The independent stash/restore run confirms 16 red assertions plus one passing guard before the fix, then 17 passing tests after restoration. The three affected validator suites independently pass 30, 58 and 51 tests (139 total); both TiKV feature-check commands also complete successfully (`review-validator.log:75`, `review-validator.log:139`, `review-validator.log:196`, `review-tikv.log:105`, `review-tikv.log:204`). Commands and restoration evidence are recorded in `review-reruns.log:1` and `review-stash.log:1`. Reverse-applicability checking confirms the target still matches `patch.diff`.

**The local CI failure is a snapshot caveat.** The disposable target's index has no `.github/advisory-db` gitlink. Consequently the existing advisory-pin test fails and the advisory database check cannot run (`review-ci.log:4673`, `review-ci.log:4691`; check at `xtask/tests/advisory_db.rs:67`). The completed rerun reports exactly those two failed checks; its remaining checks, including conformance, statics, deployment guards and DST, pass (`review-ci.log:4692`, `review-ci.log:5359`). The frozen original-worktree log actually fetches and pins the advisory database and completes full CI (`gate-logs/C4-ci.log:5114`, `gate-logs/C4-ci.log:5828`). C4 therefore uses that frozen evidence for full CI and the independent execution for red→green; it does not claim that the local full CI run is green. The target's production source is readable, matches the patch and compiles; there is no stale-source compilation finding.

Remaining gate dispositions:

- **C4 diff coverage — PASS from frozen evidence:** 258/265 instrumentable changed lines executed (97.4%); 265 further changed lines are unscored. The instance-scoped wrapper was not independently rerun; its captured output is the evidence (`gate-logs/C4-diff-cov.log:603`, `gate-logs/C4-diff-cov.log:623`).
- **C5 mutants — N/A this round:** `check-gates.json` schedules this gate for the settled round; no mutation result is claimed.
- **T4 contribution artifacts — N/A:** the artifacts are drafted after Check and the substantive audit must rerun at publish (`gate-logs/T4-contribution.log:10`).
- **Prior art — PASS:** all 14 affected paths were checked against main's history and closed PR mentions; actual changed-file lists were inspected for all 26 returned closed-unmerged PRs. Only #647 overlaps, and inspection shows unrelated segmented-object work. No earlier implementation of these two bucket operations was found (`review-prior-art.md:2`, full results in `review-prior-art.json`). The tracked #735 validator and #1226 create-race deferrals are not reopened.

<!-- pdca:leaf-complete -->

### Advisory — adversary

# Adversarial review — #1222 (ListBuckets, GetBucketLocation)

**Evidence re-run.** In a scratch copy of `$PDCA_TARGET` I ran the new test with the fix: 17 of 17 pass. I then reverted the five production files to the base and kept the test: 16 fail by assertion, and 1 passes. The one that passes is `e_other_subresources_stay_refused`, the (E) regression guard, which the brief expects to be green on the base. So the red→green proof holds. The test runs the real production path: `serve_s3` over the real `Gateway` on redb. Its only wrapper (`Shared`) returns the `bucket:` scan in reverse order, which the trait allows, so the listing's own sort really is exercised.

## Findings

- NEEDS-HUMAN [impl] — `crates/gateway-s3/src/bucket.rs:509` (token built at `:477`, written into the page at `:639`): **the continuation token has no size limit, so a `200` page can carry a token that the next request cannot send.** I confirmed this end to end, and the result is worse than the open T4 gating finding says (`gate-logs/T4-batch-review.log:13`).
  - **Setup:** store a bucket record named `a` × 50,000 beside `aaa` and `zzz`, then page with `max-buckets=1`.
  - **Result:** page 2 is a `200` with a 66,668-byte token. Sending that token back gets `HTTP/1.1 414 URI Too Long` from hyper (the HTTP server library), which caps the request target at 65,534 bytes.
  - **The SDK crashes instead of erroring.** The stock `aws-sdk-s3` 1.163 paginator does not return an error. It **panics** inside the SDK (`aws-sdk-s3-1.163.0/src/operation/list_buckets.rs:306`, `valid request: http::Error(InvalidUri(TooLong))`), because the `http` crate has the same 65,534-byte cap.
  - **The size threshold is lower than the T4 finding's 50 KB.** The SDK percent-encodes `+` and `/` in the token, so a 24,601-byte name also panics the paginator. That name is `m` followed by 8,200 × U+EFFF, and is legal XML 1.0.
  - **Scope:** a plain `GET /` with no paging still lists all three buckets. Only paging breaks.
  - **Why the patch is answerable for this:** `bucket.rs:520-522` and `docs/design/architecture/06-runtime-view.md:102` both say the listing handles names that "a restore or a hand edit can leave". The brief's invariant (`brief.md:58-61`) says every page "either lets it resume … or is refused". This is also the rubric's *protocol input* class: size limits must allow for the worst-case **encoded** form.
  - **Fix:** if a truncated page's token, at its worst-case percent-encoded size (3 × its length), would exceed a fixed limit well under 65,534 bytes (say 8 KiB), refuse the page `500`. Name the bucket in the log, the way `unlistable_bucket` already does.
  - **Test to add:** a stored name of about 25 KB that ends a page. Assert `500`, and assert the SDK paginator ends in an `Err`, not a panic. Run the paginator in a spawned task so a panic shows up as a test failure, not an abort.
  - **The other option** is a recorded rejection, under the rubric's "do not iterate review rounds chasing silence". This is round 3, and only a restore or hand edit reaches the case. But the SDK panic makes that harder to justify, and the fix is a few lines.

- Gate wording only, not the patch: `gate-logs/C4-verify.log:167` says "17 test(s) ran red", but the RED run itself (`:164`) is 1 passed, 16 failed. The proof holds; only the gate's count is wrong.

## Tried to refute, could not

- **(F) selector order.** I sent these through `serve_s3`:
  - `GET /aaa?location=foo`, `?location&location` and `?location&x-id=a&x-id=b` all return GetBucketLocation, which is harmless.
  - `?location&versionId=1` and `?location&encoding-type=url` return `501` naming the other key.
  - `?Location` (capital L) is ListObjects, the same as on the base, so it is outside this diff.
  - `HEAD`, `PUT`, `POST` and `DELETE /` keep the base's `400`.
  - No location document is ever returned beside another selector.
- **Service path.** `GET /?list-type=2`, `?max-keys=1`, `?x-id=ListBuckets` and `?Location` all list buckets. S3 also ignores unknown keys, and (C) only covers the paging parameters, which are served correctly.
- **Scan prefix.** `bucket_key("")` is `bucket:` (`crates/core/src/metadata.rs:75-77`). ADR-0046's deletion fence key is `bucket-deleting:{name}`, which does not share that prefix, so #1224 will not leak extra records into the listing.
- **Trait default.** `list_containers` defaults to `Ok(vec![])` (`crates/gateway-core/src/lib.rs:516`). Only `wyrd-server`'s `Gateway` overrides `create_container`, so no gateway can create buckets and then list none.
- **Sort and resume.** Because the test store returns the scan reversed, `c_paging_parameters_are_never_silently_ignored` and `c_a_token_alone_gets_a_page_of_ten_thousand` would catch any of these: a dropped sort, `<` instead of `<=` in `partition_point` (`bucket.rs:503`), or a missing 10,000 default for a token-only request.
- **Unbounded await.** `list_containers().await` has no timeout, but no S3 handler bounds its store call (ListObjects and HeadBucket don't either). That is not new debt from this diff.

<!-- pdca:leaf-complete -->

### Advisory — code-review

- NEEDS-HUMAN [impl] — `crates/gateway-s3/src/bucket.rs:509`: **A successful page can issue an unusable continuation token.** The token encodes the entire stored name, while `bucket_name_text` only rejects empty or XML-invalid names (`crates/gateway-s3/src/bucket.rs:523`) and the new scan accepts longer names when the record matches its key (`crates/server/src/lib.rs:873`). A 50,000-byte XML-safe name produces a 66,668-byte token, already beyond the HTTP URI ceiling before query encoding and overhead. If that name ends a truncated page, the client cannot follow its token to the remaining buckets. Use a bounded cursor or explicitly fail the page before returning `200` when its continuation cannot fit; account for percent-encoding and cover the stored-name boundary. This confirms one distinct defect reported twice in the frozen batch-review evidence.

No additional correctness or material reuse, simplification, or efficiency findings. Reviewed the diff against the target source and frozen gate evidence; no tests were rerun and no target files were changed.

<!-- pdca:leaf-complete -->

### Advisory — security-review

Assets: metadata/namespace and stored-object integrity through shared delete routing; boundaries: Internet → S3 gateway (L1) → metadata/namespace store (§14.1–§14.2).

No security findings. No adverse security effect or weakening of an existing defence was identified in this diff.

- Authentication still precedes both new routes (`crates/gateway-s3/src/dispatch.rs:54`, `crates/gateway-s3/src/dispatch.rs:105`). Listing all bucket records follows ADR-0046 decision 4's single-owner Alpha scope; it does not bypass an existing tenant partition (§14.5 External-principal impersonation; §14.5 Cross-tenant read / traversal).
- The new scan preserves the bounded, complete-or-error metadata contract and rejects mismatched records (`crates/server/src/lib.rs:869`). XML-unrepresentable names and backend read failures return errors; internal diagnostics remain outside client responses (`crates/gateway-s3/src/bucket.rs:615`, `crates/gateway-s3/src/bucket.rs:677`, `crates/gateway-s3/src/error.rs:326`). No new credential disclosure was found (§14.2 metadata boundary; §14.4 Information disclosure).
- Removing `location` from the denylist preserves conflicting-selector refusals and explicitly retains the bulk-delete fence (`crates/gateway-s3/src/routing.rs:214`, `crates/gateway-s3/src/routing.rs:345`). Regression assertions check refusals and that stored objects remain intact (`crates/server/tests/s3_bucket_list_location.rs:1200`); metadata-failure and invalid-name cases also assert failure (`crates/server/tests/s3_bucket_list_location.rs:830`, `crates/server/tests/s3_bucket_list_location.rs:897`, `crates/server/tests/s3_bucket_list_location.rs:1161`). These preserve the relevant gateway boundary protections (§14.4 Tampering; §14.6–§14.7).

Read-only review against the target threat model, SECURITY.md and relevant ADRs. No builds or tests were run. Frozen gate evidence reports CI success and all 17 new integration tests passing. The separate batch-review pagination findings do not establish an additional security weakening. No supply-chain change or threat-model update is required by the reviewed changes.
<!-- pdca:leaf-complete -->

### Finding triage — shadow mode, does not route (docs/finding-triage.md)

Triage unavailable this round: ModuleNotFoundError: No module named 'anthropic'

## 6. NEEDS-HUMAN — items the human must clear before sign-off
- [ ] C5 Causal adequacy — Fix F1 so every successful truncated page can be resumed — an accepted long stored name produces a cursor the SDK cannot send, stranding later buckets; `crates/gateway-s3/src/bucket.rs:509`, `review-probe.log:3`.
- [ ] Validation — fitness-to-purpose — Decide whether the resulting Alpha CLI/SDK behavior meets the intended workflows after F1 is corrected — automated interoperability does not replace product acceptance of the documented owner, filter and scan-limit behavior; `brief.md:11`, `docs/design/architecture/06-runtime-view.md:102`.
- [ ] `crates/gateway-s3/src/bucket.rs:509` (token built at `:477`, written into the page at `:639`): **the continuation token has no size limit, so a `200` page can carry a token that the next request cannot send.** I confirmed this end to end, and the result is worse than the open T4 gating finding says (`gate-logs/T4-batch-review.log:13`).
- [ ] `crates/gateway-s3/src/bucket.rs:509`: **A successful page can issue an unusable continuation token.** The token encodes the entire stored name, while `bucket_name_text` only rejects empty or XML-invalid names (`crates/gateway-s3/src/bucket.rs:523`) and the new scan accepts longer names when the record matches its key (`crates/server/src/lib.rs:873`). A 50,000-byte XML-safe name produces a 66,668-byte token, already beyond the HTTP URI ceiling before query encoding and overhead. If that name ends a truncated page, the client cannot follow its token to the remaining buckets. Use a bounded cursor or explicitly fail the page before returning `200` when its continuation cannot fit; account for percent-encoding and cover the stored-name boundary. This confirms one distinct defect reported twice in the frozen batch-review evidence.
- [ ] C5 surviving mutants on the bundle diff (cargo mutants --in-diff) NEVER RAN — deferred to the settled round, which did not run on this patch; `pdca run <id>` runs it
- [ ] T4 batched multi-pass rubric review (3x codex, union, triaged) FAILED (gating) — review-branch: 2 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_1222/review-
- [ ] **The promised RED result contradicts criterion E.** `brief.md:35-38` says “every leg fails by assertion,” but E (`brief.md:33-34`) requires the existing `501 NotImplemented` refusals for `acl`, `policy`, and `versioning`. Those keys already appear in the denylist (`crates/gateway-s3/src/routing.rs:15-55`), which wins before ordinary bucket dispatch (`crates/gateway-s3/src/dispatch.rs:138`). E is a preservation check, not a RED discriminator. Revise the brief to identify which positive tests must fail on the #1221 base and which regression checks must already pass; record those counts separately.
- [ ] **“Move … to supported” leaves a consequential scope decision unresolved.** `brief.md:60-62` budgets matrix rows and their exact-row assertions only. The matrix has two distinct success-side states: `Required` and `SupportedNotChecked { issue }` (`crates/validate/src/matrix.rs:95-105`). Selecting `Required` would leave these operations unexercised because smoke sends their probes only for `Unsupported` rows (`crates/validate/src/smoke.rs:965-976`), and would fail the simulation's explicit row-state assertion (`crates/validate/src/smoke/sim.rs:1113-1130`). Select `SupportedNotChecked` with a concrete follow-up issue in the brief, or explicitly budget the additional validator implementation and acceptance checks. A row edit alone cannot make these operations verified support.
- [ ] **The location exception omits the existing mixed-query routing constraint.** `brief.md:58-59` allows bucket GET `location`, while E tests other subresources only on their own (`brief.md:33-34`). A location shortcut ahead of classification could satisfy these examples while returning a location document for a request that also carries a refused selector. The source explicitly documents this interception problem and checks every other selector before its existing bulk-delete shortcut (`crates/gateway-s3/src/dispatch.rs:113-125`); the shared classifier gives denied selectors priority (`crates/gateway-s3/src/routing.rs:159-174`). Revise the brief to preserve that priority when exempting `location`, define mixed location/multipart behavior, and require assertions for combined selectors, including percent-encoded keys. The current single-selector examples do not verify that preservation.
- [ ] **Without `max-buckets`, the page size has no limit below `SCAN_CAP`.**
- [ ] **The C4-ci gate is "unverifiable" (it timed out), not red.**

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
- Iteration delta (if iterating): Auto-iterate (round 3): rebuilding for the implementation-level findings — C5 Causal adequacy — Fix F1 so every successful truncated page can be resumed — an accepted long stored name produces a cursor the SDK cannot send, stranding later buckets; `crates/gateway-s3/src/bucket.rs:509`, `review-probe.log:3`.; `crates/gateway-s3/src/bucket.rs:509` (token built at `:477`, written into the page at `:639`): **the continuation token has no size limit, so a `200` page can carry a token that the next request cannot send.** I confirmed this end to end, and the result is worse than the open T4 gating finding says (`gate-logs/T4-batch-review.log:13`).; `crates/gateway-s3/src/bucket.rs:509`: **A successful page can issue an unusable continuation token.** The token encodes the entire stored name, while `bucket_name_text` only rejects empty or XML-invalid names (`crates/gateway-s3/src/bucket.rs:523`) and the new scan accepts longer names when the record matches its key (`crates/server/src/lib.rs:873`). A 50,000-byte XML-safe name produces a 66,668-byte token, already beyond the HTTP URI ceiling before query encoding and overhead. If that name ends a truncated page, the client cannot follow its token to the remaining buckets. Use a bounded cursor or explicitly fail the page before returning `200` when its continuation cannot fit; account for percent-encoding and cover the stored-name boundary. This confirms one distinct defect reported twice in the frozen batch-review evidence.; T4 batched multi-pass rubric review (3x codex, union, triaged) FAILED (gating) — review-branch: 2 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_1222/review-. Deferred, not addressed here: 3 finding(s) that need human judgment, held in deferred-findings.json for the human at handover — not build work
- By / date: auto-iterate / 2026-12-13

## 10. Act candidates (hints for the next Act review)
- Plan advisory: 3 finding(s); brief revised: yes (plan-advisory-*.md)
- (empty is the common case)
