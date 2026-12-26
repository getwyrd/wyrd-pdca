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
- C4 per-fix red->green: this patch's test red pre-fix, green post-fix: pass — run-verify.sh: PASS — red without the fix, green with it (21 test(s) ran red).
- C4 diff coverage: changed lines executed by the patch's tests: pass — diff coverage 99.6% — 243 of 244 instrumentable changed lines executed (floor 80%); 244 of 471 changed lines were instru
- C5 surviving mutants on the bundle diff (cargo mutants --in-diff): pending — deferred to the settled round (rounds = "settled")

## 4. Conformance (Check — stack)
- T1 Structure: none — (no gate configured)
- T2 Shape: none — (no gate configured)
- T3 Runtime: none — (no gate configured)
- T4 batched multi-pass rubric review (3x codex, union, triaged): pass — review-branch: 0 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_1312/review-
- T4 contribution artifacts complete (user-impact opener + tracker id in both): deferred — pr-description.md not drafted yet — the substantive T4 audit of the contribution artifacts runs at publish
- T4 tikv feature compiles (crate + server selection arms): pass —     Finished `dev` profile [unoptimized + debuginfo] target(s) in 16.83s
- T5 Judgment: none — reviewer + human sign-off
- T5 judgment: → see §5.

## 5. Advisory review (artifact-only, decorrelated)
Reviewer ran without build-notes.md. Summary:

Review #1312: give refused oversized metadata the same outcomes as damaged values in multipart readers, bucket deletion, and subsequent bucket reads.

| Item | Verdict | Basis |
|------|---------|-------|
| C1 Spec | PASS | The revised criteria distinguish first reads, later bucket judgments, and commits still in doubt, with executable expected outcomes; `brief.md:16`, `brief.md:125`, `crates/core/tests/refused_value_outcomes.rs:674`. |
| C2 Reproduction (red pre-fix) | PASS | With production changes stashed and regression tests retained, compilation succeeds and nine core cases, the prefix helper, and four server cases fail on the intended incorrect answers; `reviewer-red-green.log:100`, `reviewer-red-green.log:124`, `reviewer-red-green.log:247`. |
| C3 Change | NEEDS-HUMAN | Approve the additional object DELETE scope — single and bulk deletion now report `NoSuchContainer` on a refused bucket reread, beyond the revised brief's named Create/Complete/PUT callers; `brief.md:125`, `crates/server/src/lib.rs:1111`, `crates/server/src/lib.rs:1142`, `crates/server/src/lib.rs:1163`. |
| C4 Verification (red→green) | PASS | Restoring the patch gives 21/21 core tests, the prefix helper, and 105/105 server tests passing; removing only the prefix check also makes its negative integration case fail before restoration passes; `reviewer-red-green.log:336`, `reviewer-red-green.log:347`, `reviewer-red-green.log:467`, `reviewer-prefix-guard.log:25`, `reviewer-prefix-guard.log:43`. |
| C5 Causal adequacy | NEEDS-HUMAN | Decide the explicitly reserved damaged-slot semantics — parity is demonstrated, but treating a damaged slot as `SlotLost` with nothing in doubt remains the human's causal decision, not requested builder work; `brief.md:139`, `crates/core/src/multipart/stage.rs:1817`, `crates/core/tests/refused_value_outcomes.rs:585`. |
| T1 Structure | PASS | Exact bytes remain necessary for acquiring a write pin; later classification stays at the shared metadata seam without introducing a concrete backend dependency; `crates/core/src/metadata.rs:248`, `crates/core/src/metadata.rs:284`, `crates/core/src/multipart/create.rs:678`. |
| T2 Shape | PASS | The changed API behavior is documented and existing assertions are strengthened; formatting, spelling, and documentation lint pass independently; `docs/design/architecture/06-runtime-view.md:104`, `crates/core/tests/oversized_value_readers.rs:1354`, `reviewer-checks.log:5`. |
| T3 Runtime | PASS | Both readable and refused damage, ascending and descending scans, fence release, first-read errors, and continuing commit doubt are exercised with expected outcomes; `crates/server/src/container_delete.rs:477`, `crates/core/tests/refused_value_outcomes.rs:701`, `crates/core/tests/refused_value_outcomes.rs:841`, `reviewer-red-green.log:467`. |
| T4 Contribution | N/A | Contribution drafts are intentionally absent at Check; their substantive audit must rerun at publish, so this deferred artifact check is neither green nor a human blocker; `gate-logs/T4-contribution.log:10`. |
| T5 Judgment | NEEDS-HUMAN | Complete the affected-path prior-art check before sign-off — closed/rejected work for `stored_value.rs` and coverage of the expanded file set are not evidenced, and the target has only a synthetic base commit with no remote; `brief.md:73`, `reviewer-checks.log:15`, `reviewer-checks.log:26`. |
| Validation — fitness-to-purpose | NEEDS-HUMAN | Accept these client-visible damage classifications as preparation for #1282 — the local regressions prove the specified parity, while no shipped store yet refuses oversized reads and release fitness remains a human decision; `brief.md:44`, `brief.md:64`, `crates/core/tests/refused_value_outcomes.rs:7`. |

