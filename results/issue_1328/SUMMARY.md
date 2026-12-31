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
- C4 per-fix red->green: this patch's test red pre-fix, green post-fix: pass — run-verify.sh: PASS — red without the fix, green with it (20 test(s) ran, 17 red without the fix).
- C4 diff coverage: changed lines executed by the patch's tests: pass — diff coverage 98.5% — 265 of 269 instrumentable changed lines executed (floor 80%); 269 of 645 changed lines were instru
- C5 surviving mutants on the bundle diff (cargo mutants --in-diff): pending — deferred to the settled round (rounds = "settled")

## 4. Conformance (Check — stack)
- T1 Structure: none — (no gate configured)
- T2 Shape: none — (no gate configured)
- T3 Runtime: none — (no gate configured)
- T4 batched multi-pass rubric review (3x codex, union, triaged): pass — review-branch: 0 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_1328/review-
- T4 contribution artifacts complete (user-impact opener + tracker id in both): deferred — pr-description.md not drafted yet — the substantive T4 audit of the contribution artifacts runs at publish
- T4 tikv feature compiles (crate + server selection arms): pass —     Finished `dev` profile [unoptimized + debuginfo] target(s) in 14.87s
- T5 Judgment: none — reviewer + human sign-off
- T5 judgment: → see §5.

## 5. Advisory review (artifact-only, decorrelated)
Reviewer ran without build-notes.md. Summary:

Review #1328: bounded ListObjects v1/v2 metadata reads — no builder-fixable defect found; prior-art confirmation and fitness-to-purpose remain human decisions.

| Item | Verdict | Basis |
|------|---------|-------|
| C1 Spec | PASS | The acceptance criteria distinguish page-bounded reads from unavoidable unlistable-name traversal and make compatibility, scan-cap escape, and damage isolation measurable through HTTP; `brief.md:13`, `target/crates/server/tests/listing_page_reads_are_bounded.rs:502`. |
| C2 Reproduction (red pre-fix) | PASS | Independently reverting production changes while retaining the HTTP regression produced 17 assertion failures, including 3,000 entries and records read for ten keys; `reviewer-red-green.log:100`, `reviewer-red-green.log:166`. |
| C3 Change | PASS | The 19-file change stays within the listing seam, its required readers/adapters/tests, and living documentation; the sole new test file matches the brief and the inode-reuse deferral remains intact; `target/crates/server/src/container_listing.rs:260`, `target/docs/design/architecture/05-building-block-view.md:297`. |
| C4 Verification (red→green) | PASS | Restoring the identical patch turned the 20-test regression green; all 56 selected server tests and the seeded DST listing tests passed independently, with full CI and feature compilation supported by frozen logs; `reviewer-red-green.log:202`, `reviewer-red-green.log:234`, `reviewer-dst.log:260`, `gate-logs/C4-ci.log:6854`. |
| C5 Causal adequacy | PASS | Page bounds reach the metadata scan and record reads, eliminating whole-bucket work; exact look-ahead and group skipping preserve the requested answer without a capability-probe workaround; `target/crates/server/src/container_listing.rs:139`, `target/crates/server/src/container_listing.rs:244`, `reviewer-red-green.log:234`. |
| T1 Structure | PASS | Dependency direction remains sound: the neutral container contract owns paging semantics, the composition root reads metadata, and S3 handles wire parameters/tokens; `target/crates/gateway-core/src/lib.rs:266`, `target/crates/server/src/lib.rs:1292`, `target/crates/gateway-s3/src/listing.rs:226`. |
| T2 Shape | PASS | Existing key tokens and v1 markers remain usable, group tokens preserve resume behavior across parameter changes, and absent metadata remains optional; the unchanged compatibility suite passes; `target/crates/gateway-s3/src/listing.rs:282`, `target/crates/server/tests/listing_page_reads_are_bounded.rs:1227`, `reviewer-red-green.log:288`. |
| T3 Runtime | PASS | Windows stay capped, the entire listing shares one monotonic deadline including late synchronous completion, and fixture servers abort on drop; independent deadline and seeded concurrent-walk tests pass; `target/crates/server/src/container_listing.rs:79`, `target/crates/server/src/container_listing.rs:187`, `target/crates/server/tests/listing_page_reads_are_bounded.rs:238`, `reviewer-dst.log:260`. |
| T4 Contribution | NEEDS-HUMAN | Confirm prior art by all affected paths across merged and closed/rejected work — each available path history contains only the synthetic base or no history, and no remote is configured, so the brief's claim cannot be substantiated from this bundle; `reviewer-grounding.log:1`, `reviewer-grounding.log:6`, `brief.md:86`. |
| T5 Judgment | PASS | The tests address the carried-forward defects with boundary-sized groups, exact response lengths, raw-name isolation, deadline-edge completion, and invalid refused-read contents; independent suites pass and no further implementation defect was established; `target/crates/server/tests/listing_page_reads_are_bounded.rs:385`, `target/crates/server/tests/listing_page_reads_are_bounded.rs:645`, `target/crates/server/tests/listing_page_reads_are_bounded.rs:1077`, `target/crates/core/src/metadata/stored_value.rs:448`. |
| Validation — fitness-to-purpose | NEEDS-HUMAN | Accept the operational trade-offs — successful listings cease to expose unrelated damage, and a 60-second page budget can require smaller pages for large groups or prevent crossing a sufficiently long unlistable run; correctness tests establish behavior, not its suitability for deployment; `target/crates/gateway-core/src/lib.rs:794`, `target/docs/design/architecture/05-building-block-view.md:297`, `target/docs/design/architecture/14-threat-model.md:116`. |

