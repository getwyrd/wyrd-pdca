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
- C4 per-fix red->green: this patch's test red pre-fix, green post-fix: pass — run-verify.sh: PASS — red without the fix, green with it (16 test(s) ran, 13 red without the fix).
- C4 diff coverage: changed lines executed by the patch's tests: pass — diff coverage 98.4% — 244 of 248 instrumentable changed lines executed (floor 80%); 248 of 595 changed lines were instru
- C5 surviving mutants on the bundle diff (cargo mutants --in-diff): pending — deferred to the settled round (rounds = "settled")

## 4. Conformance (Check — stack)
- T1 Structure: none — (no gate configured)
- T2 Shape: none — (no gate configured)
- T3 Runtime: none — (no gate configured)
- T4 batched multi-pass rubric review (3x codex, union, triaged): fail — review-branch: 3 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_1328/review-
- T4 contribution artifacts complete (user-impact opener + tracker id in both): deferred — pr-description.md not drafted yet — the substantive T4 audit of the contribution artifacts runs at publish
- T4 tikv feature compiles (crate + server selection arms): pass —     Finished `dev` profile [unoptimized + debuginfo] target(s) in 15.04s
- T5 Judgment: none — reviewer + human sign-off
- T5 judgment: → see §5.

## 5. Advisory review (artifact-only, decorrelated)
Reviewer ran without build-notes.md. Summary:

Issue #1328 bounds ListObjects v1/v2 metadata reads by the requested page; red→green is confirmed, but the new deadline contract has one remaining implementation defect.

| Item | Verdict | Basis |
|------|---------|-------|
| C1 Spec | PASS | Page-sized work, exact pagination, unlistable-name handling and damage isolation have falsifiable criteria and require no cluster; `brief.md:12`, `brief.md:45`, `brief.md:78`. |
| C2 Reproduction (red pre-fix) | PASS | Independently stashing the tracked fix makes 13 of 16 HTTP tests fail, including 3,000 entries and records read for ten keys; `reviewer-rerun.log:337`, `reviewer-rerun.log:389`. |
| C3 Change | PASS | The changed neutral seam, its implementers and living architecture cover the requested paging scope without a persisted-format migration; `crates/gateway-core/src/lib.rs:259`, `crates/server/src/lib.rs:1287`, `docs/design/architecture/05-building-block-view.md:137`. |
| C4 Verification (red→green) | PASS | Restoring the patch gives 16/16 passing regression tests; unchanged S3 tests, related suites and seeded listing races also pass independently; this verifies the asserted suite, with the additional deadline failure recorded in C5/T3; `reviewer-rerun.log:451`, `reviewer-checks.log:61`, `reviewer-scanners.log:271`. |
| C5 Causal adequacy | NEEDS-HUMAN [impl] | Make late completion fail as the page contract requires — the actual source accepts success at 61 seconds despite its 60-second bound; `crates/server/src/container_listing.rs:63`, `reviewer-deadline.log:72`. |
| T1 Structure | PASS | Backend-independent listing parameters preserve dependency direction, and shared record reading preserves per-id errors without rereading admissible rows; `crates/gateway-core/src/lib.rs:259`, `crates/core/src/read.rs:85`, `crates/core/src/metadata/stored_value.rs:188`. |
| T2 Shape | PASS | The request holds one bounded window rather than bucket-sized state, and formatting, documentation lint and structural scanners pass; `crates/server/src/container_listing.rs:111`, `crates/server/src/container_listing.rs:154`, `reviewer-checks.log:1`, `reviewer-scanners.log:5`. |
| T3 Runtime | FAIL | A final ready window can finish after the deadline and still succeed; yielding between windows does not enforce the completion-time contract; `crates/server/src/container_listing.rs:64`, `crates/server/src/container_listing.rs:157`, `reviewer-deadline.log:72`. |
| T4 Contribution | NEEDS-HUMAN | Confirm prior art by every affected path across merged and closed/rejected work — the available history is one synthetic commit with no remote, so the brief's history claim cannot be independently established; `brief.md:86`, `reviewer-grounding.log:1`, `reviewer-grounding.log:6`. |
| T5 Judgment | NEEDS-HUMAN [impl] | Cover completion inside the final synchronous window — the current deadline regression exercises a long walk but misses the confirmed late-success case; `crates/server/tests/listing_page_reads_are_bounded.rs:945`, `reviewer-deadline.log:79`. |
| Validation — fitness-to-purpose | NEEDS-HUMAN | Accept the operational compatibility tradeoffs — narrower corruption visibility, errors for non-UTF-8 object names and a 60-second page budget change what some previously successful listings return; `crates/gateway-core/src/lib.rs:794`, `crates/server/src/container_listing.rs:188`, `docs/design/architecture/14-threat-model.md:116`. |

