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
- C4 diff coverage: changed lines executed by the patch's tests: pass — diff coverage 97.4% — 565 of 580 instrumentable changed lines executed (floor 80%); 580 of 1303 changed lines were instr
- C5 surviving mutants on the bundle diff (cargo mutants --in-diff): pending — deferred to the settled round (rounds = "settled")

## 4. Conformance (Check — stack)
- T1 Structure: none — (no gate configured)
- T2 Shape: none — (no gate configured)
- T3 Runtime: none — (no gate configured)
- T4 batched multi-pass rubric review (3x codex, union, triaged): fail — review-branch: 2 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_1280/review-
- T4 contribution artifacts complete (user-impact opener + tracker id in both): deferred — pr-description.md not drafted yet — the substantive T4 audit of the contribution artifacts runs at publish
- T4 tikv feature compiles (crate + server selection arms): pass —     Finished `dev` profile [unoptimized + debuginfo] target(s) in 14.90s
- T5 Judgment: none — reviewer + human sign-off
- T5 judgment: → see §5.

## 5. Advisory review (artifact-only, decorrelated)
Reviewer ran without build-notes.md. Summary:

Review of #1280’s typed oversized-value handling: two multipart outcome defects remain, although the supplied 62-test suite passes.

| Item | Verdict | Basis |
|------|---------|-------|
| C1 Spec | PASS | The latest carry-forward resolves scope and exception policy: server presence reads are included, while counter allocation and exact-byte bucket reads remain fail-closed; brief.md:135, brief.md:138, brief.md:143. |
| C2 Reproduction (red pre-fix) | PASS | Retaining the new error type makes the discriminator executable: reverting the reader changes yields 28 failures, all on the refusing-store leg, and 34 passes; reviewer-red.log:251. |
| C3 Change | PASS | The diff stays within the revised reader/error/documentation scope; backend enforcement and custodian changes remain separate, as authorized by brief.md:135 and reflected in crates/traits/src/lib.rs:350. |
| C4 Verification (red→green) | PASS | Independent type-retained red→green is 28 failures to 62 passes; frozen full CI succeeds, while the local full run encounters missing snapshot Git metadata, not a patch defect; reviewer-red.log:251, reviewer-green.log:75, gate-logs/C4-ci.log:6207, reviewer-ci.log:4910. |
| C5 Causal adequacy | NEEDS-HUMAN [impl] | Fix F1 and F2: refused session reads still bypass outcome settlement, producing different correctness answers from undecodable bytes; crates/core/src/multipart/commit.rs:1052, crates/core/src/multipart/abort.rs:544, reviewer-regressions.log:25. |
| T1 Structure | PASS | Backend independence holds through the trait-owned error and shared core boundary; server checks identify the exact refused key without duplicating downcasts; crates/traits/src/lib.rs:356, crates/core/src/metadata/stored_value.rs:118, crates/server/src/lib.rs:1578. |
| T2 Shape | PASS | Refused rows retain page slots/order/cursors, error formatting excludes stored values, and retirement assertions require the exact mark set; crates/core/src/metadata/stored_value.rs:304, crates/traits/src/lib.rs:372, crates/core/tests/oversized_value_readers.rs:1244. |
| T3 Runtime | FAIL | Two executable counterexamples return premature InDoubt or retain may_still_commit after session replacement; corresponding plain-redb executions pass; crates/core/src/multipart/commit.rs:1052, crates/core/src/multipart/abort.rs:610, reviewer-regressions.log:9, reviewer-regressions.log:15. |
| T4 Contribution | NEEDS-HUMAN | Confirm prior-art review by affected path across merged history and closed/rejected work — the artifact-only snapshot has one synthetic commit, no remote, and no supplied evidence of that search; reviewer-history.log:1. |
| T5 Judgment | PASS | The accepted counter and bucket exceptions remain intact, and no production capability probe masks a load-time cause; the backend-behavior probe is test-only and explicitly requested; brief.md:137, brief.md:143, crates/core/tests/oversized_value_readers.rs:93, crates/core/src/inode_alloc.rs:57. |
| Validation — fitness-to-purpose | NEEDS-HUMAN | Decide readiness of this preparatory slice after F1/F2 are corrected — shipped adapters do not yet emit the error, so reader tests cannot establish deployed-backend behavior or completion of #1282; crates/traits/src/lib.rs:350, brief.md:137. |

