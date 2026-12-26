Advisory: #1311’s durable vacated-mark settlement passes its regression suites, but a delayed older-custodian adoption can still cause GC to delete a live fragment.

| Item | Verdict | Basis |
|------|---------|-------|
| C1 Spec | PASS | Reader grace, eventual reclamation, withheld double-refusal moves and the #1314 exception are explicit, falsifiable requirements; `brief.md:16`, `brief.md:66`, `brief.md:85`. |
| C2 Reproduction (red pre-fix) | PASS | Removing production changes preserves compilation and produces 12/16 failing regressions, including early reclamation; both focused DST tests also fail on base production; `reviewer-red.log:116`, `reviewer-dst-red.log:10`, `crates/custodian/tests/vacated_mark_settlement.rs:651`. |
| C3 Change | PASS | The patch stays within the authorized settlement, mover, GC, regression and documentation surfaces, including the carry-forward corrections; `crates/custodian/src/premark.rs:641`, `crates/custodian/src/vacated.rs:369`, `docs/design/architecture/08-crosscutting-concepts.md:93`. |
| C4 Verification (red→green) | PASS | Restored production passes all 16 regressions within 889 passing custodian tests, and both focused DST tests pass; the additional counterexample is adjudicated under C5; `reviewer-custodian.log:1150`, `reviewer-dst-restored.log:12`, `gate-logs/C4-ci.log:6420`. |
| C5 Causal adequacy | NEEDS-HUMAN [impl] | Close the late older-adoption window: settlement trusts an outdated placement snapshot and can authorize deletion of a now-live fragment under Defer; `crates/custodian/src/vacated.rs:377`, `crates/custodian/src/gc.rs:845`, `reviewer-handoff-probe.log:7`. |
| T1 Structure | PASS | The shared key protocol remains in core and settlement uses the existing MetadataStore seam without introducing a concrete backend dependency; `crates/core/src/metadata.rs:467`, `crates/custodian/src/vacated.rs:56`. |
| T2 Shape | PASS | Canonical mark encoding, namespace separation and current architecture documentation support the new persisted record; `crates/core/tests/multipart_keys.rs:595`, `crates/custodian/src/vacated.rs:149`, `docs/design/architecture/08-crosscutting-concepts.md:93`. |
| T3 Runtime | PASS | Settlement bounds page memory and progresses past damaged records; reclaim batches account for the added precondition, and lifecycle stamps retain the supplied clock; `crates/custodian/src/vacated.rs:70`, `crates/custodian/src/vacated.rs:393`, `crates/custodian/src/gc.rs:222`, `crates/custodian/src/premark.rs:660`. |
| T4 Contribution | FAIL | The required batched review has one unresolved data-loss finding, independently corroborated here; its disposition remains incomplete; `gate-logs/T4-batch-review.log:13`, `reviewer-handoff-probe.log:7`. |
| T5 Judgment | NEEDS-HUMAN | Confirm the recorded path-based prior-art search covered merged and closed/rejected work sufficiently: the brief attests it, but the supplied target contains only a synthetic base commit and cannot establish that history; `brief.md:94`, `reviewer-prior-art.log:1`. |
| Validation — fitness-to-purpose | NEEDS-HUMAN | Approve the grace/reclamation guarantee after C5 is resolved and explicitly accept the pre-production format/rollback boundary and #1314 exception; `brief.md:66`, `brief.md:151`, `docs/design/architecture/08-crosscutting-concepts.md:93`. |

Source citations beginning `crates/` or `docs/` refer to the supplied `$PDCA_TARGET`; the other citations refer to evidence in this review directory. The supplied patch applies exactly in reverse to that target. No stale-target caveat applies.

The remaining implementation defect is a live-fragment deletion during an older mover’s delayed adoption. `settle_all` checks the reference sets read earlier by GC, then commits a batch requiring only the settlement record and orphan mark (`crates/custodian/src/gc.rs:581`, `crates/custodian/src/vacated.rs:364`, `crates/custodian/src/vacated.rs:215`). Its safety argument assumes every return mover deletes the settlement record during pre-marking (`crates/custodian/src/vacated.rs:306`). The older protocol does not perform the newly added delete at `crates/custodian/src/premark.rs:568`.