**One implementation finding: reject success completed after the page deadline (P2).** `within_bound` returns every `Ok(answer)` from Tokio's timeout without checking completion time. A ready final window can therefore return success after the budget expires, contrary to `crates/gateway-core/src/lib.rs:791`. The between-window yield cannot help an exit from the final window (`crates/server/src/container_listing.rs:127`, `crates/server/src/container_listing.rs:147`).

The independent check compiles the unchanged target module directly through `#[path]`, using the target's locked dependency versions. A future completing after 59 seconds succeeds; one completing after 61 seconds also succeeds and fails the required-error assertion (`reviewer-deadline.log:72`). The test uses Tokio's paused monotonic clock and no external service. Enforce the deadline when accepting completion and cover the final-window case. C5, T3 and T5 describe this one defect and its missing regression. The frozen batch gate's three findings are the same defect, not three separate bugs (`gate-logs/T4-batch-review.log:13`).

**The paging change itself is supported by independent execution.** The new HTTP suite is 3 passed/13 failed on the pre-fix source and 16 passed/0 failed after restoration. Additional reruns pass: unchanged S3 listing tests (24), batched listing reads (5), multipart seam tests (7), core record reads (6), S3 library tests (158), and seeded listing races under `--cfg madsim` (2). Formatting, docs lint, the statics scanner and conformance vectors pass (`reviewer-checks.log:1`, `reviewer-scanners.log:1`). Both TiKV feature Clippy commands also pass (`reviewer-tikv.log:1`).

The raw-group isolation, Unicode continuation token, small-group call bound, exact Content-Length comparison and abort-on-drop repairs are present and exercised by the passing suites. The patch removes whole-bucket materialization; it adds no capability probe masking a load-time cause. The explicitly tracked inode-rebinding deferral remains settled (`crates/server/src/container_listing.rs:227`).

**Frozen gate evidence has the following limits.** Instance-scoped CI and coverage wrappers were adjudicated from their captured output; their absence from this target is not a defect.

| Gate | Verdict | Evidence |
|------|---------|----------|
| C4-ci | PASS | Full captured CI includes build, Clippy, tests, docs rendering, dependency checks and DST, ending successfully; `gate-logs/C4-ci.log:6849`. Full CI was not independently repeated as a whole. |
| C4-verify | PASS | Captured 13 red/16 green agrees with the independent rerun; `gate-logs/C4-verify.log:144`, `reviewer-rerun.log:451`. |
| C4-diff-cov | PASS | 244/248 instrumentable changed lines executed (98.4%); 347 other changed lines were unscored, so this is not complete semantic coverage; `gate-logs/C4-diff-cov.log:1640`. |
| T4-batch-review | FAIL | Three reports of the one independently confirmed deadline defect; `gate-logs/T4-batch-review.log:13`. |
| T4-contribution | N/A | Publication artifacts are absent by design; the substantive audit must rerun at publish; `gate-logs/T4-contribution.log:10`. |
| host-tikv | PASS | Both feature builds finish in the frozen log and both Clippy reruns succeed here; `gate-logs/host-tikv.log:114`, `gate-logs/host-tikv.log:213`, `reviewer-tikv.log:1`. |
| C5-mutants | N/A | Explicitly pending until the settled round; no mutation result or green is claimed for this round; `check-gates.json:70`. |

