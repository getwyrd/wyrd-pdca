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
- C4 per-fix red->green: this patch's test red pre-fix, green post-fix: pass — run-verify.sh: PASS — red without the fix, green with it (15 test(s) ran red).
- C4 diff coverage: changed lines executed by the patch's tests: pass — diff coverage 100.0% — 104 of 104 instrumentable changed lines executed (floor 80%); 104 of 221 changed lines were instr
- C5 surviving mutants on the bundle diff (cargo mutants --in-diff): pass — mutants-in-diff: PARTIAL — budget of 1800s reached; 15 of 16 mutants reported, 0 missed. The nightly full sweep covers t

## 4. Conformance (Check — stack)
- T1 Structure: none — (no gate configured)
- T2 Shape: none — (no gate configured)
- T3 Runtime: none — (no gate configured)
- T4 batched multi-pass rubric review (3x codex, union, triaged): pass — review-branch: 0 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_1312/review-
- T4 contribution artifacts complete (user-impact opener + tracker id in both): deferred — pr-description.md not drafted yet — the substantive T4 audit of the contribution artifacts runs at publish
- T4 tikv feature compiles (crate + server selection arms): pass —     Finished `dev` profile [unoptimized + debuginfo] target(s) in 15.23s
- T5 Judgment: none — reviewer + human sign-off
- T5 judgment: → see §5.

## 5. Advisory review (artifact-only, decorrelated)
Reviewer ran without build-notes.md. Summary:

Advisory PASS for #1312: make oversized-value refusals follow damaged-row outcomes in multipart commit, staging, creation, and bucket deletion; human fitness-to-purpose sign-off remains.

| Item | Verdict | Basis |
|------|---------|-------|
| C1 Spec | PASS | The four readers have explicit, falsifiable outcomes, including error precedence, unchanged store faults, and fence cleanup; scope and exclusions are clear (`brief.md:16`, `brief.md:54`, `brief.md:87`). |
| C2 Reproduction (red pre-fix) | PASS | Independent runs with production changes removed reached assertion failures in seven core cases, two bucket-delete cases, and the shared prefix-contract case (`reviewer-core-red.log:72`, `reviewer-server-red.log:310`, `reviewer-rows-red.log:25`). |
| C3 Change | PASS | The seven-file patch covers the agreed readers and prefix contract, strengthens the existing ledger assertion, and includes the requested scan-order correction (`patch.diff:1`, `patch.diff:307`, `patch.diff:339`, `brief.md:115`). |
| C4 Verification (red→green) | PASS | Restoring the exact patch passes 99 relevant tests; formatting, spelling, and targeted all-targets Clippy also pass; full CI is supported by its frozen log (`reviewer-core-green-final.log:81`, `reviewer-core-green-final.log:102`, `reviewer-server-green-final.log:21`, `reviewer-rows-green.log:13`, `reviewer-clippy.log:238`, `gate-logs/C4-ci.log:6419`). |
| C5 Causal adequacy | PASS | Row classification and scan ordering explain the divergence; independently removing prefix validation or sorting makes the corresponding behavioral regression fail, with no capability-probe workaround (`reviewer-wrong-prefix-red.log:21`, `reviewer-descending-red.log:26`, `patch.diff:171`). |
| T1 Structure | PASS | Row interpretation stays behind the existing metadata helpers and domain decisions stay with their callers; no new crate or dependency direction is introduced (`patch.diff:16`, `patch.diff:152`, `patch.diff:344`). |
| T2 Shape | PASS | The patch adds exactly one integration-test file and keeps production changes focused; repository formatting and changed-file spelling checks pass (`patch.diff:504`, `reviewer-fmt.log:4`, `reviewer-typos.log:4`). |
| T3 Runtime | PASS | Existing read sequencing and cleanup remain intact; added scan work is local validation and in-place sorting, and all delete variants assert fence removal (`patch.diff:66`, `patch.diff:138`, `patch.diff:344`, `patch.diff:434`, `reviewer-server-green-final.log:21`). |
| T4 Contribution | PASS | Exact-path merged history and all 28 closed/unmerged PR file sets were checked with no closed/rejected overlap; the recorded batch review is clean, while the publication-artifact audit is N/A until publish (`reviewer-prior-art.log:1`, `reviewer-prior-art.log:41`, `gate-logs/T4-batch-review.log:10`, `gate-logs/T4-contribution.log:10`). |
| T5 Judgment | PASS | The prior descending-scan finding is demonstrably resolved, unrelated refusals retain store-error precedence, and the tracked bucket-fence DST deferral remains settled (`reviewer-descending-red.log:34`, `reviewer-server-green-final.log:21`, `reviewer-wrong-prefix-red.log:21`, `brief.md:59`). |
| Validation — fitness-to-purpose | NEEDS-HUMAN | Confirm these damaged-row outcomes meet intended client behavior before store refusals are enabled in #1282 — the tests establish reader semantics, while shipped stores do not yet exercise that behavior (`brief.md:16`, `brief.md:43`). |

