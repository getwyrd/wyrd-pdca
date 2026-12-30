Issue #1181 should let an unreadable orphan mark hold only its own fragment; advisory outcome: one reproduced retirement/GC race still violates the promised drain-time grace.

| Item | Verdict | Basis |
|------|---------|-------|
| C1 Spec | PASS | Isolation, progress, byte preservation and full grace have observable acceptance criteria; retained-session records remain explicitly outside scope (`brief.md:12`, `brief.md:43`). |
| C2 Reproduction (red pre-fix) | PASS | The retained regression compiles against the matching pre-fix base and fails seven cases on the old obligation-wide hold (`reviewer-red.log:7`, `reviewer-red.log:21`). |
| C3 Change | PASS | The change addresses unretained retirement positions, preserves retained-record holds, and documents the additional persisted key and compatibility boundary (`patch.diff:728`, `patch.diff:888`, `patch.diff:1678`). |
| C4 Verification (red→green) | PASS | The asserted regression independently changes from seven failures to eight passes; 221 related tests and format/docs/spelling checks pass. This does not discharge the additional failing interleaving below (`reviewer-green.log:17`, `reviewer-checks.log:16`, `reviewer-checks.log:377`). |
| C5 Causal adequacy | NEEDS-HUMAN [impl] | Make the settlement handoff exclude an already-authorized reclaim — both reviewer cases lose the fragment at 0 of 60,000 ms despite committed fresh grace evidence (`patch.diff:451`, `patch.diff:808`, `reviewer-race.log:7`). |
| T1 Structure | PASS | Settlement handling stays behind the existing metadata seam and shares key handling with GC and premarking; no new backend dependency or mutable production global appears (`patch.diff:931`, `patch.diff:1057`). |
| T2 Shape | PASS | Extra record reads and the longer key are budgeted, GC intents account for four operations, and the bounded-drain cases pass (`patch.diff:125`, `patch.diff:707`, `reviewer-green.log:12`). |
| T3 Runtime | FAIL | Overlapping admitted drain/GC passes can destroy a freshly protected fragment before its grace expires; this is a runtime failure, not merely a missing test (`reviewer-race.log:9`, `reviewer-race.log:19`). |
| T4 Contribution | FAIL | The required deep review has an unresolved defect: the frozen two reports describe the same independently reproduced race; the contribution-artifact audit remains deferred to publish (`gate-logs/T4-batch-review.log:13`, `gate-logs/T4-contribution.log:10`). |
| T5 Judgment | NEEDS-HUMAN [impl] | Add the operator-repair → GC-intent → settlement-commit interleaving to the regression — the supplied before/after hook runs GC later and therefore misses the C5 defect (`patch.diff:2052`, `patch.diff:2690`, `reviewer-race.log:33`). |
| Validation — fitness-to-purpose | NEEDS-HUMAN | Confirm operator fitness after the race is corrected — the spare-key rollout restriction and recovery rules for damaged settlement records need operational acceptance; passing tests cannot make that decision (`patch.diff:888`, `patch.diff:909`, `brief.md:31`). |

**One implementation defect: settlement can commit behind GC's irrevocable deletion decision.** The drain writes its new settlement record with a precondition on that record, but no condition that conflicts with a change to the orphan mark (`patch.diff:451`, `patch.diff:486`, `patch.diff:808`). GC requires both settlement keys absent when it authorizes reclamation (`patch.diff:174`), then destroys the fragment after the successful commit without rechecking newly arrived debt (target `crates/custodian/src/gc.rs:1082`, `crates/custodian/src/gc.rs:1128`). Both commits can therefore succeed in the wrong order.

The reviewer-only tests use the exact production patch, real in-memory redb, production unlink and `reconcile_step`, one elected custodian/zone, and one manual clock. They pause the drain before its first settlement commit, repair the unreadable mark to an old mark, run actual GC until its reclaim-intent commit succeeds, let the drain commit its fresh settlement record, and then release GC. For both an undecodable mark and a value exceeding 100,000 bytes, GC deletes the fragment while the fresh record remains. The recorded elapsed time is **0 ms**, with **60,000 ms** of grace owed (`reviewer-race.log:1`, `reviewer-race.log:7`, `reviewer-race.log:17`). C5, T3 and T5 refer to this single defect and its missing regression, not three independent findings.

The reachability limit is explicit: the default deployed loop awaits retirement before GC and does not overlap them (target `crates/server/src/custodian.rs:869`, `crates/server/src/custodian.rs:930`). The counterexample exercises overlapping calls through the admitted reconciliation seam, the same concurrency class the repository already tests for retirement-versus-GC correctness (target `crates/dst/tests/custodian.rs:8754`). It does not claim that one ordinary sequential server-loop iteration reproduced the race. The two frozen batch-review findings independently identify this same handoff (`gate-logs/T4-batch-review.log:13`).

