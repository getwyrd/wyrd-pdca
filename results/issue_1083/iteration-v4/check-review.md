Review #1083: prevent stale orphan marks from authorizing early garbage collection until a durable, restore-aware cleanup certifies their identity.

| Item | Verdict | Basis |
|------|---------|-------|
| C1 Spec | PASS | Reader grace, cleanup completion, restore invalidation and reaper-independent dispatch have explicit falsifiable criteria and settled scope (brief.md:44, brief.md:329). |
| C2 Reproduction (red pre-fix) | PASS | Independently stashing the tracked fix while retaining the new test produced 44 assertion failures, including premature reclamation after Complete; the test compiled against the base (reviewer-red.log:223, reviewer-red.log:346). |
| C3 Change | PASS | The change reaches the deployed reconciliation path and updates the living description of its persisted records and operational costs (crates/custodian/src/reconciliation.rs:217, docs/design/architecture/06-runtime-view.md:92). |
| C4 Verification (red→green) | PASS | Restoring the patch gives 45/45 integration tests passing; frozen CI and coverage pass, and both TiKV builds pass independently; the local full-CI gitlink caveat is isolated below (reviewer-green.log:52, gate-logs/C4-ci.log:5465, reviewer-tikv.log:201). |
| C5 Causal adequacy | NEEDS-HUMAN [impl] | Prevent an obsolete pass from certifying a replacement lap when the clock repeats — the reproduced ABA race reopens GC over unjudged restored marks and violates reader grace; fix F1 (crates/custodian/src/orphan_identity.rs:581, crates/custodian/src/orphan_identity.rs:643). |
| T1 Structure | PASS | Cleanup uses the existing metadata, resolver and clock seams; its records are disjoint from reference scans and its errors do not skip earlier maintenance legs (crates/custodian/src/orphan_identity.rs:150, crates/custodian/src/orphan_identity.rs:162, crates/custodian/src/reconciliation.rs:217). |
| T2 Shape | PASS | Canonical record decoding, bounded retained indexes and bounded diagnostics have direct passing unit coverage; the previous unbounded accumulators are removed (crates/custodian/src/orphan_identity.rs:326, crates/custodian/src/orphan_identity/tests.rs:711, crates/custodian/src/orphan_identity/tests.rs:770). |
| T3 Runtime | FAIL | A repeated-clock restore interleaving actually deletes a fragment immediately after a new Complete supersedes it, before the drain or a fresh grace window; this is F1, not a second defect (crates/custodian/src/orphan_identity.rs:654, reviewer-aba.log:3). |
| T4 Contribution | FAIL | The frozen batch review has unresolved findings; its two reports consolidate into independently reproduced F1, while the contribution-artifact audit is N/A until publish (gate-logs/T4-batch-review.log:13, gate-logs/T4-contribution.log:10). |
| T5 Judgment | PASS | Affected-path merged history and closed/unmerged work were checked; the accepted #1085 and #660 deferrals remain settled, and this review adds no scope change (reviewer-prior-art.json:2, brief.md:496, crates/custodian/src/orphan_identity.rs:93). |
| Validation — fitness-to-purpose | NEEDS-HUMAN | After F1 is corrected, accept the rollout cost of stopping marked reclamation until cleanup plus one grace window, with a namespace scan per cleanup pass and the same pause after restore — deployment capacity and recovery expectations determine fitness (docs/design/architecture/06-runtime-view.md:92). |

**One P1 implementation defect remains: F1, repeated timestamps recreate a lap's compare-and-swap identity.** The ordinary red→green suite succeeds, but an additional executable interleaving demonstrates premature reclamation. This is an advisory judgment; the harness owns acceptance.

`Lap::begin(generation, now_millis)` at `crates/custodian/src/orphan_identity.rs:581` can reproduce exactly the bytes an older pass holds. The marker commit requires those lap bytes and the fence bytes (`crates/custodian/src/orphan_identity.rs:641`), both of which can repeat after restoring the same backup. A replacement lap can therefore satisfy an obsolete pass's guard before it has examined any restored marks.

