Issue #1098's unattended `Completing` recovery and shared orphan grace pass behavioral red→green, but the patch still fails private-item rustdoc and the recorded diff-coverage floor.

| Item | Verdict | Basis |
|------|---------|-------|
| C1 Spec | PASS | Recovery has falsifiable outcomes: residency takes precedence, rollback preserves the upload, foreign clocks are held, and reclamation waits for grace; brief.md:55 and brief.md:366. |
| C2 Reproduction (red pre-fix) | PASS | With tracked production changes stashed and the added test retained, the base compiled and failed seven of eight tests, including both missing exits; review-red.log:150 and crates/server/tests/multipart_reaper_completing.rs:606. |
| C3 Change | PASS | The previously absorbing state now has atomic exits with epoch-specific obligations, while the terminal deletion schedule remains intact; crates/custodian/src/reaper.rs:1133, crates/custodian/src/reaper.rs:1429, and crates/core/src/multipart/session.rs:573. |
| C4 Verification (red→green) | FAIL | Behavioral red→green is independently confirmed, but private-item documentation fails and frozen diff coverage is 237/318 (74.5%), below 80%; review-restored-green.log:17, review-rustdoc.log:11, and gate-logs/C4-diff-cov.log:2579. |
| C5 Causal adequacy | PASS | Tests demonstrate the missing transition is repaired without losing published segments or releasing admission twice; both crash exits and both publication-race orders passed, with no capability-probe workaround added; crates/dst/tests/custodian.rs:11793, crates/dst/tests/custodian.rs:12096, and review-dst.log:245. |
| T1 Structure | PASS | Core owns valid transition records, custodian owns judgment and grace, and calibration retains the trait-only dependency direction; crates/core/src/multipart/session.rs:573, crates/custodian/src/gc.rs:334, crates/metadata-conformance/Cargo.toml:11, and crates/metadata-tikv/Cargo.toml:32. |
| T2 Shape | PASS | The change follows the existing fence/clock seams and updates living architecture; formatting, spelling, docs lint/render, and diff whitespace checks passed; crates/custodian/src/reaper.rs:1472, docs/design/architecture/08-crosscutting-concepts.md:113, and review-docs-render.log:3. |
| T3 Runtime | NEEDS-HUMAN | Confirm the first-attempt FDB/TiKV calibration evidence and its deployment applicability — neither backend was timed in these reruns, frozen logs contain no measurements, and the source's figures describe single-node topology; review-calibration.log:25, review-calibration.log:33, and crates/core/src/multipart/knobs.rs:237. |
| T4 Contribution | NEEDS-HUMAN | Confirm path-based merged and closed/rejected prior art for the full changed surface — the brief records the reaper-path search, but the supplied one-commit target cannot settle the calibration/GC history; brief.md:345 and review-prior-art.log:1; the unresolved batch-review defect is detailed below. |
| T5 Judgment | NEEDS-HUMAN [impl] | Repair the dangling `seed_of` documentation link so the new calibration helper does not break private-item documentation builds under the repository's deny policy; crates/metadata-conformance/src/lib.rs:1654, Cargo.toml:293, and review-rustdoc.log:11. |
| Validation — fitness-to-purpose | NEEDS-HUMAN | Accept the 15-minute rollback policy for intended workloads and the operational handling of foreign-clock uploads — automated fixtures establish the transitions, while deployment fitness remains a sign-off decision; crates/custodian/src/reaper.rs:294 and crates/custodian/src/reaper.rs:981. |

**One implementation defect is confirmed.** `cargo doc --offline -p wyrd-metadata-conformance --no-deps --document-private-items` exits 101 because the new link at `crates/metadata-conformance/src/lib.rs:1654` names no item. The error is a patch defect, not a toolchain or stale-target failure. Replace that link with accurate prose or a valid item reference, then rerun the same command. This independently reproduces the single finding recorded in `gate-logs/T4-batch-review.log:13`; it is not an additional distinct finding.

**Recovery behavior is independently reproduced.** The disposable target matched the complete patch before testing and again after restoration (`git apply --reverse --check patch.diff`, run with the input path adjusted from the target). Its synthetic base is `a925aaf`, representing `01d4403d37760267ee925cf414ad659d19ef55b2`. No stale-target caveat applies. Source citations above are relative to `$PDCA_TARGET`; input and evidence citations are relative to this review directory.

