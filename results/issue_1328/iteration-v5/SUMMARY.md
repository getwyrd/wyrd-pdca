# Result — issue 1328 / listing-page-reads-bounded

## 1. Spec (from brief.md)              ← Check verifies against THIS
- Defect: every ListObjects request reads the whole bucket. `Gateway::list_container`
  (`crates/server/src/lib.rs:1284`) scans every directory entry under the bucket in one `scan`
  (`:1298`) and reads every object's record (`:1316-1343`). Only then does the S3 layer cut one page
  out of the result (`crates/gateway-s3/src/listing.rs:310`, `compute_page` at `:73`). Listing a
  bucket page by page therefore costs work quadratic in the number of keys, and a bucket with more
  than `SCAN_CAP` (1,048,576) keys cannot be listed at all, because `scan` fails past its cap.
  Part of the issue is already fixed: PR #1349 made the record reads one `get_many` per 1,000 names
  instead of one `get` per name. The whole-bucket scan and the unbounded number of records read remain.
- Success criterion: the metadata a listing page reads is bounded by the page and by the unlistable
  names it has to step over, not by the bucket, and every listing that succeeds today answers exactly what
  it answers today. An *unlistable* name is one with no object record or an unpublished one. Only the
  record shows that, since the directory entry holds nothing but an id
  (`crates/core/src/metadata/inode.rs:304-307`). The fixed bounds in (a) to (c) are for buckets where every
  name is a published object. A new test,
  `crates/server/tests/listing_page_reads_are_bounded.rs`, drives the S3 HTTP surface over the
  production gateway and a metadata store that counts what it returns:
  (a) in a bucket of 3,000 keys, a page of `max-keys=10` from the start, from the middle
  (`continuation-token`, `start-after`, v1 `marker`) and at the end reads at most a small fixed number
  of directory entries and object records beyond the ten. The test states the bound as a literal, and
  the same bound holds in a bucket four times the size;
  (b) with a `prefix`, entries outside the prefix are not read;
  (c) with a `delimiter`, a page of common prefixes over groups of 1,000 keys each does not read the
  groups through: the same kind of literal bound per prefix returned;
  (d) a bucket holding more keys than the store's scan cap lists completely, page by page, each key
  once and in order (`RedbMetadataStore::with_scan_cap`, `crates/metadata-redb/src/lib.rs:179`, lowers
  the cap so the test can reach it);
  (e) names with no record, or with an unpublished one, are left out, do not count towards
  `max-keys`, never make `IsTruncated` true on their own, and never produce a common prefix on their own.
  Shown with exact answers for ten published keys followed by 2,500 unlistable names and then nothing
  (`IsTruncated` false), or then one published key (`IsTruncated` true, and that key is the next page); and
  for a delimiter group of only unlistable names, and one whose only published key is its last. No fixed
  bound on the total reads is asked for here: they grow with the names stepped over. But the request reads
  them a window of at most 1,000 at a time, never holds more than one window, and stops at the first name
  that settles the answer;
  (f) damage counts where it is read. A directory entry or a record that does not decode under `z/` does
  not fail a request for `prefix=a/`. One on the page that is asked for fails the request, as today
  (`500 InternalError`), and is never skipped.
  `crates/server/tests/s3_list_objects.rs` passes **unchanged**. The seeded listing race
  (`crates/dst/tests/listing.rs`) also walks a listing in several pages while its writers run: each
  object present throughout is listed exactly once, in order, with its own size. `cargo xtask ci` is green.
