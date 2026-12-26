# Result — issue 1312 / refused-value-answers-as-damaged

## 1. Spec (from brief.md)              ← Check verifies against THIS
- Defect: a store may refuse to return a value over 100,000 bytes. Four readers give that a
  different outcome from a value they can read but not decode, although both mean "this row is
  damaged". Each reads with a plain `get` or `scan` and passes the refusal on as a store fault:
  1. **part commit:** `crates/core/src/multipart/commit.rs:1515`, the first session read after a
     commit answered `Conflict`. What it finds is ignored, yet a refusal ends the attempt;
  2. **staging:** `crates/core/src/multipart/stage.rs:1708`, `:1728` and `:2366` (the attempt's own
     slot), `:2377` and `:2398` (its owned entry), read after a batch that did not land;
  3. **create:** `crates/core/src/multipart/create.rs:672`, the admission ledger. The refusal ends
     the create before the bucket is judged;
  4. **bucket delete:** `crates/server/src/container_delete.rs:224`, the scan of the upload sessions.
     One refused session anywhere fails the whole scan.
- Success criterion: each reader gives one outcome for a refused value and for a damaged one.
  `crates/core/tests/refused_value_outcomes.rs` passes, RED on the base and GREEN with the change. It
  runs each case on in-memory redb behind a wrapper that refuses values over the ceiling and on plain
  in-memory redb, with 100,001 bytes that do not decode, and expects on both:
  (a) **part commit:** the session is oversized only at that first read and repaired right after. The
  part is `Committed`;
  (b) **staging, slot:** a batch of unknown outcome did not land, the slot is oversized and the
  session is deleted. The answer is `Refused(NoSuchUpload)`, not in doubt. With the session
  unchanged, it is `Stop::SlotLost` with nothing in doubt. Both are shown for a renewal and for an
  intent;
  (c) **staging, entry:** the owned entry is oversized at the re-read after the slot showed the batch
  had landed: `Stop::EntryLost`, nothing in doubt. It is oversized at the re-read after the session
  moved: the moved session's answer;
  (d) **create:** the bucket is missing and the ledger oversized: `Refused(NoSuchBucket)`. The bucket
  is there and the ledger oversized: the create stops with `CreateError::Ledger` and writes nothing.
  For (4), new cases in the `tests` module of `container_delete.rs` show, on both stores: a live
  upload in the bucket that sorts before the oversized session gives `NotEmpty`; an oversized session
  that sorts first, or with no live upload beside it, is an error that names its key; no fence is left
  in either case. One more case guards what must not change: a refusal of that scan which names a key
  outside `mpu:`, with a live upload of the bucket among its readable rows, is answered with the
  store's own error, not `NotEmpty`, and no fence is left. `cargo xtask ci` is green.
- Repo + branch target: getwyrd/wyrd @ main
- Scope: the different outcome in the four readers above; all four are fixed and none is
  accepted as it is. It includes making `rows_under` keep its module's contract (Notes for Do),
  which the bucket delete needs. / out of scope: reads where both kinds of value already stop with the same doubt
  and only the reported cause differs (`stage.rs:1798` and `:2354`, `commit.rs:1516-1517` and
  `:1405-1406`); the custodian's readers; making stores refuse (#1282); any change to what a damaged
  value does today; seeded coverage of the bucket fence (#1226, already marked in
  `container_delete.rs`).

## 2. Disposition claimed               ← sign-off confirms or overrides
- Outcome: likely-fix
- Confidence: medium
- Recommendation: (set by Do)

## 3. Correctness (Check — chain)
- C1 Spec: none — brief.md
- C2 Reproduction (red pre-fix): none — (no gate configured)
- C3 Change: none — patch.diff
- C4 Wyrd gate: cargo xtask ci (fmt/clippy/build/test/deny/conformance): pass — xtask ci: all checks passed
- C4 per-fix red->green: this patch's test red pre-fix, green post-fix: pass — run-verify.sh: PASS — red without the fix, green with it (14 test(s) ran red).
- C4 diff coverage: changed lines executed by the patch's tests: pass — diff coverage 100.0% — 101 of 101 instrumentable changed lines executed (floor 80%); 101 of 197 changed lines were instr
- C5 surviving mutants on the bundle diff (cargo mutants --in-diff): pending — deferred to the settled round (rounds = "settled")