This review is advisory. Source citations resolve under `$PDCA_TARGET`; evidence-file citations resolve in the review directory.

1. **F1 — Preserve the later commit proof after a refused first session read (P2).** After a replacement UploadPart commits with an unknown outcome, let its session temporarily become oversized and restore the original session immediately after the first settling session read. The slot is gone and the final session read can prove the commit. Plain redb reaches that proof and returns `Committed`; the refusing store exits at `Doubt::read` with `InDoubt(Stop::Store(ValueCeilingExceeded))`. This changes the operation’s answer, beyond the classification-only differences excluded by the brief. Handle this row-level refusal through the first read’s damage judgment so the subsequent proof still runs, and retain a regression for both stores. Grounding: `crates/core/src/multipart/commit.rs:1052`, `crates/core/src/multipart/commit.rs:1089`; execution: `reviewer-regressions.log:14`.

2. **F2 — Settle an earlier unknown Abort when a later conflict finds an oversized session (P2).** Return `CommitUnknownResult { may_still_commit: true }` from the first fence attempt without applying it; let the next attempt conflict after the session is replaced by oversized bytes. Plain redb passes the changed bytes through `Lost::Moved` and clears the held doubt. The refusing store propagates the error from `lost`, bypasses settlement, and still reports `InDoubt` with `may_still_commit: true`. Preserve the exact-key refusal evidence across this conflict path and test the unknown-then-conflict sequence. Grounding: `crates/core/src/multipart/abort.rs:536`, `crates/core/src/multipart/abort.rs:610`, `crates/core/src/multipart/abort.rs:671`; execution: `reviewer-regressions.log:8`.

Both findings independently reproduce the two entries in `gate-logs/T4-batch-review.log:13`. The four additional tests produce two plain-redb passes and two refusing-store failures (`reviewer-regressions.log:25`). Their source is retained in `reviewer-regressions.rs`; it was temporarily appended to the supplied integration test and run with `cargo test --offline --locked -p wyrd-core --test oversized_value_readers reviewer_ -- --nocapture`. The supplied test file was restored afterward. No production fix was made.

The independently established red is behavioral, not a compilation failure. I stashed the patch, restored only the trait error/type addition and the supplied test, ran the 62 tests, and restored the full patch before the green run. The frozen verifier’s missing-symbol red remains accurately recorded as `unverifiable` (`gate-logs/C4-verify.log:16`); the independent run supplies the isolable red that it lacked.

The local full-CI caveat is the disposable snapshot’s missing `.github/advisory-db` gitlink: `git ls-files --stage -- .github/advisory-db` returns no entry, matching `reviewer-ci.log:4910`. This is not a changed-source defect. The frozen CI log records the actual pinned database and successful dependency audits (`gate-logs/C4-ci.log:5454`, `gate-logs/C4-ci.log:5477`, `gate-logs/C4-ci.log:5499`).

The frozen diff-coverage evidence is **97.4% of 580 instrumentable changed lines**, with 723 changed lines unscored (`gate-logs/C4-diff-cov.log:1278`, `gate-logs/C4-diff-cov.log:1306`); that metric does not cover the missing interleavings above. The instance-scoped coverage and batch-review wrappers are absent from this artifact-only target, so their captured logs supply their evidence. TiKV compilation also passes independently for both the backend and server feature selections (`reviewer-host-tikv.log:108`, `reviewer-host-tikv.log:211`), agreeing with `gate-logs/host-tikv.log:213`. The full mutation sweep is **pending for the settled round**, with no result credited here (`check-gates.json:69`).

**T4-contribution: N/A.** Contribution artifacts are intentionally drafted after Check; the substantive check must rerun at publish (`gate-logs/T4-contribution.log:10`). This deferred row creates no human-clearance item.

The carry-forward test requirements were independently checked:

- Making either counter guard unconditional causes both store legs to fail on the required audit outcome (`reviewer-counter-guard-1.log:32`, `reviewer-counter-guard-2.log:32`).
- Reverting the second first-upload part read to the raw read produces one refusing-store failure while plain redb passes (`reviewer-first-part-read.log:22`).
- Temporarily making redb itself refuse oversized values in `get`, `scan`, and `scan_page` leaves the supplied test file unchanged and passes all 62 tests (`reviewer-redb-refusing.log:71`). This is a compatibility experiment, not evidence that the future production backend implementation has shipped. Restoring redb and all other experiments returns the unchanged suite to 62 passes (`reviewer-restored-green.log:71`). The reproducible experiment script is `reviewer-audit-checks.py`.