Independent evidence supports the bounded-read fix and its compatibility claims. The red leg compiled and failed on assertions, then the restored patch passed all 20 new HTTP tests, five existing batched-listing tests, seven multipart-seam tests, and all 24 unchanged S3 listing tests. The 19 patch files were restored byte-for-byte, and the stash is empty (`reviewer-red-green.log:166`, `reviewer-red-green.log:202`, `reviewer-red-green.log:288`). The target is usable and current for this patch; its synthetic history is a provenance limitation, not a compilation or application defect.

Additional independent checks passed: six inode-reader tests, five stored-value tests, 159 S3 library tests, and both DST listing tests with `RUSTFLAGS="--cfg madsim" MADSIM_TEST_NUM=50`. Formatting, docs lint, the shared-state scanner, and all three repository guards passed. `ci-dry-run` executed its guards; its printed clippy/build/test commands were not a full CI rerun (`reviewer-checks.log:1`, `reviewer-checks.log:29`, `reviewer-checks.log:133`, `reviewer-checks.log:148`, `reviewer-checks.log:332`, `reviewer-dst.log:1`).

The remaining gate evidence is distinguished from those reruns:

- **C4-ci — PASS from frozen evidence:** the log records actual fmt/clippy/build/tests, dependency checks, conformance and DST, ending with all checks passed; the instance-scoped wrapper is not bundled (`gate-logs/C4-ci.log:30`, `gate-logs/C4-ci.log:6068`, `gate-logs/C4-ci.log:6854`).
- **C4-verify — PASS independently reproduced:** both the frozen and independent runs show 17 red tests and 20 green tests (`gate-logs/C4-verify.log:14`, `gate-logs/C4-verify.log:174`, `reviewer-red-green.log:166`, `reviewer-red-green.log:234`).
- **C4-diff-cov — PASS from frozen evidence:** 265/269 instrumentable changed lines executed (98.5%); 376 other changed production lines were unscored. This does not establish coverage of every changed line (`gate-logs/C4-diff-cov.log:1629`, `gate-logs/C4-diff-cov.log:1645`).
- **host-tikv — PASS from frozen evidence:** both requested feature-enabled clippy compilations finished successfully; this establishes compilation, not a live-cluster listing test (`gate-logs/host-tikv.log:2`, `gate-logs/host-tikv.log:114`, `gate-logs/host-tikv.log:213`). The brief requires no external service, and its counting-redb environment independently exhibited the pre-fix failure (`brief.md:78`, `reviewer-red-green.log:100`).
- **T4-batch-review — PASS from frozen evidence:** three completed passes report no findings (`gate-logs/T4-batch-review.log:10`).
- **T4-contribution — N/A:** publication artifacts are absent by design; their substantive audit must rerun at publish. This is not a missing-evidence finding (`gate-logs/T4-contribution.log:10`).
- **C5-mutants — pending:** the non-gating mutation run is scheduled for the settled round and has no supplied result/log; no surviving-mutant verdict is claimed here (`check-gates.json:70`). The C5 verdict above is the causal assessment supported by the independent red/green run.