Reproduce the two failing checks from this review directory:

```sh
cd pdca-reviewer-1181-worktree
CARGO_TARGET_DIR="$PWD/target" TMPDIR="$PWD" cargo test --offline -p wyrd-custodian --test reviewer_grace_race reviewer_ -- --nocapture
```

The harness is `pdca-reviewer-1181-worktree/crates/custodian/tests/reviewer_grace_race.rs`; only test scheduling was added. No production fix was made by the reviewer.

**The target-state mismatch was resolved for verification, without changing the target.** `$PDCA_TARGET` is a shared worktree at `566c0ae`, containing unrelated edits and missing the #1180 prerequisite used by this patch. It is not the disposable, patched copy described in the generic instructions. Direct application has documentation-context mismatches; reconstructing only changed files also exposes the missing prerequisite imports. Those are target-state caveats, not C4 defects. The target's own Git object database contains prerequisite commit `e4d1b61`, which matches all 20 existing-file preimage hashes. Its snapshot plus the patch matches all 21 postimage hashes (`reviewer-grounding.log:30`). All final reruns use that complete base under this review directory. Changed-source citations therefore use `patch.diff`; unchanged-source citations above were checked against `$PDCA_TARGET`. The shared target and its unrelated edits were left untouched.

**Verification supports the intended serial behavior, with the interleaving exception above.** Production changes were reversed in the scratch copy while retaining the new regression: seven failures and one pass. Restoring them produced eight passes (`reviewer-red.log:7`, `reviewer-green.log:17`). Related settlement, marking, oversized-value, repair, reclaim-intent and key-parser tests add 221 passes. `cargo fmt --all -- --check`, documentation lint and spelling checks also pass (`reviewer-checks.log:2`, `reviewer-checks.log:268`, `reviewer-checks.log:377`). The replay used the repository's pinned Rust 1.96.0. No external service or substituted tool was needed for these checks; the brief specifies no external dependencies (`brief.md:62`).

Frozen gate adjudication:

- **C4-ci — PASS from captured evidence.** The full CI wrapper was not independently replayed. Its log records formatting, Clippy, build, tests, dependency checks, conformance, statics and DST, ending with all checks passed (`gate-logs/C4-ci.log:30`, `gate-logs/C4-ci.log:5971`, `gate-logs/C4-ci.log:6755`).
- **C4-verify — PASS, independently reproduced.** The captured seven-red/eight-green result agrees with the reviewer rerun (`gate-logs/C4-verify.log:14`, `gate-logs/C4-verify.log:97`).
- **C4-diff-cov — PASS from captured evidence.** It reports 142/154 instrumentable changed lines, 92.2%; 444 other changed lines are unscored. This is line coverage, not coverage of concurrent orderings (`gate-logs/C4-diff-cov.log:1143`, `gate-logs/C4-diff-cov.log:1168`).
- **host-tikv — PASS from captured evidence.** Both requested feature-enabled Clippy builds completed; this establishes compilation, not a live TiKV exercise (`gate-logs/host-tikv.log:2`, `gate-logs/host-tikv.log:114`, `gate-logs/host-tikv.log:213`).
- **T4-batch-review — FAIL, independently corroborated as one defect.** The log contains two descriptions of the same missing exclusion between settlement and reclaim authorization (`gate-logs/T4-batch-review.log:13`).
- **T4-contribution — N/A.** The artifacts are intentionally drafted later; the substantive audit must rerun at publish (`gate-logs/T4-contribution.log:10`).
- **C5-mutants — N/A for this unsettled round; still pending.** It is scheduled only for the settled round and has no result log. No claim is made about surviving mutants; its scheduled check remains owed (`check-gates.json:69`).

**Prior art was checked by affected path.** Local merged/HEAD history was queried separately for every changed path, finding the routing and vacated-settlement antecedents. Changed-file lists were checked for all 31 returned closed/unmerged PRs. The only overlap was [PR #647](https://github.com/getwyrd/wyrd/pull/647), an earlier segmented-map change closed for needing smaller scope, not an earlier version of this unreadable-mark fix (`reviewer-prior-art-summary.log:1`, `reviewer-prior-art-summary.log:3`; complete evidence in `reviewer-prior-art.log` and `reviewer-prior-art-closed.json`). No matching rejected fix appeared in those results.

The capability-probe smell test does not fire: these are persisted-data validation branches, not optional-capability probes masking load-time effects. Damaged rows are preserved. The explicit seeded-DST deferral to #660 remains settled (`patch.diff:758`), and the threat-model text now accurately distinguishes deterministic coverage. Tier-1 disk-fault and Tier-2 kill/reconstruct observation would be useful follow-up for this durable handoff after its race is corrected; neither is claimed as executed here.

<!-- pdca:leaf-complete -->