The local full CI run finished with exactly two failed checks, both caused by the absent advisory-db gitlink (`reviewer-ci.log:5636`); the workspace test command stopped at that metadata-dependent test, so later workspace test targets were not independently exercised by that command. Formatting, docs lint/render, workspace clippy/build, the tests preceding that failure, conformance, statics/dependency-direction guards, and the separately continued DST suite succeeded; the lengthy custodian simulation finished with 66 passes and one ignored test (`reviewer-ci.log:5552`). The frozen full CI remains the evidence for the dependency audits and complete original-worktree run.

All 25 destination file hashes match `patch.diff`, and `git diff --check` passes (`reviewer-integrity.log:26`). No review experiment remains in target source; the harness-owned evidence files remain in this review directory.

<!-- pdca:leaf-complete -->

### Advisory — adversary

# Adversarial review: issue 1280

**Result.** The red→green evidence holds. The fix is refuted on two multipart paths, where an oversized session record still gives a different answer from an unreadable one. One branch group the patch adds has no test. Everything below was run in scratch copies, on the test file's own two stores, except where noted.

## Refuted

- NEEDS-HUMAN [human] — `crates/core/src/multipart/abort.rs:536`: an Abort still reports a doubt that its own read has settled. **Failing case:** round 1's fence answers `CommitUnknownResult { may_still_commit: true }` and does not land; the session then turns oversized; round 2's fence answers `Conflict`. `lost_any` reads the session with a plain `get`, so the refusal ends the Abort as `InDoubt { may_still_commit: true, cause: Store }`. Plain redb with the same rows gives `Stopped { cause: Record("mpu:") }`. This is more than `Stop::Record` against `Stop::Store`: `InDoubt` is classed `Indeterminate` and logged as "left a fence in doubt", although the fence can no longer land. The patch fixes the same read 19 lines below (`:555`), and its test drives only that arm: `gate-logs/C4-diff-cov.log` lists `abort.rs:537` and `:539` as not executed. Your round 2 list did not name this read and said not to convert others, so this is your scope call. **Decision:** add this read to the list, or accept that #1282 ships the wrong answer. Fix tried: map the refusal to `StoredValue::Refused` in that `Err` arm. Both stores then agree, no public type changes, and the existing `wyrd-core` tests pass.

- NEEDS-HUMAN [human] — `crates/core/src/multipart/commit.rs:1052`: the first session read of a settling lap still uses `Doubt::read`, so a refusal ends the lap before the reads that would settle it. **Failing case 1:** a first upload's commit lands with an unknown outcome, and the session is oversized at this read and repaired before the lap's last read. Plain redb answers `Committed`; the refusing store answers `InDoubt`, so the client gets a 500 for a part that landed. **Failing case 2:** the commit lands between the lap's first part read and this read, and the session stays oversized. Plain redb reports `may_still_commit: false`; the refusing store reports `true`. Both windows are narrow. Your list named the slot read next to this one, not this one, so it is the same decision as the item above. Fix tried: `read_value` here, with a refusal passed to `seen_session` as damage. Both cases then match plain redb, and the existing `wyrd-core` tests pass.

- NEEDS-HUMAN [impl] — `crates/core/src/metadata/resolve.rs:785`, `:970` and `crates/core/src/multipart/commit.rs:1037`: three conditions this patch adds can be made always true, and the full `wyrd-core`, `wyrd-server` and `wyrd-custodian` suites still pass. None is an equivalent change. (1) With either `refusal_of(..).is_some()` guard always true, a root read that fails with "the store is down" while the name moves is answered `Moved` (`:785`) or served as a normal read (`:970`), instead of returning the store's error. This is the guard check round 2 asked for in `inode_alloc.rs`. (2) With `found.is(prior)` always true, a re-upload in doubt over a damaged prior part reports `OutcomeUnknown` instead of the damaged `part:` record. Add one two-store case for each. Cases I wrote pass on the patch and fail on the mutants.