## 4. Conformance (Check — stack)
- T1 Structure: none — (no gate configured)
- T2 Shape: none — (no gate configured)
- T3 Runtime: none — (no gate configured)
- T4 batched multi-pass rubric review (3x codex, union, triaged): fail — review-branch: 2 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_1312/review-
- T4 contribution artifacts complete (user-impact opener + tracker id in both): deferred — pr-description.md not drafted yet — the substantive T4 audit of the contribution artifacts runs at publish
- T4 tikv feature compiles (crate + server selection arms): pass —     Finished `dev` profile [unoptimized + debuginfo] target(s) in 14.94s
- T5 Judgment: none — reviewer + human sign-off
- T5 judgment: → see §5.

## 5. Advisory review (artifact-only, decorrelated)
Reviewer ran without build-notes.md. Summary:

Review of #1312’s refused-value/damaged-record equivalence in multipart readers and bucket deletion: one bucket-delete ordering defect remains.

| Item | Verdict | Basis |
|------|---------|-------|
| C1 Spec | PASS | The four affected readers, required outcomes, negative prefix case, and exclusions are explicit and falsifiable; `brief.md:16`, `brief.md:54`, `brief.md:87`. |
| C2 Reproduction (red pre-fix) | PASS | Removing production changes while retaining tests independently reproduces seven core failures, two bucket-delete failures, and the prefix-contract failure; `reviewer-core-red.log:70`, `reviewer-server-red.log:40`, `reviewer-prefix-red.log:21`. |
| C3 Change | PASS | The diff stays within the approved readers and shared prefix validation, with only the requested new integration-test file and a stronger existing assertion; `patch.diff:18`, `patch.diff:294`, `brief.md:65`. |
| C4 Verification (red→green) | PASS | The asserted regressions reproduce red→green: restored core 14/14, bucket-delete 8/8, prefix contract 1/1; whole-CI success is supported by frozen output, not claimed as an independent rerun; `reviewer-core-restored.log:22`, `reviewer-server-restored.log:22`, `reviewer-prefix-restored.log:9`, `gate-logs/C4-ci.log:6413`. |
| C5 Causal adequacy | NEEDS-HUMAN [impl] | Make the specified bucket-delete precedence hold for every permitted scan order and add a descending-order regression — identical rows still yield NotEmpty when refused but an error when readable; `patch.diff:960`, `crates/traits/src/lib.rs:1441`, `reviewer-ordering.log:11`. |
| T1 Structure | PASS | The change preserves the MetadataStore seam and centralizes refused-value classification; no new backend coupling is needed for these outcomes; `patch.diff:110`, `patch.diff:150`, `patch.diff:960`. |
| T2 Shape | PASS | The helpers and record conversions remain local, and independent formatting and documentation lint pass; `patch.diff:88`, `patch.diff:133`, `reviewer-checks.log:1`. |
| T3 Runtime | PASS | Multipart read sequencing and the existing lease/fence lifecycle remain intact, with no additional store calls, clock source, or background task; observed outcome divergence is the C5 defect; `patch.diff:105`, `patch.diff:140`, `patch.diff:211`. |
| T4 Contribution | FAIL | The required batch review has an unresolved ordering finding, independently confirmed here; its two entries describe one defect. Contribution-artifact auditing is separately N/A until publish; `gate-logs/T4-batch-review.log:13`, `gate-logs/T4-contribution.log:10`, `AGENTS.md:221`. |
| T5 Judgment | PASS | Scope and tracked deferrals remain appropriate, and affected-path prior-art checks cover merged history plus all 28 closed/unmerged PRs without an overlapping rejected change; `brief.md:54`, `reviewer-merged-history.log:1`, `reviewer-prior-art.json:4`, `AGENTS.md:215`. |
| Validation — fitness-to-purpose | NEEDS-HUMAN | Accept the intended client-visible precedence between a live upload and damaged metadata before production stores enable refusal — passing regressions cannot decide that product behavior; `brief.md:31`, `brief.md:43`. |