No builder-fixable implementation defect was found. Independent execution supports the revised functional criteria; the outstanding decisions concern scope, the expressly reserved staging policy, incomplete prior-art evidence, and fitness-to-purpose. Source citations above are relative to `$PDCA_TARGET`; evidence citations are relative to this review directory.

- **The failure-to-success evidence is independently reproduced.** `reviewer-red-green.log:1` records the stash, retention of test-only hunks, failing base runs, restoration, and passing runs. The core base result is 12 passed and nine failed, not 21 failures. Server failures cover both bucket-delete precedence/error reporting and damaged-bucket PUT/DELETE answers (`reviewer-red-green.log:247`). The outside-prefix counter-case independently returns the incorrect `NotEmpty` when only the new prefix check is removed (`reviewer-prefix-guard.log:17`), then passes with the check restored (`reviewer-prefix-guard.log:43`). All 11 final source blobs match the supplied patch, and no reviewer stash remains (`reviewer-checks.log:25`, `reviewer-checks.log:29`). The target is current for this patch.
- **The remaining frozen gates support their stated, limited verdicts.** The instance-scoped wrappers were not rerun here. Their supplied logs show the full CI run finishing successfully, including dependency checks, conformance, and DST (`gate-logs/C4-ci.log:5693`, `gate-logs/C4-ci.log:5716`, `gate-logs/C4-ci.log:6345`, `gate-logs/C4-ci.log:6429`); three review passes with no findings (`gate-logs/T4-batch-review.log:10`); and actual TiKV feature compilation in both commands (`gate-logs/host-tikv.log:114`, `gate-logs/host-tikv.log:213`). Coverage reports 243/244 instrumentable changed lines, with 227 unscored lines and a generous treatment of colocated test code; it is not proof of every behavior (`gate-logs/C4-diff-cov.log:10`, `gate-logs/C4-diff-cov.log:1201`). Local formatting, spelling, docs lint, conformance vectors, and the statics scanner also pass (`reviewer-checks.log:5`, `reviewer-checks.log:17`). Mutation analysis is still pending for the settled round in `check-gates.json`; no mutation result is claimed. The contribution-artifact gate is **N/A** until its required publish rerun.
- **The standing rubric's relevant boundaries hold.** The patch interprets typed row refusals at existing reads; it introduces no capability probe or load-time fallback. First reads still require real bytes, unrelated errors remain errors, scan order is normalized before precedence is judged, and uncertain Create/Complete commits remain uncertain (`crates/core/src/metadata.rs:248`, `crates/core/src/metadata/stored_value.rs:172`, `crates/server/src/container_delete.rs:230`, `crates/core/tests/refused_value_outcomes.rs:674`, `crates/core/tests/refused_value_outcomes.rs:701`). The tracked #1226 DST deferral remains settled (`crates/server/src/container_delete.rs:123`). The refusing wrapper exercises the actual forbidden outcomes on the base, so it is not a fixture that makes failure impossible; the brief declares no external dependency.
- **The human decisions are concrete.** Object DELETE is a functioning, tested extension, but the explicit scope addition names only Create, Complete, and PUT; accept that extension or return its scope to Plan. Preserve the staging question as human work exactly as the carry-forward requests. For prior art, the supplied brief documents merged/open/closed checks for the original four readers but only merged/open checks for `stored_value.rs`; it supplies no corresponding expanded-scope check. Searching every affected path in the provided target returns only its synthetic base commit (`reviewer-checks.log:26`), so closed/rejected history cannot be established from this bundle. This is an evidence/sign-off gap, not a source defect.

<!-- pdca:leaf-complete -->

### Advisory — adversary

# Adversarial review: issue 1312