The first two items are the same two reads the gating T4 row reports as blocking. Its findings are real, not noise.

## Attempted and could not refute

- **Red leg.** `C4-verify` is UNVERIFIABLE because the test does not compile without the new type, as the brief expects. I ran it by hand, keeping `wyrd-traits` and the test and restoring the old `crates/core/src`: 28 of 31 cases fail on the refusing store, and all 31 pass on plain redb. The three that pass on both are a refused root under a name that still holds, `allocate` failing closed, and the generic counter-read error. In all three the old code already returned the store's error.
- **Test unchanged when redb itself refuses** (round 2, item 1). I patched `crates/metadata-redb/src/lib.rs` to refuse in `get`, `scan` and `scan_page`. `crates/core/tests/oversized_value_readers.rs` passes 62 of 62 with no edit.
- **Converted readers are each pinned.** I put the plain read back at all 35 converted call sites in `crates/core/src`, one at a time, and each turned the new test file red. The five server presence reads and `container_delete.rs:158` also go red when reverted.
- **Guards that match on the key.** Making `inode_alloc.rs:540`, `:594`, `crates/server/src/lib.rs:1582`, and `container_delete.rs:213` and `:311` always true turns a test red each time.
- **Page contract over refused rows** (`crates/core/src/metadata/stored_value.rs:158`). By reading the merge and the patch's page-boundary test, I found no refused row that is skipped, repeated or lost. I did not write a case of my own here.

## Notes, no action needed for this patch

- `crates/core/src/multipart/commit.rs:964`: `Doubt::owns` also uses the plain read. An oversized obligation gives `InDoubt { cause: Store }` where unreadable bytes give `ObligationKeyTaken`. Both stop in doubt with the same flag, so only the named cause differs.
- `crates/core/src/metadata/placement_move.rs:31`: this existing test helper unwraps a whole-store `scan`, so `a_segment_row_over_the_ceiling_is_never_decoded_nor_rewritten` panics once redb refuses. It was the only failure in the `wyrd-core`, `wyrd-server` and `wyrd-custodian` suites on my refusing redb. #1282 has to change the helper; the production code there is correct.

<!-- pdca:leaf-complete -->

### Advisory — code-review

- NEEDS-HUMAN [impl] — `crates/core/src/multipart/commit.rs:1052`: The first session read in `settle` still uses `Doubt::read`, so `ValueCeilingExceeded` immediately returns `InDoubt`. Returned undecodable bytes instead pass through `seen_session` without ending the lap. If a landed commit's session is temporarily oversized and repaired before the final session read, plain redb can prove `Committed` from the missing slot and restored session, while the refusing store exits before that proof. Handle this read through the stored-value adapter, preserving the existing deferred judgment, and add a two-store regression for this interleaving.

- NEEDS-HUMAN [impl] — `crates/core/src/multipart/abort.rs:537`: The retry-conflict path cannot carry a refused session into the new `Doubt::settle` handling: `lost_any` calls `lost`, whose session reads at `crates/core/src/multipart/abort.rs:610` and `crates/core/src/multipart/abort.rs:618` propagate the refusal. After an earlier `CommitUnknownResult { may_still_commit: true }`, a retry that conflicts with an oversized session therefore returns `InDoubt` with the flag retained; the same unreadable bytes on plain redb reach `Lost::Moved`, clear the held doubt, and return `Stopped`. Route a refusal naming the session through the same settlement and add an unknown-outcome → unchanged read → retry-conflict regression on both stores.

No additional reuse, simplification, or efficiency findings. Findings were checked against the read-only target and frozen gate evidence; tests were not rerun.

<!-- pdca:leaf-complete -->

### Advisory — security-review

Assets: metadata/namespace, commit authority, lease/fence state, fragment lifetime and audit output; boundaries: gateway (L1) ↔ namespace/metadata (L2/L4), maintenance/GC ↔ metadata.

No security findings. No adverse security effect or threat-model update required by this diff was identified.