No remaining implementation defect was found. The independent evidence covers the original failures, the previous review's scan-order finding, and preservation of unrelated store errors.

The target checkout is stale, not defective: `$PDCA_TARGET` is a linked worktree at `00e8c93`, and the patch expects `bd13ee0`. All six existing-file preimage hashes match that latter commit in the target's own Git object database (`reviewer-grounding.log:1`, `reviewer-grounding.log:14`). I archived that exact base into `pdca-reviewer-1312-rerun/` inside this review directory, applied the supplied patch, and reverted/reapplied only its production hunks while retaining the tests. The target remained read-only; affected source citations above therefore use `patch.diff`. All seven final postimage hashes match the supplied patch (`reviewer-restoration.log:1`).

Independent behavioral checks establish the following:

- **Original defects reproduced:** the refusing-store legs fail before the fix while all seven plain-redb legs and the unrelated-fault test pass. The bucket-delete tests independently fail before the production change, and the shared-reader test rejects the old acceptance of an out-of-prefix refusal (`reviewer-core-red.log:72`, `reviewer-server-red.log:310`, `reviewer-rows-red.log:25`).
- **Both additional protections are necessary:** with the server fix present but prefix validation removed, an unrelated refused key incorrectly yields `NotEmpty`. With only sorting removed, descending plain-redb scans produce the wrong outcome in both precedence cases (`reviewer-wrong-prefix-red.log:21`, `reviewer-descending-red.log:26`, `reviewer-descending-red.log:34`). The first sorting-removal attempt stopped on an unused-`mut` warning; the cited rerun removes that now-unused binding modifier too and reaches assertion failures.
- **The restored patch is green:** `cargo test --locked -p wyrd-core --test refused_value_outcomes --test oversized_value_readers` passes 15 + 72 tests; the server's `container_delete::tests` pass eight; the core's `metadata::stored_value::tests` pass four. `cargo fmt --all -- --check`, changed-file `typos`, and `cargo clippy --locked -p wyrd-core -p wyrd-server --all-targets` pass (`reviewer-core-green-final.log:81`, `reviewer-server-green-final.log:21`, `reviewer-rows-green.log:13`, `reviewer-fmt.log:4`, `reviewer-typos.log:4`, `reviewer-clippy.log:238`).

The remaining gate judgments use the frozen evidence; instance-scoped wrappers were not invoked from another checkout:

