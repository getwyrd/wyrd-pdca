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
- C4 per-fix red->green: this patch's test red pre-fix, green post-fix: pass — run-verify.sh: PASS — red without the fix, green with it (18 test(s) ran red).
- C4 diff coverage: changed lines executed by the patch's tests: pass — diff coverage 97.9% — 329 of 336 instrumentable changed lines executed (floor 80%); 336 of 665 changed lines were instru
- C5 surviving mutants on the bundle diff (cargo mutants --in-diff): pending — deferred to the settled round (rounds = "settled")

## 4. Conformance (Check — stack)
- T1 Structure: none — (no gate configured)
- T2 Shape: none — (no gate configured)
- T3 Runtime: none — (no gate configured)
- T4 batched multi-pass rubric review (3x codex, union, triaged): pass — review-branch: 0 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_1222/review-
- T4 contribution artifacts complete (user-impact opener + tracker id in both): deferred — pr-description.md not drafted yet — the substantive T4 audit of the contribution artifacts runs at publish
- T4 tikv feature compiles (crate + server selection arms): pass —     Finished `dev` profile [unoptimized + debuginfo] target(s) in 14.39s
- T5 Judgment: none — reviewer + human sign-off
- T5 judgment: → see §5.

## 5. Advisory review (artifact-only, decorrelated)
Reviewer ran without build-notes.md. Summary:

The #1222 implementation of S3 ListBuckets and GetBucketLocation has no confirmed implementation defects; affected-path prior art and fitness-to-purpose remain human decisions.

| Item | Verdict | Basis |
|------|---------|-------|
| C1 Spec | PASS | The exact bucket set, ordering, paging/refusal contract, location answers, and selector precedence are falsifiable and scoped to the two read operations; `brief.md:16`, `brief.md:38`, `brief.md:71`. |
| C2 Reproduction (red pre-fix) | PASS | Independently withholding the tracked fix while retaining its new test produces 17 assertion failures and one passing regression guard, with no build failure; `review-red.log:262`, `review-red.log:416`. |
| C3 Change | PASS | The change stays within the container seam, S3 routing/documents, validator migration, and living architecture updates authorized by the brief; `crates/gateway-core/src/lib.rs:516`, `crates/server/src/lib.rs:868`, `crates/validate/src/matrix.rs:328`, `docs/design/architecture/06-runtime-view.md:102`. |
| C4 Verification (red→green) | PASS | Restoring the patch independently yields 18/18 passes and the gateway/validator regression run yields 452 passes; frozen full CI also completes successfully; `review-green.log:27`, `review-regressions.log:164`, `review-regressions.log:540`, `gate-logs/C4-ci.log:5831`. |
| C5 Causal adequacy | PASS | The missing operations are supplied at the shared routing and metadata seams, with resumed-page and refusal boundaries exercised; no optional-capability probe masks a load-time cause; `crates/gateway-s3/src/dispatch.rs:105`, `crates/gateway-s3/src/routing.rs:214`, `crates/server/tests/s3_bucket_list_location.rs:1045`. |
| T1 Structure | PASS | Metadata access stays at the composition root and the protocol consumes a container-vocabulary trait; the validator remains independent in its normal dependencies; `crates/gateway-core/src/lib.rs:235`, `crates/server/src/lib.rs:868`, `review-guards.log:4`. |
| T2 Shape | PASS | Strict paging inputs, XML-safe stored names, and distinct absent/error answers preserve usable SDK documents and explicit refusals; `crates/gateway-s3/src/bucket.rs:462`, `crates/gateway-s3/src/bucket.rs:674`, `crates/gateway-s3/src/bucket.rs:732`, `crates/server/tests/s3_bucket_list_location.rs:872`. |
| T3 Runtime | PASS | One complete-or-error scan and deterministic sort preserve the bounded seam; oversized outgoing cursors fail before a successful page is emitted, and SDK waits are bounded; `crates/server/src/lib.rs:858`, `crates/gateway-s3/src/bucket.rs:494`, `crates/gateway-s3/src/bucket.rs:670`, `crates/server/tests/s3_bucket_list_location.rs:260`. |
| T4 Contribution | NEEDS-HUMAN | Confirm prior art by every affected path across merged history and closed/rejected work — the supplied target has only a synthetic base and no remote/archive, so the parent-level assertion cannot establish this; `review-prior-art.log:3`, `review-prior-art.log:8`, `review-prior-art.log:35`, `brief.md:105`. |
| T5 Judgment | PASS | The previous implementation findings are addressed and exercised; the declared Alpha limitations and tracked validator deferral remain explicit, with no new scope decision identified; `crates/server/tests/s3_bucket_list_location.rs:996`, `crates/server/tests/s3_bucket_list_location.rs:1045`, `crates/server/tests/s3_bucket_list_location.rs:1278`, `crates/server/tests/s3_bucket_list_location.rs:1317`, `crates/validate/src/matrix.rs:328`. |
| Validation — fitness-to-purpose | NEEDS-HUMAN | Accept the documented single-owner/configured-region behavior, refused ListBuckets filters, bounded materialized listing, and supported-but-unchecked smoke status for the intended Alpha clients — passing in-process SDK tests establishes behavior, not deployment suitability; `docs/design/architecture/06-runtime-view.md:102`, `crates/validate/src/matrix.rs:328`, `crates/server/tests/s3_bucket_list_location.rs:738`. |