The independent reproduction extends the supplied real-redb fixture in a separate scratch test, leaving submitted source unchanged (`reviewer-aba.rs:2964`):

1. Write a committed object with a stale mark, take a backup, restore it, and pause the first cleanup immediately before certification, after it has dropped the mark.
2. Restore the same backup again. Start another production `reconcile_step` at the same clock reading and interrupt its first orphan-page read, after it has committed its new lap record.
3. Resume the old marker commit. Both laps have `fence=1 started=10000000 clean=yes after=head`; the commit succeeds while the restored stale mark remains.
4. Advance to the marker's grace boundary, supersede the object through production Complete, and run GC before the drain without advancing time again. Fragment `(server 0, chunk 51500, index 0)` is reclaimed, failing the reader-grace assertion (`reviewer-aba.log:3`, `reviewer-aba.log:6`).

Run the retained reproduction with `./reviewer-aba-test --exact reviewer_repeated_clock_restore_preserves_reader_grace --nocapture`. The existing restore test stops after the second restore and never starts a replacement lap before resuming the old commit (`crates/custodian/tests/orphan_identity_cleanup.rs:2793`), so it misses this case. Give each lap an incarnation that cannot be recreated merely by repeating the clock and restored fence; add regressions covering obsolete marker and progress commits. The two batch-review reports at `gate-logs/T4-batch-review.log:13` are this same defect and are counted once.

**The verification caveat belongs to the disposable checkout, not the patch.** `git apply --reverse --check ../patch.diff` succeeded, and the tracked fix was restored after the red run. Independent `cargo xtask ci` passed typos, docs lint/render, formatting, clippy, build, cleanup tests, conformance, statics, deployment checks and DST. It exited 1 because the synthetic checkout has no `.github/advisory-db` gitlink: both the index test and advisory-pin step require it (`reviewer-ci.log:4239`, `reviewer-ci.log:4921`; `xtask/tests/advisory_db.rs:65`). No repair to source or Git metadata was attempted. The frozen full-CI log includes successful pinned advisory checks and ends green (`gate-logs/C4-ci.log:4756`, `gate-logs/C4-ci.log:5465`).

The remaining gate evidence is accounted for:

- **C4-verify — PASS:** independent 44-fail/45-pass red→green agrees with the frozen run (`reviewer-red.log:346`, `reviewer-green.log:52`, `gate-logs/C4-verify.log:10`).
- **C4-diff-cov — PASS from frozen evidence:** 911/998 instrumentable changed lines, 91.3%, over 602 tests; 2,112 changed lines were unscored. The instance-scoped wrapper was unavailable here, so this figure was not independently recomputed (`gate-logs/C4-diff-cov.log:1483`).
- **host-tikv — PASS:** independently ran both declared clippy commands, including server `tikv,etcd` selection arms, with the real compiler/toolchain; no alias or shim substituted for a dependency (`reviewer-tikv.log:201`). The brief's typos, renderer and TiKV build dependencies were exercised.
- **T4-contribution — N/A:** `pr-description.md` is absent by design; the substantive artifact check must rerun at publish (`gate-logs/T4-contribution.log:10`).
- **C5-mutants — pending, not a green:** the configuration schedules this campaign for the settled round; this round supplies no mutation result, and none is claimed (`check-gates.json:66`).

**Prior-art checking found no existing orphan-identity cleanup under the new paths.** GitHub history was queried by `gc.rs`, `reconciliation.rs`, `orphan_identity.rs`, the new integration-test path and the runtime document; closed/unmerged work was searched by affected source paths and `orphan_identity`. Results are retained in `reviewer-prior-art.json:2`; they include the earlier closed, unmerged segmented-map proposal [PR #647](https://github.com/getwyrd/wyrd/pull/647). The unpublished rejected attempts and their dispositions are recorded in the supplied brief (`brief.md:496`, `brief.md:775`). Source citations above were checked against `$PDCA_TARGET`; evidence-file citations refer to this review directory. No `INTEGRATION.md` is present in the supplied target.

<!-- pdca:leaf-complete -->
