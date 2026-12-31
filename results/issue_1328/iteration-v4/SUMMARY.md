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
- C4 diff coverage: changed lines executed by the patch's tests: pass — diff coverage 98.4% — 254 of 258 instrumentable changed lines executed (floor 80%); 258 of 626 changed lines were instru
- C5 surviving mutants on the bundle diff (cargo mutants --in-diff): pending — deferred to the settled round (rounds = "settled")

## 4. Conformance (Check — stack)
- T1 Structure: none — (no gate configured)
- T2 Shape: none — (no gate configured)
- T3 Runtime: none — (no gate configured)
- T4 batched multi-pass rubric review (3x codex, union, triaged): fail — review-branch: 1 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_1328/review-
- T4 contribution artifacts complete (user-impact opener + tracker id in both): deferred — pr-description.md not drafted yet — the substantive T4 audit of the contribution artifacts runs at publish
- T4 tikv feature compiles (crate + server selection arms): pass —     Finished `dev` profile [unoptimized + debuginfo] target(s) in 14.79s
- T5 Judgment: none — reviewer + human sign-off
- T5 judgment: → see §5.

## 5. Advisory review (artifact-only, decorrelated)
Reviewer ran without build-notes.md. Summary:

Issue #1328 — bound S3 listing-page metadata reads while preserving successful answers: red→green is reproduced, but refusal validation still needs a builder fix.

| Item | Verdict | Basis |
|------|---------|-------|
| C1 Spec | PASS | Published-key read bounds, exact truncation, skipped-name cost, compatibility and corruption visibility are explicit and falsifiable; `brief.md:14`, `brief.md:92`. |
| C2 Reproduction (red pre-fix) | PASS | Independently stashing the tracked fix makes 15 of 18 tests fail; a ten-key page reads 3,000 entries and records against a bound of 14; `reviewer-red-green.log:98`, `reviewer-red-green.log:152`. |
| C3 Change | PASS | The supplied target matches the patch, all seam consumers compile, the existing S3 regression file is unchanged, and the changed API is documented; `reviewer-grounding.log:14`, `reviewer-grounding.log:16`, `docs/design/architecture/05-building-block-view.md:137`. |
| C4 Verification (red→green) | PASS | Restoring the patch byte-for-byte makes all 18 tests pass; full CI is green in frozen evidence, while the local replay lacks the advisory gitlink (target-state caveat below); `reviewer-red-green.log:187`, `reviewer-red-green.log:217`, `gate-logs/C4-diff-cov.log:1642`. |
| C5 Causal adequacy | NEEDS-HUMAN [impl] | Preserve the store error when admissible rows name unrequested keys — the current conversion can silently report a requested record absent despite its documented error contract; `crates/core/src/metadata/stored_value.rs:186`, `crates/core/src/metadata/stored_value.rs:199`, `reviewer-refusal.log:5`. |
| T1 Structure | PASS | The protocol-neutral seam preserves dependency direction and keeps metadata traversal at the composition root; `crates/gateway-core/src/lib.rs:266`, `crates/server/src/lib.rs:1292`, `crates/gateway-s3/src/listing.rs:226`. |
| T2 Shape | PASS | The traversal is isolated in one module, shared record-reading logic is reused, and living architecture documentation covers the changed contract; `crates/server/src/container_listing.rs:99`, `crates/core/src/read.rs:84`, `docs/design/architecture/05-building-block-view.md:297`. |
| T3 Runtime | PASS | Real-redb HTTP tests demonstrate bounded windows, exact pagination and terminal deadline rejection; the deadline uses one monotonic clock and fixture servers abort on drop; `crates/server/tests/listing_page_reads_are_bounded.rs:500`, `crates/server/tests/listing_page_reads_are_bounded.rs:1023`, `crates/server/src/container_listing.rs:77`, `crates/server/tests/listing_page_reads_are_bounded.rs:233`. |
| T4 Contribution | NEEDS-HUMAN | Confirm prior art by every affected path across merged and closed/rejected work — the available history is one synthetic commit with no remote, so the brief's claim cannot be independently established; `brief.md:86`, `reviewer-grounding.log:4`, `reviewer-grounding.log:9`. |
| T5 Judgment | NEEDS-HUMAN | Review the settled-round mutation results and disposition any survivors — C5-mutants is pending with no log, so this evidence is unavailable, not green; it remains non-gating under the standing rubric; `check-gates.json:69`, `AGENTS.md:72`. |
| Validation — fitness-to-purpose | NEEDS-HUMAN | Accept the operational tradeoff — 1,000 large prefixes can require about 2,000 sequential calls and hit the 60-second limit, long unlistable runs can hide later keys, and successful pages no longer certify bucket-wide health; `docs/design/architecture/05-building-block-view.md:297`, `docs/design/architecture/14-threat-model.md:116`, `crates/gateway-core/src/lib.rs:794`. |