The independent evidence supports the implementation verdict. In the supplied disposable target, `git stash push` retained the untracked test while restoring the production base; `cargo test --offline --locked -p wyrd-server --test s3_bucket_list_location` compiled and failed by assertion (17 failed, one guard passed). After `git stash pop`, the identical command passed all 18 tests. The base is the synthetic commit `93b0f7a`, identified as source base `43cf44596cab8e0531a06fb99dc7a2b372abb197`; CreateBucket is present and exercised. The final `git apply --reverse --check patch.diff` succeeded, confirming that the patch is restored. No stale-target or missing-prerequisite defect was inferred.

Additional independent checks passed:

- `cargo test --offline --locked -p wyrd-gateway-s3 -p wyrd-validate --lib --tests`: 452 passed, zero failures or ignored tests, including the capability matrix, real gateway probe answers, and smoke loopback tests (`review-regressions.log:239`, `review-regressions.log:465`, `review-regressions.log:540`).
- `git diff --check`, `cargo fmt --all -- --check`, `typos`, and documentation lint: all exit zero (`review-scanners.log:1`).
- The actual xtask `blackbox-guard`, `conformance`, and `statics` commands: all exit zero; conformance reports five valid and six invalid vectors passing (`review-guards.log:1`).

The frozen gates provide additional evidence, with the limits below; these full gate runs were not independently repeated.

| Gate | Verdict | Evidence and limit |
|------|---------|--------------------|
| C4-ci | PASS | The captured output includes formatting, clippy, workspace tests, dependency scans, conformance, and DST, ending with all checks passed; `gate-logs/C4-ci.log:32`, `gate-logs/C4-ci.log:5110`, `gate-logs/C4-ci.log:5831`. |
| C4-verify | PASS | The log shows 18 green tests and a red result of 17 failures plus one passing guard, matching the independent rerun; its phrase “18 test(s) ran red” is the suite size, not the failure count; `gate-logs/C4-verify.log:14`, `gate-logs/C4-verify.log:171`. |
| C4-diff-cov | PASS | The captured run reports 329/336 instrumentable changed lines executed, 97.9%, with 473 tests; uninstrumented lines are explicitly excluded, so this is not complete branch coverage; `gate-logs/C4-diff-cov.log:626`. |
| T4-batch-review | PASS | The captured three passes report no findings and zero blocking items; this is supporting review evidence, not proof of affected-path prior art; `gate-logs/T4-batch-review.log:10`. |
| T4-contribution | N/A | The contribution artifacts are absent by design at Check; their substantive audit is owed at publish, not to human clearance now; `gate-logs/T4-contribution.log:10`. |
| host-tikv | PASS | Both required feature compilations finish successfully; this establishes compilation, not a live TiKV deployment exercise, which the brief does not require; `gate-logs/host-tikv.log:2`, `gate-logs/host-tikv.log:114`, `gate-logs/host-tikv.log:213`. |