The independent probe prepares the return mover’s adoption before GC starts, after its destination pre-mark and fragment copy have completed. GC reads the old placement; the adoption then returns the fragment and consumes its pre-mark, leaving the old settlement record. Settlement subsequently finds no mark, installs the expired stamp and removes the record. The same GC pass, still using its earlier placement snapshot, reclaims the now-live fragment. Under `ExpiredPendingPolicy::Defer`, this happened at two of eleven tested landing points; the current-protocol control survived all eight of its landing points (`reviewer-handoff-probe.log:6`). The probe has no expired pending lease, so this is outside the deferred #1314 expired-lease failure.

This probe runs the supplied production GC and real in-memory redb. Its wrapper models the older mover by preserving `vacated:` records when applying the return mover’s pre-mark; an actual older binary was not run. A second probe also reproduces the absent → pre-mark → absent interleaving after GC has constructed its settlement batch (`reviewer-older-probe.log:15`). The defect therefore needs a settlement precondition that protects the placement observations, or an enforced exclusion of outstanding older adoptions, plus a regression for the delayed adoption. The existing older-custodian test starts after the return has completed and cannot expose this window (`crates/custodian/tests/vacated_mark_settlement.rs:1323`).

Reproduce the delayed-adoption counterexample from this review directory:

```sh
CARGO_TARGET_DIR="$PWD/pdca-reviewer-1311-build" \
TMPDIR="$PWD/pdca-reviewer-1311-tmp" \
cargo test --offline --manifest-path pdca-reviewer-1311-probe/Cargo.toml \
  reviewer_older_adoption_already_sent_at_handoff -- --nocapture
```

The verification evidence supports the supplied test claims, with these boundaries:

- **PASS — independent red→green:** stashed tracked production changes while retaining the regression test, observed 12 failures and four passes, restored the patch, then ran the entire custodian suite: 889 passed, zero failed, one ignored. Separately retained the changed DST tests while stashing production: both failed on base and both passed after restoration. The DST base failures occur before the overlap-specific cases, so they do not independently establish each simulation arm’s sensitivity (`reviewer-red.log:116`, `reviewer-custodian.log:1150`, `reviewer-dst-red.log:10`, `reviewer-dst-restored.log:12`).
- **PASS — independent source checks:** `git diff --check` and the documentation linter passed. All 22 core key tests passed (`reviewer-core-keys.log:126`).
- **PASS — frozen C4-ci evidence:** the log records formatting, clippy, build, tests, dependency checks and simulation checks, ending with all checks passed (`gate-logs/C4-ci.log:6420`). Full CI was not independently rerun: this sandbox lacks cargo-fmt (`reviewer-fmt.log:1`). This is a host limitation, not a patch defect.
- **PASS — frozen coverage evidence:** 356/380 instrumentable changed lines executed, 93.7%; 1,023 changed production lines were unscored. This does not establish coverage of every changed line (`gate-logs/C4-diff-cov.log:1374`).
- **PASS — frozen TiKV compilation evidence:** both requested feature selections completed clippy; this establishes compilation, not a live-service exercise (`gate-logs/host-tikv.log:1`, `gate-logs/host-tikv.log:213`). The brief declares no external dependency, and the refusal wrapper demonstrably exposes the original failure.
- **FAIL — frozen T4 review:** the single reported finding is corroborated by the probes above, rather than accepted from the verdict alone (`gate-logs/T4-batch-review.log:13`).
- **N/A — T4-contribution:** contribution artifacts are intentionally absent at Check; their substantive audit must rerun at publish (`gate-logs/T4-contribution.log:10`).
- **N/A this round — mutation gate:** the row is pending for the settled round; no mutation result is claimed (`check-gates.json:69`).

The capability-probe smell-test does not fire: the added guards inspect durable record state rather than hide a capability/load-time failure. The reported #1314, #1100 and other tracked deferrals remain settled. Restore still retains referenced/displaced copies and skips pending chunks when adding marks (`crates/custodian/src/restore.rs:824`, `crates/custodian/src/restore.rs:859`). Tier-1 disk-fault and Tier-2 kill/reconstruct observation is warranted for this durability change, as the standing rubric requests; those non-gating campaigns were not run here.

<!-- pdca:leaf-complete -->