The builder-fixable concern is the batch review's refusal-validation finding, independently confirmed against the compiled target. `stored_values_at` checks only `oversized` keys through `refused_rows`, then incorporates `admissible` rows without checking their membership. For requested keys `p:1,p:2`, a refusal carrying oversized `p:1` and admissible `q:1` returns `Ok([Refused, None])`; the documented result is the original store error. The matching-key control passes and the rejection assertion fails (`reviewer-refusal.log:5`, `reviewer-refusal.log:18`). This requires a nonconforming backend reply; it is not evidence that production redb produces that reply. Validate both sets against the requested window before normalizing the error, and extend the existing regression beyond foreign oversized keys (`crates/core/src/metadata/stored_value.rs:439`). This is one finding, not an additional finding on top of `gate-logs/T4-batch-review.log:13`.

The whole-bucket cause is removed, with no capability-probe workaround. The tests cover old tokens, Unicode group boundaries, damaged raw names within consumed groups, exact response lengths, call bounds across small and large groups, and completion at or beyond the deadline. The tracked `#1244` deferral remains settled (`crates/server/src/container_listing.rs:257`).

Verification evidence:

- **PASS — independent red→green:** `cargo test --locked --offline -p wyrd-server --test listing_page_reads_are_bounded`, with the new HTTP test retained during `git stash` / `git stash pop`: 3 passed / 15 failed before, 18 passed after. The tracked diff was restored byte-for-byte; reverse application of the supplied patch checks successfully (`reviewer-red-green.log:152`, `reviewer-red-green.log:217`, `reviewer-grounding.log:14`).
- **Full CI — target-state caveat:** The independent `cargo xtask ci` replay passes prose checks, repository guards, fmt, clippy, build and the changed listing suites, including all 24 unchanged S3 regression tests (`reviewer-ci.log:4557`). The synthetic target omits `.github/advisory-db` from its index: the pin test fails and the advisory audit cannot start (`reviewer-ci.log:5396`, `reviewer-ci.log:5422`). This is a target-state limitation, not a patch defect. The original full CI and all three dependency-wall invocations passed (`gate-logs/C4-ci.log:6077`, `gate-logs/C4-ci.log:6096`, `gate-logs/C4-ci.log:6115`, `gate-logs/C4-ci.log:6118`, `gate-logs/C4-ci.log:6851`). The local simulation lint and seeded DST suite also pass, including both listing race tests (`reviewer-ci.log:6062`, `reviewer-ci.log:6065`). The completed run reports exactly the two checks affected by the omitted pin (`reviewer-ci.log:6155`); no source fix is indicated for these host failures.
- **PASS — frozen diff coverage:** 254/258 instrumentable changed lines executed (98.4%); 368 additional changed lines are unscored. This does not establish semantic completeness or mutation resistance. The instance-scoped wrapper is not part of this target; its captured output is the evidence (`gate-logs/C4-diff-cov.log:1626`, `gate-logs/C4-diff-cov.log:1642`).
- **PASS — independent TiKV feature checks:** Both `cargo clippy -p wyrd-metadata-tikv --features tikv --tests` and `cargo clippy -p wyrd-server --features tikv,etcd --tests` pass, agreeing with the frozen log (`reviewer-tikv.log:105`, `reviewer-tikv.log:204`, `gate-logs/host-tikv.log:213`).
- **FAIL — frozen batch review:** One unresolved finding, independently reproduced above; this is not a C4 compilation failure (`gate-logs/T4-batch-review.log:13`).
- **N/A — contribution-artifact audit:** The gate found the PR description absent by design; the substantive audit is required again at publish. No human clearance is requested for this deferral (`gate-logs/T4-contribution.log:10`).
- **NEEDS-HUMAN — mutation evidence:** The settled-round row has no log and no result to inspect; do not infer a survivor or a successful mutation run (`check-gates.json:69`).