**One implementation finding, P2: bucket deletion still depends on the store’s scan order.** The new loop at `patch.diff:960` promises key-order precedence (`patch.diff:950`) but does not sort. The target’s `MetadataStore::scan` explicitly leaves order unspecified (`crates/traits/src/lib.rs:1441`), whereas `ValueCeilingExceeded` requires both row lists in key order (`crates/traits/src/lib.rs:359`). Successful `rows_under` reads preserve their input order; refusal reads merge by key (`patch.diff:17`, target `crates/core/src/metadata/stored_value.rs:155`).

The compiled counterexample exercises the actual patched bucket-delete function through a store wrapper that reverses successful scans and preserves the required refusal ordering. With live `mpu:…01` and damaged `mpu:…02`, the refusing store returns `Ok(NotEmpty)` and the readable store returns an invalid-session error for `mpu:…02`. Both leave no fence. The equality assertion fails (`reviewer-ordering.log:11`, `reviewer-ordering.log:26`); the scratch-only test is preserved in `reviewer-ordering-test.rs:1`. Normalize the session order before applying the specified precedence and cover both ascending and descending scan results. The supplied tests use redb’s ordered scans (`patch.diff:1011`), so they cannot expose this case. This is the single defect reported twice by the frozen batch gate, not two findings.

**The supplied red→green evidence is independently reproduced.** All tests compiled; the red legs failed on assertions, not on missing symbols or tools. Production hunks were reversed and restored only in a scratch copy, retaining the new tests. The core suite went from 7 failed/7 passed to 14 passed; bucket-delete tests went from 2 failed/6 passed to 8 passed. The prefix-contract unit test also went red→green. Separately, keeping the bucket-delete change but removing only the prefix check made the outside-`mpu:` test return `NotEmpty` incorrectly (`reviewer-outside-prefix-red.log:15`); restoration passed (`reviewer-outside-prefix-restored.log:14`). This discharges the brief’s additional server and negative-case reproduction requirements without reading builder notes.

The remaining gate evidence has these limits:

- **C4-ci — PASS from frozen evidence:** the log records formatting, clippy, build, tests, dependency checks, conformance suites, static-state checks, and DST execution, ending successfully at `gate-logs/C4-ci.log:6413`. Independent formatting and docs lint also passed (`reviewer-checks.log:1`).
- **C4-verify — PASS:** frozen output shows seven assertion failures among fourteen tests without the fix and fourteen passes with it (`gate-logs/C4-verify.log:10`, `gate-logs/C4-verify.log:79`); the independent rerun agrees.
- **C4-diff-cov — PASS from frozen evidence:** 101/101 instrumentable changed lines executed; 96 changed lines were unscored, and the server portion uses its broader suite and counts colocated tests. This is execution coverage, not proof of all permitted scan orders (`gate-logs/C4-diff-cov.log:10`, `gate-logs/C4-diff-cov.log:1268`).
- **host-tikv — PASS from frozen evidence:** both requested feature selections compiled under clippy; this does not assert live TiKV service coverage (`gate-logs/host-tikv.log:2`, `gate-logs/host-tikv.log:213`).
- **T4-batch-review — FAIL:** its two ordering reports reduce to the one independently reproduced finding above (`gate-logs/T4-batch-review.log:13`).
- **T4-contribution — N/A:** publication artifacts are absent by design; their substantive audit must rerun at publish (`gate-logs/T4-contribution.log:10`).
- **C5-mutants — pending, not a pass:** configured for the settled round; this round supplies no mutation result (`check-gates.json:69`).

**The stale target is a grounding caveat, not a verification defect.** `$PDCA_TARGET` is a shared worktree at `00e8c93`, without the patch or its stored-value prerequisite, so it was left read-only. Commit `ebc2bb3` is present in that target repository’s object database and matches every existing file’s pre-patch blob hash. Its archive, under this review’s cwd, accepted the complete patch and supplied the independent compile/test runs (`reviewer-target-state.log:3`). After all temporary reversals and instrumentation, every changed file again matched the patch’s new blob hash (`reviewer-checks.log:3`). Changed-code citations therefore use `patch.diff`; other repository citations resolve against `$PDCA_TARGET`, and log/artifact citations resolve in this cwd. No other checkout was used.

No unmet external service dependency was needed for these scoped tests (`brief.md:64`). The default toolchain lacked rustfmt, but the installed Rust 1.96.0 formatter passed; archive build-identity warnings did not prevent compilation (`reviewer-checks.log:4`). The added prefix check validates the read boundary rather than probing an optional capability, so the C5 load-time symptom-guard trigger does not apply. Existing fence/DST deferrals #1226 and #1235 remain settled (`crates/server/src/container_delete.rs:75`, `crates/server/src/container_delete.rs:123`).