Source citations under `target/` refer only to the supplied `$PDCA_TARGET`; other citations refer to the supplied inputs or reviewer-produced evidence in this sandbox. No builder rationale or other checkout was used. The existing `deferred: #1244` remains settled for this review (`target/crates/server/src/container_listing.rs:261`).

<!-- pdca:leaf-complete -->

### Advisory — adversary

# Adversarial review: issue 1328 / listing-page-reads-bounded

One finding, for the human. I could not refute the listing logic or the red→green evidence. All runs below were in a scratch copy of the target, on in-memory redb. I had no TiKV or FoundationDB cluster.

## Refuted

- NEEDS-HUMAN [human] — **A delimiter listing that answers `200` today can now answer `500`.** `crates/server/src/container_listing.rs:64` (`NAMES_PER_ENTRY = 32`), `:71` (`PAGE_BOUND`, 60 s) and `:180-187` (window size).
  - **Failing case:** 1,000 groups of 32 published keys (32,000 objects), `GET /bkt?delimiter=%2F&list-type=2` at the default page size, with a store that takes 30 ms a call.
  - **Measured** with the new test's own `World` and `Pace::Suspends`, the same probe on both trees (one key fewer per group shows the step):

    | Keys per group | Latency per call | Base | Patch |
    |---|---|---|---|
    | 31 | 30 ms | 200, 32 calls, 0.99 s | 200, 92 calls, 2.79 s |
    | 32 | 5 ms | 200, 33 calls, 0.17 s | 200, 2,001 calls, 10.0 s |
    | 32 | 30 ms | **200, 33 calls, 1.02 s** | **500 after 60 s, 2,000 calls** |
    | 100 | 30 ms | 200, 101 calls, 3.06 s | 500 after 60 s, 2,000 calls |

  - **Caveat:** the base's whole-bucket `scan` counts as one call here. TiKV reads it 1,024 keys at a time (`crates/metadata-tikv/src/lib.rs:433`), so the base would make about 64 round trips for the 32-key case, not 33. That is still far below 2,001.
  - **Unwarranted claim:** the brief's criterion says "every listing that succeeds today answers exactly what it answers today" (`brief.md:14-15`). The brief records the damaged-record change as decided, but not this one. The patch discloses it (`docs/design/architecture/05-building-block-view.md:297`, `docs/design/architecture/14-threat-model.md:116`), and the new test accepts about 2,000 calls for these groups. No gate tests it against the criterion.
  - **To decide:** accept the slowdown and the possible `500` for buckets with many groups of 32 or more keys, or ask for a different trade. Options are more names read per prefix, or groups read concurrently. The documented way out, a smaller `max-keys`, needs the client to change its request.

## Attempted, could not refute