`C5-mutants` is explicitly pending until the settled round; no mutation verdict is claimed (`check-gates.json:69`). The brief declares no external dependencies, and the independent exercise compiled the real server, redb adapter, and SDK. The scan-order/error wrapper forwards to real redb and deliberately exposes adverse ordering and failures; it does not replace a missing required backend. The provided standing rubric was applied, including settled tracked deferrals. No `INTEGRATION.md` is present in the supplied target (`review-prior-art.log:36`).

The only unresolved contribution evidence is prior art: path-specific history queries ran for all 14 affected files, but the available history contains just the synthetic base and no closed/rejected-work evidence (`review-prior-art.log:8`). This remains a human confirmation, not a patch defect. Source citations above resolve under `$PDCA_TARGET`; brief, gate, and reviewer-log citations resolve in the review directory. No builder rationale was consulted and no implementation edits were made.
<!-- pdca:leaf-complete -->

### Advisory — adversary

# Adversarial review — #1222 ListBuckets and GetBucketLocation (iteration 4)

Bottom line: I tried to refute the fix and could not. I re-ran the red→green myself, read every routing path that `location` can reach, ran three mutations, and sent edge-case requests through `serve_s3`. One finding needs a human decision: unpaged listings above 10,000 buckets. One doc phrase is loose. Nothing here blocks.

## The evidence

- **Red→green reproduced independently.** I ran this on a scratch copy of `$PDCA_TARGET` with a fresh build dir. With the fix, `cargo test -p wyrd-server --test s3_bucket_list_location` gives 18/18. With the six production files put back to the base and the test kept, 17 tests fail on assertions. The answers in those failures come from the real gateway: `GET /` gives `400 InvalidRequest`, `?location` gives `501`, and `location&uploads` gives `501` where the test wants `400`. Only the (E) guard `e_other_subresources_stay_refused` passes on the base. So the test runs the production path through `serve_s3`, not a copy of it. The gate's summary "18 test(s) ran red" (`check-gates.json`, C4-verify `path_line`) is a miscount: the real split is 17 red and 1 guard, as the brief wants recorded. The cause is the harness wording, not the patch.
- **Evidence gap, not a fix defect.** (F) puts red rows and guard rows in one function, `crates/server/tests/s3_bucket_list_location.rs:1317`. On the base it panics at row 5 (`location&uploads`, `:1328`). So the guard rows after it never ran on the base: `location&abac`, `PUT`/`DELETE /aaa?location`, `GET /aaa/k?location` and `POST ?delete&location`. Their "green on the base" status is inferred from the old denylist, not observed. They do run and pass after the fix, which is what a regression guard is for.
- **Mutations are caught.** I made three changes and each one failed the new test:
  - `<=` changed to `<` in `bucket_page`'s `partition_point` (`crates/gateway-s3/src/bucket.rs:532`): 4 tests fail.
  - The default page of 10,000 for a request carrying only a token removed (`bucket.rs:665`): 1 test fails.
  - The sort removed from `list_containers` (`crates/server/src/lib.rs:889`): 8 tests fail.

  No test passes by accident. The test store returns scans in reverse order, so the sort is really what gets tested.

## The fix

