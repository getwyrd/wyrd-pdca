# Result — issue 1280 / oversized-value-error-and-core-readers

## 1. Spec (from brief.md)              ← Check verifies against THIS
- Defect: no caller can tell "this one row's value is too large to read" from "the store is
  failing". There is no type for it, and `wyrd-core`'s readers `?` every read error. So when a store
  starts refusing oversized values (#674, the last sibling of this split), one bad row would stop
  gateway startup, the lease sweep and every pass that resolves a segmented object. Today each of
  those contains and names such a row.
- Success criterion: `crates/core/tests/oversized_value_readers.rs` passes on **two** stores: a
  test-local wrapper over `RedbMetadataStore::in_memory()` that refuses values over 100,000 bytes
  with the new typed error (Design §1), and plain in-memory redb. On both, for a value of 100,001
  bytes that does not decode:
  (a) an oversized `inode:<id>` with the highest id still sets the recovered floor to that id and is
  named, with healthy rows on both sides of it handled;
  (b) `sweep_expired_leases` lists an oversized `pending:` row as skipped and still reclaims the
  expired leases on both sides of it;
  (c) an oversized `seg:` row under a live root is `ChunkMapError::SegmentValueOverCeiling`, from a
  resolve and from `repoint_chunk`; under a root that has moved on, the resolve restarts;
  (d) an oversized root met on a re-read is `ChunkMapError::RootRecordUndecodable`.
  `cargo xtask ci` is green.
- Repo + branch target: getwyrd/wyrd @ main
- Scope: the typed error, the one ceiling constant, and `wyrd-core`'s handling of that error
  (Design §1-§4). / out of scope: any store raising it, the `MetadataStore` contract text and the
  conformance suite (sibling); any `wyrd-custodian` file (sibling); changing `get` / `scan` /
  `scan_page` return types; moving a reader between `scan` and `scan_page`; any write-side change.

## 2. Disposition claimed               ← sign-off confirms or overrides
- Outcome: new-feature
- Confidence: medium
- Recommendation: (set by Do)

## 3. Correctness (Check — chain)
- C1 Spec: none — brief.md
- C2 Reproduction (red pre-fix): none — (no gate configured)
- C3 Change: none — patch.diff
- C4 Wyrd gate: cargo xtask ci (fmt/clippy/build/test/deny/conformance): pass — xtask ci: all checks passed
- C4 per-fix red->green: this patch's test red pre-fix, green post-fix: unverifiable —                why this slice has no isolable red (the cargo output is above).
- C4 diff coverage: changed lines executed by the patch's tests: pass — diff coverage 97.1% — 304 of 313 instrumentable changed lines executed (floor 80%); 313 of 827 changed lines were instru
- C5 surviving mutants on the bundle diff (cargo mutants --in-diff): fail — mutants-in-diff: PARTIAL — budget of 1800s reached; 23 of 98 mutants reported, 2 missed. The nightly full sweep covers t

## 4. Conformance (Check — stack)
- T1 Structure: none — (no gate configured)
- T2 Shape: none — (no gate configured)
- T3 Runtime: none — (no gate configured)
- T4 batched multi-pass rubric review (3x codex, union, triaged): pass — review-branch: 0 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_1280/review-
- T4 contribution artifacts complete (user-impact opener + tracker id in both): deferred — pr-description.md not drafted yet — the substantive T4 audit of the contribution artifacts runs at publish
- T4 tikv feature compiles (crate + server selection arms): pass —     Finished `dev` profile [unoptimized + debuginfo] target(s) in 14.92s
- T5 Judgment: none — reviewer + human sign-off
- T5 judgment: → see §5.

## 5. Advisory review (artifact-only, decorrelated)
Reviewer ran without build-notes.md. Summary:

Review of #1280: typed oversized-value errors and core-reader containment pass red→green, with one audit-test gap and two human sign-off items outstanding.

| Item | Verdict | Basis |
|------|---------|-------|
| C1 Spec | PASS | The two-store outcomes are falsifiable, and the carry-forward explicitly settles counter behavior and retained scope (`brief.md:8`, `brief.md:121`, `brief.md:127`). |
| C2 Reproduction (red pre-fix) | PASS | With the new type retained and reader changes stashed, the suite compiled: 21 refusing-store cases failed and all 23 plain-redb cases passed (`review-red.log:5`, `review-red.log:185`). |
| C3 Change | PASS | The patch follows the approved retained-reader scope and supplies the shared ceiling and living runtime documentation in this change (`brief.md:119`, `target/crates/core/src/metadata.rs:513`, `target/docs/design/architecture/06-runtime-view.md:33`). |
| C4 Verification (red→green) | PASS | Restoring the patch gives 802 passing core tests and 30 passing trait tests; the frozen CI and TiKV logs also show successful checks (`review-core-final.log:1`, `review-traits.log:39`, `gate-logs/C4-ci.log:6183`, `gate-logs/host-tikv.log:213`). |
| C5 Causal adequacy | NEEDS-HUMAN [impl] | Add negative counter-read audit tests — making either refusal guard unconditional survives all 802 core tests while allowing an unknown outcome to be reported as confirmed peer replacement (`target/crates/core/src/inode_alloc.rs:540`, `target/crates/core/src/inode_alloc.rs:594`, `review-mutant-read.log:1`, `review-mutant-settle.log:1`). |
| T1 Structure | PASS | The shared adapter keeps error interpretation in core and the public error in the traits seam, without adding backend dependencies (`target/crates/core/src/metadata/stored_value.rs:69`, `target/crates/traits/src/lib.rs:343`). |
| T2 Shape | PASS | Refused keys retain page slots, ordering and cursor checks; error diagnostics omit stored values (`target/crates/core/src/metadata/stored_value.rs:273`, `target/crates/core/src/metadata/paging.rs:39`, `target/crates/traits/src/lib.rs:372`). |
| T3 Runtime | PASS | Native compiled tests exercise both real in-memory redb and its refusing wrapper, including continuation, retirement and commit settlement; the statics and conformance reruns pass (`review-final-tests.log:53`, `review-statics.log:3`, `review-conformance.log:1`). |
| T4 Contribution | NEEDS-HUMAN | Supply the affected-path prior-art disposition — all 18 paths were investigated, but the supplied target has only a synthetic base and no remotes, and the frozen logs do not establish merged or closed/rejected history (`review-history.log:1`, `review-history.log:42`). |
| T5 Judgment | PASS | The approved counter policy and three requested regression improvements are present; the first-upload test independently fails when only its second-read fix is reverted (`target/crates/core/tests/oversized_value_readers.rs:895`, `target/crates/core/tests/oversized_value_readers.rs:1015`, `target/crates/traits/src/lib.rs:2318`, `review-second-read-red.log:13`). |
| Validation — fitness-to-purpose | NEEDS-HUMAN | Accept consumer-side preparation as this child's deliverable and confirm the deferred work's ordering before #1282 — shipped stores do not yet raise this error, and the remaining reader classifications are explicitly outside this round (`brief.md:28`, `brief.md:127`). |

**The remaining implementation concern is missing audit regression coverage, not a demonstrated production failure.** Both current guards correctly distinguish a refusal of `meta:next_inode` from an unrelated store error. However, independently replacing each guard with `true` left every core test green: 802 passed for each mutation. This reproduces the two survivors recorded at `gate-logs/C5-mutants.log:22` and `gate-logs/C5-mutants.log:25`.

The missing cases are a failed counter read while `DamageWitness` still holds an unresolved replacement: after a lost compare-and-set on the next attempt, and after the eighth conflict on the give-up re-read. Inject a generic store error and a refusal naming another key. Assert that the original error escapes, the counter is unchanged, and the audit reports the held value exactly once as `outcome-unknown`, never `superseded-by-a-concurrent-writer`. The existing negative test exercises `leave_refused` directly, so it cannot detect either witness misclassification (`target/crates/core/src/inode_alloc.rs:680`). The server's existing audit fixture injects commit faults, while its `get` delegates directly to redb (`target/crates/server/tests/inode_allocator_safety.rs:550`, `target/crates/server/tests/inode_allocator_safety.rs:598`). This is one advisory test-gap finding; mutation testing remains non-gating under `target/AGENTS.md:72`.

The symptom-guard check does not fire: the new downcasts classify row failures, without probing an optional capability or masking a load-time side effect (`target/crates/core/src/metadata/stored_value.rs:84`).

**The behavioral evidence establishes a real red→green.** In the disposable target, `git stash push -- crates/core/src` removed the tracked reader edits while retaining the new traits API and integration test. `cargo test --offline -p wyrd-core --test oversized_value_readers` ran and failed 21 refusing-store cases; the other 25 cases passed. After `git stash pop`, all 46 passed (`review-red.log:185`, `review-green-restored.log:53`). Reverting only the hunk at `target/crates/core/src/multipart/commit.rs:1061` separately produced one refusing-store failure and one plain-redb pass: the error was incorrectly classified as `Store(ValueCeilingExceeded)` (`review-second-read-red.log:14`). Restoring it returned both legs to green.

Final independent checks passed: all 802 core tests, all 30 trait tests, formatting, whitespace validation, typos, documentation lint, the DST statics scanner and 11 conformance vectors. The 16 segmented-record tests are included in the core run. Both temporary mutations were reversed; `git apply --reverse --check ../patch.diff` succeeded, and no stash remains. All source citations refer to the supplied `target/`; no stale-target caveat applies.

**Frozen gate evidence has the following limits.** The instance-root wrappers were not invoked from another checkout. Their captured logs supplement the direct target reruns; they are not represented as independent reruns of the full host pipeline.

| Gate | Disposition | Evidence |
|------|-------------|----------|
| C4-ci | PASS | Full captured CI ends with all checks passed; its test summaries contain 3,464 passes, zero failures and 16 ignored tests (`gate-logs/C4-ci.log:6183`). |
| C4-verify | PASS | Frozen result: UNVERIFIABLE. The automatic full-reversion red leg cannot compile after removing the new API; it establishes no behavioral red. The independent type-retaining red above supplies that evidence (`gate-logs/C4-verify.log:16`, `review-red.log:185`). |
| C4-diff-cov | PASS | Captured coverage is 304/313 instrumentable changed lines, 97.1%; 514 changed lines are unscored. This is coverage evidence, not proof of complete behavior (`gate-logs/C4-diff-cov.log:152`). |
| C5-mutants | FAIL | The two survivors were reproduced and form the single C5 test-gap finding above. The original sweep stopped at its 1,800-second budget after 23 of 98 mutants; no verdict is claimed for the remainder (`gate-logs/C5-mutants.log:39`). |
| T4-batch-review | PASS | Three captured review passes report no findings; the log does not establish a prior-art search (`gate-logs/T4-batch-review.log:10`). |
| T4-contribution | N/A | Contribution artifacts are absent by design at Check; their substantive audit is deferred to the mandatory publish rerun, with nothing for a human to clear here (`gate-logs/T4-contribution.log:10`). |
| host-tikv | PASS | The log shows completed clippy/type-check runs for the TiKV crate and server feature selection; it does not claim live-cluster testing (`gate-logs/host-tikv.log:114`, `gate-logs/host-tikv.log:213`). |

**Human clearance concerns history and intended delivery.** The local prior-art investigation returned only the synthetic base for existing affected paths and no history for new files; no configured remote or frozen closed/rejected-work evidence fills that gap (`review-history.log:2`, `review-history.log:42`). Separately, the refusing wrapper can exhibit the failure and is the brief's intended consumer test seam; it is not evidence that real backends already enforce the ceiling. The brief declares no external dependencies, and compilation used the actual Rust toolchain. The authorized deferrals remain settled; sign-off should confirm their follow-up ordering rather than expand this patch.

<!-- pdca:leaf-complete -->

### Advisory — adversary

# Adversarial review: issue 1280

**Verdict: I tried to refute the fix and could not.** The red→green evidence is real, and I found no input that breaks a converted reader. One item needs a human: the scope of the follow-up issue. Nothing here needs another build round.

## Needs a human

- NEEDS-HUMAN [human] — The sign-off's list for the follow-up issue (`abort.rs:547`, `expire.rs:344`, `complete.rs:1420`, `commit.rs:834`, `:855`, and the `wyrd-server` reads) is missing two things. Neither has any effect until a store raises the error, so both can wait for that issue, but it should name them because it must land before #1282. `build-notes.md` is withheld from me, so it may already list them.
  - **Settle's slot read, `crates/core/src/multipart/commit.rs:1051`.** Failing case, run on both stores: a first part commit lands but is reported unknown, and `slot:<id>:000000` is oversized when settle reads it. Plain redb keeps the doubt with `Stop::Record(MalformedRecordValue { namespace: "slot:" })`; the refusing store keeps it with `Stop::Store(ValueCeilingExceeded)`. So one damaged row is reported as a store fault. The upload stops either way and `may_still_commit` is the same. From reading only, `:1313` (the compensation settle) has the same shape.
  - **Two server doc comments that are false for a refused counter.** `crates/server/src/lib.rs:222-227` says recovery over a counter it cannot read continues, "still seeding the allocator above every inode id". `crates/server/src/cli/store.rs:86-88` says "an unreadable counter is replaced". `leave_refused` (`crates/core/src/inode_alloc.rs:426`) does neither. The patch corrected this wording in core; the round was limited to files already touched, so these were left. `docs/design/architecture/m4-first-deployment-blueprint.md:240-246` also does not mention that a refused counter fails every allocation.

## Attempted, not refuted

- **The hand-captured red (C4-verify is UNVERIFIABLE).** I rebuilt it: the `wyrd-traits` type, the constant and the test, with all other `crates/core/src` edits reverted. 21 of the 23 refusing-store cases fail and all 23 plain-redb cases pass. With the patch, 46 of 46 pass. Every case for criteria (a) to (d) is among the 21.
- **Two refusing-store cases are not red evidence.** `crates/core/tests/oversized_value_readers.rs:801` (a name that still binds the oversized root) and `:945` (the allocation) pass without the reader edits, because the old `?` already returned the store's error. They pin required behaviour and should not be counted as red→green. The allocation case does have teeth: an allocator that writes over a refused counter without its compare-and-set fails it.
- **Whether the tests notice each edit.** I made 37 single changes to the patched code, mostly reverting one converted read at a time, and ran the core unit tests and the new test file. 35 were caught. The two that survived:
  - `crates/core/src/metadata/resolve.rs:300`: using the constant instead of the store's reported ceiling. The two are equal by design, so no test can tell them apart.
  - `crates/core/src/multipart/commit.rs:1033`: treating a refused `part:` value as unchanged on a replacing commit. No test covers that value with the slot still held. I ran that case and the shipped code is right: both stores report the damaged `part:` record. An optional test, not worth a round.
- **The five sign-off items.**
  - Counter: `seed_floor` returns `Ok` and leaves a refused counter alone on both the loop read and the give-up re-read (`crates/core/src/inode_alloc.rs:391`, `:408`). Letting either error escape fails a test. `allocate` returns the store's error and writes nothing (`:224`).
  - Bucket records: unchanged, as decided.
  - The 900 marks are now an exact key and value set (`oversized_value_readers.rs:1015`).
  - The second part read (`commit.rs:1061`) goes red when reverted.
  - `Debug` prints no stored value (`crates/traits/src/lib.rs`, `value_ceiling_tests`).
- **Check order in `read_group_range`.** An oversized row whose key is malformed, or whose index the root does not claim, gives `SegmentKeyMalformed` or `SegmentUnknown` on both stores, never the ceiling fault.
- **Merging and paging** (`crates/core/src/metadata/stored_value.rs:127`). Dropping the cursor, breaking the merge order, or ignoring which key was refused each fails a test.
- **Unconverted readers in `wyrd-core`.** I read the remaining `get`, `scan` and `scan_page` calls looking for one that carries on past undecodable bytes today but would stop healthy work on a refusal. I found none; the differences are in how a stop is classified.

## Not checked

- I did not re-run `cargo xtask ci`, the TiKV clippy gate or the T4 review; for those I relied on the recorded results. The mutation gate (C5) is still pending, and my 37 changes do not replace it.

<!-- pdca:leaf-complete -->

### Advisory — code-review

No findings on either advisory lens: no introduced correctness bugs or actionable reuse, simplification, or efficiency issues identified within this diff.

Reviewed the merged-row adapter and page checks (`crates/core/src/metadata/stored_value.rs:127`, `crates/core/src/metadata/paging.rs:39`), resolver confirmation (`crates/core/src/metadata/resolve.rs:967`), counter recovery (`crates/core/src/inode_alloc.rs:390`), and multipart settlement (`crates/core/src/multipart/commit.rs:1029`). The regression tests check the exact orphan-mark set (`crates/core/tests/oversized_value_readers.rs:1015`) and the first-upload settlement's second part read (`crates/core/tests/oversized_value_readers.rs:1153`). Citations were verified against `$PDCA_TARGET`.

Validation used the frozen gate evidence; no builds were rerun. CI passed, all 46 reader tests passed, and diff coverage was 97.1%. The automated red leg was unverifiable because the reverted source lacks the new error type, as anticipated by the brief. This report is advisory and does not gate acceptance.

<!-- pdca:leaf-complete -->

### Advisory — security-review

Assets: metadata/namespace, commit integrity, lease/retirement state, fragment safety, and audit output; boundaries: gateway↔metadata and metadata↔custodian (§14.1–§14.2).

No security findings: no weakened defence or adverse security effect identified in this diff.

- Refused values retain their protective meaning: occupied IDs remain occupied, allocation fails on a refused counter, and a refused bucket fence still blocks writes (`crates/core/src/inode_alloc.rs:224`, `crates/core/src/inode_alloc.rs:329`, `crates/core/src/metadata.rs:250`). Name-addressed reads retain confirmation and bounded restart logic (`crates/core/src/metadata/resolve.rs:970`, `crates/core/src/metadata/resolve.rs:995`). Relevant catalog entries: §14.5 “A name’s id issued again…” and “A write racing a bucket’s deletion”.
- Unreadable leases are skipped, refused roots remain typed failures, and unreadable retirement gates do not authorize obligation routing (`crates/core/src/write.rs:927`, `crates/core/src/metadata/resolve.rs:319`, `crates/core/src/metadata/retirement.rs:205`). A refused first-upload proof preserves an unknown commit outcome (`crates/core/src/multipart/commit.rs:1061`). These preserve §14.5 Premature GC and Torn write / half-commit mitigations; ADR-0011, ADR-0015 and ADR-0045.
- Merged pages remain subject to bounds, prefix, ordering and cursor checks (`crates/core/src/metadata/paging.rs:39`). Error formatting omits stored values and escapes keys (`crates/traits/src/lib.rs:372`, `crates/traits/src/lib.rs:394`), consistent with §14.4 denial-of-service and information-disclosure concerns. No dependencies, features, build scripts, CI actions, transport or authorization mechanisms change.

For §14.6–§14.7, source review confirmed the added refusal tests and existing abuse-case assertions remain substantive, including exact orphan marks (`crates/core/tests/oversized_value_readers.rs:1015`) and preservation of fragments under an incomplete reference set (`crates/custodian/tests/gc.rs:975`). Frozen C4 evidence records all 46 new reader tests and the relevant existing suites passing. The automated red leg is unverifiable because the new API is absent from the base, as anticipated in the brief. No builds or tests were run for this review. Shipped stores do not yet emit the new error (`crates/traits/src/lib.rs:350`); no threat-model update is required by this diff.
<!-- pdca:leaf-complete -->

### Finding triage — shadow mode, does not route (docs/finding-triage.md)

**Would:** rebuild — 1 IMPL P0-P2 finding\(s\); 2 HUMAN finding\(s\) held for the handover.  
**Today's rule (auto-iterate, as `pdca flow` applies it) decides:** stop-for-human.  
**Success criterion met (model's view):** yes.

| Type | Prio | Finding | Where | Source |
|---|---|---|---|---|
| IMPL | P2 | The two new counter-read refusal guards in inode\_alloc.rs are untested: making either guard unconditional leaves all 802 core tests green, and the audit then reports an unknown outcome as a confirmed peer replacement. | crates/core/src/inode\_alloc.rs:540 | reviewer \(C5 Causal adequacy\) + C5-mutants gate \(2 missed\) |
| IMPL | P3 | The follow-up issue's scope should also name settle's slot read \(commit.rs:1051, likely :1313\) being reported as a store fault, and the server doc comments that are false for a refused counter \(server lib.rs:222-227, cli/store.rs:86-88, blueprint :240-246\). | crates/core/src/multipart/commit.rs:1051 | adversary advisory |
| IMPL | P3 | There is no test for a refused part: value on a replacing commit while the slot is still held; that mutant survived even though the shipped code is correct. | crates/core/src/multipart/commit.rs:1033 | adversary advisory |
| IMPL | P3 | C4 per-fix red-&gt;green is unverifiable because the automatic red leg cannot compile without the net-new error type. | — | C4-verify gate |
| HUMAN | P3 | The reviewer could not establish the prior-art disposition for the 18 affected paths, because the target has only a synthetic base and no remotes. | review-history.log:42 | reviewer \(T4 Contribution\) |
| HUMAN | P3 | The size backstop fired: the patch touches 16 production files against a threshold of 15. | — | size backstop |

Proposed follow-up issues (IMPL P3):

* Before #1282: classify refused multipart settle reads and correct counter docs in wyrd-server and the m4 blueprint
* Add test: refused part record on a replacing multipart commit with the slot held
* C4-verify: support a type-retaining red leg for patches that add a new public type

Notes: Gating gates pass: xtask ci, T4 batch review and TiKV are green. The reviewer and the adversary both reproduced a genuine red \(21 refusing-store failures with the type kept and the reader edits removed\), and all 46 tests pass with the patch, covering \(a\)-\(d\) on both stores. All five carry-forward items are verified. The mutants gate stopped at its time budget after 23 of 98 mutants; no verdict exists for the other 75, and the two survivors are the C5 finding above. build-notes already lists commit.rs:1053 and cli/store.rs:86-90 for the follow-up; the server lib.rs:222-227 comment is not listed. The Validation row asks the human to accept consumer-side preparation as this child's deliverable and to confirm the follow-up lands before #1282. The C5 test gap is the only item that would trigger a rebuild, and it is small; given the size backstop, the human may prefer to accept with it as a follow-up.

## 6. NEEDS-HUMAN — items the human must clear before sign-off
- [ ] C5 Causal adequacy — Add negative counter-read audit tests — making either refusal guard unconditional survives all 802 core tests while allowing an unknown outcome to be reported as confirmed peer replacement (`target/crates/core/src/inode_alloc.rs:540`, `target/crates/core/src/inode_alloc.rs:594`, `review-mutant-read.log:1`, `review-mutant-settle.log:1`).
- [ ] T4 Contribution — Supply the affected-path prior-art disposition — all 18 paths were investigated, but the supplied target has only a synthetic base and no remotes, and the frozen logs do not establish merged or closed/rejected history (`review-history.log:1`, `review-history.log:42`).
- [ ] Validation — fitness-to-purpose — Accept consumer-side preparation as this child's deliverable and confirm the deferred work's ordering before #1282 — shipped stores do not yet raise this error, and the remaining reader classifications are explicitly outside this round (`brief.md:28`, `brief.md:127`).
- [ ] The sign-off's list for the follow-up issue (`abort.rs:547`, `expire.rs:344`, `complete.rs:1420`, `commit.rs:834`, `:855`, and the `wyrd-server` reads) is missing two things. Neither has any effect until a store raises the error, so both can wait for that issue, but it should name them because it must land before #1282. `build-notes.md` is withheld from me, so it may already list them.
- [ ] C4 per-fix red->green: this patch's test red pre-fix, green post-fix unverifiable —                why this slice has no isolable red (the cargo output is above).
- [ ] size backstop — this slice is behaving oversized: patch touches 16 production file(s), 2 test file(s) (threshold 15 production files). Recommend answering `iterate-plan` at sign-off and authoring the split in the re-plan (`pdca split`), rather than `iterate-do`: a slice that is too big yields implementation-shaped findings every round, and splitting authors briefs, which is Plan's beat.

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
- Iteration delta (if iterating): Keep the round 2 patch as it is. #1282 is scheduled in this run, so what it needs must land here, not in a follow-up issue. This overrides the brief's wyrd-core-only scope and round 1's deferral, for this list only. 1. crates/core/tests/oversized_value_readers.rs must pass unchanged when redb itself refuses oversized values (#1282 criterion c). Today the plain-redb leg hardcodes REFUSES = false (:83), and rows() (:281) unwraps a redb scan. Find out at run time whether the store refuses, and inspect rows without failing on a refused one. Do not weaken any assertion. Prove it with a temporary redb that refuses in get, scan and scan_page; paste the result in build-notes.md and leave that change out of the patch. 2. wyrd-server presence-only reads: a refused row is a row that exists. crates/server/src/lib.rs:527, :1199, :1234, :1285; multipart.rs:821; container_delete.rs:158, :207. At container_delete.rs:296 a refused fence is not this delete's fence. Expose one small public helper from wyrd-core; do not copy the downcast. Test on a refusing store. container_delete.rs:129 needs exact bytes and keeps failing closed. 3. Multipart: a refused value takes the damaged or present branch. abort.rs:547, expire.rs:344, complete.rs:1420 (FenceState::Gone, not Unknown), commit.rs:834, :855, :1051, :1313. Include gone_in_doubt's slot read. Two-store test for each. 4. Correct the text on a refused counter: crates/server/src/lib.rs:222-227, crates/server/src/cli/store.rs:86-90, docs/design/architecture/m4-first-deployment-blueprint.md:238-246. 5. Test the guards at inode_alloc.rs:540 and :594: with a torn value held, a generic store error and a refusal naming another key must each escape, leave the counter unchanged, and be audited once as outcome-unknown. Each test must go red when its guard is always true. Unchanged: the human decisions on allocate, BucketPin and rename. Out of scope: reads that stop either way and differ only in Stop::Record against Stop::Store. Do not convert others; if one would break #1282, list it in build-notes.md as NEEDS-HUMAN.
- By / date: Eduard Ralph / 2026-12-23

## 10. Act candidates (hints for the next Act review)
- (empty is the common case)