I could not refute the red→green evidence or the fix at the sites the brief and the sign-off name.
I did find one second read of the bucket where the two kinds of store still answer differently, and a
new sentence in the architecture document that is wrong about it.

## Findings

- NEEDS-HUMAN [impl] — `docs/design/architecture/06-runtime-view.md:104`: the new sentence is false for
  two of the four verbs it names. It says a write that had read the bucket's record and creation
  identity *before* the store refused them answers as for any other change, with
  CreateMultipartUpload and CompleteMultipartUpload giving `404 NoSuchBucket`. That holds only after a
  commit made under the pin has lost. I ran two counterexamples on the refusing store:
  - **Complete.** It reads the bucket at `crates/core/src/multipart/complete.rs:991` and discards that
    pin. It then takes its fence and reads the bucket again at `:1041`, through `BucketPin::read`
    (`:1155`). With the bucket record or its creation identity damaged once the fence has landed, the
    answer is `Err(Stopped { fence: Released, cause: Store(ValueCeilingExceeded) })`, which is a 500
    and not a 404.
  - **Create.** An identity collision re-mints before `pinned` is set, so the next read is again
    `BucketPin::read` (`crates/core/src/multipart/create.rs:679`). With the bucket damaged between
    those two reads, the answer is `Err(CreateError::Store(..))`.

  Fix the sentence to say "a write whose commit under them lost". The comments at `create.rs:359` and
  `:665` ("the bucket as this create first read it") are wrong for the collision case too.

- NEEDS-HUMAN [human] — `crates/core/src/multipart/complete.rs:1041`: this second read of the bucket
  still has two outcomes. The sign-off lists three callers, all reading after a commit that *lost*;
  this one reads after the fence commit *won*, so it is not on the list. With 100,001 undecodable bytes
  landing under `bucket:photos` or `bucket-creation:photos` between the two validations, plain redb
  answers `Ok(Published(..))` and the refusing store answers the store error above, with the fence
  released. The Create collision case differs the same way (`Created` against `CreateError::Store`).
  They cannot be made equal without changing what an undecodable value does today, because a refused
  value leaves no bytes to require. The choice is to accept both as covered by the "first read stops"
  rule, or to have `:1041` compare with the pin read at `:991` and answer `NoSuchBucket` on both stores.
  Accepting looks consistent with the sign-off, but it should be a decision and not an oversight.

- Note, no action needed: the patch also changes object DELETE, which the sign-off's list of three does
  not include (`crates/server/src/lib.rs:1142`, `:1163`). A container refused after the pin was read
  now answers `NoSuchContainer` instead of the store's error, as an undecodable one already did. It has
  a test, and that test fails with the old code restored.

- Note on the C4-verify row: "21 test(s) ran red" overstates it. `gate-logs/C4-verify.log` shows 9
  failed and 12 passed on the base. The 9 are the refusing-store leg of every paired case, each failing
  on the store's own `ValueCeilingExceeded`. The plain-redb legs and the three guards are green on the
  base, as the brief intends. The red is genuine.

## Attempted and could not refute

All of this ran in a scratch copy of the target.

- **Server red legs, which the verify gate cannot show.** Each reverted change fails the case written
  for it: the old scan in `is_empty`; the sort alone (`crates/server/src/container_delete.rs:230`); the
  prefix check in `rows_under` (`crates/core/src/metadata/stored_value.rs:175`), which fails only the
  outside-`mpu:` case; the old `container_lost`; the old reads in `delete_pinned`.
- **Staging, one read at a time.** Putting a plain `get` back at each of the five reads in
  `crates/core/src/multipart/stage.rs` (`:1718`, `:1738`, `:2380`, `:2387`, `:2410`) fails at least one
  case every time, so none is covered only by its neighbours.
- **`read_again` (`crates/core/src/metadata.rs:284`).** Ignoring the creation identity, ignoring a held
  fence, or treating a refused record as removed is caught in each case. The gateway's unit tests miss
  the held-fence change, but `crates/server/tests/s3_bucket_delete.rs` and the core cases catch it.
- **Reads the brief puts out of scope** (`crates/core/src/multipart/commit.rs`, `lost_commit`'s slot and
  last session reads; the first entry read and the session read in `stage.rs`). By reading the code,
  refused and damaged values both stop there with the same doubt, as the brief claims.
- **Not checked:** the C5-mutants sweep is deferred to the settled round. I made only the hand
  mutations above and did not run `cargo mutants`.

<!-- pdca:leaf-complete -->

### Advisory — code-review