Source citations resolve inside the supplied `$PDCA_TARGET`; evidence-log citations resolve in the review sandbox. The patch passes reverse-application checking, so no source/patch staleness applies; the synthetic checkout does omit the advisory-database gitlink, as noted above. The brief declares no external dependencies, and the central reproduction uses the production gateway and real in-memory redb. The path-scoped history investigation returned only the synthetic base; it establishes neither merged prior art nor closed/rejected attempts. No builder notes or other checkout was used.

<!-- pdca:leaf-complete -->

### Advisory — adversary

# Adversarial review — issue 1328

Three findings: one for the builder, two for the human. I could not break the page walk, its answers or its read bounds.

## Findings

- NEEDS-HUMAN [human] — `crates/server/src/container_listing.rs:41` (with `:62` and `:179-181`): **a delimiter listing that succeeds quickly today can now fail with `500` after 60 seconds.** Round 3 raised the threshold from 8 to 32 keys a group. It did not remove the case. Each group of 32 or more keys still costs two store calls, one after the other.
  - I listed 1,010 directories of 100 keys with `?list-type=2&delimiter=/` (default `max-keys`), over the test's own paced store. The base ran the same test.

    | Time per store call | Base | Patch |
    |---|---|---|
    | 5 ms | `200` in 0.5 s, 102 calls | `200` in 10.0 s, 2,002 calls |
    | 20 ms | `200` in 2.1 s | `200` in 40.1 s |
    | 30 ms | `200` in 3.1 s | **`500` after 60 s** |

  - Groups of 40 keys give the same patch timings; the base needs only 42 calls. The store counts the base's bucket scan as one call. A networked backend pages it internally, so the real gap is nearer 10 times than 20.
  - This contradicts the brief's "every listing that succeeds today answers exactly what it answers today". The code (`:41-47`), section 5 and the threat model row (`docs/design/architecture/14-threat-model.md:116`) say so openly. Their remedy is a smaller `max-keys`, which a plain `aws s3 ls` does not try by itself.
  - The next group cannot be found before the last one is passed, so the calls are inherent in criterion (c)'s literal bound per prefix. Decide whether that trade is right for the production store, or whether a page may read more names per group to save calls. The new test accepts it: `crates/server/tests/listing_page_reads_are_bounded.rs` allows two calls a group at 32 and 100 keys.

- NEEDS-HUMAN [impl] — `crates/core/src/metadata/stored_value.rs:199`: **the blocking T4 finding is real, but its practical severity is low.** The check looks only at the refusal's `oversized` keys, though the doc at `:186` promises that a refusal naming *any* other key is returned as the store's own error.
  - Reproduced: ids 1 and 2 asked, refusal with `oversized = [1]` and `admissible = [99]`. `read_inodes` answers `[Err, Ok(None)]`. Id 2 reads as having no record, so a listing would leave out that object without an error.
  - It takes a store that breaks the `get_many` contract. The shared `ManyRows` builder that every backend uses cannot produce this refusal.
  - Fix: apply the same check to the `admissible` keys. Add that case to the test at `:421`, whose three bad refusals (`:440-442`) never have a foreign admissible key.

- NEEDS-HUMAN [human] — `crates/server/src/container_listing.rs:217`: **a published object whose stored name is not UTF-8 now fails a listing that answered `200` before.** For the names `a`, `b\xFF` and `c`, `GET ?list-type=2` answers `200` with three keys on the base and `500 InternalError` on the patch.
  - Brief (f) allows a failure for an *entry or record that does not decode*. Here both decode, and only the name is damaged. The seam doc (`crates/gateway-core/src/lib.rs:796`) states the new rule, but the brief does not sanction it.
  - Reach is small: the S3 layer decodes request keys lossily (`crates/gateway-s3/src/routing.rs:412`), so a client cannot create such a name. Only damage or an out-of-band write can. Once there, it blocks a plain walk of the bucket at that name.
  - Failing loudly is defensible. It needs an explicit yes at sign-off, because it is an exception to the success criterion.

## Notes, no action required

