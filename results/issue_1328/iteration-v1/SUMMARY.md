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
- C4 per-fix red->green: this patch's test red pre-fix, green post-fix: pass — run-verify.sh: PASS — red without the fix, green with it (11 test(s) ran, 10 red without the fix).
- C4 diff coverage: changed lines executed by the patch's tests: pass — diff coverage 98.2% — 162 of 165 instrumentable changed lines executed (floor 80%); 165 of 417 changed lines were instru
- C5 surviving mutants on the bundle diff (cargo mutants --in-diff): pending — deferred to the settled round (rounds = "settled")

## 4. Conformance (Check — stack)
- T1 Structure: none — (no gate configured)
- T2 Shape: none — (no gate configured)
- T3 Runtime: none — (no gate configured)
- T4 batched multi-pass rubric review (3x codex, union, triaged): fail — review-branch: 6 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_1328/review-
- T4 contribution artifacts complete (user-impact opener + tracker id in both): deferred — pr-description.md not drafted yet — the substantive T4 audit of the contribution artifacts runs at publish
- T4 tikv feature compiles (crate + server selection arms): pass —     Finished `dev` profile [unoptimized + debuginfo] target(s) in 14.89s
- T5 Judgment: none — reviewer + human sign-off
- T5 judgment: → see §5.

## 5. Advisory review (artifact-only, decorrelated)
Reviewer ran without build-notes.md. Summary:

Issue #1328 bounds ListObjects metadata reads by the requested page; the core red→green is reproduced, but three implementation/test defects remain.

| Item | Verdict | Basis |
|------|---------|-------|
| C1 Spec | PASS | The page/read bounds, unlistable-name exception, compatibility obligation and corruption policy are falsifiable and scoped; `brief.md:13`, `brief.md:63`, `brief.md:92`. |
| C2 Reproduction (red pre-fix) | PASS | Stashing the tracked fix reproduced 10 assertion failures, including 3,000 entries and records read for ten keys against a bound of 14; `reviewer-red-green.log:70`, `reviewer-red-green.log:107`. |
| C3 Change | PASS | The changes address the specified listing seam and its callers without changing persisted records or the deferred name-binding issue; `crates/gateway-core/src/lib.rs:266`, `crates/server/src/container_listing.rs:170`, `docs/design/architecture/05-building-block-view.md:297`. |
| C4 Verification (red→green) | PASS | Restoring the patch gives 11/11 passing regression tests; the unchanged 24 S3 listing tests and the seeded listing race also pass independently; `reviewer-red-green.log:161`, `reviewer-regression.log:56`, `reviewer-dst.log:259`. |
| C5 Causal adequacy | NEEDS-HUMAN [impl] | Correct the group-token upper bound — reusing a token without its delimiter re-lists a consumed valid Unicode key, violating resume compatibility; `crates/gateway-s3/src/listing.rs:113`, `reviewer-adversarial.log:10`. |
| T1 Structure | PASS | Protocol query parsing stays in S3 and bounded metadata traversal stays at the composition root behind a neutral seam; `crates/gateway-s3/src/listing.rs:236`, `crates/server/src/lib.rs:1299`, `crates/gateway-core/src/lib.rs:266`. |
| T2 Shape | PASS | The traversal reuses checked metadata paging, bounds windows at 1,000 and updates the living architecture description; formatting, typos and docs lint pass; `crates/server/src/container_listing.rs:118`, `crates/server/src/container_listing.rs:155`, `docs/design/architecture/05-building-block-view.md:297`, `reviewer-format.log:4`. |
| T3 Runtime | FAIL | The new fixture violates abort-on-drop discipline: its detached server still accepts connections after World drops, retaining resources until the test runtime exits; `crates/server/tests/listing_page_reads_are_bounded.rs:202`, `reviewer-adversarial.log:15`. |
| T4 Contribution | FAIL | The required batch review has three distinct unresolved findings, independently reproduced here; prior art is checked by path, while the contribution-artifact audit is N/A until publish; `gate-logs/T4-batch-review.log:13`, `reviewer-prior-art.json:2`, `gate-logs/T4-contribution.log:10`. |
| T5 Judgment | NEEDS-HUMAN [impl] | Strengthen the HTTP completeness assertion — it accepts a 100-byte body declared as 1,000 bytes, so it cannot establish the claimed wire-integrity property; `crates/server/tests/listing_page_reads_are_bounded.rs:294`, `reviewer-adversarial.log:4`. |
| Validation — fitness-to-purpose | NEEDS-HUMAN | Accept the narrower corruption visibility and non-snapshot page walk — successful listings no longer imply that unvisited bucket metadata is readable, and concurrent changes can differ between pages; `brief.md:101`, `crates/gateway-core/src/lib.rs:780`, `crates/gateway-core/src/lib.rs:786`. |