No findings on either advisory lens: no introduced correctness bugs or actionable reuse, simplification, or efficiency issues found in this diff.

Reviewed the affected source at `$PDCA_TARGET` and the supplied frozen gate evidence. CI passed; the core regression suite passed all 21 tests with the patch and failed 9 without it. Tests were not rerun during this read-only review.

<!-- pdca:leaf-complete -->

### Advisory — security-review

Assets: metadata/namespace, commit-point integrity, multipart lease/ownership records and bucket deletion fences; boundaries: L1 gateway ↔ metadata/coordination (L4/L5), including fenced write/delete paths (§14.1–§14.2).

No security findings. No adverse security effect or weakening of the modeled defences was identified.

- Refused scan keys outside the requested prefix now preserve the store error (`crates/core/src/metadata/stored_value.rs:172`). A refused admission ledger still prevents creation, rather than bootstrapping an empty ledger (`crates/core/src/multipart/create.rs:420`). This preserves fail-closed admission (§14.5 Write-path DoS / resource exhaustion; ADR-0022).
- Bucket re-reads classify outcomes without constructing preconditions from refused values (`crates/core/src/metadata.rs:284`); writes retain the original record/creation preconditions and absent-fence requirement (`crates/core/src/metadata.rs:201`). Unreadable sessions cannot establish an empty bucket (`crates/server/src/container_delete.rs:229`). These preserve §14.5 A write racing a bucket's deletion (ADR-0046 decisions 2 and 5).
- Regression assertions retain uncertainty while a publication may still commit, keep its fence, and verify that nothing was published (`crates/core/tests/refused_value_outcomes.rs:701`). Existing bucket-race tests still assert that fenced writers publish or remove nothing (`crates/server/tests/s3_bucket_delete.rs:2015`). These support §14.6–§14.7 Torn write / atomicity and A write racing a bucket's deletion. No additional abuse-case test gap was identified within this diff; the recorded #1226 deferral remains unchanged.

Frozen gate evidence reports all 21 new core tests passing, nine failing with production changes reverted, and all 30 bucket-delete integration tests passing. No dependency, authentication/TLS, secret-handling or GC grace-window changes were introduced. The runtime documentation reflects the changed error outcomes; no threat-model update is needed. This was a reading review; no builds or tests were run.
<!-- pdca:leaf-complete -->

### Finding triage — shadow mode, does not route (docs/finding-triage.md)