- `crates/gateway-s3/src/listing.rs:292`: the token after a common prefix now ends in the byte 0xFF, and a pre-patch gateway answers it `400 InvalidArgument` (confirmed on the base). In a mixed fleet or after a rollback, a delimiter walk in progress breaks. ADR-0050 decision 4 asks adjacent releases to interoperate over the wire, but it is only Proposed and there is no release yet.
- `crates/server/src/container_listing.rs:135`: no test covers the look-ahead in the first window. Without the `+ 1` the new test file still passes. Answers stay the same, but a full page takes a second pair of calls.

## Attempted and could not refute

- **Red to green.** Re-run in a scratch copy. On the base, 15 of the 18 tests fail and 3 pass, as the gate says; with the patch all 18 pass. The logged failures are the claimed defects (3,000 entries read for a ten-key page, for example). The test drives the production gateway over HTTP. The patch does not touch `s3_list_objects.rs`, and its 24 tests pass.
- **The walk's answers.** I ran 520,552 random listings at the seam against a model I wrote from the seam doc. They mixed prefixes, separators, both kinds of resume point, page sizes, scan caps down to 3, unlistable and damaged rows, and names that are not text. Every entry, `more` flag and failure matched.
- **The time bound.** Removing the late-success check or the yield between windows each fails a test. The two paused-clock tests passed 25 of 25 runs with 24 busy loops alongside.
- **Test strength.** `C5-mutants` is still pending, so this is no substitute for it. Of nine hand-made changes to the walk and token code that compiled, eight were caught. The ninth is the look-ahead note above.
- **Not re-run by me:** the simulated listing race and the full `cargo xtask ci`. The frozen `gate-logs/C4-ci.log` shows both race tests passing.

<!-- pdca:leaf-complete -->

### Advisory — code-review

- NEEDS-HUMAN [impl] — `crates/core/src/metadata/stored_value.rs:199`: Validate admissible keys as well as oversized keys before recovering a refused read. For requested `[p:1, p:2]`, a malformed `ValueCeilingExceeded` containing oversized `p:1` and admissible `q:1` passes this check and becomes `Ok([Refused, None])`: the unrelated row disappears and `p:2` is treated as absent. This contradicts the new helper's promise to preserve refusals naming any unrequested key. Check both lists and add this case to the regression at `crates/core/src/metadata/stored_value.rs:439`. This confirms the finding in the frozen T4 review log.

No additional diff-scoped correctness, reuse, simplification, or efficiency findings. Validation used source inspection and frozen gate evidence; no tests were rerun. The recorded CI, 18 new HTTP regressions, unchanged 24-test S3 suite, and seeded listing race passed.

<!-- pdca:leaf-complete -->

### Advisory — security-review

Assets: metadata/namespace and gateway/metadata availability (§14.1); boundaries: external S3 clients → L1 gateway → zonal metadata, including container isolation (§14.2).

No security findings in this diff. The patch strengthens listing resource bounds; no weakened defence or missing abuse-case coverage was identified.

- `crates/server/src/container_listing.rs:73` and `crates/server/src/container_listing.rs:183` enforce the whole-page deadline and 1,000-name window cap. Late successful completion is rejected. `crates/server/tests/listing_page_reads_are_bounded.rs:974` and `crates/server/tests/listing_page_reads_are_bounded.rs:1023` assert errors for prolonged walks, stalled reads, and completion at or beyond the deadline, matching §14.5 “One S3 listing request…” and §14.7 “Endless object listing”.
- `crates/server/src/container_listing.rs:110`, `crates/server/src/container_listing.rs:148`, and `crates/server/src/container_listing.rs:241` preserve container-scoped scans, checked page boundaries, and errors for damaged records needed by the page. Oversized values remain refused, with regression coverage at `crates/server/tests/listing_page_reads_are_bounded.rs:811` (§14.5 “Cross-tenant read / traversal” and “One oversized metadata value…”). The listing id-reuse limitation remains explicitly deferred to #1244 at `crates/server/src/container_listing.rs:256`, as already recorded in §14.5.

Read-only review of the target source, threat model, SECURITY.md, relevant ADRs, and frozen gate evidence. No builds or tests were run. This advisory does not change the existing T4 correctness finding or gate outcome.
<!-- pdca:leaf-complete -->

### Finding triage — shadow mode, does not route (docs/finding-triage.md)

