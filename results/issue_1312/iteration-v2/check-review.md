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