| Gate | Verdict | Basis |
|------|---------|-------|
| C4-ci | PASS | Captured output includes formatting, Clippy, build, tests, dependency checks, conformance, and DST, ending with all checks passed; this full run was log-reviewed, not independently repeated (`gate-logs/C4-ci.log:30`, `gate-logs/C4-ci.log:5705`, `gate-logs/C4-ci.log:5968`, `gate-logs/C4-ci.log:6419`). |
| C4-verify | PASS | The log shows 15 passing tests with the fix and seven assertion failures without it; independent runs reproduce those outcomes (`gate-logs/C4-verify.log:14`, `gate-logs/C4-verify.log:77`, `reviewer-core-red.log:72`, `reviewer-core-green-final.log:102`). |
| C4-diff-cov | PASS | The frozen run covers 104/104 instrumentable changed lines; 117 additional changed lines are unscored, and server coverage includes its existing suite and colocated tests, so this is not a claim that every changed line was measured (`gate-logs/C4-diff-cov.log:10`, `gate-logs/C4-diff-cov.log:1191`, `gate-logs/C4-diff-cov.log:1204`). |
| C5-mutants | N/A | This iteration schedules the mutation-suite gate for the settled round and records it as pending; no cargo-mutants result is claimed here (`check-gates.json:69`). |
| T4-batch-review | PASS | All three recorded review passes report no findings and the union reports zero blockers (`gate-logs/T4-batch-review.log:10`). |
| T4-contribution | N/A | Contribution artifacts are absent by design at Check; their substantive audit must run at publish (`gate-logs/T4-contribution.log:10`). |
| host-tikv | PASS | The frozen log shows successful TiKV backend and TiKV/etcd server Clippy compilation; it does not claim a live-cluster integration run (`gate-logs/host-tikv.log:2`, `gate-logs/host-tikv.log:114`, `gate-logs/host-tikv.log:213`). |

No external service is required for this scoped reader contract (`brief.md:64`). The refusing wrapper exercises the forbidden failures against actual in-memory redb, and the descending wrapper exercises the seam's unspecified scan order; #1282 is the downstream store-enforcement work, not an unmet prerequisite for these reader tests (`brief.md:43`, `brief.md:50`, `patch.diff:424`).

<!-- pdca:leaf-complete -->

### Advisory — adversary

# Adversarial review: issue 1312

**Not refuted for the four readers in the brief.** One finding needs a scope decision. It is older
than this patch and is not a reason to hold it.

Grounding: `$PDCA_TARGET` is checked out at `00e8c93`, where the patch does not apply. It applies
cleanly to `bd13ee0` (`origin/main`), so I ran everything on a scratch export of that commit. Line
numbers are for the patched tree unless marked otherwise.

## Findings

- NEEDS-HUMAN [human] — `crates/core/src/multipart/create.rs:674` (through `crates/core/src/metadata.rs:249`): a fifth reader still breaks the brief's invariant, and the brief's out-of-scope list does not name it. A create reads the bucket record again after a commit that lost, and `create.rs:413` treats a changed record as a missing bucket.
  - **Failing case:** the bucket exists, the admission commit answers `Conflict`, and `bucket:photos` holds 100,001 undecodable bytes at the re-read. Plain redb answers `Ok(Refused(NoSuchBucket))`. A refusing store answers `Err(CreateError::Store(ValueCeilingExceeded))`. `CommitUnknownResult { may_still_commit: false }` gives the same split.
  - **Why it is the same class:** a refused value is not the bytes the create first pinned. The patch makes that argument for the staging slot.
  - **Limits:** the patch neither causes nor worsens this, and no shipped store refuses a value yet. A first read of a refused bucket record has to stop anyway, because there are no bytes to require.
  - **Decision:** either open a follow-up that lands before #1282, or accept the difference and record it. Until then, "every reader that does more than stop on a damaged one" is not true of create.
- `crates/core/src/multipart/create.rs:158`: small doc gap, not worth a round of its own. The patch updates the doc of `CreateError::Ledger` (`:113`) to cover a refused ledger, but not its twin `Unsettled::Ledger`. That variant now carries a refused ledger too: with `may_still_commit: true` and an oversized ledger, the create ends `InDoubt { cause: Ledger(..) }` on both stores.
- `check-gates.json`, row `C4-verify`: "15 test(s) ran red" overstates the evidence. `gate-logs/C4-verify.log` shows 7 of the 15 failing before the fix. The other 8 pass on the base by design: 7 plain-redb controls and the guard `a_read_that_fails_otherwise_is_a_store_fault`. The 7 are exactly the refusing-store legs the brief asked for, so the pass stands.

## Attempted and could not refute