**Human decisions remain prior art and fitness-to-purpose.** The affected-path history investigation was performed, but the synthetic checkout cannot establish merged or rejected work. No `INTEGRATION.md` was supplied in the target to inspect an additional §4 human-only checklist (`reviewer-grounding.log:15`). The brief declares no external dependency, and the required in-memory redb and seeded-runtime checks were exercised; there is no unmet dependency behind the page-read result.

Repository citations above are relative to `$PDCA_TARGET`; evidence citations are relative to the review bundle. Reverse-applying the patch passes its check, so the target is current for this bundle (`reviewer-grounding.log:13`). The patch was restored after the red leg, and no production or supplied test source was edited by this review. This report is advisory and does not gate acceptance.
<!-- pdca:leaf-complete -->

### Advisory — adversary

# Adversarial review: issue 1328, listing-page-reads-bounded (iteration 3)

I re-ran the patch's test and added probes in a scratch copy, on both the patched tree and the base. The listing **answers** held up. The **round trips** of a `delimiter` page did not, and the time bound turns that into errors.

## Refuted

- NEEDS-HUMAN [impl] — `crates/server/src/container_listing.rs:152`: **a `delimiter` page over groups of 8 or more keys makes about 2,000 store calls, one after the other, and the test stops at 7.** The next window is `found * 8` names. When a group fills the window, `found` is 1, so the window never grows. Every prefix then costs its own `scan_page` and `get_many`.
  - Measured with `GET ?list-type=2&delimiter=/` over 1,200 groups of published keys:

    | Keys per group | Calls, patch | Calls, base | Time at 5 ms a call, patch | Time at 5 ms a call, base |
    |---|---|---|---|---|
    | 7 | 106 | 10 | 0.5 s | 0.06 s |
    | 8 | 2,002 | 11 | 10.0 s | 0.06 s |
    | 20 | 2,002 | 25 | 10.0 s | 0.13 s |

    The base's one `scan` may be several round trips on a networked store, so its real count is higher than shown.
  - `a_page_of_small_groups_takes_few_calls` (`crates/server/tests/listing_page_reads_are_bounded.rs:627`) samples groups of 1, 2, 5 and 7, just below the jump. The mixed-size test (`:644`) checks names read, not calls. No doc gives this cost.
  - It can be fixed within the brief, which asks only for *a* literal bound per prefix. I let the window double while total names read stayed within 32 per prefix. Groups of 20 fell from 2,002 calls to 188, and groups of 8 to 94. The only tests that failed were the two that hard-code 8 names per prefix (`:65`).
  - Raise the budget, and assert calls for groups of 8, 20 and 100.

- NEEDS-HUMAN [human] — `crates/server/src/container_listing.rs:55`: **a listing that succeeds on the base can now fail every time, in a bucket where every name is a published object.** This is the result of two serial calls per large group and the 60 s page bound together.
  - With 1,200 groups of 20 keys and 31 ms a call, the patch answers `500 InternalError` at 60 s. The base answers `200` in 0.8 s. A retry repeats the same walk, and the error carries no resume token, so the client has to know to lower `max-keys`.
  - The brief says every listing that succeeds today answers exactly what it does today. The docs name only runs of *unlistable* names as able to reach the bound (`container_listing.rs:33`, `docs/design/architecture/14-threat-model.md:116`).
  - The [impl] fix above removes this for small and medium groups. For groups of hundreds of keys, about two calls per prefix remain under any skipping design.
  - Decide whether a full page of 1,000 large groups may fail once calls average about 30 ms, or whether the bound or the reads per prefix should change.

- NEEDS-HUMAN [impl] — `crates/server/src/container_listing.rs:63`: **the blocking T4 finding is real, but its impact is small.** `tokio::time::timeout` polls the listing before it checks the timer. I gave a one-key bucket a store whose reads each hold the thread for 21 s: the request answered `200` after 63 s.
  - The seam doc says a page not settled by the bound is an `Err` (`crates/gateway-core/src/lib.rs:791`), so code and contract disagree. The late page is still exact, so no client gets a wrong answer.
  - `a_page_of_many_quick_reads_ends_at_its_time_bound` (`listing_page_reads_are_bounded.rs:945`) covers late errors but never a late success.
  - Either compare the elapsed time after the `timeout` returns, or change the doc to say an exact page that finishes late is still returned. Add the case to the test either way.

