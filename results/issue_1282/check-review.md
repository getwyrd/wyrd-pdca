Review of #1282's 100,000-byte metadata read ceiling: no implementation defect found; live TiKV coverage and fitness-to-purpose remain human decisions.

| Item | Verdict | Basis |
|------|---------|-------|
| C1 Spec | PASS | The inclusive boundary, healthy-neighbour preservation, cap precedence and backend obligations are falsifiable and consistent with the stated scope (`brief.md:7`, `brief.md:67`, `crates/traits/src/lib.rs:1502`). |
| C2 Reproduction (red pre-fix) | PASS | Independently stashing the patch while retaining its regression test produced five assertion failures, including all three read surfaces and unreadable-object publication; both boundary controls passed (`reviewer-red-green.log:75`, `reviewer-red-green.log:119`). |
| C3 Change | PASS | The backend changes and publication/backfill checks address the read ceiling and the explicitly carried-forward publication defect; the living architecture describes the resulting guarantee (`brief.md:186`, `crates/core/src/metadata/inode.rs:227`, `crates/custodian/src/backfill.rs:255`, `docs/design/architecture/05-building-block-view.md:268`). |
| C4 Verification (red→green) | PASS | Independent red→green, targeted suites, four native feature builds and live FDB pass; frozen CI is green, while fresh CI encounters the disposable target's absent advisory gitlink (`reviewer-red-green.log:185`, `reviewer-fdb-live.log:48`, `gate-logs/C4-ci.log:6532`, `reviewer-ci.log:4969`). |
| C5 Causal adequacy | PASS | Oversized bytes are rejected before the retained copy, and publication cannot create a record the new reads reject; boundary and adversarial-store tests exercise both causes (`crates/traits/src/lib.rs:667`, `crates/metadata-redb/src/lib.rs:213`, `crates/core/src/metadata/inode_ceiling.rs:127`, `reviewer-targeted.log:49`). |
| T1 Structure | PASS | A shared trait-level admission/row accumulator keeps all five implementations on the same size, counting and cursor rules without adding backend-to-backend dependencies (`crates/traits/src/lib.rs:686`, `crates/traits/src/lib.rs:712`, `crates/dst/tests/support/mod.rs:838`). |
| T2 Shape | PASS | Healthy encodings retain byte identity, and conformance accepts legal short pages and unordered successful scans while checking ordered refusal payloads (`reviewer-targeted.log:671`, `crates/metadata-conformance/tests/demonstrated_red.rs:849`, `crates/metadata-conformance/tests/demonstrated_red.rs:856`). |
| T3 Runtime | NEEDS-HUMAN | Decide whether simulation plus native compilation sufficiently covers the stood-down TiKV fallback — no live PD endpoint was configured, so actual receipt and internal-chunk refusal remain unexercised; live FDB passed (`reviewer-environment.log:2`, `crates/metadata-tikv/tests/scan.rs:283`, `reviewer-fdb-live.log:33`). |
| T4 Contribution | PASS | Prior art was checked by all 32 affected paths and across 568 closed PRs, including every unmerged PR's filenames; the two matching rejected works have recorded dispositions, and the frozen three-pass review is clean (`reviewer-prior-art.log:1`, `reviewer-prior-art.log:34`, `gate-logs/T4-batch-review.log:10`). |
| T5 Judgment | PASS | The guarantee remains explicitly per returned value, with transient backend allocation and aggregate page bytes outside it; the patch preserves settled deferrals and addresses the prior publication finding (`crates/traits/src/lib.rs:1526`, `brief.md:38`, `brief.md:186`). |
| Validation — fitness-to-purpose | NEEDS-HUMAN | Accept the per-value ceiling and publication-refusal behavior for Alpha, and assign the page-byte-budget follow-up and skipped-drain reporting decision — these operational choices are not established by passing tests (`brief.md:160`, `brief.md:167`, `crates/server/tests/s3_object_metadata.rs:384`). |

Source citations resolve within `$PDCA_TARGET`; evidence-log citations resolve in this review directory. The disposable target matched the patch, and reverse-apply validation succeeded after the stash was restored (`reviewer-target-state.log:11`). Its synthetic Git history omits the RustSec submodule gitlink; this affects repository checks, not the patched source. No implementation files were edited for this review.

Independent verification supports the behavior under review:

- The original seven-test regression compiled against the pre-fix base: five failed for the expected assertions, then all seven passed after restoration (`reviewer-red-green.log:4`, `reviewer-red-green.log:167`).
- The reruns passed 34 demonstrated-red/conformance tests, three inode-boundary tests, 72 core reader tests, 123 custodian reader tests and two redb compatibility tests (`reviewer-targeted.log:49`, `reviewer-targeted.log:193`, `reviewer-targeted.log:472`, `reviewer-targeted.log:659`, `reviewer-targeted.log:671`). Six backfill tests and all three S3 metadata tests also passed. The S3 case observed refused create/overwrite requests, preserved readable content, a working bucket listing and successful deletion (`reviewer-backfill.log:14`, `reviewer-s3.log:1`).
- Both FDB and both TiKV feature-enabled clippy commands passed, including their server selection arms. The real FDB conformance, connection and calibration tests ran against the configured cluster and passed; this was not an endpoint-gated skip (`reviewer-targeted.log:762`, `reviewer-targeted.log:1004`, `reviewer-tikv-build.log:1`, `reviewer-tikv-server-build.log:1`, `reviewer-fdb-live.log:28`).
- Formatting, spelling, documentation lint, rendering/link audit and whitespace checks passed (`reviewer-scanners.log:1`).

Frozen evidence was read with its limits preserved:

- `C4-ci` records a complete successful run, including DST and repository guards (`gate-logs/C4-ci.log:6532`). The independent rerun found a target-copy caveat: both `git ls-tree HEAD .github/advisory-db` and `git ls-files --stage .github/advisory-db` returned no entry although `.gitmodules` declares it (`reviewer-target-state.log:4`). Consequently, the existing advisory-index test fails and dependency-wall setup stops (`reviewer-ci.log:4969`, `reviewer-ci.log:4987`). The original gate demonstrably used the pinned database and passed its audits (`gate-logs/C4-ci.log:5772`, `gate-logs/C4-ci.log:5795`, `gate-logs/C4-ci.log:5814`, `gate-logs/C4-ci.log:5817`). This is a target-state caveat, not a C4 patch defect. The fresh run finished with exactly two failed checks caused by that same absent gitlink (`reviewer-ci.log:5702`); DST clippy and tests completed successfully, including all 72 non-ignored custodian tests (`reviewer-ci.log:5618`).
- `C4-verify` matches the independently reproduced five-red/seven-green result (`gate-logs/C4-verify.log:64`).
- `C4-diff-cov` records 507/514 instrumentable changed lines executed, or 98.6%; 626 changed lines were unscored. This does not establish coverage of every feature-gated branch (`gate-logs/C4-diff-cov.log:4211`, `gate-logs/C4-diff-cov.log:4231`). The instance-scoped coverage wrapper was adjudicated from its frozen log.
- `host-tikv` records both native compilation successes, independently reproduced here (`gate-logs/host-tikv.log:114`, `gate-logs/host-tikv.log:213`). `T4-batch-review` records three clean passes (`gate-logs/T4-batch-review.log:10`).
- **T4-contribution: N/A.** The PR description is absent by design; the substantive artifact audit reruns at publish (`gate-logs/T4-contribution.log:10`).
- `C5-mutants` is pending for the settled round and has no captured run; no mutation result is claimed (`check-gates.json:69`). The adversarial-store tests above are separate evidence.

The prior-art investigation found no unresolved conflicting implementation. Every affected path's merged history was queried. Of 568 closed PRs, all 27 unmerged PRs were inspected by changed filename: #647 overlaps four paths and was closed for requiring a smaller split; #336 overlaps the DST test and was withdrawn as a duplicate of ADR-0035. Their recorded dispositions remain settled (`reviewer-prior-art.log:34`). All six ordering dependencies are closed (`reviewer-prior-art.log:39`).

For T3, the human can accept the documented TiKV evidence limit or supply live coverage. With a disposable TiKV cluster's comma-separated PD endpoints in `WYRD_TIKV_PD_ENDPOINTS`, run from the target:

```sh
cargo test -p wyrd-metadata-tikv --features tikv --test conformance --test scan -- --nocapture
```

Require actual execution without a skip, especially `an_oversized_row_counts_across_internal_chunks`: it must retain healthy rows exactly once, count refused rows across chunks, resume after the merged last key, and prefer `ScanCapExceeded` beyond the cap (`crates/metadata-tikv/tests/scan.rs:282`). This is the remaining external-runtime evidence decision, not an implementation iteration request.

<!-- pdca:leaf-complete -->