- NEEDS-HUMAN [human] — **ListBuckets with no paging parameters returns every bucket in one response, up to `SCAN_CAP` (1,048,576, `crates/traits/src/lib.rs:286`).** When neither `max-buckets` nor `continuation-token` is sent, `crates/gateway-s3/src/bucket.rs:665` leaves `max` as `None`, so `bucket_page` (`:526`) returns the whole set. I probed this through `serve_s3` with 100,000 bucket records. A bare `GET /` gave one `200` of 14.1 MB with 100,000 `<Bucket>` entries and no token, in 0.44 s, and the AWS SDK's unpaged `list_buckets()` read all 100,000. At `SCAN_CAP` that is roughly 150 MB in one response. CreateBucket here has no bucket quota, so any signed caller can push the count that high. The comment at `bucket.rs:605-606` says this is "as S3 answers an unpaginated ListBuckets". That holds only up to 10,000: S3 never returns more than 10,000 buckets in one response, and it refuses unpaginated ListBuckets for accounts allowed more than 10,000 buckets. This doesn't break the brief's invariant, since a whole answer is complete and needs no token, and `docs/design/architecture/06-runtime-view.md:102` documents it ("one with neither gets the whole list"). So it is a scope decision: keep it, refuse unpaged requests above 10,000 as S3 does, or track it as follow-up. If you keep it, correct the S3-parity claim in the comment.
- **Doc wording, optional.** `docs/design/architecture/06-runtime-view.md:102` says paging "loses and repeats nothing, even across a create or a delete between pages". My probe: create `bbb` and `ccc`, read page 1 with `max-buckets=1` (gives `bbb` plus a token), create `aaa`, then resume. The paged result is `[bbb, ccc]` while the store holds `[aaa, bbb, ccc]`. S3 behaves the same way, and the code comment at `crates/gateway-s3/src/bucket.rs:518-520` states it correctly ("none that existed throughout is skipped"). Only the architecture doc overstates it. I don't think this is worth a rebuild round on its own.

## Attempted, could not refute

- **`location` jumping the classifier** (`crates/gateway-s3/src/routing.rs:214-253`). The denylist still runs first. A multipart key or `list-type` beside `location` gives `400`. Any key outside `location`/`x-id` gives `501` naming that key, and a key that isn't printable ASCII is refused without being echoed. Every other method, the object path and the service path give `501`. All of this works in decoded spellings too. The only route that skips `classify_query` is bulk delete, and the patch adds `location` to its refusal list (`routing.rs:348`). Nothing else reads `UNSUPPORTED_SUBRESOURCES`, so dropping `location` from the denylist opens no other path.
- **Odd requests I probed end to end:**
  - `GET /aaa?location&x-id=ListObjectsV2` → `200` location document. `x-id` is treated as selecting nothing, as #1221's CreateBucket allowlist treats it, and S3 does not route on `x-id`. It is read-only either way, so I didn't raise it.
  - `GET /aaa?location=acl` → `200`. The value is ignored, as S3 ignores it.
  - `GET /?list-type=2` and `GET /?max-keys=1` → plain ListBuckets. Those are ListObjects parameters, which ListBuckets does not take.
  - `HEAD /` and `PUT /` → `400`, unchanged.
- **Only buckets.** The `bucket:` scan prefix is shared by no other key family (`crates/core/src/metadata.rs:56-120`). A record whose key disagrees with its name, or that doesn't decode, fails the listing with `500` instead of being skipped (`crates/server/src/lib.rs:868-890`).
- **Can't-carry names and tokens.** An empty name, a name XML 1.0 can't carry, and a page ending on a name over 1,024 bytes each give a `500`, never a `200` that is malformed or can't be resumed. A token-only request is capped at 10,000. A forged or over-long token gives `400`. All of these are exercised end to end by the new test.
- **`GET /` taking over something else.** No deploy manifest or validator path uses `GET /` as a health or reachability probe, so routing it to ListBuckets breaks no probe (rubric: probes and readiness).
- **Trait default.** `list_containers` answers empty by default (`crates/gateway-core/src/lib.rs:516`). That matches the existing `head_container` and `list_container` defaults, and the only production impl overrides it. The test double `StoredMetaGateway` would list no buckets despite having one, but it is not production. Not raised.
- **Pre-existing, not filed against this diff.**
  - The new `head_container` and `list_containers` awaits have no deadline. Neither do the existing `head_bucket` and `list_objects` awaits; `gateway-s3` has no request deadline anywhere.
  - The matrix `gw!` citations point at `crates/gateway-s3/src/lib.rs:1797-1826`, but that file has 585 lines. Every row's citation is stale, not just the two this patch relabels.