## Evidence notes, no action needed on their own

- **The red→green proof is genuine.** I got 16 of 16 green with the fix. The gate log shows 13 of 16 red without it, over real HTTP and the production `Gateway`. One red is weaker than it looks: `a_page_of_small_groups_takes_few_calls` fails on the base for *entries* read (8,400 over 8,008, `gate-logs/C4-verify.log:113`). The base makes only 10 calls, so that red says nothing about the call count in the test's name.
- **One hand-made mutant survives.** Dropping `after = Some(key)` in the group skip (`container_listing.rs:117`) passes every test. It matters only for a group with a full window of names past a 0xFF byte. The S3 layer decodes keys to text, so only a corrupt store could hold those.
- **Names that are not text now fail.** A published object with such a name was listed on the base under a replacement character, and now answers `500` (`container_listing.rs:188`). This departs from "answers what it answers today", but no S3 request can create such a name, and the rubric prefers an explicit error. The seam doc states it.

## Attempted, could not refute

- **Listing answers.** I sent 7,590 random requests: names, prefixes, delimiters of up to three characters, `start-after` values, and tokens reused under another prefix and delimiter. All matched the test's model of the old rule. That model is sound: its own tests are also green on the base.
- **Cursors outside the prefix.** The `scan_page` contract defines both cases, and TiKV handles them explicitly (`crates/metadata-tikv/src/lib.rs:1345`).
- **Oversized records.** `stored_values_at` relies on the `get_many` clause that a refusal carries every other present row (`crates/traits/src/lib.rs:1832`), and no record is read twice.
- **Other window rules.** Removing the doubling, the `yield_now`, or the growth by entries found, or shortening the bound to 57 s, each turns a test red.
- **Not re-run:** the DST sweep and the TiKV and FoundationDB backends. For those I relied on the gate logs and on reading the code. `C5-mutants` is still pending.

<!-- pdca:leaf-complete -->

### Advisory — code-review

- NEEDS-HUMAN [impl] — `crates/server/src/container_listing.rs:63`: A listing can succeed after its 60-second deadline. Tokio polls the wrapped future before its timer, and `Ok(answer)` is accepted without checking the clock. A final synchronous metadata window can therefore cross `PAGE_BOUND` and return success; the yield at `crates/server/src/container_listing.rs:157` only helps unfinished walks. Capture one monotonic deadline and check it before accepting success. Extend the paused-clock regression at `crates/server/tests/listing_page_reads_are_bounded.rs:945` with a final non-suspending window that finishes past the deadline: its current long-run cases expire between windows and miss this branch. This consolidates the three duplicate findings in the frozen T4 review log.

No additional correctness or reuse/simplification/efficiency findings. Validation evidence was read from the frozen gate logs; tests were not rerun and the target was not modified.

<!-- pdca:leaf-complete -->

### Advisory — security-review

Assets: metadata/namespace and gateway/metadata availability; boundaries: Internet → L1 gateway → metadata, including bucket-scoped namespace isolation (§14.1–§14.2).

- NEEDS-HUMAN [impl] — `crates/server/src/container_listing.rs:63`: **Reject listing success after the page deadline.** Tokio's timeout polls the wrapped future before its timer, and `Ok(answer)` is accepted without checking elapsed time. A final synchronous metadata window can cross the 60-second budget and return through `crates/server/src/container_listing.rs:129` or `crates/server/src/container_listing.rs:148` before reaching the cooperative yield. Production redb reads are synchronous (`crates/metadata-redb/src/lib.rs:221`). Consequently, an over-budget listing can answer success, contrary to **§14.5 “One S3 listing request…”** and **§14.7 “Endless object listing”**, which require an error. Capture one absolute monotonic deadline and check it before accepting success. Extend `crates/server/tests/listing_page_reads_are_bounded.rs:945` with a paused-clock case where the final non-yielding window crosses that deadline; expect `500 InternalError`, not a listing. The existing long-run cases exercise expiry between windows and miss this terminal case. The frozen `gate-logs/T4-batch-review.log` independently reports the same defect.