The independent sequence was: patched test run, `git stash push` of tracked changes while retaining the added test, base test run, `git stash pop`, and restored test run. The same command, `cargo test --offline -p wyrd-server --test multipart_reaper_completing`, produced eight passes, seven failures/one pass, then eight passes. The profile-mismatch leg passed on the base as the brief predicts. The kept-session leg's red result concerns the missing kept tally; the exit legs independently fail on durable session bytes. Logs are `review-green.log`, `review-red.log`, `review-stash.log`, and `review-restored-green.log`.

Additional independent checks passed:

- All 49 reaper unit tests and the core rollback-constructor test (`review-reaper-tests.log:104`, `review-core-test.log`).
- The deployed-value orphan-grace boundary test, including opening the cleanup gate before judging the mark's own grace (`review-gc-test.log:6`; `crates/custodian/tests/gc.rs:1886`).
- Five `reaper_completing` DST tests with `RUSTFLAGS="--cfg madsim"` and `MADSIM_TEST_NUM=50`: crash/restart for both exits, stage-reachability checks, and both flip/rollback interleavings (`review-dst.log:245`). The fixture actually uses a segmented upload (`crates/dst/tests/custodian.rs:10754`).
- `cargo fmt --all -- --check`, `typos`, docs lint, the 100-page docs render/link audit, and `git diff --check`.

**Frozen gate evidence remains separately attributable.** Instance-root wrappers are absent from this target by design; their captured results below are not represented as full independent reruns.

| Gate | Verdict | Evidence assessed |
|------|---------|-------------------|
| C4-ci | PASS | The captured output contains the compiler/test/scanner steps, DST tests, and final success; gate-logs/C4-ci.log:11, gate-logs/C4-ci.log:5354, and gate-logs/C4-ci.log:5769. This does not cover the separately failing private-item rustdoc command. |
| C4-verify | PASS | Captured eight green tests and seven red failures; independently reproduced above; gate-logs/C4-verify.log:10 and gate-logs/C4-verify.log:168. |
| C4-diff-cov | FAIL | The captured measurement is 74.5%; ten changed custodian lines and 71 calibration lines were not executed. This is a coverage shortfall, not proof of a runtime defect; gate-logs/C4-diff-cov.log:2579. |
| C5-mutants | N/A | Pending for the settled round, not executed or claimed green in this round; check-gates.json:65. |
| T4-batch-review | FAIL | One unresolved rustdoc finding, independently reproduced; gate-logs/T4-batch-review.log:13. |
| T4-contribution | N/A | Contribution artifacts are absent by design; substantive audit must rerun at publish; gate-logs/T4-contribution.log:10. |
| host-tikv | PASS | Captured feature-enabled clippy compilation completed for backend and server; gate-logs/host-tikv.log:2 and gate-logs/host-tikv.log:213. Compilation supplies no backend timing evidence. |

**Three human decisions remain.** First, retain or confirm the first raw outputs from `cargo xtask fdb-conformance` and `cargo xtask tikv-conformance` before accepting the source's calibration claim: each operation-full and byte-full batch must report its charged operations/bytes, all five timings, successful commits, and a slowest time no greater than 2.5 seconds. The independent default-feature calibration run visibly skipped FDB because its feature was disabled and TiKV because no endpoints were configured. Docker and the local toolchain are available; this is an unexercised backend/topology dependency, not a claim that those tools are missing. The disclosed single-node measurements also do not establish a replicated deployment's latency bound.

Second, confirm the prior-art search for the full affected file set against merged and closed/rejected work. The brief records that search for `crates/custodian/src/reaper.rs` and names existing teardown peers, but this target contains only the synthetic base commit and no remote. No additional historical conclusion can be derived from it.

Third, accept fitness for the intended workload and decide the real-environment follow-up. Tier-1 disk-fault and Tier-2 kill/reconstruct observation is warranted for this custodian durability change (`AGENTS.md:78`); it complements the seeded DST results and is not promoted here into a deterministic gate. `INTEGRATION.md` was neither supplied nor present in the target, so any additional human-only items from its §4 must be checked at sign-off.

<!-- pdca:leaf-complete -->
