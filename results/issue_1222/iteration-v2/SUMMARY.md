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
- C4 per-fix red->green: this patch's test red pre-fix, green post-fix: pass — run-verify.sh: PASS — red without the fix, green with it (16 test(s) ran red).
- C4 diff coverage: changed lines executed by the patch's tests: pass — diff coverage 96.9% — 253 of 261 instrumentable changed lines executed (floor 80%); 261 of 502 changed lines were instru
- C5 surviving mutants on the bundle diff (cargo mutants --in-diff): pending — deferred to the settled round (rounds = "settled")

## 4. Conformance (Check — stack)
- T1 Structure: none — (no gate configured)
- T2 Shape: none — (no gate configured)
- T3 Runtime: none — (no gate configured)
- T4 batched multi-pass rubric review (3x codex, union, triaged): fail — review-branch: 3 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_1222/review-
- T4 contribution artifacts complete (user-impact opener + tracker id in both): deferred — pr-description.md not drafted yet — the substantive T4 audit of the contribution artifacts runs at publish
- T4 tikv feature compiles (crate + server selection arms): pass —     Finished `dev` profile [unoptimized + debuginfo] target(s) in 14.34s
- T5 Judgment: none — reviewer + human sign-off
- T5 judgment: → see §5.

## 5. Advisory review (artifact-only, decorrelated)
Reviewer ran without build-notes.md. Summary:

Review #1222: serve S3 ListBuckets and GetBucketLocation with complete bucket enumeration, resumable pages, and shared-classifier selector precedence.

| Item | Verdict | Basis |
|------|---------|-------|
| C1 Spec | PASS | Exact wire outcomes, regression guards, dependency on #1221, and scope exclusions make the requested behavior falsifiable; `brief.md:16`, `brief.md:38`, `brief.md:71`. |
| C2 Reproduction (red pre-fix) | PASS | Independent pre-fix execution compiled and produced 15 assertion failures plus one passing regression guard, matching the missing operations; `review-red.log:400`, `gate-logs/C4-verify.log:155`. |
| C3 Change | PASS | The promised operations, capability declarations, and living architecture updates remain within the brief; `crates/gateway-s3/src/dispatch.rs:99`, `crates/validate/src/matrix.rs:328`, `docs/design/architecture/06-runtime-view.md:102`. |
| C4 Verification (red→green) | PASS | Restoring the patch made all 16 tests pass; 450 gateway/validator regression tests and independent scanners also passed, while frozen logs establish full CI and feature-build completion; `review-green.log:25`, `review-reruns.log:6`, `gate-logs/C4-ci.log:5827`. |
| C5 Causal adequacy | PASS | Enumeration comes from bucket records and location uses shared routing; reversed scans, invalid stored names, and a 10,002-bucket case test the prior failure boundaries, with no capability-probe workaround; `crates/server/src/lib.rs:868`, `crates/server/tests/s3_bucket_list_location.rs:144`, `crates/server/tests/s3_bucket_list_location.rs:978`. |
| T1 Structure | PASS | Backend access stays at the composition root and S3 projection stays behind the container seam; `crates/gateway-core/src/lib.rs:507`, `crates/server/src/lib.rs:868`, `docs/design/architecture/05-building-block-view.md:137`. |
| T2 Shape | PASS | Formatting, docs lint, and diff checks pass; the new test root forbids unsafe code and existing XML escaping is reused; `review-reruns.log:7`, `crates/server/tests/s3_bucket_list_location.rs:36`, `crates/gateway-s3/src/bucket.rs:520`. |
| T3 Runtime | PASS | Real loopback/SDK execution confirms listing, pagination, locations, and refusal behavior; scans fail explicitly and selector combinations preserve stored data; `review-green.log:8`, `crates/server/tests/s3_bucket_list_location.rs:815`, `crates/server/tests/s3_bucket_list_location.rs:1221`. |
| T4 Contribution | FAIL | Complete disposition of F1 is still owed under the review protocol: the three frozen findings describe that one unresolved defect; affected-path prior-art checking is complete; `gate-logs/T4-batch-review.log:13`, `AGENTS.md:221`, `review-prior-art.log:251`. |
| T5 Judgment | NEEDS-HUMAN [impl] | Bound every SDK request and paginator wait — a stalled response can otherwise hang the new tests despite their raw-HTTP timeout; `crates/server/tests/s3_bucket_list_location.rs:258`, `crates/server/tests/s3_bucket_list_location.rs:275`, `AGENTS.md:196`. |
| Validation — fitness-to-purpose | NEEDS-HUMAN | Accept the documented Alpha limits for the intended clients and deployments — a fixed owner, capped full scan, refused filters, and smoke coverage deferred to #735 still require product sign-off despite passing SDK tests; `docs/design/architecture/06-runtime-view.md:102`, `brief.md:80`, `brief.md:92`. |