**Would:** rebuild — 1 IMPL P0-P2 finding\(s\); gating gate red: T4 batched multi-pass rubric review \(3x codex, union, triaged\); 4 HUMAN finding\(s\) held for the handover.  
**Today's rule (auto-iterate, as `pdca flow` applies it) decides:** rebuild.  
**Success criterion met (model's view):** no.

| Type | Prio | Finding | Where | Source |
|---|---|---|---|---|
| IMPL | P0 | A refused \`get\_many\` is checked only for unrequested \`oversized\` keys, so an unrelated \`admissible\` row is silently dropped and a requested record reads as absent instead of returning the store error. This is the single blocking finding of the red T4 gate. | crates/core/src/metadata/stored\_value.rs:199 | T4 batched multi-pass rubric review \(gating\); reviewer C5; advisory adversary; advisory code-review |
| HUMAN | P1 | A delimiter page over 1,000 groups of 32 or more keys costs two sequential store calls per prefix, about 2,000 in all, and fails with \`500\` after the 60 s bound once calls take about 30 ms; the base answered \`200\` in about 3 s. | crates/server/src/container\_listing.rs:41 | advisory adversary; deferred from earlier rounds; reviewer Validation row |
| HUMAN | P2 | A published object whose stored name is not UTF-8 now fails the listing page that would list it \(\`500\`\), where the base answered \`200\` with a replacement character. | crates/server/src/container\_listing.rs:217 | advisory adversary; deferred from earlier rounds |
| HUMAN | P2 | The new 60 s whole-page deadline means a run of unlistable names too long to cross in time hides the keys after it, except from a \`start-after\` or a prefix beyond it. | docs/design/architecture/14-threat-model.md:116 | reviewer Validation row; build-notes decision 2 |
| IMPL | P3 | No test covers the \`+ 1\` look-ahead in the first listing window; removing it still passes the test file, though a full page then costs an extra pair of calls. | crates/server/src/container\_listing.rs:135 | advisory adversary |
| HUMAN | P3 | The prior-art claim cannot be independently confirmed, because the review target has only one synthetic commit and no remote; the builder reports a read-only GitHub check of merged, closed and open PRs. | brief.md:86 | reviewer T4 Contribution |

Proposed follow-up issues (IMPL P3):

* Add a call-count test for the first-window look-ahead in container listing

Notes: The patch otherwise looks strong. Red to green is reproduced independently \(15 of 18 red, 18 green\), CI and TiKV checks pass, and the adversary's 520k randomized listings matched its model. The round fails on the one red gating T4 finding, a small fix in \`stored\_values\_at\` that should also extend the regression at \`:439\`. C5-mutants is pending for the settled round and is not listed as a finding. The two plan-review items in §6 \(page-bound versus visibility, and error visibility\) appear to have been resolved by the brief's 2026-12-28 revision; the human may tick them. The adversary also noted, without asking for action, that the new 0xFF-terminated group token is rejected by a pre-patch gateway \(mixed fleet or rollback\); the brief allows the token payload to change and there is no release yet. Size signal: 181 KB patch after 3 auto-iterations.

## 6. NEEDS-HUMAN — items the human must clear before sign-off
- [ ] C5 Causal adequacy — Preserve the store error when admissible rows name unrequested keys — the current conversion can silently report a requested record absent despite its documented error contract; `crates/core/src/metadata/stored_value.rs:186`, `crates/core/src/metadata/stored_value.rs:199`, `reviewer-refusal.log:5`.
- [ ] T4 Contribution — Confirm prior art by every affected path across merged and closed/rejected work — the available history is one synthetic commit with no remote, so the brief's claim cannot be independently established; `brief.md:86`, `reviewer-grounding.log:4`, `reviewer-grounding.log:9`.
- [ ] T5 Judgment — Review the settled-round mutation results and disposition any survivors — C5-mutants is pending with no log, so this evidence is unavailable, not green; it remains non-gating under the standing rubric; `check-gates.json:69`, `AGENTS.md:72`.
- [ ] Validation — fitness-to-purpose — Accept the operational tradeoff — 1,000 large prefixes can require about 2,000 sequential calls and hit the 60-second limit, long unlistable runs can hide later keys, and successful pages no longer certify bucket-wide health; `docs/design/architecture/05-building-block-view.md:297`, `docs/design/architecture/14-threat-model.md:116`, `crates/gateway-core/src/lib.rs:794`.
- [ ] `crates/server/src/container_listing.rs:41` (with `:62` and `:179-181`): **a delimiter listing that succeeds quickly today can now fail with `500` after 60 seconds.** Round 3 raised the threshold from 8 to 32 keys a group. It did not remove the case. Each group of 32 or more keys still costs two store calls, one after the other.
- [ ] `crates/core/src/metadata/stored_value.rs:199`: **the blocking T4 finding is real, but its practical severity is low.** The check looks only at the refusal's `oversized` keys, though the doc at `:186` promises that a refusal naming *any* other key is returned as the store's own error.
- [ ] `crates/server/src/container_listing.rs:217`: **a published object whose stored name is not UTF-8 now fails a listing that answered `200` before.** For the names `a`, `b\xFF` and `c`, `GET ?list-type=2` answers `200` with three keys on the base and `500 InternalError` on the patch.
- [ ] `crates/core/src/metadata/stored_value.rs:199`: Validate admissible keys as well as oversized keys before recovering a refused read. For requested `[p:1, p:2]`, a malformed `ValueCeilingExceeded` containing oversized `p:1` and admissible `q:1` passes this check and becomes `Ok([Refused, None])`: the unrelated row disappears and `p:2` is treated as absent. This contradicts the new helper's promise to preserve refusals naming any unrequested key. Check both lists and add this case to the regression at `crates/core/src/metadata/stored_value.rs:439`. This confirms the finding in the frozen T4 review log.
- [ ] C5 surviving mutants on the bundle diff (cargo mutants --in-diff) NEVER RAN — deferred to the settled round, which did not run on this patch; `pdca run <id>` runs it
- [ ] T4 batched multi-pass rubric review (3x codex, union, triaged) FAILED (gating) — review-branch: 1 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_1328/review-
- [ ] **The unconditional page-read bound conflicts with the required visibility semantics.** `brief.md:13-23` and `brief.md:35-36` promise work bounded by the requested page, never the namespace, while `brief.md:27-28` and `brief.md:83-84` require skipping unpublished/missing records and exact `IsTruncated`. On target main (`40298bb`), `crates/core/src/metadata/inode.rs:304-307` stores only an inode id in each dirent; visibility is learned from the separate record read and state check at `crates/server/src/lib.rs:1325-1334`. After ten committed keys, an arbitrarily long tail of pending records must be examined to distinguish “no further listable key” from “one committed key at the tail's end.” Likewise, a pending-only delimiter group cannot be discarded without checking its records. This can require bucket-sized work even with `max-keys=10`; batching bounds individual calls, not total work. Revise the invariant and acceptance criteria to state the population assumptions for the fixed bound and account explicitly for non-listable candidates. Add long-gap/tail and pending-only-group cases with exact output assertions, without demanding an impossible constant total-read bound for those cases.
- [ ] **The promise of identical answers hides a change in error visibility.** `brief.md:13-14` says every page answers exactly as today, but `brief.md:21-23` requires leaving unrelated prefixes and most rolled-up records unread. Currently every dirent is decoded (`crates/server/src/lib.rs:1298-1306`) and every inode read is decoded (`crates/core/src/read.rs:75-85`) before S3 applies the requested prefix (`crates/gateway-s3/src/listing.rs:100-103`); any failure becomes the request's error at `crates/gateway-s3/src/listing.rs:310-320`. Thus a malformed record under `z/` currently fails a request for healthy `prefix=a/`, whereas the proposed prefix-only read cannot observe it. Explicitly scope compatibility to successful listing results and define the intended error boundary: faults in records actually examined must still fail, while faults in skipped ranges are no longer detected by that request. Include an observable acceptance case so Do does not silently choose this behavior under an unconditional compatibility promise.
- [ ] `crates/server/src/container_listing.rs:40` and `:114-118`: **a page of common prefixes now makes up to 2,001 store calls, one after another.** With a separator the window is 8 names, and the next one is 8 for each entry found. A group of 8 or more keys fills a window and yields one entry, so the window never grows past 8. Each prefix then costs one `scan_page` and one `get_many`. I measured one `delimiter=/`, `max-keys=1000` page over 1,000 directories, on redb with a counting store (the bucket-existence read is not counted):
- [ ] `crates/server/src/container_listing.rs:80`: **a listing that succeeds today now fails, which the brief rules out.** The brief says every listing that succeeds today "answers exactly what it answers today", and (f) defines damage as an entry or record that does not decode. The patch adds a third kind, a name that is not UTF-8. The red leg shows the change: for that test the base answered `200` with the key shown as `b\u{FFFD}`, and the patch requires `500` (`gate-logs/C4-verify.log`, `left: 200, right: 500`; test at `crates/server/tests/listing_page_reads_are_bounded.rs:749-770`). A token walk cannot get past such a name; only a `start-after` beyond it can. The builder's reason is sound: a made-up name could page for ever. The front door cannot write such a name, because it decodes keys to text. So the risk is limited to damaged or restored stores, but it is an exception to the criterion that sign-off should accept knowingly.
- [ ] T5 Judgment — Assess the scheduled settled-round mutation results before concluding test adequacy — C5-mutants is pending and has no captured log in this round; line coverage alone cannot establish that the tests reject wrong behavior; `check-gates.json:69`, `gate-logs/C4-diff-cov.log:1619`.
- [ ] `crates/server/src/container_listing.rs:40`: **once every group holds 8 or more keys, a 1,000-prefix page makes about 2,000 store calls, one after another, where the base made about a dozen.** The new test stops at 7 keys per group, one short of the jump (`crates/server/tests/listing_page_reads_are_bounded.rs:569`). I measured `?list-type=2&delimiter=/` over 1,200 groups with the patch's own counting store:
- [ ] `crates/server/src/container_listing.rs:84`: **an entry whose name is not UTF-8 now fails a listing that succeeds today.** The base lists it with a replacement character and answers 200; the patch answers 500. The red leg shows this itself (`gate-logs/C4-verify.log`, `an_entry_whose_name_is_not_text…`: left 200, right 500). The success criterion says every listing that succeeds today answers exactly the same, and (f) defines damage as an entry or record that does not decode, not a name. The builder's reason is sound: a page ending on the made-up name could repeat for ever. I found no write path that creates such a name, so it takes a corrupt store. **Decision:** confirm this exception to the criterion.
- [ ] `crates/server/src/container_listing.rs:55`: **a listing that succeeds on the base can now fail every time, in a bucket where every name is a published object.** This is the result of two serial calls per large group and the 60 s page bound together.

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
- Iteration delta (if iterating): Auto-iterate (round 4): rebuilding for the implementation-level findings — C5 Causal adequacy — Preserve the store error when admissible rows name unrequested keys — the current conversion can silently report a requested record absent despite its documented error contract; `crates/core/src/metadata/stored_value.rs:186`, `crates/core/src/metadata/stored_value.rs:199`, `reviewer-refusal.log:5`.; T4 Contribution — Confirm prior art by every affected path across merged and closed/rejected work — the available history is one synthetic commit with no remote, so the brief's claim cannot be independently established; `brief.md:86`, `reviewer-grounding.log:4`, `reviewer-grounding.log:9`.; `crates/core/src/metadata/stored_value.rs:199`: **the blocking T4 finding is real, but its practical severity is low.** The check looks only at the refusal's `oversized` keys, though the doc at `:186` promises that a refusal naming *any* other key is returned as the store's own error.; `crates/core/src/metadata/stored_value.rs:199`: Validate admissible keys as well as oversized keys before recovering a refused read. For requested `[p:1, p:2]`, a malformed `ValueCeilingExceeded` containing oversized `p:1` and admissible `q:1` passes this check and becomes `Ok([Refused, None])`: the unrelated row disappears and `p:2` is treated as absent. This contradicts the new helper's promise to preserve refusals naming any unrequested key. Check both lists and add this case to the regression at `crates/core/src/metadata/stored_value.rs:439`. This confirms the finding in the frozen T4 review log.; T4 batched multi-pass rubric review (3x codex, union, triaged) FAILED (gating) — review-branch: 1 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_1328/review-. Deferred, not addressed here: 5 finding(s) that need human judgment, held in deferred-findings.json for the human at handover — not build work
- By / date: auto-iterate / 2026-12-28

## 10. Act candidates (hints for the next Act review)
- Plan advisory: 2 finding(s); brief revised: yes (plan-advisory-*.md)
- (empty is the common case)