- **Red→green evidence.** All 15 new core tests pass with the patch, as do the 72 in `oversized_value_readers.rs`. I put each changed read back to a plain `get`, one at a time. Every one turned at least one refusing-store test red: `stage.rs:1718`, `:1738`, `:2380`, `:2387`, `:2410`, `commit.rs:1516` and `create.rs:673`. The tests call the production entry points, not a copy.
- **Bucket delete red**, which the verify gate cannot show (`crates/server/src/container_delete.rs:229-231`).
  - With the base's plain `scan` back, both oversized-session cases fail on the refusing store.
  - With only the sort removed, both fail on descending scans, so the defect from round 1 is now pinned.
  - With only the prefix check in `rows_under` removed, the outside-`mpu:` case fails, and so does the unit test in `stored_value.rs`.
  - Changing that check from `any` to `all` also fails the unit test.
- **An interleaving that splits the two stores.** I ran create, intent, renewal and part commit on a refusing store and on plain redb, and compared the answers over 30,294 scripted schedules. The schedules varied the damaged record, the read at which damage and repair land, session deletion or a new epoch, and a doubtful batch landing late.
  - As a control, a smaller grid (4,998 schedules) on the base sources finds the slot, entry, session and ledger splits the issue describes.
  - With the patch, those are gone. What remains is the bucket record above, and the first read of an intent's entry (`stage.rs:2366`), where only the cause differs and which the brief puts out of scope.
  - The comparison treats a refused and an undecodable value as one cause. I checked separately that a create reports `Ledger` on both stores.
- **The new `rows_under` check harming other callers** (`crates/core/src/metadata/stored_value.rs:170-180`). It only affects a refusal that names a key outside the prefix asked for, which a store keeping its contract never sends. An empty refusal still comes back as the store's own error.
- **Docs.** `docs/design/architecture/06-runtime-view.md:106` says a session record the emptiness read cannot decode is a `500`. That is still true, and now covers a refused record.

Not covered: `C5-mutants` is still pending in `check-gates.json`. The hand-made reverts above cover the changed reads, not the whole diff.

<!-- pdca:leaf-complete -->

### Advisory — code-review

No findings on either advisory lens: no introduced correctness bugs or actionable reuse, simplification, or efficiency issues identified in this diff.

Reviewed the changed read ordering, uncertainty settlement, refusal-key checks, bucket scan ordering, fence cleanup, and regression fixtures against the target source. Validation relied on the frozen gate logs: CI passed; all 15 core regression tests passed, with seven refusal cases failing when the fix was reverted; the bucket-delete regressions passed. No builds or tests were rerun.

<!-- pdca:leaf-complete -->

### Advisory — security-review

Assets: metadata/namespace, multipart commit integrity, upload leases and ownership records; boundaries: gateway/core ↔ metadata authority (§14.1–§14.2).

No security findings. The diff preserves the existing defences and strengthens refusal attribution; no threat-model update is needed.