One implementation concern remains: the new SDK tests need bounded waits. The requested functionality passes independent red→green verification, the prior round's boundary fixes have executable coverage, and the prior-art investigation found no competing bucket-verb implementation. This report is advisory; it does not gate acceptance.

**F1 — SDK test waits lack a deadline.** The client disables stalled-stream protection and supplies no operation timeout (`crates/server/tests/s3_bucket_list_location.rs:246`). Its paginator awaits `pages.next()` directly at line 275; direct ListBuckets and GetBucketLocation requests also await without an outer deadline at lines 729, 863, and 1133. The 30-second `HTTP_TIMEOUT` only bounds `exchange` at line 547, which those SDK requests bypass. A response that stalls can therefore leave a test waiting indefinitely, violating `AGENTS.md:196`. Configure an overall SDK operation timeout or wrap every SDK send/page wait in the existing timeout. Preserve the paginator's page-count bound as well. This is one concern, independently grounded in the target, matching all three entries in `gate-logs/T4-batch-review.log:13`. Successful SDK calls were exercised; a stalled-response experiment was not performed.

**Verification evidence supports the functionality.** In the disposable target I stashed the tracked patch while keeping the new integration test, compiled and ran the red leg, then restored the patch and ran green. Red was **15 failed / 1 passed**, not 16 failures; the frozen gate's “16 test(s) ran red” counts executions. Green was **16 passed**. The wider gateway/validator run was **450 passed / 0 failed**. Formatting, docs lint, statics, conformance, and `git diff --check` passed independently (`review-reruns.log:2`). Reverse-application checking confirms the target still contains the supplied patch; no implementation edits were made.

The frozen gate rows are adjudicated as follows. Instance-scoped wrappers were not invoked from the target, and their absence is not a defect.

| Gate | Verdict | Evidence |
|------|---------|----------|
| C4-ci | PASS | Captured fmt, clippy, build, tests, dependency checks, conformance, and DST end in “all checks passed”; `gate-logs/C4-ci.log:5827`. Full CI was not independently repeated. |
| C4-verify | PASS | Frozen 15 assertion failures / 1 guard pass become 16 passes, independently reproduced; `gate-logs/C4-verify.log:14`, `gate-logs/C4-verify.log:155`, `review-green.log:25`. |
| C4-diff-cov | PASS | 253/261 instrumentable changed lines executed (96.9%); 241 changed lines were unscored, so this is not whole-diff coverage; `gate-logs/C4-diff-cov.log:623`. Not independently repeated. |
| C5-mutants | N/A | Pending for the settled round, not an executed green result; no mutation result is claimed here; `check-gates.json:69`. |
| T4-batch-review | FAIL | Three entries independently reduce to F1, still present in the target; `gate-logs/T4-batch-review.log:13`. |
| T4-contribution | N/A | Contribution artifacts are absent by design; the substantive audit re-runs at publish; `gate-logs/T4-contribution.log:10`. |
| host-tikv | PASS | Both requested feature-enabled clippy builds completed successfully; `gate-logs/host-tikv.log:114`, `gate-logs/host-tikv.log:213`. No live TiKV service test is claimed or required by this brief. |

**Prior art and review boundaries are accounted for.** Default-branch commit history was queried separately for all 14 affected paths. All 26 closed/unmerged PRs returned by the repository search had their changed-file lists checked against those paths. Only #647 overlapped; its two overlapping patches concern segmented chunk maps, not bucket verbs (`review-prior-art.log:251`, `review-prior-art.log:278`). The history includes the ListObjects container-seam precedent and #668's capability migration (`review-prior-art.log:279`). This discharges the earlier prior-art uncertainty.