Prior art was checked by all seven affected paths: target merged history is recorded in `reviewer-merged-history.log:1`; GitHub’s complete closed/unmerged result contained 28 PRs, and their fetched changed-file lists had no intersection with those paths (`reviewer-prior-art.json:1`). This also closes the brief’s missing closed-work check for `stored_value.rs` (`brief.md:73`). Fitness-to-purpose remains the human decision in the matrix; this review is advisory and does not override deterministic gates.
<!-- pdca:leaf-complete -->

### Advisory — adversary

# Adversary: issue 1312 (refused-value-answers-as-damaged)

Line numbers are the patched tree. `$PDCA_TARGET` is checked out at `00e8c93`, where the patch does
not apply, so I took its real base `bd13ee0` from the target's object store, applied `patch.diff` in
a scratch clone, and ran everything there.

## Findings

- NEEDS-HUMAN [impl] — `crates/server/src/container_delete.rs:226`: on a store whose `scan` is not
  in key order, a refused session and a damaged one still get different answers. This is the T4
  batch-review blocker, and it is correct. The trait leaves `scan` order unspecified
  (`crates/traits/src/lib.rs:1442-1443`). `rows_under` keeps the store's order on `Ok`
  (`crates/core/src/metadata/stored_value.rs:168`) and merges by key only on a refusal (`:176`). I ran
  `delete_held` on a wrapper that returns `scan` in descending order. The answers come out swapped:

  | sessions, by key | refused value | damaged value |
  |---|---|---|
  | live, then oversized | `NotEmpty` | error naming `mpu:…02` |
  | oversized, then live | error naming `mpu:…01` | `NotEmpty` |

  So the new doc sentence "The sessions are judged in key order" (`:205`) and the test comment at
  `:419` state something the code does not enforce. The two other `mpu:`/`psum:` listings in this
  crate sort for this very reason (`crates/server/src/multipart.rs:742`, `:806`). Reach: redb, TiKV
  and FDB all scan in key order today, so this breaks the contract but is not live. Fix: sort the
  rows by key in `is_empty` before the loop, and add a case on an unordered store. With that sort in
  place, my probe gave the same answer for both values in both rows, and the module's other tests
  passed.

- NEEDS-HUMAN [human] — `crates/core/src/multipart/stage.rs:2374-2376` (also `:1712`, `:1816`): the
  brief's reason for dropping the doubt, "no batch that required those bytes can land", is false if
  the slot is repaired. Failing case, run on the refusing store: an intent answers
  `CommitUnknownResult { may_still_commit: true }` and the slot is oversized at the re-read. Staging
  answers `SlotLost` with nothing in doubt. The slot is then restored to its earlier bytes, the held
  batch answers `Committed`, and the `sidx:` entry appears. Before the patch, a refused slot kept the
  doubt here. `commit.rs` applies the opposite rule: "Damage settles nothing … a repair can let the
  round land" (`crates/core/src/multipart/commit.rs:909-910`, `:1085-1086`). An existing test pins
  that for this same slot key
  (`crates/core/tests/oversized_value_readers.rs:1531`, `a_batch_in_doubt_is_kept_in_doubt_by_an_oversized_slot`).
  The patch does what the brief asked, and it matches what staging already does for a damaged slot, so
  the builder should not change it alone. Decide whether to accept it (the late batch leaves only a
  slot lease and an owned entry, with no fragment written) or to open an issue to align staging with
  `commit.rs` for both kinds of value.

## Overstated evidence (no action needed)

- `check-gates.json`, row C4-verify, says "14 test(s) ran red". Only 7 of the 14 fail without the fix
  (`gate-logs/C4-verify.log`). The 7 plain-redb legs pass on the base, as the brief says they should.
  The red is real; the count is not.
- C4-verify cannot show the bucket-delete red, since those tests sit beside the code. I reproduced it
  (below).

## Tried to refute, could not

- **Red to green.** With `crates/core/src` back at `bd13ee0`, the 7 refusing-store legs of
  `crates/core/tests/refused_value_outcomes.rs` fail with the store's own error. With the patch all 14
  pass, and so do all 72 in `oversized_value_readers.rs`. The tests call the production entry points
  (`upload_part`, `stage_part`, `renew`, `create_session`), not a copy.