- `crates/core/src/metadata/stored_value.rs:125`, `crates/core/src/multipart/create.rs:422`: the prefix check rejects refusals naming unrelated keys, and an oversized admission ledger remains an error rather than absence or permission to admit. This preserves fail-closed admission (§14.5 Write-path DoS / resource exhaustion; ADR-0022, ADR-0045).
- `crates/core/src/multipart/commit.rs:1515`, `crates/core/src/multipart/stage.rs:1707`, `crates/core/src/multipart/stage.rs:2365`: refusal handling preserves read order and exact-byte ownership checks. Unrelated store failures retain uncertainty; commit preconditions and lease-clock checks remain intact (§14.5 Torn write / half-commit observable; Clock skew extends a lease or breaks GC timing; ADR-0015, ADR-0024).
- `crates/server/src/container_delete.rs:224`: sorted session processing can return NotEmpty or an error on the affected cases, never authorize deletion past an unreadable session. Fence ownership and cleanup remain enforced (§14.5 A write racing a bucket's deletion; ADR-0046). Existing abuse tests still assert refused writes publish nothing and malformed sessions prevent deletion (`crates/server/tests/s3_bucket_delete.rs:1979`, `crates/server/tests/s3_bucket_delete.rs:2806`; §14.6–§14.7).

Frozen evidence: `gate-logs/C4-verify.log` records 15 core tests passing with the fix and seven failing without it; `gate-logs/C4-ci.log` records the new bucket-delete cases and all 30 existing bucket-delete tests passing. Reviewed source and logs only; no builds or tests were run. Seeded fence coverage remains the recorded #1226 deferral.
<!-- pdca:leaf-complete -->

### Finding triage — shadow mode, does not route (docs/finding-triage.md)

**Would:** stop-for-human — 2 HUMAN finding\(s\).  
**Today's rule (auto-iterate, as `pdca flow` applies it) decides:** stop-for-human.  
**Success criterion met (model's view):** yes.

| Type | Prio | Finding | Where | Source |
|---|---|---|---|---|
| HUMAN | P1 | Staging now drops the doubt for a refused slot, but if the slot is later repaired the held batch can still land, which contradicts the brief's stated reason and the rule \`commit.rs\` applies. | crates/core/src/multipart/stage.rs:2374-2376 | driver §6 open item \(deferred from an earlier round\) |
| HUMAN | P2 | A fifth reader, the create's re-read of the bucket record after a lost or unknown admission commit, still answers a refused record with a store error where a damaged one gives \`Refused\(NoSuchBucket\)\`. | crates/core/src/multipart/create.rs:674 | check-advisory-adversary \(also driver §6 open item\) |
| IMPL | P3 | The doc of \`Unsettled::Ledger\` was not updated to cover a refused ledger, although its twin \`CreateError::Ledger\` was and the variant now carries that case. | crates/core/src/multipart/create.rs:158 | check-advisory-adversary |
| IMPL | P3 | The C4-verify gate reports that '15 test\(s\) ran red' when only 7 of the 15 failed before the fix; the other 8 are plain-redb controls and a guard that pass on the base by design. | check-gates.json \(row C4-verify\) | check-advisory-adversary |

Proposed follow-up issues (IMPL P3):

* Document refused ledger in Unsettled::Ledger doc comment
* run-verify: report the number of tests that actually failed pre-fix, not the total run

Notes: The §6 item 'bucket-delete plan relies on a guard rows\_under does not provide' is a plan-review finding the brief already accepted. The patch adds the prefix check in \`rows\_under\` and the negative outside-\`mpu:\` case, and both the reviewer and the adversary show it failing when that check is removed, so I treat it as resolved: tick it rather than act on it. The round-1 scan-order blocker is fixed: the sessions are sorted, and descending-scan regressions are pinned. Both reviewers found \`$PDCA\_TARGET\` stale at \`00e8c93\` while the patch targets \`bd13ee0\`, and verified against an export of \`bd13ee0\`. C5-mutants reads 'pass \(partial, 15 of 16 reported, 0 missed\)' in check-gates.md, but the reviewer cites it as pending in check-gates.json. The bucket-delete red is shown only in build-notes and the reviewers' independent reverts, because the verify gate cannot reach that private module.

## 6. NEEDS-HUMAN — items the human must clear before sign-off
- [ ] Validation — fitness-to-purpose — Confirm these damaged-row outcomes meet intended client behavior before store refusals are enabled in #1282 — the tests establish reader semantics, while shipped stores do not yet exercise that behavior (`brief.md:16`, `brief.md:43`).
- [ ] `crates/core/src/multipart/create.rs:674` (through `crates/core/src/metadata.rs:249`): a fifth reader still breaks the brief's invariant, and the brief's out-of-scope list does not name it. A create reads the bucket record again after a commit that lost, and `create.rs:413` treats a changed record as a missing bucket.
- [ ] **The bucket-delete plan relies on a guard that `rows_under` does not provide.** `brief.md:82-83` requires refusals naming unrelated keys to remain store faults and says “`value_at` and `rows_under` already tell them apart.” On the target at `bd13ee0`, `crates/core/src/metadata/stored_value.rs:166-168` sends scan errors to `with_refused`; that function checks only the error type and a nonempty oversized list (`:195-199`), without receiving or checking the requested prefix. A refusal naming only a key outside `mpu:`, but carrying an admissible live upload that sorts earlier, would therefore reach the `NotEmpty` branch at `crates/server/src/container_delete.rs:234-241` after the proposed helper substitution. Today the scan propagates that error at `:224`. The success cases in `brief.md:31-34` exercise oversized sessions, so they would miss this change in behavior. Revise the brief to explicitly account for validating that a refusal belongs to the upload-session scan, and require a negative case asserting the original store error and fence cleanup for an unrelated-key refusal; relying on the existing helper alone cannot satisfy the stated preservation requirement.
- [ ] `crates/core/src/multipart/stage.rs:2374-2376` (also `:1712`, `:1816`): the brief's reason for dropping the doubt, "no batch that required those bytes can land", is false if the slot is repaired. Failing case, run on the refusing store: an intent answers `CommitUnknownResult { may_still_commit: true }` and the slot is oversized at the re-read. Staging answers `SlotLost` with nothing in doubt. The slot is then restored to its earlier bytes, the held batch answers `Committed`, and the `sidx:` entry appears. Before the patch, a refused slot kept the doubt here. `commit.rs` applies the opposite rule: "Damage settles nothing … a repair can let the round land" (`crates/core/src/multipart/commit.rs:909-910`, `:1085-1086`). An existing test pins that for this same slot key (`crates/core/tests/oversized_value_readers.rs:1531`, `a_batch_in_doubt_is_kept_in_doubt_by_an_oversized_slot`). The patch does what the brief asked, and it matches what staging already does for a damaged slot, so the builder should not change it alone. Decide whether to accept it (the late batch leaves only a slot lease and an owned entry, with no fragment written) or to open an issue to align staging with `commit.rs` for both kinds of value.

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
- Iteration delta (if iterating): The four readers are correct: keep that work and its tests as they are. The human decided that what must be fixed before #1282 is fixed in this patch, not in a follow-up. This extends the brief's scope and success criterion by the item below. Line numbers are base `bd13ee0`. **What to add: a second read of the bucket gives one outcome for a refused and an undecodable value.** `BucketPin::read_name` (`crates/core/src/metadata.rs:249-250`) reads the bucket record and its creation identity with a plain `get`, so a refusal of either ends the caller as a store fault. An undecodable value is only compared with what the caller read first. Three callers read the bucket again after a commit that lost, and all three differ: 1. **Create:** `crates/core/src/multipart/create.rs:673`, judged at `:411-417`. Expected on both stores after a `Conflict`, or an unknown outcome with `may_still_commit: false`: `Refused(NoSuchBucket)`. 2. **Complete:** `crates/core/src/multipart/complete.rs:1766`, judged at `:1773`. Expected on both after a flip that lost: `Refusal::NoSuchBucket`, with the fence released, as an undecodable record gives today. 3. **Object PUT:** `container_lost`, `crates/server/src/lib.rs:561`, called by `lost_write` (`:496`). A refused record is still a record, so the bucket is not lost. Expected on both: `GatewayError::Conflict`, as an undecodable record gives today. **What must not change:** - A FIRST read that meets a refused bucket record or creation identity still stops with the store's error: there are no bytes to require in a commit. Never treat a refused value as absent, and never build a precondition from one. - Any other store error, and a refusal that names another key, still stops the call as today. - What an undecodable value does today, and the doubt rules: a batch that may still commit stays in doubt. **Tests:** cover the bucket record and the creation identity, each on the refusing store and on plain redb. Create and Complete go in `crates/core/tests/refused_value_outcomes.rs`, still the only file added under `tests/`. The server case goes beside the code; show it failing with the production change removed and quote that in `build-notes.md`. Add a guard that a first read of a refused bucket record still stops with the store's error. **Also fix:** the doc of `Unsettled::Ledger` (`create.rs:159`) must say it covers a ledger the store refuses, as `CreateError::Ledger` now does. **Leave alone:** what staging does with a damaged slot (`SlotLost`, nothing in doubt). That question stays with the human and is not build work.
- By / date: Eduard Ralph / 2026-12-24

## 10. Act candidates (hints for the next Act review)
- Plan advisory: 1 finding(s); brief revised: yes (plan-advisory-*.md)
- (empty is the common case)