Code citations are relative to `$PDCA_TARGET`; brief, gate, and reviewer-log citations are relative to this report's directory. The supplied target contains #1221 and supported both executable legs, so no stale-target caveat applies. No `INTEGRATION.md` was present. No external dependency named in the brief remains unexercised (`brief.md:96`). The reversed-scan wrapper increases the ordering test's ability to detect a missing sort; the primary tests still run through the real server, redb, and SDK. Existing tracked deferrals, including #735, remain settled and are not raised as new defects.

<!-- pdca:leaf-complete -->

### Advisory — adversary

# Adversarial review — #1222 (ListBuckets + GetBucketLocation)

I re-ran the red→green proof myself on a scratch copy of `$PDCA_TARGET`. Green: 16/16 pass. Red, with the six production files put back to `HEAD`: 15 fail, and `e_other_subresources_stay_refused` passes, as the brief says it should (it is a regression guard). The test drives the real `wyrd_server::cli::serve_s3` over a real `Gateway`. The only test double is a store wrapper that reverses the `bucket:` scan order and can make that scan fail, so the production sort and the error path both run. The evidence holds. One routing case breaks the fix:

- NEEDS-HUMAN [impl] — `crates/gateway-s3/src/routing.rs:215-226`: `location` still outranks operation keys that are on no list. I confirmed this end to end through `serve_s3`. `GET /aaa?location&abac`, `?location&session` and `?location&metadataConfiguration` each return **`200` with a `LocationConstraint` document**. On the base all three returned `501 NotImplemented`, because `location` was on the denylist. So this is a regression the patch introduces, and it breaks the brief's (F) rule: "`location` routes to GetBucketLocation only when no other operation-selecting key is present". The classifier only blocks denylisted keys, multipart keys and `list-type`. The doc comment at `routing.rs:66-67` says `list-type` is "the one operation-selecting key on that route that is neither denylisted nor a multipart key". The same crate says otherwise at `crates/gateway-s3/src/bucket.rs:30-36`: S3 adds bucket configurations over time (`?metadataJournalTable`, `?abac`) that no list names, which is why #1221 gave CreateBucket an allowlist (`CREATE_BUCKET_QUERY_KEYS = ["x-id"]`, checked with `DecodedQuery::key_outside`). Suggested fix: route to `QueryRoute::Location` only when `query.key_outside(&["location", "x-id"])` is `None`, and refuse any other key (`501`, naming it). Then add `?location&abac` and `?location&session` to the (F) table at `crates/server/tests/s3_bucket_list_location.rs:1168` and to the unit test in `crates/gateway-s3/src/tests/routing.rs`. Severity is low: the request is made up and the answer only reads. But it is a concrete counterexample to the rule the reviewer accepted as met.
- NEEDS-HUMAN [impl] — `crates/server/tests/s3_bucket_list_location.rs:258`: the gating T4 finding is valid, not noise. The SDK client turns off stalled-stream protection and sets no operation timeout, so the `send().await` and `pages.next().await` calls (e.g. `:267-275`, `:1134`) have no time limit. Only the raw-HTTP `exchange` is bounded by `HTTP_TIMEOUT`. The doc comment at `:245` says it "mirrors `s3_list_objects.rs::sdk_client`", which is the older unbounded pattern. Newer tests in the repo already set the limit: `crates/server/tests/s3_multipart_parts.rs:825-827` and `crates/server/tests/s3_multipart_complete.rs:708-710` use `TimeoutConfig::builder().operation_timeout(HTTP_TIMEOUT)`. Copying that pattern fixes it.
- NEEDS-HUMAN [impl] — `crates/gateway-s3/src/bucket.rs:674`: no test runs GetBucketLocation's `Err` arm (the diff-coverage log lists it as `MISS`). The test store can fail scans but not `get`. If someone changed that arm to answer `404 NoSuchBucket`, the tests would still pass, and a client would be told an existing bucket is absent whenever the store fails. That is the rubric's "absent vs. error" class. Add a failing-`get` switch to `Shared` and assert `500 InternalError` for `GET /aaa?location`, as `b_a_listing_the_store_cannot_finish_is_an_internal_error` does for the scan.
- Note, not a patch defect: the C4-verify summary in `check-gates.json` ("16 test(s) ran red") overstates. Its own log and my re-run both show 15 red and 1 guard passing. The brief asks for the red count and the guard count to be kept separate, so don't copy the gate's number into the record.

## What I tried that did not break the fix