**Would:** rebuild — 1 IMPL P0-P2 finding\(s\); 4 HUMAN finding\(s\) held for the handover.  
**Today's rule (auto-iterate, as `pdca flow` applies it) decides:** rebuild.  
**Success criterion met (model's view):** yes.

| Type | Prio | Finding | Where | Source |
|---|---|---|---|---|
| HUMAN | P1 | Decide the reserved staging semantics: a refused or damaged slot now gives \`SlotLost\` with nothing in doubt, yet a repaired slot can still let the held batch land, which contradicts \`commit.rs\`'s 'damage settles nothing' rule. | crates/core/src/multipart/stage.rs:1817 | check-review C5 Causal adequacy + deferred HUMAN finding from an earlier round |
| IMPL | P2 | The new architecture sentence, and the comments at \`create.rs:359\` and \`:665\`, wrongly claim that every later bucket read after a refusal answers \`NoSuchBucket\`; Complete after a won fence and Create after an identity collision still return the store error. | docs/design/architecture/06-runtime-view.md:104 | check-advisory-adversary |
| HUMAN | P2 | Approve the added object DELETE scope: single and bulk delete now answer \`NoSuchContainer\` on a refused bucket reread, beyond the three callers \(Create, Complete, PUT\) the sign-off named. | crates/server/src/lib.rs:1142 | check-review C3 Change \(also noted by check-advisory-adversary\) |
| HUMAN | P2 | Decide whether Complete's post-fence bucket read \(and Create's identity-collision re-read\) may keep two outcomes, refused = store error versus undecodable = success, or must compare against the earlier pin and answer \`NoSuchBucket\` on both stores. | crates/core/src/multipart/complete.rs:1041 | check-advisory-adversary |
| HUMAN | P2 | Complete the affected-path prior-art check: closed or rejected work for \`stored\_value.rs\` and for the expanded file set is not evidenced. | brief.md:73 | check-review T5 Judgment |
| IMPL | P3 | The C4-verify gate reports '21 test\(s\) ran red' when the log shows 9 failed and 12 passed on the base. | gate-logs/C4-verify.log | check-advisory-adversary |

Proposed follow-up issues (IMPL P3):

* run-verify.sh: report the count of tests that actually failed pre-fix, not the total run

Notes: All gating gates are green: CI, T4 batch review with 0 findings, and tikv. C2/C4 red→green was reproduced independently, including the server cases and the outside-\`mpu:\` guard. C5-mutants is pending and T4-contribution is deferred to publish. The §6 item 'bucket-delete plan relies on a guard that rows\_under does not provide' is a stale plan-review finding: the brief was revised and the prefix check plus its negative case are implemented and verified \(\`reviewer-prefix-guard.log\`\), so it can be ticked. The doc-sentence fix interacts with the human's decision on \`complete.rs:1041\`: if the human picks the compare-with-pin option, the sentence wording changes again. Deciding that first avoids an extra rebuild.

## 6. NEEDS-HUMAN — items the human must clear before sign-off
- [ ] C3 Change — Approve the additional object DELETE scope — single and bulk deletion now report `NoSuchContainer` on a refused bucket reread, beyond the revised brief's named Create/Complete/PUT callers; `brief.md:125`, `crates/server/src/lib.rs:1111`, `crates/server/src/lib.rs:1142`, `crates/server/src/lib.rs:1163`.
- [ ] C5 Causal adequacy — Decide the explicitly reserved damaged-slot semantics — parity is demonstrated, but treating a damaged slot as `SlotLost` with nothing in doubt remains the human's causal decision, not requested builder work; `brief.md:139`, `crates/core/src/multipart/stage.rs:1817`, `crates/core/tests/refused_value_outcomes.rs:585`.
- [ ] T5 Judgment — Complete the affected-path prior-art check before sign-off — closed/rejected work for `stored_value.rs` and coverage of the expanded file set are not evidenced, and the target has only a synthetic base commit with no remote; `brief.md:73`, `reviewer-checks.log:15`, `reviewer-checks.log:26`.
- [ ] Validation — fitness-to-purpose — Accept these client-visible damage classifications as preparation for #1282 — the local regressions prove the specified parity, while no shipped store yet refuses oversized reads and release fitness remains a human decision; `brief.md:44`, `brief.md:64`, `crates/core/tests/refused_value_outcomes.rs:7`.
- [ ] `docs/design/architecture/06-runtime-view.md:104`: the new sentence is false for two of the four verbs it names. It says a write that had read the bucket's record and creation identity *before* the store refused them answers as for any other change, with CreateMultipartUpload and CompleteMultipartUpload giving `404 NoSuchBucket`. That holds only after a commit made under the pin has lost. I ran two counterexamples on the refusing store:
- [ ] `crates/core/src/multipart/complete.rs:1041`: this second read of the bucket still has two outcomes. The sign-off lists three callers, all reading after a commit that *lost*; this one reads after the fence commit *won*, so it is not on the list. With 100,001 undecodable bytes landing under `bucket:photos` or `bucket-creation:photos` between the two validations, plain redb answers `Ok(Published(..))` and the refusing store answers the store error above, with the fence released. The Create collision case differs the same way (`Created` against `CreateError::Store`). They cannot be made equal without changing what an undecodable value does today, because a refused value leaves no bytes to require. The choice is to accept both as covered by the "first read stops" rule, or to have `:1041` compare with the pin read at `:991` and answer `NoSuchBucket` on both stores. Accepting looks consistent with the sign-off, but it should be a decision and not an oversight.
- [ ] C5 surviving mutants on the bundle diff (cargo mutants --in-diff) NEVER RAN — deferred to the settled round, which did not run on this patch; `pdca run <id>` runs it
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
- Iteration delta (if iterating): Auto-iterate (round 2): rebuilding for the implementation-level findings — `docs/design/architecture/06-runtime-view.md:104`: the new sentence is false for two of the four verbs it names. It says a write that had read the bucket's record and creation identity *before* the store refused them answers as for any other change, with CreateMultipartUpload and CompleteMultipartUpload giving `404 NoSuchBucket`. That holds only after a commit made under the pin has lost. I ran two counterexamples on the refusing store:. Deferred, not addressed here: 5 finding(s) that need human judgment, held in deferred-findings.json for the human at handover — not build work
- By / date: auto-iterate / 2026-12-24

## 10. Act candidates (hints for the next Act review)
- Plan advisory: 1 finding(s); brief revised: yes (plan-advisory-*.md)
- (empty is the common case)