No other diff-scoped security findings. The patch strengthens listing resource bounds and preserves bucket scoping, metadata-value refusal, and malformed-token rejection. The existing inode-reuse gap remains explicitly deferred to #1244.

Reading-only review: no builds or tests run. Frozen C4 evidence reports all 16 new listing tests passing, the unchanged 24 S3 listing tests passing, and both seeded listing tests passing; those results do not cover the deadline case above.
<!-- pdca:leaf-complete -->

### Finding triage — shadow mode, does not route (docs/finding-triage.md)

**Would:** rebuild — 2 IMPL P0-P2 finding\(s\); gating gate red: T4 batched multi-pass rubric review \(3x codex, union, triaged\); 3 HUMAN finding\(s\) held for the handover.  
**Today's rule (auto-iterate, as `pdca flow` applies it) decides:** rebuild.  
**Success criterion met (model's view):** no.

| Type | Prio | Finding | Where | Source |
|---|---|---|---|---|
| IMPL | P0 | A listing whose last synchronous metadata window finishes after the 60-second PAGE\_BOUND still returns a successful page, and no regression test covers this case. | crates/server/src/container\_listing.rs:63 | T4-batch-review \(gating, 3 duplicate reports\); also reviewer C5/T3/T5, advisory code-review, security-review, adversary |
| HUMAN | P1 | The new 60-second page bound, combined with serial per-group calls, can make a listing that succeeds on the base \(200 in 0.8 s\) fail every time with 500 when calls average about 30 ms, even in a bucket of only published objects. | crates/server/src/container\_listing.rs:55 | advisory adversary; reviewer Validation row; build-notes decisions 1 and 4 |
| IMPL | P2 | A delimiter page over groups of 8 or more keys makes about 2,000 serial store calls \(the base makes about 11\), because the window never grows past 8 names when each group fills it, and the call test stops at groups of 7. | crates/server/src/container\_listing.rs:152 | advisory adversary \(also deferred from earlier rounds\) |
| HUMAN | P2 | A published object whose name is not UTF-8, listed on the base under a replacement character with 200, now fails the page that would list it with 500. | crates/server/src/container\_listing.rs:188 | deferred from earlier rounds; reviewer Validation row; advisory adversary evidence notes |
| IMPL | P3 | A hand-made mutant that drops \`after = Some\(key\)\` in the group skip survives every test. | crates/server/src/container\_listing.rs:117 | advisory adversary \(evidence notes\) |
| HUMAN | P3 | Prior art by affected path cannot be independently confirmed from the synthetic single-commit checkout, although the builder reports a read-only GitHub check. | brief.md:86 | reviewer T4 Contribution |

Proposed follow-up issues (IMPL P3):

* Cover the group-skip cursor advance over a full window of names after 0xFF

Notes: The paging core is independently confirmed: 13 of 16 tests red before the fix, 16 of 16 green after, the unchanged S3 tests and the DST races pass, and reads are bounded by the page. criterion\_met is false for two reasons: the gating T4 gate is red on the late-success deadline defect, and the non-UTF-8 and 60-second exceptions contradict the literal 'answers exactly as today' clause until the human accepts them. The deferred T5 item about mutation results refers to C5-mutants, which is pending for the settled round, so it is not listed. The two plan-review HUMAN items \(visibility versus the bound, error-visibility scope\) were resolved by the brief revision and are not open. The builder also notes that during a rolling upgrade an older gateway rejects new post-prefix tokens with 400; no reviewer raised this, but the human may want to acknowledge it. Size signal: about 176 KB across 19 files after 2 auto-iterations.

## 6. NEEDS-HUMAN — items the human must clear before sign-off
- [ ] C5 Causal adequacy — Make late completion fail as the page contract requires — the actual source accepts success at 61 seconds despite its 60-second bound; `crates/server/src/container_listing.rs:63`, `reviewer-deadline.log:72`.
- [ ] T4 Contribution — Confirm prior art by every affected path across merged and closed/rejected work — the available history is one synthetic commit with no remote, so the brief's history claim cannot be independently established; `brief.md:86`, `reviewer-grounding.log:1`, `reviewer-grounding.log:6`.
- [ ] T5 Judgment — Cover completion inside the final synchronous window — the current deadline regression exercises a long walk but misses the confirmed late-success case; `crates/server/tests/listing_page_reads_are_bounded.rs:945`, `reviewer-deadline.log:79`.
- [ ] Validation — fitness-to-purpose — Accept the operational compatibility tradeoffs — narrower corruption visibility, errors for non-UTF-8 object names and a 60-second page budget change what some previously successful listings return; `crates/gateway-core/src/lib.rs:794`, `crates/server/src/container_listing.rs:188`, `docs/design/architecture/14-threat-model.md:116`.
- [ ] `crates/server/src/container_listing.rs:152`: **a `delimiter` page over groups of 8 or more keys makes about 2,000 store calls, one after the other, and the test stops at 7.** The next window is `found * 8` names. When a group fills the window, `found` is 1, so the window never grows. Every prefix then costs its own `scan_page` and `get_many`.
- [ ] `crates/server/src/container_listing.rs:55`: **a listing that succeeds on the base can now fail every time, in a bucket where every name is a published object.** This is the result of two serial calls per large group and the 60 s page bound together.
- [ ] `crates/server/src/container_listing.rs:63`: **the blocking T4 finding is real, but its impact is small.** `tokio::time::timeout` polls the listing before it checks the timer. I gave a one-key bucket a store whose reads each hold the thread for 21 s: the request answered `200` after 63 s.
- [ ] `crates/server/src/container_listing.rs:63`: A listing can succeed after its 60-second deadline. Tokio polls the wrapped future before its timer, and `Ok(answer)` is accepted without checking the clock. A final synchronous metadata window can therefore cross `PAGE_BOUND` and return success; the yield at `crates/server/src/container_listing.rs:157` only helps unfinished walks. Capture one monotonic deadline and check it before accepting success. Extend the paused-clock regression at `crates/server/tests/listing_page_reads_are_bounded.rs:945` with a final non-suspending window that finishes past the deadline: its current long-run cases expire between windows and miss this branch. This consolidates the three duplicate findings in the frozen T4 review log.
- [ ] `crates/server/src/container_listing.rs:63`: **Reject listing success after the page deadline.** Tokio's timeout polls the wrapped future before its timer, and `Ok(answer)` is accepted without checking elapsed time. A final synchronous metadata window can cross the 60-second budget and return through `crates/server/src/container_listing.rs:129` or `crates/server/src/container_listing.rs:148` before reaching the cooperative yield. Production redb reads are synchronous (`crates/metadata-redb/src/lib.rs:221`). Consequently, an over-budget listing can answer success, contrary to **§14.5 “One S3 listing request…”** and **§14.7 “Endless object listing”**, which require an error. Capture one absolute monotonic deadline and check it before accepting success. Extend `crates/server/tests/listing_page_reads_are_bounded.rs:945` with a paused-clock case where the final non-yielding window crosses that deadline; expect `500 InternalError`, not a listing. The existing long-run cases exercise expiry between windows and miss this terminal case. The frozen `gate-logs/T4-batch-review.log` independently reports the same defect.
- [ ] C5 surviving mutants on the bundle diff (cargo mutants --in-diff) NEVER RAN — deferred to the settled round, which did not run on this patch; `pdca run <id>` runs it
- [ ] T4 batched multi-pass rubric review (3x codex, union, triaged) FAILED (gating) — review-branch: 3 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_1328/review-
- [ ] **The unconditional page-read bound conflicts with the required visibility semantics.** `brief.md:13-23` and `brief.md:35-36` promise work bounded by the requested page, never the namespace, while `brief.md:27-28` and `brief.md:83-84` require skipping unpublished/missing records and exact `IsTruncated`. On target main (`40298bb`), `crates/core/src/metadata/inode.rs:304-307` stores only an inode id in each dirent; visibility is learned from the separate record read and state check at `crates/server/src/lib.rs:1325-1334`. After ten committed keys, an arbitrarily long tail of pending records must be examined to distinguish “no further listable key” from “one committed key at the tail's end.” Likewise, a pending-only delimiter group cannot be discarded without checking its records. This can require bucket-sized work even with `max-keys=10`; batching bounds individual calls, not total work. Revise the invariant and acceptance criteria to state the population assumptions for the fixed bound and account explicitly for non-listable candidates. Add long-gap/tail and pending-only-group cases with exact output assertions, without demanding an impossible constant total-read bound for those cases.
- [ ] **The promise of identical answers hides a change in error visibility.** `brief.md:13-14` says every page answers exactly as today, but `brief.md:21-23` requires leaving unrelated prefixes and most rolled-up records unread. Currently every dirent is decoded (`crates/server/src/lib.rs:1298-1306`) and every inode read is decoded (`crates/core/src/read.rs:75-85`) before S3 applies the requested prefix (`crates/gateway-s3/src/listing.rs:100-103`); any failure becomes the request's error at `crates/gateway-s3/src/listing.rs:310-320`. Thus a malformed record under `z/` currently fails a request for healthy `prefix=a/`, whereas the proposed prefix-only read cannot observe it. Explicitly scope compatibility to successful listing results and define the intended error boundary: faults in records actually examined must still fail, while faults in skipped ranges are no longer detected by that request. Include an observable acceptance case so Do does not silently choose this behavior under an unconditional compatibility promise.
- [ ] `crates/server/src/container_listing.rs:40` and `:114-118`: **a page of common prefixes now makes up to 2,001 store calls, one after another.** With a separator the window is 8 names, and the next one is 8 for each entry found. A group of 8 or more keys fills a window and yields one entry, so the window never grows past 8. Each prefix then costs one `scan_page` and one `get_many`. I measured one `delimiter=/`, `max-keys=1000` page over 1,000 directories, on redb with a counting store (the bucket-existence read is not counted):
- [ ] `crates/server/src/container_listing.rs:80`: **a listing that succeeds today now fails, which the brief rules out.** The brief says every listing that succeeds today "answers exactly what it answers today", and (f) defines damage as an entry or record that does not decode. The patch adds a third kind, a name that is not UTF-8. The red leg shows the change: for that test the base answered `200` with the key shown as `b\u{FFFD}`, and the patch requires `500` (`gate-logs/C4-verify.log`, `left: 200, right: 500`; test at `crates/server/tests/listing_page_reads_are_bounded.rs:749-770`). A token walk cannot get past such a name; only a `start-after` beyond it can. The builder's reason is sound: a made-up name could page for ever. The front door cannot write such a name, because it decodes keys to text. So the risk is limited to damaged or restored stores, but it is an exception to the criterion that sign-off should accept knowingly.
- [ ] T5 Judgment — Assess the scheduled settled-round mutation results before concluding test adequacy — C5-mutants is pending and has no captured log in this round; line coverage alone cannot establish that the tests reject wrong behavior; `check-gates.json:69`, `gate-logs/C4-diff-cov.log:1619`.
- [ ] `crates/server/src/container_listing.rs:40`: **once every group holds 8 or more keys, a 1,000-prefix page makes about 2,000 store calls, one after another, where the base made about a dozen.** The new test stops at 7 keys per group, one short of the jump (`crates/server/tests/listing_page_reads_are_bounded.rs:569`). I measured `?list-type=2&delimiter=/` over 1,200 groups with the patch's own counting store:
- [ ] `crates/server/src/container_listing.rs:84`: **an entry whose name is not UTF-8 now fails a listing that succeeds today.** The base lists it with a replacement character and answers 200; the patch answers 500. The red leg shows this itself (`gate-logs/C4-verify.log`, `an_entry_whose_name_is_not_text…`: left 200, right 500). The success criterion says every listing that succeeds today answers exactly the same, and (f) defines damage as an entry or record that does not decode, not a name. The builder's reason is sound: a page ending on the made-up name could repeat for ever. I found no write path that creates such a name, so it takes a corrupt store. **Decision:** confirm this exception to the criterion.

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
- Iteration delta (if iterating): Auto-iterate (round 3): rebuilding for the implementation-level findings — C5 Causal adequacy — Make late completion fail as the page contract requires — the actual source accepts success at 61 seconds despite its 60-second bound; `crates/server/src/container_listing.rs:63`, `reviewer-deadline.log:72`.; T4 Contribution — Confirm prior art by every affected path across merged and closed/rejected work — the available history is one synthetic commit with no remote, so the brief's history claim cannot be independently established; `brief.md:86`, `reviewer-grounding.log:1`, `reviewer-grounding.log:6`.; T5 Judgment — Cover completion inside the final synchronous window — the current deadline regression exercises a long walk but misses the confirmed late-success case; `crates/server/tests/listing_page_reads_are_bounded.rs:945`, `reviewer-deadline.log:79`.; `crates/server/src/container_listing.rs:152`: **a `delimiter` page over groups of 8 or more keys makes about 2,000 store calls, one after the other, and the test stops at 7.** The next window is `found * 8` names. When a group fills the window, `found` is 1, so the window never grows. Every prefix then costs its own `scan_page` and `get_many`.; `crates/server/src/container_listing.rs:63`: **the blocking T4 finding is real, but its impact is small.** `tokio::time::timeout` polls the listing before it checks the timer. I gave a one-key bucket a store whose reads each hold the thread for 21 s: the request answered `200` after 63 s.; `crates/server/src/container_listing.rs:63`: A listing can succeed after its 60-second deadline. Tokio polls the wrapped future before its timer, and `Ok(answer)` is accepted without checking the clock. A final synchronous metadata window can therefore cross `PAGE_BOUND` and return success; the yield at `crates/server/src/container_listing.rs:157` only helps unfinished walks. Capture one monotonic deadline and check it before accepting success. Extend the paused-clock regression at `crates/server/tests/listing_page_reads_are_bounded.rs:945` with a final non-suspending window that finishes past the deadline: its current long-run cases expire between windows and miss this branch. This consolidates the three duplicate findings in the frozen T4 review log.; `crates/server/src/container_listing.rs:63`: **Reject listing success after the page deadline.** Tokio's timeout polls the wrapped future before its timer, and `Ok(answer)` is accepted without checking elapsed time. A final synchronous metadata window can cross the 60-second budget and return through `crates/server/src/container_listing.rs:129` or `crates/server/src/container_listing.rs:148` before reaching the cooperative yield. Production redb reads are synchronous (`crates/metadata-redb/src/lib.rs:221`). Consequently, an over-budget listing can answer success, contrary to **§14.5 “One S3 listing request…”** and **§14.7 “Endless object listing”**, which require an error. Capture one absolute monotonic deadline and check it before accepting success. Extend `crates/server/tests/listing_page_reads_are_bounded.rs:945` with a paused-clock case where the final non-yielding window crosses that deadline; expect `500 InternalError`, not a listing. The existing long-run cases exercise expiry between windows and miss this terminal case. The frozen `gate-logs/T4-batch-review.log` independently reports the same defect.; T4 batched multi-pass rubric review (3x codex, union, triaged) FAILED (gating) — review-branch: 3 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_1328/review-. Deferred, not addressed here: 3 finding(s) that need human judgment, held in deferred-findings.json for the human at handover — not build work
- By / date: auto-iterate / 2026-12-28

## 10. Act candidates (hints for the next Act review)
- Plan advisory: 2 finding(s); brief revised: yes (plan-advisory-*.md)
- (empty is the common case)