- Refused values remain occupied or unreadable: `crates/core/src/inode_alloc.rs:327`, `crates/core/src/write.rs:927`, `crates/server/src/container_delete.rs:210`. Retirement still preserves every fragment's grace mark, asserted by the exact-set regression at `crates/core/tests/oversized_value_readers.rs:1244` (§14.5 Premature GC; §14.5 A write racing a bucket's deletion; §§14.6–14.7).
- Named reads retain binding confirmation and restart on changed records; a refused root cannot produce a successful answer (`crates/core/src/metadata/resolve.rs:970`, `crates/core/src/metadata/resolve.rs:996`). The new refusal/rebinding cases complement the existing isolation tests (§14.5 A name's id issued again; §14.7).
- The new error's formatting omits stored values (`crates/traits/src/lib.rs:372`), with a sentinel regression at `crates/traits/src/lib.rs:2318` (§14.4 Information disclosure). No dependency, build-script, CI-action, TLS or credential-handling changes appear in the diff.

Reading review only; no builds or tests run. Frozen C4 evidence reports the oversized-value, name-binding, bucket-delete and restore-gate tests passing. The separate T4 correctness findings retain uncertainty rather than weaken a defence; this advisory does not override them or gate acceptance.
<!-- pdca:leaf-complete -->

### Finding triage — shadow mode, does not route (docs/finding-triage.md)

**Would:** rebuild — 1 IMPL P0-P2 finding\(s\); gating gate red: T4 batched multi-pass rubric review \(3x codex, union, triaged\); 4 HUMAN finding\(s\) held for the handover.  
**Today's rule (auto-iterate, as `pdca flow` applies it) decides:** stop-for-human.  
**Success criterion met (model's view):** yes.

| Type | Prio | Finding | Where | Source |
|---|---|---|---|---|
| HUMAN | P1 | The first session read in \`settle\` still uses \`Doubt::read\`, so a refused \(oversized\) session ends the lap as \`InDoubt\` before the later slot and session reads can prove a landed commit, where plain redb answers \`Committed\` or \`may\_still\_commit: false\`. | crates/core/src/multipart/commit.rs:1052 | T4 batched multi-pass rubric review \(gating\); reviewer C5/T3 F1; advisory adversary; advisory code-review |
| HUMAN | P1 | On the Abort retry-conflict path, \`lost\_any\`/\`lost\` read the session with a plain \`get\`, so a refused session after an earlier \`CommitUnknownResult \{ may\_still\_commit: true \}\` ends as \`InDoubt\` with the flag kept, where plain redb settles to \`Stopped \{ Record \}\`. | crates/core/src/multipart/abort.rs:536 | T4 batched multi-pass rubric review \(gating\); reviewer C5/T3 F2; advisory adversary; advisory code-review |
| IMPL | P2 | Three guards the patch adds can be made always true while every suite still passes: the \`refusal\_of\(..\).is\_some\(\)\` guards in the named reads and \`found.is\(prior\)\` in the re-upload settle. | crates/core/src/metadata/resolve.rs:785 | advisory adversary |
| HUMAN | P2 | The size backstop fired: the patch touches 23 production files against a threshold of 15, and recommends \`iterate-plan\` and a split. | — | size backstop |
| IMPL | P3 | C4 per-fix red-&gt;green is unverifiable because the red leg cannot compile without the net-new type. | — | C4 per-fix red-&gt;green \(C4-verify\) |
| IMPL | P3 | Two existing tests go red once redb itself refuses oversized values: the \`placement\_move.rs\` \`snapshot\` helper unwraps a whole-store scan, and \`redb\_v4\_compat\` stores 300,000-byte values. | crates/metadata-redb/tests/redb\_v4\_compat.rs:145 | build-notes NEEDS-HUMAN; advisory adversary note |
| HUMAN | P3 | The reviewer could not confirm a prior-art search across merged history and closed or rejected work, because the snapshot has one synthetic commit and no remote. | — | reviewer T4 Contribution |

Proposed follow-up issues (IMPL P3):

* C4-verify: support a type-retained red leg for slices that add a net-new type
* 1282: fix placement\_move snapshot helper and redb\_v4\_compat oversized dataset for refusing redb

Notes: The gating T4 batch-review gate is red only because of the commit.rs:1052 and abort.rs:536 items. They stay blocking until fixed or recorded-rejected, so the human's scope call on those two reads unblocks the round. The adversary's tried fixes \(\`read\_value\` with the refusal passed to \`seen\_session\`; mapping to \`StoredValue::Refused\` in the \`lost\_any\` Err arm\) are small, change no public type and pass existing tests; adding both to the list looks like the cheap correct choice. The brief's \(a\)-\(d\) pass on both stores, xtask ci is green, and the suite passes unchanged on a temporarily refusing redb. One client-visible change outside the listed lines: bulk DeleteObjects now proceeds per key when the bucket record is refused, and still deletes nothing. \`commit.rs:964\` \(\`Doubt::owns\`\) differs only in the named cause and was left out as in scope policy.

## 6. NEEDS-HUMAN — items the human must clear before sign-off
- [ ] C5 Causal adequacy — Fix F1 and F2: refused session reads still bypass outcome settlement, producing different correctness answers from undecodable bytes; crates/core/src/multipart/commit.rs:1052, crates/core/src/multipart/abort.rs:544, reviewer-regressions.log:25.
- [ ] T4 Contribution — Confirm prior-art review by affected path across merged history and closed/rejected work — the artifact-only snapshot has one synthetic commit, no remote, and no supplied evidence of that search; reviewer-history.log:1.
- [ ] Validation — fitness-to-purpose — Decide readiness of this preparatory slice after F1/F2 are corrected — shipped adapters do not yet emit the error, so reader tests cannot establish deployed-backend behavior or completion of #1282; crates/traits/src/lib.rs:350, brief.md:137.
- [ ] `crates/core/src/multipart/abort.rs:536`: an Abort still reports a doubt that its own read has settled. **Failing case:** round 1's fence answers `CommitUnknownResult { may_still_commit: true }` and does not land; the session then turns oversized; round 2's fence answers `Conflict`. `lost_any` reads the session with a plain `get`, so the refusal ends the Abort as `InDoubt { may_still_commit: true, cause: Store }`. Plain redb with the same rows gives `Stopped { cause: Record("mpu:") }`. This is more than `Stop::Record` against `Stop::Store`: `InDoubt` is classed `Indeterminate` and logged as "left a fence in doubt", although the fence can no longer land. The patch fixes the same read 19 lines below (`:555`), and its test drives only that arm: `gate-logs/C4-diff-cov.log` lists `abort.rs:537` and `:539` as not executed. Your round 2 list did not name this read and said not to convert others, so this is your scope call. **Decision:** add this read to the list, or accept that #1282 ships the wrong answer. Fix tried: map the refusal to `StoredValue::Refused` in that `Err` arm. Both stores then agree, no public type changes, and the existing `wyrd-core` tests pass.
- [ ] `crates/core/src/multipart/commit.rs:1052`: the first session read of a settling lap still uses `Doubt::read`, so a refusal ends the lap before the reads that would settle it. **Failing case 1:** a first upload's commit lands with an unknown outcome, and the session is oversized at this read and repaired before the lap's last read. Plain redb answers `Committed`; the refusing store answers `InDoubt`, so the client gets a 500 for a part that landed. **Failing case 2:** the commit lands between the lap's first part read and this read, and the session stays oversized. Plain redb reports `may_still_commit: false`; the refusing store reports `true`. Both windows are narrow. Your list named the slot read next to this one, not this one, so it is the same decision as the item above. Fix tried: `read_value` here, with a refusal passed to `seen_session` as damage. Both cases then match plain redb, and the existing `wyrd-core` tests pass.
- [ ] `crates/core/src/metadata/resolve.rs:785`, `:970` and `crates/core/src/multipart/commit.rs:1037`: three conditions this patch adds can be made always true, and the full `wyrd-core`, `wyrd-server` and `wyrd-custodian` suites still pass. None is an equivalent change. (1) With either `refusal_of(..).is_some()` guard always true, a root read that fails with "the store is down" while the name moves is answered `Moved` (`:785`) or served as a normal read (`:970`), instead of returning the store's error. This is the guard check round 2 asked for in `inode_alloc.rs`. (2) With `found.is(prior)` always true, a re-upload in doubt over a damaged prior part reports `OutcomeUnknown` instead of the damaged `part:` record. Add one two-store case for each. Cases I wrote pass on the patch and fail on the mutants.
- [ ] `crates/core/src/multipart/commit.rs:1052`: The first session read in `settle` still uses `Doubt::read`, so `ValueCeilingExceeded` immediately returns `InDoubt`. Returned undecodable bytes instead pass through `seen_session` without ending the lap. If a landed commit's session is temporarily oversized and repaired before the final session read, plain redb can prove `Committed` from the missing slot and restored session, while the refusing store exits before that proof. Handle this read through the stored-value adapter, preserving the existing deferred judgment, and add a two-store regression for this interleaving.
- [ ] `crates/core/src/multipart/abort.rs:537`: The retry-conflict path cannot carry a refused session into the new `Doubt::settle` handling: `lost_any` calls `lost`, whose session reads at `crates/core/src/multipart/abort.rs:610` and `crates/core/src/multipart/abort.rs:618` propagate the refusal. After an earlier `CommitUnknownResult { may_still_commit: true }`, a retry that conflicts with an oversized session therefore returns `InDoubt` with the flag retained; the same unreadable bytes on plain redb reach `Lost::Moved`, clear the held doubt, and return `Stopped`. Route a refusal naming the session through the same settlement and add an unknown-outcome → unchanged read → retry-conflict regression on both stores.
- [ ] C4 per-fix red->green: this patch's test red pre-fix, green post-fix unverifiable —                why this slice has no isolable red (the cargo output is above).
- [ ] C5 surviving mutants on the bundle diff (cargo mutants --in-diff) NEVER RAN — deferred to the settled round, which did not run on this patch; `pdca run <id>` runs it
- [ ] T4 batched multi-pass rubric review (3x codex, union, triaged) FAILED (gating) — review-branch: 2 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_1280/review-
- [ ] size backstop — this slice is behaving oversized: patch touches 23 production file(s), 2 test file(s) (threshold 15 production files). Recommend answering `iterate-plan` at sign-off and authoring the split in the re-plan (`pdca split`), rather than `iterate-do`: a slice that is too big yields implementation-shaped findings every round, and splitting authors briefs, which is Plan's beat.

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
- Iteration delta (if iterating): Keep the round 3 patch as it is; the design is right. Fix only the list below. The slice stays whole (human decision on the size warning): do not split, and do not widen the scope. 1. Abort, crates/core/src/multipart/abort.rs:536 (the `Conflict` arm that calls `lost_any`). A refusal naming the session key must settle the doubt as a damaged session does, not end the Abort as InDoubt. In that `Err` arm, map a refusal of `session_key` (`metadata::refusal_of`) to `StoredValue::Refused` and let the loop continue; every other error still ends with `Stop::Store`. `lost` and `Lost` keep their public types. Two-store test: the first fence answers CommitUnknownResult { may_still_commit: true } and does not land; the session turns oversized right after the read that follows; the second fence then conflicts. Expect AbortError::Stopped with Stop::Record on `mpu:` on both stores. Today the refusing store gives InDoubt { may_still_commit: true }. 2. Part commit, crates/core/src/multipart/commit.rs:1052 (first session read of a lap in `settle`). Read it with `read_value` and pass a refusal to `seen_session` as damage (`into_bytes("mpu:")`, then `judge_session`), so the lap goes on to its later reads. Two-store tests: (a) a first upload's commit lands with an unknown outcome, the session is oversized at this read and restored right after it: expect Committed; (b) the commit lands between the lap's first part read and this read, and the session stays oversized: expect may_still_commit: false. Both fixes were tried in a scratch copy at sign-off, with a test for item 1 and for item 2(a): red before, green after, and the wyrd-core suite passes. 3. Add a two-store test for each of three conditions that can be made always true with the wyrd-core suite still green: the `refusal_of(..).is_some()` guards at crates/core/src/metadata/resolve.rs:785 and :970 (a generic store error on the root read while the name moves must be returned, not answered `Moved` or served as a restart), and `found.is(prior)` at crates/core/src/multipart/commit.rs:1037 (a re-upload in doubt over a damaged prior part must name the damaged `part:` record, not OutcomeUnknown). Show in build-notes.md that each test goes red when its condition is always true. Unchanged: the human decisions on `allocate`, BucketPin and `rename`, and the rule that reads which stop either way and differ only in Stop::Record against Stop::Store are out of scope. Do not convert other readers; list any that would give a different answer once #1282 lands in build-notes.md as NEEDS-HUMAN.
- By / date: Eduard Ralph / 2026-12-23

## 10. Act candidates (hints for the next Act review)
- (empty is the common case)