- Repo + branch target: getwyrd/wyrd @ main
- Scope: what a ListObjects v1 or v2 request reads: the container listing seam carries what a page
  asks for, and neither the gateway nor the S3 layer ever holds a whole bucket. This changes the seam
  of ADR-0046 decision 6, so it includes every implementer of `list_container` (`crates/server/src/lib.rs`,
  the doubles in `crates/gateway-s3/src/tests/responses.rs:540` and
  `crates/server/tests/multipart_gateway_seam.rs:426`) and the tests that call it
  (`crates/server/tests/listing_reads_inodes_together.rs`, `crates/dst/tests/listing.rs`). The seam keeps
  no S3 vocabulary (ADR-0010, ADR-0046 decision 6). Docs in the same PR: the seam's doc comment, and the
  last sentence of the point-reads section of `docs/design/architecture/05-building-block-view.md`
  ("paging that scan is open (#1328)"). / out of scope: keeping size, ETag and modified time in the
  directory entry (a format change); a listing reporting a re-issued inode's metadata (#1244: keep the
  `deferred: #1244` marker at the record read); paging ListBuckets (#1239) or ListMultipartUploads;
  the emptiness check of DeleteBucket.

## 2. Disposition claimed               ← sign-off confirms or overrides
- Outcome: likely-fix
- Confidence: medium
- Recommendation: (set by Do)

## 3. Correctness (Check — chain)
- C1 Spec: none — brief.md
- C2 Reproduction (red pre-fix): none — (no gate configured)
- C3 Change: none — patch.diff
- C4 Wyrd gate: cargo xtask ci (fmt/clippy/build/test/deny/conformance): pass — xtask ci: all checks passed
- C4 per-fix red->green: this patch's test red pre-fix, green post-fix: pass — run-verify.sh: PASS — red without the fix, green with it (18 test(s) ran, 15 red without the fix).
- C4 diff coverage: changed lines executed by the patch's tests: pass — diff coverage 98.5% — 263 of 267 instrumentable changed lines executed (floor 80%); 267 of 641 changed lines were instru
- C5 surviving mutants on the bundle diff (cargo mutants --in-diff): pending — deferred to the settled round (rounds = "settled")

## 4. Conformance (Check — stack)
- T1 Structure: none — (no gate configured)
- T2 Shape: none — (no gate configured)
- T3 Runtime: none — (no gate configured)
- T4 batched multi-pass rubric review (3x codex, union, triaged): pass — review-branch: 0 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_1328/review-
- T4 contribution artifacts complete (user-impact opener + tracker id in both): deferred — pr-description.md not drafted yet — the substantive T4 audit of the contribution artifacts runs at publish
- T4 tikv feature compiles (crate + server selection arms): pass —     Finished `dev` profile [unoptimized + debuginfo] target(s) in 15.02s
- T5 Judgment: none — reviewer + human sign-off
- T5 judgment: → see §5.

## 5. Advisory review (artifact-only, decorrelated)
Reviewer ran without build-notes.md. Summary:

Issue #1328’s page-bounded ListObjects v1/v2 reads pass independent red→green verification; mutation evidence, prior-art confirmation, and operational fitness remain for sign-off.

| Item | Verdict | Basis |
|------|---------|-------|
| C1 Spec | PASS | Page cost, resume compatibility, unlistable names, and damage isolation have concrete HTTP acceptance cases without an external service dependency; `brief.md:13`, `brief.md:78`, `crates/server/tests/listing_page_reads_are_bounded.rs:501`. |
| C2 Reproduction (red pre-fix) | PASS | The retained HTTP regression compiled with the tracked fix stashed: a ten-key page read 3,000 entries and records, and 15 of 18 tests failed; `reviewer-red.log:103`, `reviewer-red.log:150`. |
| C3 Change | PASS | The change stays within listing, its shared read helper, seam consumers, and living documentation; the deferred inode-reuse issue remains explicitly excluded; `crates/server/src/lib.rs:1287`, `crates/server/src/container_listing.rs:257`, `docs/design/architecture/05-building-block-view.md:297`. |
| C4 Verification (red→green) | PASS | Restoring the identical tracked patch changed the same suite from 15 failures to 18 passes; the 24 unchanged S3 compatibility tests and seeded listing race also passed independently; `reviewer-stash.log:32`, `reviewer-restored-green.log:31`, `reviewer-checks.log:328`, `reviewer-dst.log:259`. |
| C5 Causal adequacy | NEEDS-HUMAN | Obtain and assess the settled-round mutation result — the whole-bucket cause is removed, but C5-mutants is pending with no log and its instance-scoped wrapper is outside the supplied bundle, leaving surviving-mutant evidence unassessed; `check-gates.json:69`, `crates/server/src/container_listing.rs:139`. |
| T1 Structure | PASS | Backend reads remain at the composition root and the protocol-neutral seam carries only listing values; shared decoding retains per-record errors rather than silently dropping damaged entries; `crates/gateway-core/src/lib.rs:267`, `crates/server/src/container_listing.rs:240`, `crates/core/src/read.rs:84`. |
| T2 Shape | PASS | Paging is isolated in one module, existing consumers are updated, and the sole added integration-test file exercises the HTTP boundary; format, typos, docs lint, and clippy passed independently; `crates/server/src/container_listing.rs:99`, `crates/server/tests/listing_page_reads_are_bounded.rs:355`, `reviewer-checks.log:4`, `reviewer-checks.log:698`. |
| T3 Runtime | PASS | Windows stay capped, resume skips consumed groups, and one monotonic budget rejects late completion; paused-clock boundary tests and seeded concurrent walks passed, and the HTTP fixture aborts its server on drop; `crates/server/src/container_listing.rs:77`, `crates/server/src/container_listing.rs:183`, `crates/server/tests/listing_page_reads_are_bounded.rs:234`, `crates/server/tests/listing_page_reads_are_bounded.rs:1027`, `reviewer-dst.log:259`. |
| T4 Contribution | NEEDS-HUMAN | Confirm prior art by every affected path across merged and closed/rejected work — the actual path queries expose only one synthetic base commit and no remote, so they cannot substantiate the brief’s history claim; `reviewer-grounding.log:3`, `reviewer-grounding.log:8`, `reviewer-grounding.log:29`, `brief.md:86`. |
| T5 Judgment | PASS | No new implementation defect found: tests cover raw-byte group boundaries, exact HTTP length, final-window deadline expiry, and invalid refusal payloads; the earlier refusal finding is fixed and its focused test passes; `crates/server/tests/listing_page_reads_are_bounded.rs:381`, `crates/server/tests/listing_page_reads_are_bounded.rs:876`, `crates/core/src/metadata/stored_value.rs:213`, `reviewer-checks.log:448`. |
| Validation — fitness-to-purpose | NEEDS-HUMAN | Accept the operational tradeoff of the 60-second page budget and narrower damage visibility — 1,000 large groups can require about 2,000 serial calls, and sufficiently long unlistable runs prevent a listing from reaching later keys within the budget; `docs/design/architecture/05-building-block-view.md:297`, `crates/gateway-core/src/lib.rs:794`. |

No new builder-fixable concern was found. The fix removes eager whole-bucket materialization; its cursor, decoding, and timeout checks enforce request contracts rather than probing for a capability expected to exist. The tracked #1244 deferral remains settled.

Independent verification used the disposable target only. The red leg retained the new HTTP test and stashed tracked changes; the new listing module remained unreferenced by the base. After restoration, the tracked diff matched byte-for-byte, reverse patch validation and `git diff --check` succeeded, and `s3_list_objects.rs` remained unchanged. Source citations above are relative to `$PDCA_TARGET`; bundle and reviewer-log citations are relative to this report.

- **PASS — independent checks:** 18 HTTP regressions; 24 unchanged S3 compatibility tests; five listing-record tests; seven multipart-seam tests; six core record-read tests; one refusal-payload unit test; and both listing DST tests with `RUSTFLAGS='--cfg madsim' MADSIM_TEST_NUM=50`. Format, typos, docs lint, selected-crate all-target clippy with warnings denied, and the statics scanner passed (`reviewer-restored-green.log:31`, `reviewer-checks.log:285`, `reviewer-checks.log:298`, `reviewer-checks.log:328`, `reviewer-checks.log:435`, `reviewer-checks.log:448`, `reviewer-checks.log:704`, `reviewer-dst.log:259`).
- **PASS — frozen full CI evidence:** the captured run includes formatting, clippy, builds, tests, dependency checks, repository guards, and DST, ending with all checks passed (`gate-logs/C4-ci.log:6851`). Full CI was not independently repeated. My attempted standalone `unsafe-guard` and `deploy-guard` commands returned “unknown task”; these guards run inside CI, whose captured outputs pass (`reviewer-checks.log:709`, `reviewer-checks.log:715`, `gate-logs/C4-ci.log:25`, `gate-logs/C4-ci.log:6125`). Those invocation errors are not patch failures.
- **PASS — frozen coverage evidence:** 263 of 267 instrumentable changed lines executed, 98.5%; 374 additional changed lines were unscored, not proven covered (`gate-logs/C4-diff-cov.log:1625`, `gate-logs/C4-diff-cov.log:1642`). The instance-scoped coverage wrapper was not independently rerun.
- **PASS — frozen review and feature-build evidence:** the batch review reports three clean passes; the TiKV crate and server TiKV/etcd feature compilation completed successfully. These establish review and compilation, not a live TiKV latency measurement (`gate-logs/T4-batch-review.log:10`, `gate-logs/host-tikv.log:2`, `gate-logs/host-tikv.log:213`).
- **N/A — T4-contribution:** contribution artifacts are absent by design at Check; their substantive audit must rerun at publish. This is not a missing-evidence escalation (`gate-logs/T4-contribution.log:10`).

The brief declares no external dependencies, and the independent tests exercised real in-memory redb, including a bucket beyond its configured scan cap. No required dependency was replaced with a shim. No `INTEGRATION.md` was present in the supplied target, so no additional project-specific human-only checklist could be derived (`brief.md:78`, `crates/server/tests/listing_page_reads_are_bounded.rs:718`, `reviewer-grounding.log:28`).

<!-- pdca:leaf-complete -->

### Advisory — adversary

# Adversarial review: issue 1328, listing-page-reads-bounded

I could not refute the walk's correctness or the red→green proof. Two behaviour changes need a human
decision. Both were reproduced by running the pre-fix tree and the patched tree side by side.
Neither is a coding slip, so there is no `[impl]` finding.

## For the human

- NEEDS-HUMAN [human] — **A delimiter listing that answers 200 in about 1 s before the patch can answer
  500 after it, on every retry.** `crates/server/src/container_listing.rs:176-181` gives each group of 32
  or more names a window of its own: two store calls, one after the other.
  - **Reproduced:** a bucket of 1,010 directories with 32 keys each, `GET ?list-type=2&delimiter=/` with
    the default page size, and each store read taking 30 ms. The base answered `200` in 1.05 s with 34
    listing calls. The patch answered `500 InternalError` at the 60 s bound; with no delay it needs 2,002
    calls.
  - **The cliff is sharp.** Groups of 31 keys take 92 calls and 2.8 s at the same 30 ms. At 20 ms a
    read, groups of 32 succeed, but in 40 s against 0.7 s on the base.
  - **Why it needs a decision:** `brief.md:13-15` says every listing that succeeds today answers
    exactly what it does today. The architecture doc states the 30 ms limit
    (`docs/design/architecture/05-building-block-view.md:297`), but the brief does not. Stock clients ask
    for 1,000 keys by default, so "ask for fewer keys" means every user changes a setting.
  - **An option the patch rules out:** the module doc (`container_listing.rs:44-46`) treats an error as
    the only alternative to guessing `IsTruncated`. With two or more entries found at the deadline, the
    page can return all but the last with `more = true`, and that is exact. S3 allows a short truncated
    page. Only the seam's own rule forbids it (`crates/gateway-core/src/lib.rs:297`).

- NEEDS-HUMAN [human] — **An older gateway refuses the new continuation token, so a paged delimiter
  listing can fail during a rolling upgrade or after a rollback.** A page that ends on a common prefix now
  issues a token ending in the byte 0xFF (`crates/gateway-s3/src/listing.rs:284-292`). The old decoder
  requires UTF-8.
  - **Reproduced:** the patched gateway issued `ZzA0L/8=` for `g04/`. The pre-fix gateway answers that
    token with `400`, which SDKs do not retry. The patched gateway answers it with `200`.
  - **Why it needs a decision:** the brief and tests cover only the other direction (old token, new
    gateway). ADR-0050 (Proposed), line 117, says adjacent releases must interoperate over the wire and
    assumes no rollout order. `docs/design/architecture/08-crosscutting-concepts.md:85` says version skew
    is designed for. No doc in this patch mentions the break. It may be acceptable before the first
    production release, but it should be accepted knowingly.

## Lower-severity notes (no action asked)

- **"Two kinds of page take many" calls is incomplete** (`crates/server/src/container_listing.rs:39`).
  There is a third: a delimiter page over sparsely published names. The cap at `:181` drops the window
  back to 32 names after each entry found, though no group is involved. With one published key in every
  65 names, a 1,000-key page takes 3,034 calls with `delimiter=/`, 132 without it, and 67 on the base.
  It needs more than 30 unlistable names per published one, so I expect it only in a damaged bucket.
- **"Every answer is the one a listing gave" has one exception**
  (`crates/server/tests/listing_page_reads_are_bounded.rs:19`). The test at `:934` requires `500` for a
  published object whose name is not UTF-8, where the base answered `200` (`gate-logs/C4-verify.log`,
  `left: 200, right: 500`). The S3 front door decodes keys to valid text, so only a restore or a hand
  edit could plant such a name. The seam doc states the new behaviour; the brief does not.

## Attempted to refute; could not

- **The red→green evidence.** I re-ran both legs: 18 of 18 pass with the patch, and 15 of 18 fail on
  the base. In `gate-logs/C4-verify.log` all 15 failures are assertions about reads, statuses or answers,
  not compile errors. The three that stay green guard answers that must not change. The tests go through signed HTTP to the production `Gateway`, not a copy.
- **Exact answers.** I ran 3,600 random cases of names, prefix, delimiter, resume point and page size,
  with multi-byte delimiters, U+10FFFF and unlistable names. Each was asked for one page in v1 and walked to its end in v2. All
  matched the test's model, and the base matched it on the same cases, so the model is faithful.
- **Tokens.** 2,112 follow-up requests used tokens in the new and the old form, each under another random
  prefix and delimiter. None listed a consumed key again or lost one.
- **Weak tests.** `C5-mutants` is still pending, so I ran one narrow sweep of `container_listing.rs`: 34
  mutants, 20 caught, 14 unviable, none missed. Three hand-made mutants it does not generate were also
  caught: no window growth over small groups, no `yield_now`, and no skip of a listed group's raw names.
- **Refused reads.** By reading only, I found no refusal shape that `refuses_only`
  (`crates/core/src/metadata/stored_value.rs`) wrongly accepts. It now checks both lists, as the last
  round asked.

**Not checked:** real TiKV or FoundationDB latency. The 30 ms figure comes from a simulated delay, so how
often the first finding occurs in practice is unknown.

<!-- pdca:leaf-complete -->

### Advisory — code-review

No findings on either advisory lens: introduced correctness bugs or actionable reuse, simplification, and efficiency improvements.

Reviewed cursor and group handling (`crates/server/src/container_listing.rs:116`), continuation-token compatibility (`crates/gateway-s3/src/listing.rs:297`), per-record refusal handling (`crates/core/src/metadata/stored_value.rs:190`), and deadline enforcement (`crates/server/src/container_listing.rs:73`), including their regression coverage.

Validation used the read-only target and frozen gate evidence; no builds were rerun. The logs record passing CI, all 18 new HTTP tests, the unchanged 24-test S3 listing suite, and both DST listing tests.

<!-- pdca:leaf-complete -->

### Advisory — security-review

Assets: metadata/namespace and its availability; boundaries: Internet → gateway (L1), gateway → zonal metadata (L4), and bucket namespace isolation (§14.1–§14.2).

No security findings in this diff. The patch strengthens listing resource bounds without an identified weakening of an existing defence.

- `crates/server/src/container_listing.rs:77` rejects pages that finish at or after the monotonic deadline; `crates/server/src/container_listing.rs:183` caps each window at 1,000 names and yields between windows. The abuse cases at `crates/server/tests/listing_page_reads_are_bounded.rs:978` and `:1027` assert errors for unfinished and late-completing reads, including non-suspending reads. This implements §14.5 “One S3 listing request…” and §14.7 “Endless object listing”.
- `crates/server/src/container_listing.rs:110` preserves the bucket prefix boundary, and `:240` uses the existing checked-page validator before consuming rows. `crates/core/src/metadata/stored_value.rs:213` rejects malformed refusal envelopes; required damaged or oversized records remain errors, covered at `crates/server/tests/listing_page_reads_are_bounded.rs:815`. No weakening found against §14.2 namespace boundaries or §14.5 “One oversized metadata value…”.

Read-only review; no builds or tests run. Frozen `gate-logs/C4-ci.log` reports all 18 new listing tests and the seeded listing race passing. `gate-logs/C4-verify.log` records 15 failures before the fix and all 18 passing afterward. The threat model includes the new mitigation and test mapping. The existing listing id-reuse deferral (#1244, §14.5) is preserved and is not a new finding.
<!-- pdca:leaf-complete -->

### Finding triage — shadow mode, does not route (docs/finding-triage.md)

**Would:** stop-for-human — 3 HUMAN finding\(s\).  
**Today's rule (auto-iterate, as `pdca flow` applies it) decides:** rebuild.  
**Success criterion met (model's view):** no.

| Type | Prio | Finding | Where | Source |
|---|---|---|---|---|
| HUMAN | P1 | On a slow store \(about 30 ms a read\), a default-size delimiter listing over 1,000 groups of 32 or more keys now fails with 500 at the 60 s bound on every retry, where the base answered 200 in about 1 s. | crates/server/src/container\_listing.rs:176-181 | check-advisory-adversary \(also Validation row in check-review; deferred §6 rows at container\_listing.rs:40, :41, :55\) |
| HUMAN | P2 | A pre-patch gateway answers the new continuation token after a common prefix \(which ends in byte 0xFF\) with a non-retryable 400, so paged delimiter listings can fail during a rolling upgrade or after a rollback. | crates/gateway-s3/src/listing.rs:284-292 | check-advisory-adversary |
| HUMAN | P2 | A published object whose stored name is not UTF-8 now makes a listing fail with 500 where the base answered 200 with a replacement character; the brief does not state this exception. | crates/server/src/container\_listing.rs:217 | check-advisory-adversary \(also deferred §6 rows at container\_listing.rs:80, :84, :217\) |
| IMPL | P3 | The module doc's claim that "two kinds of page take many calls" leaves out a third: a delimiter page over sparsely published names \(about 3,034 calls when one name in 65 is published\). | crates/server/src/container\_listing.rs:39 | check-advisory-adversary \(lower-severity note\) |
| IMPL | P3 | The surviving-mutant evidence is unassessed because C5-mutants is pending with no log. | crates/server/src/container\_listing.rs:139 | check-review C5 Causal adequacy \(also deferred T5 rows\) |
| IMPL | P3 | The reviewer could not confirm prior art by path because the snapshot holds one synthetic commit and no remote. | brief.md:86 | check-review T4 Contribution |

Proposed follow-up issues (IMPL P3):

* Document the sparse-published delimiter case in the container\_listing call-cost doc
* Review settled-round C5 mutation results for container\_listing.rs
* Re-verify prior art by path at publish \(contribcheck\)

Notes: All gating gates pass, and the HTTP tests \(a\)–\(f\) are red→green, with s3\_list\_objects and the DST race green. The literal clause "every listing that succeeds today answers exactly what it answers today" is still broken in two reproduced cases: slow stores with large groups, and non-UTF-8 names. The criterion is met only if the human accepts those as exceptions. The two plan-review items still open in §6 \(the page-read bound against unlistable names, and error visibility\) were resolved by the brief's 2026-12-28 revision and its tests \(e\) and \(f\), so they can be ticked as superseded. The remaining §6 deferred rows are duplicates merged into the findings above. This is round 5 after 4 auto-iterations, with a 182 KB patch; no builder-fixable work remains, and every open item needs a human decision.

## 6. NEEDS-HUMAN — items the human must clear before sign-off
- [ ] C5 Causal adequacy — Obtain and assess the settled-round mutation result — the whole-bucket cause is removed, but C5-mutants is pending with no log and its instance-scoped wrapper is outside the supplied bundle, leaving surviving-mutant evidence unassessed; `check-gates.json:69`, `crates/server/src/container_listing.rs:139`.
- [ ] T4 Contribution — Confirm prior art by every affected path across merged and closed/rejected work — the actual path queries expose only one synthetic base commit and no remote, so they cannot substantiate the brief’s history claim; `reviewer-grounding.log:3`, `reviewer-grounding.log:8`, `reviewer-grounding.log:29`, `brief.md:86`.
- [ ] Validation — fitness-to-purpose — Accept the operational tradeoff of the 60-second page budget and narrower damage visibility — 1,000 large groups can require about 2,000 serial calls, and sufficiently long unlistable runs prevent a listing from reaching later keys within the budget; `docs/design/architecture/05-building-block-view.md:297`, `crates/gateway-core/src/lib.rs:794`.
- [ ] **A delimiter listing that answers 200 in about 1 s before the patch can answer 500 after it, on every retry.** `crates/server/src/container_listing.rs:176-181` gives each group of 32 or more names a window of its own: two store calls, one after the other.
- [ ] **An older gateway refuses the new continuation token, so a paged delimiter listing can fail during a rolling upgrade or after a rollback.** A page that ends on a common prefix now issues a token ending in the byte 0xFF (`crates/gateway-s3/src/listing.rs:284-292`). The old decoder requires UTF-8.
- [ ] C5 surviving mutants on the bundle diff (cargo mutants --in-diff) NEVER RAN — deferred to the settled round, which did not run on this patch; `pdca run <id>` runs it
- [ ] **The unconditional page-read bound conflicts with the required visibility semantics.** `brief.md:13-23` and `brief.md:35-36` promise work bounded by the requested page, never the namespace, while `brief.md:27-28` and `brief.md:83-84` require skipping unpublished/missing records and exact `IsTruncated`. On target main (`40298bb`), `crates/core/src/metadata/inode.rs:304-307` stores only an inode id in each dirent; visibility is learned from the separate record read and state check at `crates/server/src/lib.rs:1325-1334`. After ten committed keys, an arbitrarily long tail of pending records must be examined to distinguish “no further listable key” from “one committed key at the tail's end.” Likewise, a pending-only delimiter group cannot be discarded without checking its records. This can require bucket-sized work even with `max-keys=10`; batching bounds individual calls, not total work. Revise the invariant and acceptance criteria to state the population assumptions for the fixed bound and account explicitly for non-listable candidates. Add long-gap/tail and pending-only-group cases with exact output assertions, without demanding an impossible constant total-read bound for those cases.
- [ ] **The promise of identical answers hides a change in error visibility.** `brief.md:13-14` says every page answers exactly as today, but `brief.md:21-23` requires leaving unrelated prefixes and most rolled-up records unread. Currently every dirent is decoded (`crates/server/src/lib.rs:1298-1306`) and every inode read is decoded (`crates/core/src/read.rs:75-85`) before S3 applies the requested prefix (`crates/gateway-s3/src/listing.rs:100-103`); any failure becomes the request's error at `crates/gateway-s3/src/listing.rs:310-320`. Thus a malformed record under `z/` currently fails a request for healthy `prefix=a/`, whereas the proposed prefix-only read cannot observe it. Explicitly scope compatibility to successful listing results and define the intended error boundary: faults in records actually examined must still fail, while faults in skipped ranges are no longer detected by that request. Include an observable acceptance case so Do does not silently choose this behavior under an unconditional compatibility promise.
- [ ] `crates/server/src/container_listing.rs:40` and `:114-118`: **a page of common prefixes now makes up to 2,001 store calls, one after another.** With a separator the window is 8 names, and the next one is 8 for each entry found. A group of 8 or more keys fills a window and yields one entry, so the window never grows past 8. Each prefix then costs one `scan_page` and one `get_many`. I measured one `delimiter=/`, `max-keys=1000` page over 1,000 directories, on redb with a counting store (the bucket-existence read is not counted):
- [ ] `crates/server/src/container_listing.rs:80`: **a listing that succeeds today now fails, which the brief rules out.** The brief says every listing that succeeds today "answers exactly what it answers today", and (f) defines damage as an entry or record that does not decode. The patch adds a third kind, a name that is not UTF-8. The red leg shows the change: for that test the base answered `200` with the key shown as `b\u{FFFD}`, and the patch requires `500` (`gate-logs/C4-verify.log`, `left: 200, right: 500`; test at `crates/server/tests/listing_page_reads_are_bounded.rs:749-770`). A token walk cannot get past such a name; only a `start-after` beyond it can. The builder's reason is sound: a made-up name could page for ever. The front door cannot write such a name, because it decodes keys to text. So the risk is limited to damaged or restored stores, but it is an exception to the criterion that sign-off should accept knowingly.
- [ ] T5 Judgment — Assess the scheduled settled-round mutation results before concluding test adequacy — C5-mutants is pending and has no captured log in this round; line coverage alone cannot establish that the tests reject wrong behavior; `check-gates.json:69`, `gate-logs/C4-diff-cov.log:1619`.
- [ ] `crates/server/src/container_listing.rs:40`: **once every group holds 8 or more keys, a 1,000-prefix page makes about 2,000 store calls, one after another, where the base made about a dozen.** The new test stops at 7 keys per group, one short of the jump (`crates/server/tests/listing_page_reads_are_bounded.rs:569`). I measured `?list-type=2&delimiter=/` over 1,200 groups with the patch's own counting store:
- [ ] `crates/server/src/container_listing.rs:84`: **an entry whose name is not UTF-8 now fails a listing that succeeds today.** The base lists it with a replacement character and answers 200; the patch answers 500. The red leg shows this itself (`gate-logs/C4-verify.log`, `an_entry_whose_name_is_not_text…`: left 200, right 500). The success criterion says every listing that succeeds today answers exactly the same, and (f) defines damage as an entry or record that does not decode, not a name. The builder's reason is sound: a page ending on the made-up name could repeat for ever. I found no write path that creates such a name, so it takes a corrupt store. **Decision:** confirm this exception to the criterion.
- [ ] `crates/server/src/container_listing.rs:55`: **a listing that succeeds on the base can now fail every time, in a bucket where every name is a published object.** This is the result of two serial calls per large group and the 60 s page bound together.
- [ ] T5 Judgment — Review the settled-round mutation results and disposition any survivors — C5-mutants is pending with no log, so this evidence is unavailable, not green; it remains non-gating under the standing rubric; `check-gates.json:69`, `AGENTS.md:72`.
- [ ] `crates/server/src/container_listing.rs:41` (with `:62` and `:179-181`): **a delimiter listing that succeeds quickly today can now fail with `500` after 60 seconds.** Round 3 raised the threshold from 8 to 32 keys a group. It did not remove the case. Each group of 32 or more keys still costs two store calls, one after the other.
- [ ] `crates/server/src/container_listing.rs:217`: **a published object whose stored name is not UTF-8 now fails a listing that answered `200` before.** For the names `a`, `b\xFF` and `c`, `GET ?list-type=2` answers `200` with three keys on the base and `500 InternalError` on the patch.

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
- Iteration delta (if iterating): Auto-iterate (round 5): rebuilding for the implementation-level findings — T4 Contribution — Confirm prior art by every affected path across merged and closed/rejected work — the actual path queries expose only one synthetic base commit and no remote, so they cannot substantiate the brief’s history claim; `reviewer-grounding.log:3`, `reviewer-grounding.log:8`, `reviewer-grounding.log:29`, `brief.md:86`.. Deferred, not addressed here: 5 finding(s) that need human judgment, held in deferred-findings.json for the human at handover — not build work
- By / date: auto-iterate / 2026-12-28

## 10. Act candidates (hints for the next Act review)
- Plan advisory: 2 finding(s); brief revised: yes (plan-advisory-*.md)
- (empty is the common case)