Source citations above and below are relative to the supplied `$PDCA_TARGET`; evidence files are relative to this review directory. The target was readable and current enough to compile both legs. The patch was restored, its reverse application check passed, and `s3_list_objects.rs` remains identical to the base.

Three distinct findings need builder follow-up. The six entries in the frozen batch-review output are duplicate reports of these same three issues, not six separate defects.

1. **P2 — A group token can revisit consumed keys.** With published keys `c/1`, `c/\u{10FFFF}z` and `d`, request `list-type=2&delimiter=/&max-keys=1`. The page returns common prefix `c/`. Resume its token using `list-type=2&prefix=c/` without a delimiter: the patched HTTP gateway returns `c/\u{10FFFF}z`, although the previous page consumed that group. The token payload `c/\u{10FFFF}` sorts before that key. The server's internal byte cursor is different and does not have this defect; the wire token does (`crates/gateway-s3/src/listing.rs:85`, `crates/gateway-s3/src/listing.rs:113`, `crates/server/src/container_listing.rs:134`). Preserve the whole-group boundary independently of the next request's grouping parameters, retain legacy-token support, and cover this combination. The current cross-parameter test uses ASCII names, while the Unicode matrix retains its grouping parameters (`crates/server/tests/listing_page_reads_are_bounded.rs:538`, `crates/server/tests/listing_page_reads_are_bounded.rs:823`, `crates/server/tests/listing_page_reads_are_bounded.rs:864`). Actual HTTP result: `reviewer-adversarial.log:10`.

2. **P2 — World does not own its server task's lifetime.** `tokio::spawn` discards the handle and World has no task field or Drop cleanup (`crates/server/tests/listing_page_reads_are_bounded.rs:165`, `crates/server/tests/listing_page_reads_are_bounded.rs:202`). An independent check dropped World, yielded for 25 ms and successfully connected to its former address (`reviewer-adversarial.log:15`). Tests create multiple Worlds in one runtime, so earlier listeners and gateways remain alive while subsequent cases run. Keep the handle and abort the task when the fixture drops, as the standing await-discipline rubric requires.

3. **P2 — The response-length check can accept truncation.** `head.contains("content-length: 100")` matches `content-length: 1000`. The independent check supplied that header and a 100-byte body; the assertion accepted it (`crates/server/tests/listing_page_reads_are_bounded.rs:294`, `reviewer-adversarial.log:4`). Parse the complete header value and compare its numeric length exactly with the received bytes, with a negative check for this prefix collision.

Independent verification supports the bounded-read fix, with the compatibility and fixture exceptions above:

- **PASS — Red→green:** `cargo test --offline --manifest-path target/Cargo.toml -p wyrd-server --test listing_page_reads_are_bounded`; tracked fix stashed with the new regression retained: 1 passed / 10 failed; restored: 11 passed. Failures are assertions, not compilation failures (`reviewer-red-green.log:3`, `reviewer-red-green.log:107`, `reviewer-red-green.log:139`).
- **PASS — Related tests:** unchanged S3 listing 24, server record-read 5, multipart seam 7, core record-read 5, and S3 library 158 (`reviewer-regression.log:13`, `reviewer-regression.log:26`, `reviewer-regression.log:56`, `reviewer-regression.log:160`, `reviewer-regression.log:343`).
- **PASS — Seeded concurrency:** `RUSTFLAGS="--cfg madsim" MADSIM_TEST_NUM=50 cargo test --offline --manifest-path target/Cargo.toml -p wyrd-dst --test listing`; both tests pass, including the non-vacuity sweep (`reviewer-dst.log:255`).
- **PASS — Scanners:** docs lint, typos and diff whitespace checks pass (`reviewer-regression.log:350`). The initial root-directory formatting command selected stable without rustfmt; rerunning from the target selected pinned Cargo 1.96.0 and passed (`reviewer-format.log:1`). This resolved tool-selection issue is not a patch defect. The independent cargo test commands launched from the review root used stable 1.96.1.
- **FAIL — Additional reviewer checks:** all three counterexample tests fail against the patched source, confirming the findings (`reviewer-adversarial.log:28`). They were compiled from a scratch copy of the HTTP rig; no implementation or supplied test was edited. They can be repeated here with `TMPDIR="$PWD/pdca-reviewer-1328-tmp" ./pdca-reviewer-1328-repro reviewer_ --nocapture`.