<!-- pdca:leaf-complete -->

### Advisory — code-review

No introduced correctness bugs found. The frozen CI and focused 18-test suite passed; I did not rerun builds.

- NEEDS-HUMAN [impl] — `crates/gateway-s3/src/bucket.rs:462`: Low-priority reuse opportunity: `parse_max_buckets` duplicates the canonical decimal grammar in `routing::parse_part_number` (`crates/gateway-s3/src/routing.rs:179`). Reuse that parser and apply the `1..=10_000` bound, following `multipart_listing::page_size` (`crates/gateway-s3/src/multipart_listing.rs:124`). This preserves the accepted inputs while keeping sign, whitespace, and leading-zero handling in one place. This is an optional simplification, not a correctness defect.

<!-- pdca:leaf-complete -->

### Advisory — security-review

Assets: metadata/namespace (bucket names, creation times, existence); boundaries: Internet → S3 gateway (L1) → metadata store, within ADR-0046's single-owner Alpha scope.

- NEEDS-HUMAN [impl] — Missing authentication abuse-case coverage for the new namespace reads. The new suite signs every request through its helper (`crates/server/tests/s3_bucket_list_location.rs:329`) or credentialed SDK (`crates/server/tests/s3_bucket_list_location.rs:269`); it never asserts that anonymous or invalidly signed ListBuckets/GetBucketLocation requests are refused. Existing unsigned-request tests exercise object paths (`crates/server/tests/s3_http_wire.rs:241`, `crates/gateway-s3/src/tests.rs:650`), leaving a route-specific bypass unguarded. Add cases for both new reads asserting `403`, no bucket document, and no container lookup/scan before authentication succeeds. This pins **§14.5 External-principal impersonation** at the **§14.2 L1 boundary**, as required by **§14.6 Abuse-case tests**. The current dispatcher authenticates first (`crates/gateway-s3/src/dispatch.rs:54`); this is a missing regression test, not an observed authentication bypass.

No implementation-level weakening of an existing defence was found. The patch preserves selector refusals, bounded token decoding, complete-or-error scans, and generic client-facing backend errors. It adds no dependency, unsafe code, TLS change, or destructive storage path. Alpha's whole-store bucket listing follows ADR-0046 decision 4; it does not remove an existing tenant partition.

Reading review only; no builds or tests run. Frozen evidence reports passing CI and all 18 new integration tests passing.
<!-- pdca:leaf-complete -->

### Finding triage — shadow mode, does not route (docs/finding-triage.md)

Triage unavailable this round: ModuleNotFoundError: No module named 'anthropic'