- **Paging:** `bucket_page` resumes from a name, not a position, using `partition_point(<= after)` over a list sorted by bytes. The token is canonical base64, and an empty token is refused. A request with only a token gets a 10,000 page, and a page that exactly fills `max` carries no token. I could not get a page to lose or repeat a bucket.
- **Mutations that the tests catch:** removing the server-side sort, removing the key/name check, changing `<=` to `<`, removing the token-only default, removing the `list-type` check, and dropping the empty-name check. Each one turns a test red.
- **Things outside the scan prefix:** objects, multipart sessions and `abc`/`abcd`. `bucket:` is the only key family with that prefix (`crates/core/src/metadata.rs:75`).
- **Removing `location` from the denylist:** the denylist has no other users. Bulk delete refuses `location` by name (`routing.rs:329-336`, tested). `PUT`/`DELETE`/`HEAD /aaa?location` and `GET /aaa/k?location` still return `501`. A multipart write carrying `location` returns `400` before any write.
- **The service path `/`:** subresource, multipart and filter keys are all refused. `GET /?list-type=2` and `?max-keys=1` get the listing, as S3 ignores keys it does not use. Other methods on `/` keep returning `400`.
- **Region discovery:** `sigv4.rs:422` requires requests to be signed for the configured region, so a client that signs its GetBucketLocation for `us-east-1` against an `eu-west-1` gateway gets `403`. That is existing SigV4 behaviour the patch didn't touch, and the brief scopes location to the configured region, so I am not counting it against this diff.
<!-- pdca:leaf-complete -->

### Advisory — code-review

- NEEDS-HUMAN [impl] — `crates/server/tests/s3_bucket_list_location.rs:258`: **Bound the new SDK requests.** `sdk()` disables stalled-stream protection without configuring an operation timeout. The paginator's `pages.next().await` at `crates/server/tests/s3_bucket_list_location.rs:275` and the direct SDK sends can therefore wait indefinitely if a response stalls; `HTTP_TIMEOUT` only bounds the separate raw-HTTP helper. Configure the SDK operation timeout using the existing pattern at `crates/server/tests/s3_multipart_complete.rs:708`, or wrap every SDK exchange in a timeout. This confirms the frozen batch-review finding, counted once despite its three duplicate reports.

No additional correctness defects or material reuse/simplification concerns found in this diff. Validation used the frozen evidence: CI passed; the new integration suite passed all 16 tests, with 15 assertion failures and one passing regression guard before the fix. No tests were rerun and the target was not modified.

<!-- pdca:leaf-complete -->

### Advisory — security-review

Assets: metadata/namespace (bucket names and creation times); boundaries: Internet → S3 gateway (L1) → zonal metadata (L4), within ADR-0046's single-owner Alpha scope.

- No security findings; no adverse security effect identified. Both new read routes remain behind SigV4 verification (`crates/gateway-s3/src/dispatch.rs:52`, `crates/gateway-s3/src/dispatch.rs:103`; §14.2 gateway boundary, §14.5 External-principal impersonation). The complete-or-error metadata scan retains `SCAN_CAP` and rejects mismatched records (`crates/server/src/lib.rs:869`). Stored names are validated and XML-escaped before rendering (`crates/gateway-s3/src/bucket.rs:612`), and conflicting selectors remain refused, including on bulk delete (`crates/gateway-s3/src/routing.rs:334`; §14.4 Gateway tampering/information disclosure). The added regressions assert refusal of scan failures, unrepresentable names, and mixed selectors (`crates/server/tests/s3_bucket_list_location.rs:815`, `crates/server/tests/s3_bucket_list_location.rs:882`, `crates/server/tests/s3_bucket_list_location.rs:1162`; §14.6). No dependency, unsafe-code, transport, GC, fencing, or admission defence is changed.

Read-only review of the patch, target source/design, and frozen gate evidence; no build or test suite was run. No threat-model update is required by these changes.

<!-- pdca:leaf-complete -->

### Finding triage — shadow mode, does not route (docs/finding-triage.md)

Triage unavailable this round: ModuleNotFoundError: No module named 'anthropic'