- **Red→green evidence.** Reproduced. With `crates/server/tests/listing_page_reads_are_bounded.rs` on the base, 17 of 20 tests fail; on the patch all 20 pass. It drives signed HTTP through the production `Gateway`, not a copy. The three that also pass on the base guard behaviour that was already right: the full answer comparison, tokens reused under other parameters, and refused tokens. `s3_list_objects.rs` is unchanged and passes 24 of 24.
- **Same answers as the base.** I wrote a random comparison against the base's `compute_page` rule: 400 buckets of up to 3,000 names, with multi-byte names, mixed unlistable names, several delimiters, resume points inside and outside groups, and lowered scan caps. 37,622 pages (17,149 truncated) matched in entries, order, `more` and the record behind each key. In fully published buckets, entry reads stayed within 32 for each entry plus one with a delimiter, and within one extra name without.
- **Resume points outside the prefix** (`crates/server/src/container_listing.rs:140`). An inverted range would panic in the TiKV client, but `page_start` returns an empty last page first (`crates/traits/src/lib.rs:671`), and the redb, TiKV and FoundationDB stores all use it.
- **The 60 s bound dropping a TiKV read midway** (`crates/server/src/container_listing.rs:86`). By reading only: transactions open with `drop_check(CheckLevel::Warn)`, so a dropped one logs and does not panic.
- **Weak tests.** The `C5-mutants` row is still pending, so I swept `container_listing.rs` alone against the new test: 40 mutants, 26 caught, 14 unviable, none missed. Five hand-made mutants (no yield, cursor taken from the group only, resumed group not widened, no look-ahead, cursor not moved over passed names) were also caught. Two more did not compile and prove nothing. I did not sweep the `core` or `gateway-s3` changes.
- **Seeded race** (`crates/dst/tests/listing.rs`). By reading, and from `gate-logs/C4-ci.log:6761-6762`: both tests pass, and the sweep asserts that writes do land between the pages of a walk. It walks flat listings only, which is what the brief asks for.

## Notes, no action asked

- A v2 token issued after a common prefix now ends in the byte 0xFF (`crates/gateway-s3/src/listing.rs:284`). A gateway from before this patch answers it `400`, because it requires the token to be text. This matters only while old and new gateways serve the same clients. The brief asks only for old tokens to work on the new gateway, and they do.
- ADR-0046 still lists a paging contract for the container listing as `[OPEN]` (`docs/design/adr/0046-bucket-model-real-namespace.md:161`). This patch settles it for objects but not for ListBuckets.

<!-- pdca:leaf-complete -->

### Advisory — code-review

No findings on either advisory lens. I found no patch-introduced correctness defects or actionable reuse, simplification, or efficiency issues.

Reviewed pagination and deadlines (`crates/server/src/container_listing.rs:75`, `crates/server/src/container_listing.rs:101`), continuation tokens (`crates/gateway-s3/src/listing.rs:194`), positional refusal recovery (`crates/core/src/metadata/stored_value.rs:190`), and the changed tests against the read-only target source.

Validation evidence came from the frozen gate logs: CI passed, all 20 new HTTP tests passed (17 fail without the fix), and both seeded listing tests passed. I did not rerun gates or modify target files.

<!-- pdca:leaf-complete -->

### Advisory — security-review

Assets: metadata/namespace and gateway/metadata availability (§14.1, §14.4); boundaries: Internet → L1 gateway → metadata/namespace, including container isolation (§14.2).

No diff-scoped security findings. The patch strengthens listing resource bounds; no weakened defence or missing abuse-case regression was identified.

- The whole listing, including bucket existence, is deadline-bound (`crates/server/src/lib.rs:1292`); late completion is rejected explicitly (`crates/server/src/container_listing.rs:92`). Windows stay capped at 1,000 names (`crates/server/src/container_listing.rs:187`). Paused-clock regressions cover accumulated reads, stalled reads and completion at or beyond the deadline (`crates/server/tests/listing_page_reads_are_bounded.rs:1028`, `crates/server/tests/listing_page_reads_are_bounded.rs:1077`), matching §14.5 “One S3 listing request…” and §14.7 “Endless object listing”.
- Container-prefix isolation and page validation remain enforced (`crates/server/src/container_listing.rs:112`, `crates/server/src/container_listing.rs:245`). Malformed multi-key refusals propagate unchanged instead of becoming absent records (`crates/core/src/metadata/stored_value.rs:199`); needed damaged or oversized records still fail the listing (`crates/server/tests/listing_page_reads_are_bounded.rs:865`). These preserve the §14.2 namespace boundary and §14.5 “One oversized metadata value…” mitigation. Invalid continuation-token payloads are rejected before the seam call (`crates/gateway-s3/src/listing.rs:197`).