## 6. NEEDS-HUMAN — items the human must clear before sign-off
- [ ] T4 Contribution — Confirm prior art by every affected path across merged history and closed/rejected work — the supplied target has only a synthetic base and no remote/archive, so the parent-level assertion cannot establish this; `review-prior-art.log:3`, `review-prior-art.log:8`, `review-prior-art.log:35`, `brief.md:105`.
- [ ] Validation — fitness-to-purpose — Accept the documented single-owner/configured-region behavior, refused ListBuckets filters, bounded materialized listing, and supported-but-unchecked smoke status for the intended Alpha clients — passing in-process SDK tests establishes behavior, not deployment suitability; `docs/design/architecture/06-runtime-view.md:102`, `crates/validate/src/matrix.rs:328`, `crates/server/tests/s3_bucket_list_location.rs:738`.
- [ ] **ListBuckets with no paging parameters returns every bucket in one response, up to `SCAN_CAP` (1,048,576, `crates/traits/src/lib.rs:286`).** When neither `max-buckets` nor `continuation-token` is sent, `crates/gateway-s3/src/bucket.rs:665` leaves `max` as `None`, so `bucket_page` (`:526`) returns the whole set. I probed this through `serve_s3` with 100,000 bucket records. A bare `GET /` gave one `200` of 14.1 MB with 100,000 `<Bucket>` entries and no token, in 0.44 s, and the AWS SDK's unpaged `list_buckets()` read all 100,000. At `SCAN_CAP` that is roughly 150 MB in one response. CreateBucket here has no bucket quota, so any signed caller can push the count that high. The comment at `bucket.rs:605-606` says this is "as S3 answers an unpaginated ListBuckets". That holds only up to 10,000: S3 never returns more than 10,000 buckets in one response, and it refuses unpaginated ListBuckets for accounts allowed more than 10,000 buckets. This doesn't break the brief's invariant, since a whole answer is complete and needs no token, and `docs/design/architecture/06-runtime-view.md:102` documents it ("one with neither gets the whole list"). So it is a scope decision: keep it, refuse unpaged requests above 10,000 as S3 does, or track it as follow-up. If you keep it, correct the S3-parity claim in the comment.
- [ ] `crates/gateway-s3/src/bucket.rs:462`: Low-priority reuse opportunity: `parse_max_buckets` duplicates the canonical decimal grammar in `routing::parse_part_number` (`crates/gateway-s3/src/routing.rs:179`). Reuse that parser and apply the `1..=10_000` bound, following `multipart_listing::page_size` (`crates/gateway-s3/src/multipart_listing.rs:124`). This preserves the accepted inputs while keeping sign, whitespace, and leading-zero handling in one place. This is an optional simplification, not a correctness defect.
- [ ] Missing authentication abuse-case coverage for the new namespace reads. The new suite signs every request through its helper (`crates/server/tests/s3_bucket_list_location.rs:329`) or credentialed SDK (`crates/server/tests/s3_bucket_list_location.rs:269`); it never asserts that anonymous or invalidly signed ListBuckets/GetBucketLocation requests are refused. Existing unsigned-request tests exercise object paths (`crates/server/tests/s3_http_wire.rs:241`, `crates/gateway-s3/src/tests.rs:650`), leaving a route-specific bypass unguarded. Add cases for both new reads asserting `403`, no bucket document, and no container lookup/scan before authentication succeeds. This pins **§14.5 External-principal impersonation** at the **§14.2 L1 boundary**, as required by **§14.6 Abuse-case tests**. The current dispatcher authenticates first (`crates/gateway-s3/src/dispatch.rs:54`); this is a missing regression test, not an observed authentication bypass.
- [ ] C5 surviving mutants on the bundle diff (cargo mutants --in-diff) NEVER RAN — deferred to the settled round, which did not run on this patch; `pdca run <id>` runs it
- [ ] **The promised RED result contradicts criterion E.** `brief.md:35-38` says “every leg fails by assertion,” but E (`brief.md:33-34`) requires the existing `501 NotImplemented` refusals for `acl`, `policy`, and `versioning`. Those keys already appear in the denylist (`crates/gateway-s3/src/routing.rs:15-55`), which wins before ordinary bucket dispatch (`crates/gateway-s3/src/dispatch.rs:138`). E is a preservation check, not a RED discriminator. Revise the brief to identify which positive tests must fail on the #1221 base and which regression checks must already pass; record those counts separately.
- [ ] **“Move … to supported” leaves a consequential scope decision unresolved.** `brief.md:60-62` budgets matrix rows and their exact-row assertions only. The matrix has two distinct success-side states: `Required` and `SupportedNotChecked { issue }` (`crates/validate/src/matrix.rs:95-105`). Selecting `Required` would leave these operations unexercised because smoke sends their probes only for `Unsupported` rows (`crates/validate/src/smoke.rs:965-976`), and would fail the simulation's explicit row-state assertion (`crates/validate/src/smoke/sim.rs:1113-1130`). Select `SupportedNotChecked` with a concrete follow-up issue in the brief, or explicitly budget the additional validator implementation and acceptance checks. A row edit alone cannot make these operations verified support.
- [ ] **The location exception omits the existing mixed-query routing constraint.** `brief.md:58-59` allows bucket GET `location`, while E tests other subresources only on their own (`brief.md:33-34`). A location shortcut ahead of classification could satisfy these examples while returning a location document for a request that also carries a refused selector. The source explicitly documents this interception problem and checks every other selector before its existing bulk-delete shortcut (`crates/gateway-s3/src/dispatch.rs:113-125`); the shared classifier gives denied selectors priority (`crates/gateway-s3/src/routing.rs:159-174`). Revise the brief to preserve that priority when exempting `location`, define mixed location/multipart behavior, and require assertions for combined selectors, including percent-encoded keys. The current single-selector examples do not verify that preservation.
- [ ] **Without `max-buckets`, the page size has no limit below `SCAN_CAP`.**
- [ ] **The C4-ci gate is "unverifiable" (it timed out), not red.**

