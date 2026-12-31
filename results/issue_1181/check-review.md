Issue #1181: make an unreadable orphan mark hold only its own fragment; independent checks support the fix, with mutation-audit, prior-art, and fitness decisions still owed.

| Item | Verdict | Basis |
|------|---------|-------|
| C1 Spec | PASS | The acceptance criteria distinguish local quarantine, healthy-fragment grace, and expired-lease progress; retained session records remain outside scope (`brief.md:11`, `brief.md:43`). |
| C2 Reproduction (red pre-fix) | PASS | Independently reverting production code reproduced the original persistent `unreadable-mark` hold for delete, overwrite, and Complete; all 17 tests failed (`reviewer-red.log:65`, `reviewer-red.log:105`). |
| C3 Change | PASS | The changes address retirement progress and its settlement/GC dependencies, update the living protocol docs, and add exactly one integration-test file that compiles against the pre-fix API (`patch.diff:588`, `patch.diff:1689`, `patch.diff:3190`, `reviewer-red.log:1`). |
| C4 Verification (red→green) | PASS | Restoring the patch passed all 17 regression tests and 323 neighboring/unit/key tests; independent scanners passed, and the frozen full-CI log reports completion (`reviewer-verification.log:350`, `reviewer-keys.log:203`, `reviewer-scanners.log:1`, `gate-logs/C4-ci.log:6762`). |
| C5 Causal adequacy | NEEDS-HUMAN | Decide whether to await the settled-round mutation audit — `C5-mutants` is pending with no frozen log and its configured wrapper is unavailable here; surviving-mutant adequacy remains unverified despite the reproduced functional fix (`check-gates.json:69`). |
| T1 Structure | PASS | Per-position protection remains in the existing settlement subsystem behind `MetadataStore`; GC and both mover paths account for the second slot, preserving dependency direction (`patch.diff:235`, `patch.diff:370`, `patch.diff:401`, `patch.diff:1237`). |
| T2 Shape | PASS | Canonical record/key handling and the existing retained-position holds remain explicit; key-format tests, formatting, spelling, and documentation checks pass (`patch.diff:1167`, `reviewer-keys.log:203`, `reviewer-scanners.log:1`). |
| T3 Runtime | PASS | The exercised cases preserve damaged bytes, enforce grace at deletion, release unrelated garbage after draining, and stay within transaction budgets; additional reads are charged and GC intent batches shrink to 125 (`patch.diff:189`, `patch.diff:730`, `reviewer-verification.log:166`, `reviewer-verification.log:350`). |
| T4 Contribution | NEEDS-HUMAN | Confirm the affected-path closed/rejected-work sweep — all 20 paths were checked through available target history, but the brief's negative tracker-search result has no inspectable closed/rejected file-list evidence in this bundle (`reviewer-prior-art.log:1`, `brief.md:74`). |
| T5 Judgment | PASS | Deterministic cases now exercise repair before/after claim and grace commits, paused GC deletion, interrupted drains, and damaged settlement records; the recorded #660 seeded-DST deferral is settled and accurately described (`patch.diff:959`, `patch.diff:1716`, `patch.diff:3221`, `reviewer-verification.log:350`). |
| Validation — fitness-to-purpose | NEEDS-HUMAN | Accept the operational contract — repaired fragments receive the drain-recorded grace, an already-authorized reclaim can precede that grace, and the spare namespace requires the documented custodian upgrade/rollback restriction (`patch.diff:1716`, `patch.diff:3208`). |

No new implementation defect was established. The original cluster-wide hold is removed in the tested scope, and the claim-before-grace protocol passes the previously missing GC-authorization ordering. This is advisory evidence, not acceptance approval.

The independent verification used real in-memory redb and the supplied production writers/`reconcile_step` test, with deterministic metadata/fragment seams for interleavings. It did not exercise a deployed cluster. The brief declares no external dependency, and the required compiler and runtime were exercised without a replacement tool. The test's seeded-DST limitation remains the tracked #660 deferral, not a new finding. A Tier-1 disk-fault or Tier-2 kill/reconstruct follow-up is warranted for operational durability observation, as the target rubric requests for custodian changes.

