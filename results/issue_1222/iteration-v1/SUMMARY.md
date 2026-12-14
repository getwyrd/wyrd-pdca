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
- C4 Wyrd gate: cargo xtask ci (fmt/clippy/build/test/deny/conformance): unverifiable — gate exceeded its 7200s timeout
- C4 per-fix red->green: this patch's test red pre-fix, green post-fix: pass — run-verify.sh: PASS — red without the fix, green with it (10 test(s) ran red).
- C4 diff coverage: changed lines executed by the patch's tests: pass — diff coverage 87.2% — 198 of 227 instrumentable changed lines executed (floor 80%); 227 of 418 changed lines were instru
- C5 surviving mutants on the bundle diff (cargo mutants --in-diff): pending — deferred to the settled round (rounds = "settled")

## 4. Conformance (Check — stack)
- T1 Structure: none — (no gate configured)
- T2 Shape: none — (no gate configured)
- T3 Runtime: none — (no gate configured)
- T4 batched multi-pass rubric review (3x codex, union, triaged): fail — review-branch: 8 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_1222/review-
- T4 contribution artifacts complete (user-impact opener + tracker id in both): deferred — pr-description.md not drafted yet — the substantive T4 audit of the contribution artifacts runs at publish
- T4 tikv feature compiles (crate + server selection arms): pass —     Finished `dev` profile [unoptimized + debuginfo] target(s) in 14.51s
- T5 Judgment: none — reviewer + human sign-off
- T5 judgment: → see §5.

## 5. Advisory review (artifact-only, decorrelated)
Reviewer ran without build-notes.md. Summary:

Review of #1222’s S3 ListBuckets and GetBucketLocation implementation: the specified core behavior passes, but three ListBuckets defects require builder iteration.

| Item | Verdict | Basis |
|------|---------|-------|
| C1 Spec | PASS | The requested bucket-record semantics, selector precedence, exact status/code outcomes, and scope exclusions are falsifiable and consistent with ADR-0046; `brief.md:18`, `brief.md:71`, `docs/design/adr/0046-bucket-model-real-namespace.md:98`. |
| C2 Reproduction (red pre-fix) | PASS | Independently stashing production changes while retaining the new test produced 9 assertion failures and 1 passing regression test, with the expected root-path 400 and location 501 responses; `review-red.log:352`, `crates/server/tests/s3_bucket_list_location.rs:281`. |
| C3 Change | PASS | The changes address the specified routes, seam, validator migration, and living documentation within the agreed scope; `crates/gateway-s3/src/dispatch.rs:103`, `crates/validate/src/matrix.rs:328`, `docs/design/architecture/06-runtime-view.md:102`. |
| C4 Verification (red→green) | NEEDS-HUMAN | Obtain a completed required CI verdict — the independent fix test turns green, but the frozen 7,200-second CI timeout and bounded reviewer retry do not establish full-suite success or a patch-caused failure; `review-green.log:19`, `gate-logs/C4-ci.log:7`, `review-reruns.log:11`. |
| C5 Causal adequacy | NEEDS-HUMAN [impl] | Fix F1–F3 and cover their boundary cases — accepted stored names can yield unreadable XML or unusable continuation tokens, and token-only requests violate the default page limit; `crates/gateway-s3/src/bucket.rs:580`, `crates/gateway-s3/src/bucket.rs:501`, `crates/gateway-s3/src/bucket.rs:546`. |
| T1 Structure | PASS | Container semantics remain behind the narrow gateway seam, with metadata access at the composition root and S3 rendering in the protocol crate; `crates/gateway-core/src/lib.rs:516`, `crates/server/src/lib.rs:868`, `crates/gateway-s3/src/bucket.rs:518`. |
| T2 Shape | PASS | The implementation follows existing response/query helpers, updates the living architecture, and passes formatting, documentation checks, and workspace clippy; `crates/gateway-s3/src/bucket.rs:597`, `docs/design/architecture/05-building-block-view.md:137`, `review-reruns.log:11`. |
| T3 Runtime | FAIL | A token-only continuation returned 10,001 buckets and no further token, exceeding S3’s 10,000 default despite remaining below the metadata scan cap; `crates/gateway-s3/src/bucket.rs:546`, `crates/traits/src/lib.rs:286`, `review-edgecases.log:203`. |
| T4 Contribution | NEEDS-HUMAN | Confirm prior art by affected path across merged history and closed/rejected work — this bundle has only a synthetic base commit and no remote, while the brief supplies only a parent-level claim; `review-prior-art.log:20`, `brief.md:105`. |
| T5 Judgment | PASS | The fix addresses dispatch and record enumeration directly without a capability-probe workaround; paging is permitted, and the explicit #735 validator deferral remains settled; `brief.md:28`, `crates/gateway-s3/src/routing.rs:208`, `crates/validate/src/matrix.rs:328`. |
| Validation — fitness-to-purpose | NEEDS-HUMAN | Decide whether the Alpha contract meets the intended CLI/SDK use — one stable owner, configured-region answers, and explicitly refused filters are product choices whose suitability is not established by protocol tests; `docs/design/architecture/06-runtime-view.md:102`, `brief.md:90`. |