- **A staging read no test covers.** I put each of the five changed reads in `stage.rs` back to a
  plain `get`, one at a time. Every one fails at least one new case.
- **Bucket delete.** With the old `meta.scan` loop, two of the three new tests in `container_delete.rs`
  fail. With the old `rows_under`, the third fails with `NotEmpty`, as the brief predicted. Changing
  `any` to `all` in the new prefix check (`stored_value.rs:172`) fails the extended unit test.
- **A bucket deleted past an unreadable session.** Not possible: a refused row is either reached,
  which is an error, or preceded by a live upload, which is `NotEmpty`. It never gives `Deleted`.
- **Create.** The ledger is judged after the identity and the bucket, and the reads keep their order.
  An oversized ledger with the bucket present writes nothing.
- **Not run:** no `cargo mutants` sweep. C5-mutants is still pending in `check-gates.json`; the
  reverts above are not a substitute for it.

<!-- pdca:leaf-complete -->

### Advisory — code-review

- NEEDS-HUMAN [impl] — `crates/server/src/container_delete.rs:224`: Replacing this scan with `rows_under` does not enforce the new key-order precedence. `MetadataStore::scan` explicitly leaves order unspecified (`crates/traits/src/lib.rs:1442`), and the successful branch preserves that order (`crates/core/src/metadata/stored_value.rs:130`), while refusals merge their rows by key. For a live upload whose key sorts before an oversized session, a valid descending scan encounters the damaged bytes first and returns an invalid-record error; refusing that same value instead puts the live upload first and returns `NotEmpty`. Thus the changed reader still gives different outcomes for the same damage on a conforming backend. Sort the collected session rows by key before judging them, and add a descending-scan regression for both readable and refused oversized values; the new redb fixtures always supply sorted scans and miss this case.

No additional correctness, reuse, simplification, or efficiency findings.
<!-- pdca:leaf-complete -->

### Advisory — security-review

Assets: metadata/namespace, commit integrity, multipart lease/admission state and bucket-deletion fences; boundaries: L1 gateway/core access to L4 metadata authority and maintenance reads of stored metadata (§14.1–§14.2).

No security findings. No weakened defence or threat-model update is identified in this diff.

- Admission remains fail-closed: a refused ledger becomes a malformed-record error, never an absent ledger eligible for bootstrap; a missing bucket still refuses creation (`crates/core/src/multipart/create.rs:416`, `crates/core/src/multipart/create.rs:422`). This preserves §14.5 “Write-path DoS / resource exhaustion” and §14.8 admission fail-closed behaviour (ADR-0022; ADR-0045 decision 3).
- Multipart settlement still requires exact recorded bytes to adopt a batch; refused slots and entries cannot establish ownership. The ignored first session read does not replace the deciding final read (`crates/core/src/multipart/stage.rs:1707`, `crates/core/src/multipart/stage.rs:2376`, `crates/core/src/multipart/commit.rs:1515`). Commit preconditions and lease checks remain intact: §14.5 “Torn write / half-commit observable”, “Premature GC” and “Clock skew” (ADR-0015; ADR-0011; ADR-0024).
- The prefix check strengthens refusal attribution, while an unreadable session still cannot establish bucket emptiness; failure cleanup retains exact-fence ownership checks (`crates/core/src/metadata/stored_value.rs:125`, `crates/server/src/container_delete.rs:224`, `crates/server/src/container_delete.rs:169`). This preserves §14.5 “A write racing a bucket's deletion” (ADR-0046 decisions 2 and 5). T4's recorded scan-order defect changes error versus `NotEmpty`; both retain the bucket, so it is not an additional security finding.

Reading-only evidence: inspected the added regression assertions and existing bucket-protection tests (`crates/server/tests/s3_bucket_delete.rs:1634`, `crates/server/tests/s3_bucket_delete.rs:2806`; §14.6–§14.7). Frozen C4 logs report all 14 new core cases and 30 bucket-delete integration cases passing, plus the new server refusal cases; the red leg fails the seven refusing-store cases. No builds or tests were run for this review. The existing seeded bucket-fence deferral #1226 is unchanged.
<!-- pdca:leaf-complete -->