The verification results are reproducible from the sandbox source copy:

- Patched regression: 17 passed (`reviewer-green.log:167`). Reverting only production hunks while retaining the same test: 17 failed, including the three direct acceptance cases (`reviewer-red.log:65`, `reviewer-red.log:105`). Restoring those hunks: 17 passed again (`reviewer-verification.log:350`).
- Neighboring suites: custodian library 143, reclaim intent 9, multipart retirement marks 26, oversized readers 123, and multipart keys 22; all passed (`reviewer-verification.log:151`, `reviewer-verification.log:166`, `reviewer-verification.log:198`, `reviewer-verification.log:327`, `reviewer-keys.log:203`).
- Independent validators: `cargo fmt --all -- --check`, `typos`, docs lint, and a 102-page render/link audit all passed (`reviewer-scanners.log:1`).

The frozen gates have the following evidence boundaries. Their instance-scoped wrappers were not invoked from the target checkout; their captured output was inspected instead of treating absent wrappers as defects.

| Gate evidence | Verdict | Basis |
|---------------|---------|-------|
| C4-ci | PASS | The log includes fmt, clippy, build, workspace tests, dependency checks, conformance, statics, and DST, ending with all checks passed; this full run is frozen evidence, not an independent full-CI rerun (`gate-logs/C4-ci.log:30`, `gate-logs/C4-ci.log:6032`, `gate-logs/C4-ci.log:6762`). |
| C4-verify | PASS | The frozen run records 17 green and 17 red; the independent run confirms both outcomes and the direct hold symptom (`gate-logs/C4-verify.log:14`, `gate-logs/C4-verify.log:108`, `gate-logs/C4-verify.log:163`). |
| C4-diff-cov | PASS | The log reports 198/222 instrumentable changed lines covered, 89.2%, above 80%; 423 other changed lines are unscored, so this is not coverage of every changed line (`gate-logs/C4-diff-cov.log:1189`). |
| C5-mutants | NEEDS-HUMAN | Obtain or accept awaiting the settled-round mutation result — the manifest supplies neither an executed result nor a log for this row (`check-gates.json:69`). |
| T4-batch-review | PASS | The captured output reports three clean passes and zero blocking findings; it contains their summary, not their underlying transcripts (`gate-logs/T4-batch-review.log:10`). |
| T4-contribution | N/A | Publication artifacts are absent by design; the substantive contribution audit is owed to the mandatory publish rerun (`gate-logs/T4-contribution.log:10`). |
| host-tikv | PASS | The captured output shows actual TiKV crate and server-feature clippy compilation completing; it does not claim a live TiKV integration run (`gate-logs/host-tikv.log:2`, `gate-logs/host-tikv.log:213`). |

The supplied target differs from the frozen gate worktree. `$PDCA_TARGET` resolves to the shared worktree at commit `566c0ae`, with unrelated changes, rather than the advertised disposable patch-applied copy. Two documentation hunks do not apply there (`reviewer-target-state.log:1`, `reviewer-target-state.log:24`). This is a target-state caveat, not a patch defect or C4 failure. No target files were changed by this review. A target-HEAD archive inside this sandbox accepted all code hunks unchanged. Documentation checks used the exact preimage blobs named by the patch, read from the target's Git object store, then applied the documentation hunks. Changed-source citations therefore use `patch.diff`; target history and the target's root `AGENTS.md` supplied the standing conventions. All scratch artifacts remain inside the harness-owned review directory.

The causal review found no optional-capability probe or load-time symptom guard. The drain transfers durable protection to an independently settled position, which removes the whole-obligation hold. A position with both settlement slots unreadable still requires operator repair, as the explicit test and hold state require; that multiple-record case does not contradict the specified single-mark isolation (`patch.diff:468`, `patch.diff:989`).

<!-- pdca:leaf-complete -->