Frozen gate evidence supplies the remaining gate judgments; these are not claimed as independent reruns of the instance-scoped wrappers:

- **PASS — C4-ci:** the captured run executes formatting, clippy, build, tests, dependency checks, conformance, statics and DST, ending with all checks passed (`gate-logs/C4-ci.log:6087`, `gate-logs/C4-ci.log:6110`, `gate-logs/C4-ci.log:6842`).
- **PASS — C4-verify:** its 10 failing pre-fix tests and 11 passing post-fix tests agree with the independent rerun (`gate-logs/C4-verify.log:115`).
- **PASS — C4-diff-cov:** 162/165 instrumentable changed lines executed, 98.2%; 252 other changed production lines were unscored. This is coverage evidence, not proof of the missing boundary cases (`gate-logs/C4-diff-cov.log:1657`, `gate-logs/C4-diff-cov.log:1673`).
- **PASS — host-tikv:** the captured clippy commands actually compile the TiKV crate and server feature selection and finish successfully; they do not claim a live-cluster run (`gate-logs/host-tikv.log:2`, `gate-logs/host-tikv.log:213`).
- **FAIL — T4-batch-review:** the log records six raw findings with no recorded rejections; their three unique concerns are reproduced above (`gate-logs/T4-batch-review.log:13`).
- **N/A — T4-contribution:** `pr-description.md` is absent by design at Check; substantive auditing is owed to the mandatory publish rerun, not a human waiver (`gate-logs/T4-contribution.log:10`).
- **C5-mutants remains pending:** the input schedules it for the settled round; no mutation result is claimed (`check-gates.json:69`).