## 6. NEEDS-HUMAN — items the human must clear before sign-off
- [ ] T5 Judgment — Bound every SDK request and paginator wait — a stalled response can otherwise hang the new tests despite their raw-HTTP timeout; `crates/server/tests/s3_bucket_list_location.rs:258`, `crates/server/tests/s3_bucket_list_location.rs:275`, `AGENTS.md:196`.
- [ ] Validation — fitness-to-purpose — Accept the documented Alpha limits for the intended clients and deployments — a fixed owner, capped full scan, refused filters, and smoke coverage deferred to #735 still require product sign-off despite passing SDK tests; `docs/design/architecture/06-runtime-view.md:102`, `brief.md:80`, `brief.md:92`.
- [ ] `crates/gateway-s3/src/routing.rs:215-226`: `location` still outranks operation keys that are on no list. I confirmed this end to end through `serve_s3`. `GET /aaa?location&abac`, `?location&session` and `?location&metadataConfiguration` each return **`200` with a `LocationConstraint` document**. On the base all three returned `501 NotImplemented`, because `location` was on the denylist. So this is a regression the patch introduces, and it breaks the brief's (F) rule: "`location` routes to GetBucketLocation only when no other operation-selecting key is present". The classifier only blocks denylisted keys, multipart keys and `list-type`. The doc comment at `routing.rs:66-67` says `list-type` is "the one operation-selecting key on that route that is neither denylisted nor a multipart key". The same crate says otherwise at `crates/gateway-s3/src/bucket.rs:30-36`: S3 adds bucket configurations over time (`?metadataJournalTable`, `?abac`) that no list names, which is why #1221 gave CreateBucket an allowlist (`CREATE_BUCKET_QUERY_KEYS = ["x-id"]`, checked with `DecodedQuery::key_outside`). Suggested fix: route to `QueryRoute::Location` only when `query.key_outside(&["location", "x-id"])` is `None`, and refuse any other key (`501`, naming it). Then add `?location&abac` and `?location&session` to the (F) table at `crates/server/tests/s3_bucket_list_location.rs:1168` and to the unit test in `crates/gateway-s3/src/tests/routing.rs`. Severity is low: the request is made up and the answer only reads. But it is a concrete counterexample to the rule the reviewer accepted as met.
- [ ] `crates/server/tests/s3_bucket_list_location.rs:258`: the gating T4 finding is valid, not noise. The SDK client turns off stalled-stream protection and sets no operation timeout, so the `send().await` and `pages.next().await` calls (e.g. `:267-275`, `:1134`) have no time limit. Only the raw-HTTP `exchange` is bounded by `HTTP_TIMEOUT`. The doc comment at `:245` says it "mirrors `s3_list_objects.rs::sdk_client`", which is the older unbounded pattern. Newer tests in the repo already set the limit: `crates/server/tests/s3_multipart_parts.rs:825-827` and `crates/server/tests/s3_multipart_complete.rs:708-710` use `TimeoutConfig::builder().operation_timeout(HTTP_TIMEOUT)`. Copying that pattern fixes it.
- [ ] `crates/gateway-s3/src/bucket.rs:674`: no test runs GetBucketLocation's `Err` arm (the diff-coverage log lists it as `MISS`). The test store can fail scans but not `get`. If someone changed that arm to answer `404 NoSuchBucket`, the tests would still pass, and a client would be told an existing bucket is absent whenever the store fails. That is the rubric's "absent vs. error" class. Add a failing-`get` switch to `Shared` and assert `500 InternalError` for `GET /aaa?location`, as `b_a_listing_the_store_cannot_finish_is_an_internal_error` does for the scan.
- [ ] `crates/server/tests/s3_bucket_list_location.rs:258`: **Bound the new SDK requests.** `sdk()` disables stalled-stream protection without configuring an operation timeout. The paginator's `pages.next().await` at `crates/server/tests/s3_bucket_list_location.rs:275` and the direct SDK sends can therefore wait indefinitely if a response stalls; `HTTP_TIMEOUT` only bounds the separate raw-HTTP helper. Configure the SDK operation timeout using the existing pattern at `crates/server/tests/s3_multipart_complete.rs:708`, or wrap every SDK exchange in a timeout. This confirms the frozen batch-review finding, counted once despite its three duplicate reports.
- [ ] C5 surviving mutants on the bundle diff (cargo mutants --in-diff) NEVER RAN — deferred to the settled round, which did not run on this patch; `pdca run <id>` runs it
- [ ] T4 batched multi-pass rubric review (3x codex, union, triaged) FAILED (gating) — review-branch: 3 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_1222/review-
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
- Iteration delta (if iterating): Auto-iterate (round 2): rebuilding for the implementation-level findings — T5 Judgment — Bound every SDK request and paginator wait — a stalled response can otherwise hang the new tests despite their raw-HTTP timeout; `crates/server/tests/s3_bucket_list_location.rs:258`, `crates/server/tests/s3_bucket_list_location.rs:275`, `AGENTS.md:196`.; `crates/gateway-s3/src/routing.rs:215-226`: `location` still outranks operation keys that are on no list. I confirmed this end to end through `serve_s3`. `GET /aaa?location&abac`, `?location&session` and `?location&metadataConfiguration` each return **`200` with a `LocationConstraint` document**. On the base all three returned `501 NotImplemented`, because `location` was on the denylist. So this is a regression the patch introduces, and it breaks the brief's (F) rule: "`location` routes to GetBucketLocation only when no other operation-selecting key is present". The classifier only blocks denylisted keys, multipart keys and `list-type`. The doc comment at `routing.rs:66-67` says `list-type` is "the one operation-selecting key on that route that is neither denylisted nor a multipart key". The same crate says otherwise at `crates/gateway-s3/src/bucket.rs:30-36`: S3 adds bucket configurations over time (`?metadataJournalTable`, `?abac`) that no list names, which is why #1221 gave CreateBucket an allowlist (`CREATE_BUCKET_QUERY_KEYS = ["x-id"]`, checked with `DecodedQuery::key_outside`). Suggested fix: route to `QueryRoute::Location` only when `query.key_outside(&["location", "x-id"])` is `None`, and refuse any other key (`501`, naming it). Then add `?location&abac` and `?location&session` to the (F) table at `crates/server/tests/s3_bucket_list_location.rs:1168` and to the unit test in `crates/gateway-s3/src/tests/routing.rs`. Severity is low: the request is made up and the answer only reads. But it is a concrete counterexample to the rule the reviewer accepted as met.; `crates/server/tests/s3_bucket_list_location.rs:258`: the gating T4 finding is valid, not noise. The SDK client turns off stalled-stream protection and sets no operation timeout, so the `send().await` and `pages.next().await` calls (e.g. `:267-275`, `:1134`) have no time limit. Only the raw-HTTP `exchange` is bounded by `HTTP_TIMEOUT`. The doc comment at `:245` says it "mirrors `s3_list_objects.rs::sdk_client`", which is the older unbounded pattern. Newer tests in the repo already set the limit: `crates/server/tests/s3_multipart_parts.rs:825-827` and `crates/server/tests/s3_multipart_complete.rs:708-710` use `TimeoutConfig::builder().operation_timeout(HTTP_TIMEOUT)`. Copying that pattern fixes it.; `crates/gateway-s3/src/bucket.rs:674`: no test runs GetBucketLocation's `Err` arm (the diff-coverage log lists it as `MISS`). The test store can fail scans but not `get`. If someone changed that arm to answer `404 NoSuchBucket`, the tests would still pass, and a client would be told an existing bucket is absent whenever the store fails. That is the rubric's "absent vs. error" class. Add a failing-`get` switch to `Shared` and assert `500 InternalError` for `GET /aaa?location`, as `b_a_listing_the_store_cannot_finish_is_an_internal_error` does for the scan.; `crates/server/tests/s3_bucket_list_location.rs:258`: **Bound the new SDK requests.** `sdk()` disables stalled-stream protection without configuring an operation timeout. The paginator's `pages.next().await` at `crates/server/tests/s3_bucket_list_location.rs:275` and the direct SDK sends can therefore wait indefinitely if a response stalls; `HTTP_TIMEOUT` only bounds the separate raw-HTTP helper. Configure the SDK operation timeout using the existing pattern at `crates/server/tests/s3_multipart_complete.rs:708`, or wrap every SDK exchange in a timeout. This confirms the frozen batch-review finding, counted once despite its three duplicate reports.; T4 batched multi-pass rubric review (3x codex, union, triaged) FAILED (gating) — review-branch: 3 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_1222/review-. Deferred, not addressed here: 3 finding(s) that need human judgment, held in deferred-findings.json for the human at handover — not build work
- By / date: auto-iterate / 2026-12-13

## 10. Act candidates (hints for the next Act review)
- Plan advisory: 3 finding(s); brief revised: yes (plan-advisory-*.md)
- (empty is the common case)