Frozen evidence: `gate-logs/C4-ci.log` reports passing listing, refusal-handling and seeded race tests; `gate-logs/C4-verify.log` records 20 passing tests with the fix and 17 failures without it. Review was read-only; no builds or tests were run. The living threat model includes the new listing mitigation and its tests.
<!-- pdca:leaf-complete -->

### Finding triage — shadow mode, does not route (docs/finding-triage.md)

**Would:** stop-for-human — 5 HUMAN finding\(s\).  
**Today's rule (auto-iterate, as `pdca flow` applies it) decides:** stop-for-human \(auto-iterate budget spent, 5/5\).  
**Success criterion met (model's view):** yes.

| Type | Prio | Finding | Where | Source |
|---|---|---|---|---|
| HUMAN | P1 | A delimiter listing over many groups of 32 or more keys makes about 2,000 serial store calls, so a page that answers 200 in about 1 s on the base can answer 500 after the 60 s bound on a slow \(\~30 ms/call\) store, on every retry. | crates/server/src/container\_listing.rs:64 | check-advisory-adversary \(also deferred §6 rows from rounds 2–5\) |
| HUMAN | P2 | A published object whose stored name is not UTF-8 now fails the listing page that reaches it with 500; the base listed it under a replacement-character name with 200. | crates/server/src/container\_listing.rs:217 | deferred §6 \(earlier-round reviewer/adversary findings\) |
| HUMAN | P2 | A v2 continuation token issued after a common prefix now ends in byte 0xFF, and a pre-patch gateway rejects it with 400, which can break paged delimiter listings during a rolling upgrade or after a rollback. | crates/gateway-s3/src/listing.rs:284 | check-advisory-adversary notes \(also deferred §6 row\) |
| HUMAN | P2 | The new 60-second whole-page budget is a chosen number, and a run of unlistable names too long to cross within it hides every key after it from plain listings. | crates/gateway-core/src/lib.rs:794 | check-review Validation \(concrete trade-off\) / build-notes decision 2 |
| IMPL | P3 | ADR-0046 still lists the container listing paging contract as \[OPEN\], although this patch settles it for objects \(not for ListBuckets\). | docs/design/adr/0046-bucket-model-real-namespace.md:161 | check-advisory-adversary notes |
| HUMAN | P3 | Prior art by every affected path \(merged and closed/rejected work\) cannot be confirmed from the bundle: its history is one synthetic commit and no remote is configured. | brief.md:86 | check-review T4 Contribution \(NEEDS-HUMAN\) |

Proposed follow-up issues (IMPL P3):

* Update ADR-0046 paging contract status for object listing \(ListBuckets still open, #1239\)

Notes: All gating gates pass and the T4 batch review is clean. The reviewer passes C1–C5 and T1–T5, the red→green run was reproduced independently \(17/20 red, 20/20 green\), and the adversary's 37,622-page random comparison matched the base. The criterion is met as tested, but two deviations from 'answers exactly as today' remain for sign-off: the slow-store 500 for groups of 32+ keys and the 500 for non-UTF-8 names. C5-mutants is pending; the builder ran the mutation tool locally \(4 survivors, fixed by a new unit test\), and its run took 28 minutes, so the settled-round run may report PARTIAL against its 30-minute budget. The deferred §6 rows about pending mutation evidence and the earlier 8-key-threshold measurements are superseded by the current round. The two plan-review §6 items \(page-read bound vs visibility, error visibility\) were answered by the brief's revision and can be ticked. Size signal: 5 auto-iterations and a 190 KB patch.

## 6. NEEDS-HUMAN — items the human must clear before sign-off
- [x] T4 Contribution — Confirm prior art by all affected paths across merged and closed/rejected work — each available path history contains only the synthetic base or no history, and no remote is configured, so the brief's claim cannot be substantiated from this bundle; `reviewer-grounding.log:1`, `reviewer-grounding.log:6`, `brief.md:86`.
- [x] Validation — fitness-to-purpose — Accept the operational trade-offs — successful listings cease to expose unrelated damage, and a 60-second page budget can require smaller pages for large groups or prevent crossing a sufficiently long unlistable run; correctness tests establish behavior, not its suitability for deployment; `target/crates/gateway-core/src/lib.rs:794`, `target/docs/design/architecture/05-building-block-view.md:297`, `target/docs/design/architecture/14-threat-model.md:116`.
- [x] **A delimiter listing that answers `200` today can now answer `500`.** `crates/server/src/container_listing.rs:64` (`NAMES_PER_ENTRY = 32`), `:71` (`PAGE_BOUND`, 60 s) and `:180-187` (window size).
- [x] C5 surviving mutants on the bundle diff (cargo mutants --in-diff) NEVER RAN — deferred to the settled round, which did not run on this patch; `pdca run <id>` runs it
- [x] **The unconditional page-read bound conflicts with the required visibility semantics.** `brief.md:13-23` and `brief.md:35-36` promise work bounded by the requested page, never the namespace, while `brief.md:27-28` and `brief.md:83-84` require skipping unpublished/missing records and exact `IsTruncated`. On target main (`40298bb`), `crates/core/src/metadata/inode.rs:304-307` stores only an inode id in each dirent; visibility is learned from the separate record read and state check at `crates/server/src/lib.rs:1325-1334`. After ten committed keys, an arbitrarily long tail of pending records must be examined to distinguish “no further listable key” from “one committed key at the tail's end.” Likewise, a pending-only delimiter group cannot be discarded without checking its records. This can require bucket-sized work even with `max-keys=10`; batching bounds individual calls, not total work. Revise the invariant and acceptance criteria to state the population assumptions for the fixed bound and account explicitly for non-listable candidates. Add long-gap/tail and pending-only-group cases with exact output assertions, without demanding an impossible constant total-read bound for those cases.
- [x] **The promise of identical answers hides a change in error visibility.** `brief.md:13-14` says every page answers exactly as today, but `brief.md:21-23` requires leaving unrelated prefixes and most rolled-up records unread. Currently every dirent is decoded (`crates/server/src/lib.rs:1298-1306`) and every inode read is decoded (`crates/core/src/read.rs:75-85`) before S3 applies the requested prefix (`crates/gateway-s3/src/listing.rs:100-103`); any failure becomes the request's error at `crates/gateway-s3/src/listing.rs:310-320`. Thus a malformed record under `z/` currently fails a request for healthy `prefix=a/`, whereas the proposed prefix-only read cannot observe it. Explicitly scope compatibility to successful listing results and define the intended error boundary: faults in records actually examined must still fail, while faults in skipped ranges are no longer detected by that request. Include an observable acceptance case so Do does not silently choose this behavior under an unconditional compatibility promise.
- [x] `crates/server/src/container_listing.rs:40` and `:114-118`: **a page of common prefixes now makes up to 2,001 store calls, one after another.** With a separator the window is 8 names, and the next one is 8 for each entry found. A group of 8 or more keys fills a window and yields one entry, so the window never grows past 8. Each prefix then costs one `scan_page` and one `get_many`. I measured one `delimiter=/`, `max-keys=1000` page over 1,000 directories, on redb with a counting store (the bucket-existence read is not counted):
- [x] `crates/server/src/container_listing.rs:80`: **a listing that succeeds today now fails, which the brief rules out.** The brief says every listing that succeeds today "answers exactly what it answers today", and (f) defines damage as an entry or record that does not decode. The patch adds a third kind, a name that is not UTF-8. The red leg shows the change: for that test the base answered `200` with the key shown as `b\u{FFFD}`, and the patch requires `500` (`gate-logs/C4-verify.log`, `left: 200, right: 500`; test at `crates/server/tests/listing_page_reads_are_bounded.rs:749-770`). A token walk cannot get past such a name; only a `start-after` beyond it can. The builder's reason is sound: a made-up name could page for ever. The front door cannot write such a name, because it decodes keys to text. So the risk is limited to damaged or restored stores, but it is an exception to the criterion that sign-off should accept knowingly.
- [x] T5 Judgment — Assess the scheduled settled-round mutation results before concluding test adequacy — C5-mutants is pending and has no captured log in this round; line coverage alone cannot establish that the tests reject wrong behavior; `check-gates.json:69`, `gate-logs/C4-diff-cov.log:1619`.
- [x] `crates/server/src/container_listing.rs:40`: **once every group holds 8 or more keys, a 1,000-prefix page makes about 2,000 store calls, one after another, where the base made about a dozen.** The new test stops at 7 keys per group, one short of the jump (`crates/server/tests/listing_page_reads_are_bounded.rs:569`). I measured `?list-type=2&delimiter=/` over 1,200 groups with the patch's own counting store:
- [x] `crates/server/src/container_listing.rs:84`: **an entry whose name is not UTF-8 now fails a listing that succeeds today.** The base lists it with a replacement character and answers 200; the patch answers 500. The red leg shows this itself (`gate-logs/C4-verify.log`, `an_entry_whose_name_is_not_text…`: left 200, right 500). The success criterion says every listing that succeeds today answers exactly the same, and (f) defines damage as an entry or record that does not decode, not a name. The builder's reason is sound: a page ending on the made-up name could repeat for ever. I found no write path that creates such a name, so it takes a corrupt store. **Decision:** confirm this exception to the criterion.
- [x] `crates/server/src/container_listing.rs:55`: **a listing that succeeds on the base can now fail every time, in a bucket where every name is a published object.** This is the result of two serial calls per large group and the 60 s page bound together.
- [x] T5 Judgment — Review the settled-round mutation results and disposition any survivors — C5-mutants is pending with no log, so this evidence is unavailable, not green; it remains non-gating under the standing rubric; `check-gates.json:69`, `AGENTS.md:72`.
- [x] `crates/server/src/container_listing.rs:41` (with `:62` and `:179-181`): **a delimiter listing that succeeds quickly today can now fail with `500` after 60 seconds.** Round 3 raised the threshold from 8 to 32 keys a group. It did not remove the case. Each group of 32 or more keys still costs two store calls, one after the other.
- [x] `crates/server/src/container_listing.rs:217`: **a published object whose stored name is not UTF-8 now fails a listing that answered `200` before.** For the names `a`, `b\xFF` and `c`, `GET ?list-type=2` answers `200` with three keys on the base and `500 InternalError` on the patch.
- [x] C5 Causal adequacy — Obtain and assess the settled-round mutation result — the whole-bucket cause is removed, but C5-mutants is pending with no log and its instance-scoped wrapper is outside the supplied bundle, leaving surviving-mutant evidence unassessed; `check-gates.json:69`, `crates/server/src/container_listing.rs:139`.
- [x] **A delimiter listing that answers 200 in about 1 s before the patch can answer 500 after it, on every retry.** `crates/server/src/container_listing.rs:176-181` gives each group of 32 or more names a window of its own: two store calls, one after the other.
- [x] **An older gateway refuses the new continuation token, so a paged delimiter listing can fail during a rolling upgrade or after a rollback.** A page that ends on a common prefix now issues a token ending in the byte 0xFF (`crates/gateway-s3/src/listing.rs:284-292`). The old decoder requires UTF-8.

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
- By / date: Eduard Ralph / 2026-12-28

## 10. Act candidates (hints for the next Act review)
- Plan advisory: 2 finding(s); brief revised: yes (plan-advisory-*.md)
- (empty is the common case)
- File a wyrd follow-up: return a shorter page at the 60-second listing limit instead of a 500 (#1328).