Prior art was checked using all 17 affected paths: recent main-history commits per path and exact file overlap across all 31 closed, unmerged PRs returned by GitHub (`reviewer-prior-art.json:2`). [Merged PR #1349](https://github.com/getwyrd/wyrd/pull/1349) explicitly leaves bounded scans and the listing seam to #1328. [Closed PR #647](https://github.com/getwyrd/wyrd/pull/647) is the only overlapping unmerged work; its overlapping changes concern segmented chunk maps, not this listing algorithm. No conflicting rejected listing attempt was found in that check.

The brief declares no external dependencies, and the independent runs exercised compiled production gateway code over real in-memory redb, including the failing pre-fix topology. No external service or tool shim substitutes for the bounded-read evidence. The C5 symptom-guard smell-test does not fire: the change removes whole-bucket materialization rather than probing an optional capability. The tracked `#1244` deferral remains settled (`crates/server/src/container_listing.rs:170`). Fitness-to-purpose remains the human decision stated in the table; this review is advisory.

<!-- pdca:leaf-complete -->

### Advisory — adversary

# Adversarial review: issue 1328

**Not refuted on answers.** I found no input where one unchanged walk loses, repeats or misorders a key. The cost claim has a gap: a `delimiter` page over 1,000 directories of 10 keys makes about 180 times as many store calls as before. Three findings follow, two of them for the human.

## Findings

- NEEDS-HUMAN [human] — `crates/server/src/container_listing.rs:40` and `:114-118`: **a page of common prefixes now makes up to 2,001 store calls, one after another.** With a separator the window is 8 names, and the next one is 8 for each entry found. A group of 8 or more keys fills a window and yields one entry, so the window never grows past 8. Each prefix then costs one `scan_page` and one `get_many`. I measured one `delimiter=/`, `max-keys=1000` page over 1,000 directories, on redb with a counting store (the bucket-existence read is not counted):

  | keys per directory | base: calls (rows) | patch: calls (rows) |
  |---|---|---|
  | 2 | 3 (2,000) | 27 (1,996) |
  | 7 | 8 (7,000) | 105 (6,845) |
  | 8 | 9 (8,000) | **2,001** (7,979) |
  | 10 | 11 (10,000) | **2,001** (7,979) |
  | 100 | 101 (100,000) | 2,001 (7,979) |

  At 10 keys per directory the patch saves 20% of the rows for about 180 times the calls. Each call on TiKV or FoundationDB is its own transaction, so at an assumed 1 ms per call the page takes 2 s where the base's calls take about 11 ms. This is the request `aws s3 ls` sends. The brief bounds rows and never mentions calls, so the patch meets criterion (c) as written. The module doc discusses round trips only for unlistable runs (`:27-28`), and the seam doc does not mention this cost. Decide whether 8 rows per prefix is the right trade, or whether windows should grow over mid-sized groups at a looser literal bound.

- NEEDS-HUMAN [impl] — `crates/server/src/container_listing.rs:116`: **no test covers the rule that grows windows over small groups.** I replaced `(found * per_entry)` with plain `per_entry`. All of `listing_page_reads_are_bounded`, `listing_reads_inodes_together` and `s3_list_objects` still passed (11, 5 and 24 tests). That rule is all that keeps small directories at 27 to 105 calls. The new test counts calls, but asserts on them only for the unlistable run (`crates/server/tests/listing_page_reads_are_bounded.rs:401`). Add a call bound to a `delimiter` page over small groups. `cargo mutants` does not generate this mutant, so the pending C5 row will not show it.

- NEEDS-HUMAN [human] — `crates/server/src/container_listing.rs:80`: **a listing that succeeds today now fails, which the brief rules out.** The brief says every listing that succeeds today "answers exactly what it answers today", and (f) defines damage as an entry or record that does not decode. The patch adds a third kind, a name that is not UTF-8. The red leg shows the change: for that test the base answered `200` with the key shown as `b\u{FFFD}`, and the patch requires `500` (`gate-logs/C4-verify.log`, `left: 200, right: 500`; test at `crates/server/tests/listing_page_reads_are_bounded.rs:749-770`). A token walk cannot get past such a name; only a `start-after` beyond it can. The builder's reason is sound: a made-up name could page for ever. The front door cannot write such a name, because it decodes keys to text. So the risk is limited to damaged or restored stores, but it is an exception to the criterion that sign-off should accept knowingly.

## Open findings from the T4 gate (already blocking, not raised again)

- `crates/gateway-s3/src/listing.rs:113`, token reuse: **confirmed, but narrow.** With keys `c/1`, `c/\u{10FFFF}z` and `d`, I took the token from a `delimiter=/&max-keys=1` page and resumed without the delimiter. The patch lists `c/\u{10FFFF}z` again; the base answers only `d`. Resuming with the delimiter unchanged is correct on both. It needs a client that changes `delimiter` mid-walk and a key with U+10FFFF straight after the group. Repeating that character out to the 1,024-byte key limit would put the token past every key an object PUT accepts.
- `crates/server/tests/listing_page_reads_are_bounded.rs:294`, `content-length` check: **confirmed.** It is a substring match, so `content-length: 100` satisfies a 10-byte body. Parse the header value and compare it.
- `crates/server/tests/listing_page_reads_are_bounded.rs:202`, dropped server handle: **no practical effect.** Each `#[tokio::test]` has its own runtime, which drops the task when the test ends. The peer rig the brief names does the same (`crates/server/tests/s3_list_objects.rs:96`).

## Minor note, not an item

- `crates/server/src/container_listing.rs:175-187`: when the store refuses an oversized record, `fault` still holds that read's other records while the names before it are read again. That one path can hold nearly two windows, against the seam doc's "one window at most". Found by reading, not measured.

## Tried and could not refute

- **Red→green evidence.** I re-ran the green leg in a scratch clone: 11 of 11 pass. For the red leg I read the frozen log: 10 of 11 fail with the production code reverted. All 10 are assertion failures in the test file, not compile errors. The tests use HTTP over the production gateway. The one that stays green is the answers-unchanged guard, as the brief expects.
- **Resume rule.** The new cursor rule gives the same answers as the old "group sorts after the resume point" rule, including multi-byte separators and resume points inside or naming a group.
- **Endless walk.** Every window either advances the position or ends the page. `checked_page` refuses an empty page that carries a cursor.
- **Resume points outside the prefix.** All three stores use the shared `page_start` rule (`crates/traits/src/lib.rs:649`), so no inverted range reaches TiKV or FoundationDB.
- **Very long client resume points on FoundationDB.** Comments in the custodian say a backend would refuse an oversized cursor. FoundationDB's 7.3 client source shortens an oversized range bound instead of failing, so I dropped this. I did not test it on a cluster.
- **Mutants.** A narrow sweep of 13 mutants on the window, cursor and damage lines of `container_listing.rs` left no survivors: 12 were caught and 1 timed out.
- **Seeded race.** `crates/dst/tests/listing.rs` passes in the C4 log and asserts that writes land between pages. It never uses a separator, so skipping a group under concurrent writes has no seeded coverage. The brief did not ask for it.

<!-- pdca:leaf-complete -->

### Advisory — code-review

- NEEDS-HUMAN [impl] — `crates/gateway-s3/src/listing.rs:113`: Appending `char::MAX` does not put the continuation token past every key in the consumed group. With keys `c/1`, `c/\u{10FFFF}z`, and `d`, a one-entry delimiter page returns `c/`; resuming its token with `prefix=c/` and no delimiter returns `c/\u{10FFFF}z` again. The previous last-key token returned no keys. Represent an exhausted group explicitly and add this case to the existing test that changes listing parameters between pages.

- NEEDS-HUMAN [impl] — `crates/server/tests/listing_page_reads_are_bounded.rs:294`: The response-length assertion uses substring matching: a 69-byte body passes a declared `content-length: 690`. A complete-looking XML prefix can therefore pass the listing assertions despite an incomplete HTTP response. Parse the Content-Length header value and compare its numeric value exactly with the received byte count.

- NEEDS-HUMAN [impl] — `crates/server/tests/listing_page_reads_are_bounded.rs:202`: Discarding the server's JoinHandle detaches it. Dropping `World` leaves its listener, gateway, and in-memory metadata alive until the test runtime shuts down, so successive worlds retain resources and violate the rubric's abort-on-drop requirement. Retain the handle and abort it on drop, following the existing fixture pattern at `crates/server/tests/multipart_gateway_seam.rs:289`.

No additional reuse, simplification, or efficiency findings. Source inspection and small boundary checks support these findings; full-suite results were taken from the frozen gate logs, not rerun.

<!-- pdca:leaf-complete -->

### Advisory — security-review

Assets: metadata/namespace and object-listing metadata; boundaries: Internet → S3 gateway (L1) → zonal metadata (L4), including bucket namespace confinement (§14.1–§14.2).

No security findings: no weakened defence or newly missing security abuse-case test identified in this diff. Listing resource use improves through bounded windows; work still grows with unlistable names, as the brief explicitly allows.

- Namespace confinement is preserved: `crates/server/src/container_listing.rs:55` constructs the bucket-specific prefix, and `crates/server/src/container_listing.rs:154` uses the checked-page reader, which rejects out-of-prefix rows, excessive row counts and invalid cursor progression before consumption (`crates/core/src/metadata/paging.rs:61`). Relevant rubric: §14.2 tenant isolation and §14.5 Cross-tenant read / traversal.
- Metadata damage remains an error where needed to answer the page: `crates/server/src/container_listing.rs:84` propagates record errors, and `crates/server/src/container_listing.rs:175` preserves oversized-record refusal without fetching oversized bytes. The regression at `crates/server/tests/listing_page_reads_are_bounded.rs:690` asserts `500 InternalError` for required malformed or oversized entries and records. Relevant rubric: §14.5 One oversized metadata value and §14.7 Oversized metadata value.

The inode-reuse listing gap remains explicitly deferred at `crates/server/src/container_listing.rs:169`, matching §14.5 A name's id issued again (#1244); it is not a new finding.

Read-only review using the supplied diff, brief, gate results and frozen logs. Those logs report the 11 new listing tests, unchanged S3 listing suite and seeded listing race passing. No builds or tests were run. The separate T4 review gate remains failing; this advisory does not gate acceptance.
<!-- pdca:leaf-complete -->

### Finding triage — shadow mode, does not route (docs/finding-triage.md)

**Would:** rebuild — 5 IMPL P0-P2 finding\(s\); gating gate red: T4 batched multi-pass rubric review \(3x codex, union, triaged\); 2 HUMAN finding\(s\) held for the handover.  
**Today's rule (auto-iterate, as `pdca flow` applies it) decides:** rebuild.  
**Success criterion met (model's view):** no.

| Type | Prio | Finding | Where | Source |
|---|---|---|---|---|
| IMPL | P0 | The gating T4 batched rubric review is red, with 6 blocking entries that are duplicates of the three findings above and none recorded-rejected. | — | T4 batch review gate \(gating\) |
| HUMAN | P1 | A delimiter page over groups of 8 or more keys now makes up to 2,001 sequential store calls, against about 9 on the base \(around 180x the calls for 20% fewer rows\). | crates/server/src/container\_listing.rs:40 | advisory adversary \(also flagged in build-notes\) |
| IMPL | P2 | A common-prefix continuation token \(prefix + U+10FFFF\) sorts before valid keys such as \`c/\\u\{10FFFF\}z\`, so resuming it without the delimiter lists an already consumed group member again. | crates/gateway-s3/src/listing.rs:113 | T4 batch review; check-review C5; advisory code-review; advisory adversary \(confirmed\) |
| IMPL | P2 | The response-length assertion is a substring match, so a short body passes against a longer declared Content-Length \(for example a 100-byte body against \`content-length: 1000\`\). | crates/server/tests/listing\_page\_reads\_are\_bounded.rs:294 | T4 batch review; check-review T5; advisory code-review; advisory adversary \(confirmed\) |
| IMPL | P2 | The test fixture \`World\` drops the server task's JoinHandle and never aborts the task, so its listener and gateway outlive the fixture. | crates/server/tests/listing\_page\_reads\_are\_bounded.rs:202 | T4 batch review; check-review T3; advisory code-review |
| IMPL | P2 | No test covers the rule that grows windows over small groups: replacing \`\(found \* per\_entry\)\` with \`per\_entry\` still passes every listing suite. | crates/server/src/container\_listing.rs:116 | advisory adversary |
| HUMAN | P2 | A listing that meets an entry whose name is not UTF-8 now answers 500 where the base answered 200 with a lossy name, an exception to 'every listing that succeeds today answers exactly what it answers today'. | crates/server/src/container\_listing.rs:80 | advisory adversary \(also flagged in build-notes\) |
| IMPL | P3 | On the oversized-record refusal path, \`fault\` keeps that read's other records while earlier names are read again, so the request can hold nearly two windows. | crates/server/src/container\_listing.rs:175 | advisory adversary \(minor note\) |

Proposed follow-up issues (IMPL P3):

* Release buffered records before re-reading on the oversized-record path so a listing never holds more than one window

Notes: The core is met and independently reproduced: reads are bounded, red→green is 10/11 to 11/11, s3\_list\_objects is unchanged and passes, the DST race passes, and xtask ci is green. criterion\_met is false for two reasons: the non-UTF-8 name case departs from 'answers exactly what it answers today' until the human accepts it, and the gating T4 review is red. Two \[human\] rows in §6, the unconditional read bound and the error-visibility change, are Plan-review findings the revised brief already resolved \(bound scoped to published objects, compatibility scoped to successful listings, damage visibility decided\), so they are left out here and can be ticked as resolved. The narrower corruption visibility and the non-snapshot page walk are decided in the brief but still need the human's knowing acceptance at sign-off. The new v2 token is untested against a gateway from before this change. The seeded race never uses a delimiter, which the brief did not ask for. C5 mutants is still pending.

## 6. NEEDS-HUMAN — items the human must clear before sign-off
- [ ] C5 Causal adequacy — Correct the group-token upper bound — reusing a token without its delimiter re-lists a consumed valid Unicode key, violating resume compatibility; `crates/gateway-s3/src/listing.rs:113`, `reviewer-adversarial.log:10`.
- [ ] T5 Judgment — Strengthen the HTTP completeness assertion — it accepts a 100-byte body declared as 1,000 bytes, so it cannot establish the claimed wire-integrity property; `crates/server/tests/listing_page_reads_are_bounded.rs:294`, `reviewer-adversarial.log:4`.
- [ ] Validation — fitness-to-purpose — Accept the narrower corruption visibility and non-snapshot page walk — successful listings no longer imply that unvisited bucket metadata is readable, and concurrent changes can differ between pages; `brief.md:101`, `crates/gateway-core/src/lib.rs:780`, `crates/gateway-core/src/lib.rs:786`.
- [ ] `crates/server/src/container_listing.rs:40` and `:114-118`: **a page of common prefixes now makes up to 2,001 store calls, one after another.** With a separator the window is 8 names, and the next one is 8 for each entry found. A group of 8 or more keys fills a window and yields one entry, so the window never grows past 8. Each prefix then costs one `scan_page` and one `get_many`. I measured one `delimiter=/`, `max-keys=1000` page over 1,000 directories, on redb with a counting store (the bucket-existence read is not counted):
- [ ] `crates/server/src/container_listing.rs:116`: **no test covers the rule that grows windows over small groups.** I replaced `(found * per_entry)` with plain `per_entry`. All of `listing_page_reads_are_bounded`, `listing_reads_inodes_together` and `s3_list_objects` still passed (11, 5 and 24 tests). That rule is all that keeps small directories at 27 to 105 calls. The new test counts calls, but asserts on them only for the unlistable run (`crates/server/tests/listing_page_reads_are_bounded.rs:401`). Add a call bound to a `delimiter` page over small groups. `cargo mutants` does not generate this mutant, so the pending C5 row will not show it.
- [ ] `crates/server/src/container_listing.rs:80`: **a listing that succeeds today now fails, which the brief rules out.** The brief says every listing that succeeds today "answers exactly what it answers today", and (f) defines damage as an entry or record that does not decode. The patch adds a third kind, a name that is not UTF-8. The red leg shows the change: for that test the base answered `200` with the key shown as `b\u{FFFD}`, and the patch requires `500` (`gate-logs/C4-verify.log`, `left: 200, right: 500`; test at `crates/server/tests/listing_page_reads_are_bounded.rs:749-770`). A token walk cannot get past such a name; only a `start-after` beyond it can. The builder's reason is sound: a made-up name could page for ever. The front door cannot write such a name, because it decodes keys to text. So the risk is limited to damaged or restored stores, but it is an exception to the criterion that sign-off should accept knowingly.
- [ ] `crates/gateway-s3/src/listing.rs:113`: Appending `char::MAX` does not put the continuation token past every key in the consumed group. With keys `c/1`, `c/\u{10FFFF}z`, and `d`, a one-entry delimiter page returns `c/`; resuming its token with `prefix=c/` and no delimiter returns `c/\u{10FFFF}z` again. The previous last-key token returned no keys. Represent an exhausted group explicitly and add this case to the existing test that changes listing parameters between pages.
- [ ] `crates/server/tests/listing_page_reads_are_bounded.rs:294`: The response-length assertion uses substring matching: a 69-byte body passes a declared `content-length: 690`. A complete-looking XML prefix can therefore pass the listing assertions despite an incomplete HTTP response. Parse the Content-Length header value and compare its numeric value exactly with the received byte count.
- [ ] `crates/server/tests/listing_page_reads_are_bounded.rs:202`: Discarding the server's JoinHandle detaches it. Dropping `World` leaves its listener, gateway, and in-memory metadata alive until the test runtime shuts down, so successive worlds retain resources and violate the rubric's abort-on-drop requirement. Retain the handle and abort it on drop, following the existing fixture pattern at `crates/server/tests/multipart_gateway_seam.rs:289`.
- [ ] C5 surviving mutants on the bundle diff (cargo mutants --in-diff) NEVER RAN — deferred to the settled round, which did not run on this patch; `pdca run <id>` runs it
- [ ] T4 batched multi-pass rubric review (3x codex, union, triaged) FAILED (gating) — review-branch: 6 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_1328/review-
- [ ] **The unconditional page-read bound conflicts with the required visibility semantics.** `brief.md:13-23` and `brief.md:35-36` promise work bounded by the requested page, never the namespace, while `brief.md:27-28` and `brief.md:83-84` require skipping unpublished/missing records and exact `IsTruncated`. On target main (`40298bb`), `crates/core/src/metadata/inode.rs:304-307` stores only an inode id in each dirent; visibility is learned from the separate record read and state check at `crates/server/src/lib.rs:1325-1334`. After ten committed keys, an arbitrarily long tail of pending records must be examined to distinguish “no further listable key” from “one committed key at the tail's end.” Likewise, a pending-only delimiter group cannot be discarded without checking its records. This can require bucket-sized work even with `max-keys=10`; batching bounds individual calls, not total work. Revise the invariant and acceptance criteria to state the population assumptions for the fixed bound and account explicitly for non-listable candidates. Add long-gap/tail and pending-only-group cases with exact output assertions, without demanding an impossible constant total-read bound for those cases.
- [ ] **The promise of identical answers hides a change in error visibility.** `brief.md:13-14` says every page answers exactly as today, but `brief.md:21-23` requires leaving unrelated prefixes and most rolled-up records unread. Currently every dirent is decoded (`crates/server/src/lib.rs:1298-1306`) and every inode read is decoded (`crates/core/src/read.rs:75-85`) before S3 applies the requested prefix (`crates/gateway-s3/src/listing.rs:100-103`); any failure becomes the request's error at `crates/gateway-s3/src/listing.rs:310-320`. Thus a malformed record under `z/` currently fails a request for healthy `prefix=a/`, whereas the proposed prefix-only read cannot observe it. Explicitly scope compatibility to successful listing results and define the intended error boundary: faults in records actually examined must still fail, while faults in skipped ranges are no longer detected by that request. Include an observable acceptance case so Do does not silently choose this behavior under an unconditional compatibility promise.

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
- Iteration delta (if iterating): Auto-iterate (round 1): rebuilding for the implementation-level findings — C5 Causal adequacy — Correct the group-token upper bound — reusing a token without its delimiter re-lists a consumed valid Unicode key, violating resume compatibility; `crates/gateway-s3/src/listing.rs:113`, `reviewer-adversarial.log:10`.; T5 Judgment — Strengthen the HTTP completeness assertion — it accepts a 100-byte body declared as 1,000 bytes, so it cannot establish the claimed wire-integrity property; `crates/server/tests/listing_page_reads_are_bounded.rs:294`, `reviewer-adversarial.log:4`.; `crates/server/src/container_listing.rs:116`: **no test covers the rule that grows windows over small groups.** I replaced `(found * per_entry)` with plain `per_entry`. All of `listing_page_reads_are_bounded`, `listing_reads_inodes_together` and `s3_list_objects` still passed (11, 5 and 24 tests). That rule is all that keeps small directories at 27 to 105 calls. The new test counts calls, but asserts on them only for the unlistable run (`crates/server/tests/listing_page_reads_are_bounded.rs:401`). Add a call bound to a `delimiter` page over small groups. `cargo mutants` does not generate this mutant, so the pending C5 row will not show it.; `crates/gateway-s3/src/listing.rs:113`: Appending `char::MAX` does not put the continuation token past every key in the consumed group. With keys `c/1`, `c/\u{10FFFF}z`, and `d`, a one-entry delimiter page returns `c/`; resuming its token with `prefix=c/` and no delimiter returns `c/\u{10FFFF}z` again. The previous last-key token returned no keys. Represent an exhausted group explicitly and add this case to the existing test that changes listing parameters between pages.; `crates/server/tests/listing_page_reads_are_bounded.rs:294`: The response-length assertion uses substring matching: a 69-byte body passes a declared `content-length: 690`. A complete-looking XML prefix can therefore pass the listing assertions despite an incomplete HTTP response. Parse the Content-Length header value and compare its numeric value exactly with the received byte count.; `crates/server/tests/listing_page_reads_are_bounded.rs:202`: Discarding the server's JoinHandle detaches it. Dropping `World` leaves its listener, gateway, and in-memory metadata alive until the test runtime shuts down, so successive worlds retain resources and violate the rubric's abort-on-drop requirement. Retain the handle and abort it on drop, following the existing fixture pattern at `crates/server/tests/multipart_gateway_seam.rs:289`.; T4 batched multi-pass rubric review (3x codex, union, triaged) FAILED (gating) — review-branch: 6 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_1328/review-. Deferred, not addressed here: 4 finding(s) that need human judgment, held in deferred-findings.json for the human at handover — not build work
- By / date: auto-iterate / 2026-12-28

## 10. Act candidates (hints for the next Act review)
- Plan advisory: 2 finding(s); brief revised: yes (plan-advisory-*.md)
- (empty is the common case)