Source citations resolve inside `$PDCA_TARGET` (`./target`); brief, gate-log, and reviewer-log citations resolve in the review directory. The disposable target represents base `43cf44596cab8e0531a06fb99dc7a2b372abb197` as synthetic commit `cbf0f9a`. It contains the prerequisite CreateBucket implementation and compiled successfully on both legs. No target-staleness caveat was needed. The supplied patch was restored, and `git apply --reverse --check ../patch.diff` plus `git diff --check` succeeded (`review-reruns.log:14`).

**F1 — FAIL: a stored name can make the successful listing unreadable.** The new renderer passes every bucket name through `xml_escape`, which explicitly preserves characters XML cannot represent (`crates/gateway-s3/src/bucket.rs:577`, `crates/gateway-s3/src/error.rs:20`). Such names are reachable through the existing container seam: `create_container` stores the supplied string, and the record decoder accepts it (`crates/server/src/lib.rs:825`, `crates/core/src/metadata.rs:94`, `crates/core/src/metadata.rs:283`). An isolated test using that seam observed HTTP 200 followed by the XML parser error `NonXmlChar` (`review-edgecases.log:190`). The listing must either represent every returned name faithfully in valid XML or return an explicit error; silently dropping or changing a name would violate the exact-set contract. Add a parser-backed regression; the supplied listing helper currently uses substring extraction (`crates/server/tests/s3_bucket_list_location.rs:326`).

**F2 — FAIL: an accepted empty name breaks pagination.** An empty container name passes the new key/record identity check. It sorts before ordinary names, so a one-entry first page encodes its last name as an empty token; the decoder rejects that same token (`crates/server/src/lib.rs:873`, `crates/gateway-s3/src/bucket.rs:470`, `crates/gateway-s3/src/bucket.rs:477`, `crates/gateway-s3/src/bucket.rs:501`). The independent wire test observed a first page with HTTP 200 and an empty token, followed by HTTP 400 `InvalidArgument`, leaving the next bucket unreachable through the supplied continuation (`review-edgecases.log:196`). Return an explicit error for an unpageable stored name or provide a token representation that round-trips it, and test the full traversal.