### Finding triage — shadow mode, does not route (docs/finding-triage.md)

**Would:** rebuild — 1 IMPL P0-P2 finding\(s\); gating gate red: T4 batched multi-pass rubric review \(3x codex, union, triaged\); 1 HUMAN finding\(s\) held for the handover.  
**Today's rule (auto-iterate, as `pdca flow` applies it) decides:** rebuild.  
**Success criterion met (model's view):** no.

| Type | Prio | Finding | Where | Source |
|---|---|---|---|---|
| IMPL | P0 | Bucket delete still gives different answers for a refused and a damaged session on a store whose \`scan\` is not in key order; the patch has no sort and no descending-scan regression. | crates/server/src/container\_delete.rs:226 | T4-batch-review \(gating, 2 entries for one defect\); reviewer C5; adversary; advisory code-review |
| HUMAN | P2 | The brief's reason for dropping the doubt \('no batch that required those bytes can land'\) is false if the slot is repaired: staging answers SlotLost with nothing in doubt, yet the held batch can later commit, and \`commit.rs\` applies the opposite rule. | crates/core/src/multipart/stage.rs:2374-2376 | advisory adversary |

Notes: The literal criterion is met: the new tests go red to green, bucket-delete and outside-\`mpu:\` cases reproduce independently, and \`cargo xtask ci\` passes. The invariant still breaks under unordered scans, and the gating T4 batch review is red. The live scan-order risk is low, because redb, TiKV and FDB all scan in key order today. The fix is to sort the session rows by key before judging them, as \`multipart.rs:742\`/\`:806\` already do, and to add a descending-scan case. The last §6 item \(rows\_under prefix guard\) is the plan-review finding the brief already accepted. The patch implements the prefix check and the negative case, both verified red to green by the reviewer and the adversary, so I left it out as resolved; untick it in §6. The C4-verify 'ran red' count is overstated: 7 of 14 failed without the fix, not 14, though the red is genuine. C5-mutants is still pending, and T4-contribution is deferred to publish.

## 6. NEEDS-HUMAN — items the human must clear before sign-off
- [ ] C5 Causal adequacy — Make the specified bucket-delete precedence hold for every permitted scan order and add a descending-order regression — identical rows still yield NotEmpty when refused but an error when readable; `patch.diff:960`, `crates/traits/src/lib.rs:1441`, `reviewer-ordering.log:11`.
- [ ] Validation — fitness-to-purpose — Accept the intended client-visible precedence between a live upload and damaged metadata before production stores enable refusal — passing regressions cannot decide that product behavior; `brief.md:31`, `brief.md:43`.
- [ ] `crates/server/src/container_delete.rs:226`: on a store whose `scan` is not in key order, a refused session and a damaged one still get different answers. This is the T4 batch-review blocker, and it is correct. The trait leaves `scan` order unspecified (`crates/traits/src/lib.rs:1442-1443`). `rows_under` keeps the store's order on `Ok` (`crates/core/src/metadata/stored_value.rs:168`) and merges by key only on a refusal (`:176`). I ran `delete_held` on a wrapper that returns `scan` in descending order. The answers come out swapped:
- [ ] `crates/core/src/multipart/stage.rs:2374-2376` (also `:1712`, `:1816`): the brief's reason for dropping the doubt, "no batch that required those bytes can land", is false if the slot is repaired. Failing case, run on the refusing store: an intent answers `CommitUnknownResult { may_still_commit: true }` and the slot is oversized at the re-read. Staging answers `SlotLost` with nothing in doubt. The slot is then restored to its earlier bytes, the held batch answers `Committed`, and the `sidx:` entry appears. Before the patch, a refused slot kept the doubt here. `commit.rs` applies the opposite rule: "Damage settles nothing … a repair can let the round land" (`crates/core/src/multipart/commit.rs:909-910`, `:1085-1086`). An existing test pins that for this same slot key (`crates/core/tests/oversized_value_readers.rs:1531`, `a_batch_in_doubt_is_kept_in_doubt_by_an_oversized_slot`). The patch does what the brief asked, and it matches what staging already does for a damaged slot, so the builder should not change it alone. Decide whether to accept it (the late batch leaves only a slot lease and an owned entry, with no fragment written) or to open an issue to align staging with `commit.rs` for both kinds of value.
- [ ] `crates/server/src/container_delete.rs:224`: Replacing this scan with `rows_under` does not enforce the new key-order precedence. `MetadataStore::scan` explicitly leaves order unspecified (`crates/traits/src/lib.rs:1442`), and the successful branch preserves that order (`crates/core/src/metadata/stored_value.rs:130`), while refusals merge their rows by key. For a live upload whose key sorts before an oversized session, a valid descending scan encounters the damaged bytes first and returns an invalid-record error; refusing that same value instead puts the live upload first and returns `NotEmpty`. Thus the changed reader still gives different outcomes for the same damage on a conforming backend. Sort the collected session rows by key before judging them, and add a descending-scan regression for both readable and refused oversized values; the new redb fixtures always supply sorted scans and miss this case.
- [ ] C5 surviving mutants on the bundle diff (cargo mutants --in-diff) NEVER RAN — deferred to the settled round, which did not run on this patch; `pdca run <id>` runs it
- [ ] T4 batched multi-pass rubric review (3x codex, union, triaged) FAILED (gating) — review-branch: 2 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_1312/review-
- [ ] **The bucket-delete plan relies on a guard that `rows_under` does not provide.** `brief.md:82-83` requires refusals naming unrelated keys to remain store faults and says “`value_at` and `rows_under` already tell them apart.” On the target at `bd13ee0`, `crates/core/src/metadata/stored_value.rs:166-168` sends scan errors to `with_refused`; that function checks only the error type and a nonempty oversized list (`:195-199`), without receiving or checking the requested prefix. A refusal naming only a key outside `mpu:`, but carrying an admissible live upload that sorts earlier, would therefore reach the `NotEmpty` branch at `crates/server/src/container_delete.rs:234-241` after the proposed helper substitution. Today the scan propagates that error at `:224`. The success cases in `brief.md:31-34` exercise oversized sessions, so they would miss this change in behavior. Revise the brief to explicitly account for validating that a refusal belongs to the upload-session scan, and require a negative case asserting the original store error and fence cleanup for an unrelated-key refusal; relying on the existing helper alone cannot satisfy the stated preservation requirement.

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
- Iteration delta (if iterating): Auto-iterate (round 1): rebuilding for the implementation-level findings — C5 Causal adequacy — Make the specified bucket-delete precedence hold for every permitted scan order and add a descending-order regression — identical rows still yield NotEmpty when refused but an error when readable; `patch.diff:960`, `crates/traits/src/lib.rs:1441`, `reviewer-ordering.log:11`.; `crates/server/src/container_delete.rs:226`: on a store whose `scan` is not in key order, a refused session and a damaged one still get different answers. This is the T4 batch-review blocker, and it is correct. The trait leaves `scan` order unspecified (`crates/traits/src/lib.rs:1442-1443`). `rows_under` keeps the store's order on `Ok` (`crates/core/src/metadata/stored_value.rs:168`) and merges by key only on a refusal (`:176`). I ran `delete_held` on a wrapper that returns `scan` in descending order. The answers come out swapped:; `crates/server/src/container_delete.rs:224`: Replacing this scan with `rows_under` does not enforce the new key-order precedence. `MetadataStore::scan` explicitly leaves order unspecified (`crates/traits/src/lib.rs:1442`), and the successful branch preserves that order (`crates/core/src/metadata/stored_value.rs:130`), while refusals merge their rows by key. For a live upload whose key sorts before an oversized session, a valid descending scan encounters the damaged bytes first and returns an invalid-record error; refusing that same value instead puts the live upload first and returns `NotEmpty`. Thus the changed reader still gives different outcomes for the same damage on a conforming backend. Sort the collected session rows by key before judging them, and add a descending-scan regression for both readable and refused oversized values; the new redb fixtures always supply sorted scans and miss this case.; T4 batched multi-pass rubric review (3x codex, union, triaged) FAILED (gating) — review-branch: 2 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_1312/review-. Deferred, not addressed here: 2 finding(s) that need human judgment, held in deferred-findings.json for the human at handover — not build work
- By / date: auto-iterate / 2026-12-24

## 10. Act candidates (hints for the next Act review)
- Plan advisory: 1 finding(s); brief revised: yes (plan-advisory-*.md)
- (empty is the common case)