## 7. Proven / not proven
- Proven by which oracle: gates overall = pass (stub oracles).
- Unproven / needs manual run: anything flagged in §6.

## 8. Ready-to-ship attachments
- patch.diff
- tracker-comment.md     (ALWAYS, every tracker item)
- build-notes.md         (builder rationale — for the human, not the reviewer)

## 9. Check sign-off                     ← human completes Check here
- Disposition confirmed / overridden:
- Outcome: iterated-to-Do
- Iteration delta (if iterating): Auto-iterate (round 4): rebuilding for the implementation-level findings — T4 Contribution — Confirm prior art by every affected path across merged history and closed/rejected work — the supplied target has only a synthetic base and no remote/archive, so the parent-level assertion cannot establish this; `review-prior-art.log:3`, `review-prior-art.log:8`, `review-prior-art.log:35`, `brief.md:105`.; `crates/gateway-s3/src/bucket.rs:462`: Low-priority reuse opportunity: `parse_max_buckets` duplicates the canonical decimal grammar in `routing::parse_part_number` (`crates/gateway-s3/src/routing.rs:179`). Reuse that parser and apply the `1..=10_000` bound, following `multipart_listing::page_size` (`crates/gateway-s3/src/multipart_listing.rs:124`). This preserves the accepted inputs while keeping sign, whitespace, and leading-zero handling in one place. This is an optional simplification, not a correctness defect.; Missing authentication abuse-case coverage for the new namespace reads. The new suite signs every request through its helper (`crates/server/tests/s3_bucket_list_location.rs:329`) or credentialed SDK (`crates/server/tests/s3_bucket_list_location.rs:269`); it never asserts that anonymous or invalidly signed ListBuckets/GetBucketLocation requests are refused. Existing unsigned-request tests exercise object paths (`crates/server/tests/s3_http_wire.rs:241`, `crates/gateway-s3/src/tests.rs:650`), leaving a route-specific bypass unguarded. Add cases for both new reads asserting `403`, no bucket document, and no container lookup/scan before authentication succeeds. This pins **§14.5 External-principal impersonation** at the **§14.2 L1 boundary**, as required by **§14.6 Abuse-case tests**. The current dispatcher authenticates first (`crates/gateway-s3/src/dispatch.rs:54`); this is a missing regression test, not an observed authentication bypass.. Deferred, not addressed here: 4 finding(s) that need human judgment, held in deferred-findings.json for the human at handover — not build work
- By / date: auto-iterate / 2026-12-13

## 10. Act candidates (hints for the next Act review)
- Plan advisory: 3 finding(s); brief revised: yes (plan-advisory-*.md)
- (empty is the common case)