**F3 — FAIL: token-only requests omit S3’s default page limit.** Absent `max-buckets` remains `None`, which makes `bucket_page` return all remaining records (`crates/gateway-s3/src/bucket.rs:545`, `crates/gateway-s3/src/bucket.rs:498`). With 10,002 valid bucket records, the independent test fetched one bucket and then followed its token without a maximum: it received 10,001 buckets and no continuation (`review-edgecases.log:203`). S3 specifies a default of 10,000 for this request form, with another token when more remain. [AWS ListBuckets API reference](https://docs.aws.amazon.com/AmazonS3/latest/API/API_ListBuckets.html). Apply that default and test across its boundary; the current three-bucket token-only test cannot distinguish the behaviors (`crates/server/tests/s3_bucket_list_location.rs:763`).

The eight reports in the frozen batch-review log collapse into these three distinct defects; all three ground on the target and reproduced against the unchanged patched code (`gate-logs/T4-batch-review.log:13`). No recorded rejection or tracked-issue deferral for these findings appears in the supplied evidence. The separate review harness lives at `pdca-reviewer-1222-probes/`, reuses the supplied in-process server helpers, and links the target crates. Its three assertions failed after successful compilation (`review-edgecases.log:218`); it does not modify production or supplied test sources.

**Verification supports the requested behavior, with a remaining full-CI limit.** Independent runs passed all 10 new integration tests, 139 gateway unit tests, and 166 affected validator tests (`review-green.log:19`, `review-gateway.log:166`, `review-validator.log:72`, `review-validator.log:108`, `review-validator.log:172`, `review-validator.log:229`). On the pre-fix leg, 9 tests failed and the E regression test passed; F also passed its first four denylist cases before failing on `location&uploads`, so later F guards were not reached on that leg. The patched run executed every F case successfully. The brief names no external dependency, and these checks used real compilation, the real gateway, and in-memory redb.

The frozen CI log records successful progress through formatting, clippy, build, and numerous tests before its 7,200-second timeout during `custodian_day_one` (`gate-logs/C4-ci.log:3400`). The reviewer’s 180-second retry completed typos, documentation lint/render/link audit, gitlink/unsafe/blackbox guards, formatting, workspace clippy, and build; it was still executing `s3_multipart_parts` when its time bound expired (`review-reruns.log:11`). Neither run supplies a completed CI verdict, and neither timeout is attributed here to this patch. A complete `cargo xtask ci` run remains owed.

The remaining frozen gate evidence is accounted for as follows:

- **C4-verify — PASS:** independently reproduced the logged 9 assertion failures/1 passing test before the fix and 10 passing tests after it; the log’s “10 test(s) ran red” is the number executed, not the number failed (`gate-logs/C4-verify.log:107`).
- **C4-diff-cov — PASS on frozen evidence:** the log reports 198/227 instrumentable changed lines executed, 87.2%, with 191 additional changed lines unscored and 462 tests run. The instance-scoped aggregate coverage wrapper was not independently rerun; these are the captured gate’s measurements (`gate-logs/C4-diff-cov.log:637`).
- **host-tikv — PASS:** both feature compilation commands were independently rerun successfully, matching the frozen evidence; this establishes compilation, not a live TiKV deployment exercise (`review-tikv.log:105`, `review-tikv.log:204`).
- **T4-batch-review — FAIL:** the captured eight reports are the three independently confirmed findings above; no additional review agents were launched (`gate-logs/T4-batch-review.log:13`).
- **T4-contribution — N/A:** publication artifacts are absent by design; the substantive artifact audit runs at publish, so no human clearance is requested for this deferred row (`gate-logs/T4-contribution.log:10`).
- **C5-mutants — N/A this round:** execution is scheduled for the settled round; no mutation result is claimed (`check-gates.json:73`).

The affected-path prior-art investigation returned only the synthetic base commit for the 14 changed paths and no remote (`review-prior-art.log:25`). It cannot establish merged or closed/rejected upstream history from this artifact bundle. This is the decision owed in T4, separate from the deliberately deferred publication-artifact audit.

<!-- pdca:leaf-complete -->

### Advisory — adversary

# Adversarial review — #1222 (ListBuckets and GetBucketLocation)

**Verdict:** I could not refute the fix itself. The red→green proof holds, it runs the production path, and every routing case in (D)–(F) gives the answer the brief asks for, including cases the test does not cover. What I could break is the tests' hold on the fix: three single-line mutants of the new code survive every relevant suite. Two record shapes that only an out-of-band write can create also make ListBuckets give a bad answer.

## Evidence I re-ran

- **Green leg.** I re-ran `cargo test -p wyrd-server --test s3_bucket_list_location` on a scratch copy of the patched tree: 10/10 pass.
- **Red leg.** I took this from `gate-logs/C4-verify.log`: 9 tests fail at the expected assertion and 1 regression guard, (E), passes.
  - `GET /` answers `400 InvalidRequest`.
  - `?location` answers `501`.
  - (F) goes red at `location&uploads`, as the brief predicted.
  - The gate's summary line says "10 test(s) ran red". The log shows 9 failed and 1 passed. This is only a counting slip in the summary.
- **Production path.** The test serves through `wyrd_server::cli::serve_s3` over a real `Gateway` on redb, not through a copy of the logic.

## Findings

- NEEDS-HUMAN [impl] — **No test checks the sort that ListBuckets paging relies on.**
  - The sort is at `crates/server/src/lib.rs:889`. redb's `scan` walks the table in key order (`crates/metadata-redb/src/lib.rs:213`), so the scan already returns `bucket:aaa`, `bucket:bbb`, `bucket:ccc` in order.
  - So leg (A), which creates `ccc, aaa, bbb` and expects `aaa, bbb, ccc` (`crates/server/tests/s3_bucket_list_location.rs:611-617`), passes with the sort deleted. I applied that mutant and all 10 tests still pass.
  - The sort matters. `bucket_page`'s `partition_point` (`crates/gateway-s3/src/bucket.rs:495`) assumes sorted input, and the trait says scan order is unspecified. Take an unordered scan `[ccc, aaa, bbb]` with `max-buckets=1`:
    - page 1 is `ccc` with token `ccc`;
    - page 2 starts at index 3, so it is empty with no token;
    - `aaa` and `bbb` are silently lost. That is exactly the (C) invariant.
  - **Fix:** make the test's `Shared::scan` (`s3_bucket_list_location.rs:115`) reverse its `bucket:` results.

- NEEDS-HUMAN [impl] — **No test checks that `GET /` refuses a subresource or an unsupported filter.**
  - I applied two mutants:
    - `crates/gateway-s3/src/dispatch.rs:105-106`: route `Some(QueryRoute::Unsupported(_))` to `list_buckets`.
    - `crates/gateway-s3/src/bucket.rs:536`: never match `prefix` or `bucket-region`.
  - With both in place, `GET /?acl`, `GET /?location`, `GET /?prefix=` and `GET /?bucket-region=us-east-1` all answered `200` with a `ListAllMyBucketsResult`. I saw this through the real server.
  - Every suite still passed:
    - server: `s3_bucket_list_location` 10, `s3_bucket_create_head` 14, `s3_list_objects` 24;
    - gateway-s3 lib: 139;
    - validate: `capability_matrix` 30, `s3_client_smoke_verbs` 58, `smoke_loopback` 51.
  - The new unit test (`crates/gateway-s3/src/tests/routing.rs:712`) proves that `classify_query(Service, "acl")` refuses. It does not prove that dispatch acts on that answer.
  - Diff coverage lists these lines as never run: `dispatch.rs:106` and `:468-483` (all of `service_route_refusal`), and `bucket.rs:448-450`, `:538-542`, `:550-555` and `:563`.
  - Refusing `prefix` and `bucket-region` is the patch's own "never silently ignored" claim (06-runtime-view). Ignoring them silently is the rubric's *Absent or unsupported entries* class.
  - **Fix:** add server-test legs for:
    - `GET /?acl` → 501
    - `GET /?location` → 501
    - `GET /?uploads` → 400
    - `GET /?prefix=a` and `GET /?bucket-region=x` → 501
    - `GET /?max-buckets=1&max-buckets=2` and `GET /?max-buckets=0` → 400

- NEEDS-HUMAN [impl] — **A record with an empty name produces an empty continuation token, which clients read as "no more pages".**
  - `list_containers` (`crates/server/src/lib.rs:868-890`) accepts a record keyed `bucket:` with `"name":""`. The key check at `:873` passes because `bucket_key("") == "bucket:"`.
  - I wrote one beside `aaa` and `bbb`:
    - `GET /?max-buckets=1` → `200` with `<Name></Name>` and `<ContinuationToken></ContinuationToken>`;
    - resuming with that token → `400 InvalidArgument`, because `decode_bucket_token` (`bucket.rs:477`) refuses an empty token.
  - botocore's paginator treats an empty token as no token. So a paginator using `PageSize=1` lists the nameless bucket, stops, and silently drops `aaa` and `bbb`.
  - Only an out-of-band write can create this record (a restore or a hand edit). CreateBucket refuses the name.
  - The repo already has a precedent: ListMultipartUploads fails the listing with `500` for an entry it cannot page past (06-runtime-view, the empty-key paragraph).
  - **Fix:** treat an empty name as a structural fault in `list_containers` (`500`).
  - This confirms T4's `bucket.rs:501` finding. The effect is worse than "pagination cannot finish": the rest of the list is lost silently.

- NEEDS-HUMAN [impl] — **A stored name containing a character XML 1.0 cannot carry gives a `200` with a malformed body.**
  - Record `bucket:a\u0001b` → `GET /` → `200`, with a raw 0x01 byte inside `<Name>` (seen in the probe). A strict XML parser rejects the whole listing.
  - `xml_escape` (`crates/gateway-s3/src/error.rs:23-37`) passes control characters through unchanged. It is used at `bucket.rs:579-580`.
  - Only an out-of-band write can create this record.
  - The rubric forbids output "emitted unvalidated against their grammar".
  - **Fix:** reject the record in the structural check beside `server/src/lib.rs:873` (`500`), as a name/key mismatch is rejected.
  - This confirms T4's `bucket.rs:580` finding.

- NEEDS-HUMAN [human] — **Without `max-buckets`, the page size has no limit below `SCAN_CAP`.**
  - `GET /` and `GET /?continuation-token=T` return every remaining bucket.
  - I saw this: after page 1 of 4 buckets, a request with only the token returned `bbb, ccc, ddd` and no token.
  - The limit is `SCAN_CAP` = 1,048,576 (`crates/traits/src/lib.rs:286`). The whole answer is built as one String (`bucket.rs:571-596`), which would be 100+ MB at the cap.
  - Nothing is lost, so (C) holds as written. But S3 caps a page at 10,000, and refuses unpaginated ListBuckets for accounts with more than 10,000 buckets.
  - Defaulting the page to `MAX_BUCKETS_LIMIT` when a token is present is a one-line change.
  - The harder question is what an unpaginated request should get past 10,000 buckets: the whole list, a truncated page with a token, or a refusal. That is a contract choice. ADR-0046 only says `SCAN_CAP` is "an acceptable Alpha bound".
  - T4 marks this as blocking. A human should accept or reject it and record why.

- NEEDS-HUMAN [human] — **The C4-ci gate is "unverifiable" (it timed out), not red.**
  - It hung in `crates/server/tests/custodian_day_one.rs`: all 15 tests were "running for over 60 seconds". That is a fleet/dserver test this diff does not touch.
  - Before the hang, fmt, workspace clippy (all targets) and the build all passed.
  - The changed crates' tests ran elsewhere:
    - diff-cov ran gateway-s3 lib (139) and validate's `capability_matrix`, `s3_client_smoke_verbs` and `smoke_loopback`, all green;
    - I re-ran server `s3_bucket_create_head` and `s3_list_objects`, both green.
  - The timeout looks like an environment problem. Re-run C4-ci before accepting. My verdict on CI is provisional until then.

## Attacks that did not land (run against the real server)

- **(D)/(F) edge cases** all answered correctly:
  - `?location&location`, `?location=xyz`, `?location&list-type=2` and `?location&prefix=x` → location document. AWS does the same, since those keys select no other operation.
  - `?location&versionId=1` and `?location&delete` → 501.
  - `HEAD /aaa?location` and `POST /aaa?location` → 501.
  - `PUT /aaa/k?partNumber=1&uploadId=x&location` and `GET /aaa/k?partNumber=1&location` → 400. They never reach UploadPart or the part read, and the object was intact afterwards. On the object route this used to be 501; it is still a refusal with no write, so it is not a defect.
  - `GET /AAA?location` and `GET /a%2Fb?location` → 404 `NoSuchBucket`.
- **Other methods on `/`:** `HEAD /`, `POST /` and `DELETE /?location` → 400, unchanged from the base.
- **`max-buckets` grammar:** `0`, `10001` and `%2B1` → 400. An empty `continuation-token` → 400.
- **Timestamps:** `created_millis = u64::MAX` leaves `CreationDate` out rather than making up a date.
- **Validator migration:** moving the rows to `not_checked(735)` and pointing the cut-body leg at CopyObject (`crates/validate/tests/smoke_loopback.rs:1989`) follows the #1221 precedent. Those suites are green in the diff-cov run.

<!-- pdca:leaf-complete -->

### Advisory — code-review

- NEEDS-HUMAN [impl] — `crates/gateway-s3/src/bucket.rs:580`: ListBuckets escapes stored names without checking whether XML 1.0 can represent them. The new scan accepts names containing forbidden control characters when the record and key agree, so a legacy or native-created container can make the response malformed XML despite status 200. Reuse `xml10_text` (`crates/gateway-s3/src/multipart.rs:653`) and return an explicit error for an unrepresentable name; do not silently omit the bucket. Add coverage with a stored non-S3 name.

- NEEDS-HUMAN [impl] — `crates/gateway-s3/src/bucket.rs:501`: An empty-name record passes the new scan's validation (`crates/server/src/lib.rs:873`). If it ends a truncated page, its base64 continuation token is empty, but `decode_bucket_token` rejects that token (`crates/gateway-s3/src/bucket.rs:481`), so the remaining buckets cannot be reached by following the response. Reject empty stored names before pagination, or use a token representation that round-trips every accepted name, and cover this boundary.

- NEEDS-HUMAN [impl] — `crates/gateway-s3/src/bucket.rs:546`: A request supplying only `continuation-token` leaves `max` as `None`; `bucket_page` consequently returns every remaining bucket without another token (`crates/gateway-s3/src/bucket.rs:504`). With more than 10,000 remaining records, this exceeds the continuation-request default identified in the frozen gate evidence. Apply the 10,000 default when a token is supplied without `max-buckets`, and test a remainder exceeding that size; the current three-bucket test cannot distinguish these behaviors.

- NEEDS-HUMAN [impl] — `crates/gateway-s3/src/routing.rs:212`: The new location arm excludes multipart and denylisted selectors but ignores `list-type`, which selects ListObjectsV2 (`crates/gateway-s3/src/listing.rs:243`). A bucket request carrying both location and ListObjectsV2 selectors therefore succeeds with a location document, contrary to brief (F)'s requirement that location never outrank another operation selector. Reject that combination in the shared classifier and extend the new routing tests to cover both decoded spellings.
<!-- pdca:leaf-complete -->

### Advisory — security-review

Assets and boundaries touched: bucket namespace metadata (names and creation times); Internet → L1 S3 gateway → metadata store (§14.1–§14.2).

- No security findings: no adverse security effect identified in this diff. The new routes remain behind SigV4 authentication (`crates/gateway-s3/src/dispatch.rs:52`, `crates/gateway-s3/src/dispatch.rs:103`). Enumerating the bucket namespace matches ADR-0046 decision 4's single-owner Alpha model; it does not bypass an existing tenant partition (§14.5 External-principal impersonation; §14.5 Cross-tenant read / traversal).
- The routing defences remain intact: denylisted selectors retain priority, mixed location/multipart selectors are refused, and bulk delete explicitly retains its location guard (`crates/gateway-s3/src/routing.rs:193`, `crates/gateway-s3/src/routing.rs:313`). Regression assertions check refusals and preservation of the object (`crates/server/tests/s3_bucket_list_location.rs:843`). Multipart dispatch still enters its existing restore gate (`crates/gateway-s3/src/dispatch.rs:456`), preserving the §14.5 multipart-restoration mitigation and §14.7 test surface.
- The new listing uses the existing capped metadata scan and propagates scan/decode/key-mismatch errors (`crates/server/src/lib.rs:869`); refusal tests cover scan failure and inconsistent records (`crates/server/tests/s3_bucket_list_location.rs:683`, `crates/server/tests/s3_bucket_list_location.rs:699`). No scan-bound defence is removed (§14.4 Denial of service).

Reading review only; no builds or tests run. Frozen evidence records all 10 new tests passing. Full CI timed out, and the separate review gate reports XML/pagination correctness defects; this advisory does not override those results.
<!-- pdca:leaf-complete -->

### Finding triage — shadow mode, does not route (docs/finding-triage.md)

Triage unavailable this round: ModuleNotFoundError: No module named 'anthropic'

## 6. NEEDS-HUMAN — items the human must clear before sign-off
- [ ] C4 Verification (red→green) — Obtain a completed required CI verdict — the independent fix test turns green, but the frozen 7,200-second CI timeout and bounded reviewer retry do not establish full-suite success or a patch-caused failure; `review-green.log:19`, `gate-logs/C4-ci.log:7`, `review-reruns.log:11`.
- [ ] C5 Causal adequacy — Fix F1–F3 and cover their boundary cases — accepted stored names can yield unreadable XML or unusable continuation tokens, and token-only requests violate the default page limit; `crates/gateway-s3/src/bucket.rs:580`, `crates/gateway-s3/src/bucket.rs:501`, `crates/gateway-s3/src/bucket.rs:546`.
- [ ] T4 Contribution — Confirm prior art by affected path across merged history and closed/rejected work — this bundle has only a synthetic base commit and no remote, while the brief supplies only a parent-level claim; `review-prior-art.log:20`, `brief.md:105`.
- [ ] Validation — fitness-to-purpose — Decide whether the Alpha contract meets the intended CLI/SDK use — one stable owner, configured-region answers, and explicitly refused filters are product choices whose suitability is not established by protocol tests; `docs/design/architecture/06-runtime-view.md:102`, `brief.md:90`.
- [ ] **No test checks the sort that ListBuckets paging relies on.**
- [ ] **No test checks that `GET /` refuses a subresource or an unsupported filter.**
- [ ] **A record with an empty name produces an empty continuation token, which clients read as "no more pages".**
- [ ] **A stored name containing a character XML 1.0 cannot carry gives a `200` with a malformed body.**
- [ ] **Without `max-buckets`, the page size has no limit below `SCAN_CAP`.**
- [ ] **The C4-ci gate is "unverifiable" (it timed out), not red.**
- [ ] `crates/gateway-s3/src/bucket.rs:580`: ListBuckets escapes stored names without checking whether XML 1.0 can represent them. The new scan accepts names containing forbidden control characters when the record and key agree, so a legacy or native-created container can make the response malformed XML despite status 200. Reuse `xml10_text` (`crates/gateway-s3/src/multipart.rs:653`) and return an explicit error for an unrepresentable name; do not silently omit the bucket. Add coverage with a stored non-S3 name.
- [ ] `crates/gateway-s3/src/bucket.rs:501`: An empty-name record passes the new scan's validation (`crates/server/src/lib.rs:873`). If it ends a truncated page, its base64 continuation token is empty, but `decode_bucket_token` rejects that token (`crates/gateway-s3/src/bucket.rs:481`), so the remaining buckets cannot be reached by following the response. Reject empty stored names before pagination, or use a token representation that round-trips every accepted name, and cover this boundary.
- [ ] `crates/gateway-s3/src/bucket.rs:546`: A request supplying only `continuation-token` leaves `max` as `None`; `bucket_page` consequently returns every remaining bucket without another token (`crates/gateway-s3/src/bucket.rs:504`). With more than 10,000 remaining records, this exceeds the continuation-request default identified in the frozen gate evidence. Apply the 10,000 default when a token is supplied without `max-buckets`, and test a remainder exceeding that size; the current three-bucket test cannot distinguish these behaviors.
- [ ] `crates/gateway-s3/src/routing.rs:212`: The new location arm excludes multipart and denylisted selectors but ignores `list-type`, which selects ListObjectsV2 (`crates/gateway-s3/src/listing.rs:243`). A bucket request carrying both location and ListObjectsV2 selectors therefore succeeds with a location document, contrary to brief (F)'s requirement that location never outrank another operation selector. Reject that combination in the shared classifier and extend the new routing tests to cover both decoded spellings.
- [ ] C4 Wyrd gate: cargo xtask ci (fmt/clippy/build/test/deny/conformance) unverifiable — gate exceeded its 7200s timeout
- [ ] C5 surviving mutants on the bundle diff (cargo mutants --in-diff) NEVER RAN — deferred to the settled round, which did not run on this patch; `pdca run <id>` runs it
- [ ] T4 batched multi-pass rubric review (3x codex, union, triaged) FAILED (gating) — review-branch: 8 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_1222/review-
- [ ] **The promised RED result contradicts criterion E.** `brief.md:35-38` says “every leg fails by assertion,” but E (`brief.md:33-34`) requires the existing `501 NotImplemented` refusals for `acl`, `policy`, and `versioning`. Those keys already appear in the denylist (`crates/gateway-s3/src/routing.rs:15-55`), which wins before ordinary bucket dispatch (`crates/gateway-s3/src/dispatch.rs:138`). E is a preservation check, not a RED discriminator. Revise the brief to identify which positive tests must fail on the #1221 base and which regression checks must already pass; record those counts separately.
- [ ] **“Move … to supported” leaves a consequential scope decision unresolved.** `brief.md:60-62` budgets matrix rows and their exact-row assertions only. The matrix has two distinct success-side states: `Required` and `SupportedNotChecked { issue }` (`crates/validate/src/matrix.rs:95-105`). Selecting `Required` would leave these operations unexercised because smoke sends their probes only for `Unsupported` rows (`crates/validate/src/smoke.rs:965-976`), and would fail the simulation's explicit row-state assertion (`crates/validate/src/smoke/sim.rs:1113-1130`). Select `SupportedNotChecked` with a concrete follow-up issue in the brief, or explicitly budget the additional validator implementation and acceptance checks. A row edit alone cannot make these operations verified support.
- [ ] **The location exception omits the existing mixed-query routing constraint.** `brief.md:58-59` allows bucket GET `location`, while E tests other subresources only on their own (`brief.md:33-34`). A location shortcut ahead of classification could satisfy these examples while returning a location document for a request that also carries a refused selector. The source explicitly documents this interception problem and checks every other selector before its existing bulk-delete shortcut (`crates/gateway-s3/src/dispatch.rs:113-125`); the shared classifier gives denied selectors priority (`crates/gateway-s3/src/routing.rs:159-174`). Revise the brief to preserve that priority when exempting `location`, define mixed location/multipart behavior, and require assertions for combined selectors, including percent-encoded keys. The current single-selector examples do not verify that preservation.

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
- Iteration delta (if iterating): Auto-iterate (round 1): rebuilding for the implementation-level findings — C4 Verification (red→green) — Obtain a completed required CI verdict — the independent fix test turns green, but the frozen 7,200-second CI timeout and bounded reviewer retry do not establish full-suite success or a patch-caused failure; `review-green.log:19`, `gate-logs/C4-ci.log:7`, `review-reruns.log:11`.; C5 Causal adequacy — Fix F1–F3 and cover their boundary cases — accepted stored names can yield unreadable XML or unusable continuation tokens, and token-only requests violate the default page limit; `crates/gateway-s3/src/bucket.rs:580`, `crates/gateway-s3/src/bucket.rs:501`, `crates/gateway-s3/src/bucket.rs:546`.; T4 Contribution — Confirm prior art by affected path across merged history and closed/rejected work — this bundle has only a synthetic base commit and no remote, while the brief supplies only a parent-level claim; `review-prior-art.log:20`, `brief.md:105`.; **No test checks the sort that ListBuckets paging relies on.**; **No test checks that `GET /` refuses a subresource or an unsupported filter.**; **A record with an empty name produces an empty continuation token, which clients read as "no more pages".**; **A stored name containing a character XML 1.0 cannot carry gives a `200` with a malformed body.**; `crates/gateway-s3/src/bucket.rs:580`: ListBuckets escapes stored names without checking whether XML 1.0 can represent them. The new scan accepts names containing forbidden control characters when the record and key agree, so a legacy or native-created container can make the response malformed XML despite status 200. Reuse `xml10_text` (`crates/gateway-s3/src/multipart.rs:653`) and return an explicit error for an unrepresentable name; do not silently omit the bucket. Add coverage with a stored non-S3 name.; `crates/gateway-s3/src/bucket.rs:501`: An empty-name record passes the new scan's validation (`crates/server/src/lib.rs:873`). If it ends a truncated page, its base64 continuation token is empty, but `decode_bucket_token` rejects that token (`crates/gateway-s3/src/bucket.rs:481`), so the remaining buckets cannot be reached by following the response. Reject empty stored names before pagination, or use a token representation that round-trips every accepted name, and cover this boundary.; `crates/gateway-s3/src/bucket.rs:546`: A request supplying only `continuation-token` leaves `max` as `None`; `bucket_page` consequently returns every remaining bucket without another token (`crates/gateway-s3/src/bucket.rs:504`). With more than 10,000 remaining records, this exceeds the continuation-request default identified in the frozen gate evidence. Apply the 10,000 default when a token is supplied without `max-buckets`, and test a remainder exceeding that size; the current three-bucket test cannot distinguish these behaviors.; `crates/gateway-s3/src/routing.rs:212`: The new location arm excludes multipart and denylisted selectors but ignores `list-type`, which selects ListObjectsV2 (`crates/gateway-s3/src/listing.rs:243`). A bucket request carrying both location and ListObjectsV2 selectors therefore succeeds with a location document, contrary to brief (F)'s requirement that location never outrank another operation selector. Reject that combination in the shared classifier and extend the new routing tests to cover both decoded spellings.; T4 batched multi-pass rubric review (3x codex, union, triaged) FAILED (gating) — review-branch: 8 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_1222/review-. Deferred, not addressed here: 5 finding(s) that need human judgment, held in deferred-findings.json for the human at handover — not build work
- By / date: auto-iterate / 2026-12-13

## 10. Act candidates (hints for the next Act review)
- Plan advisory: 3 finding(s); brief revised: yes (plan-advisory-*.md)
- (empty is the common case)
