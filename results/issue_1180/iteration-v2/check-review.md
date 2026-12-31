The #1180 fix makes oversized flat generations retire within the batch budget and passes independent red→green verification; legacy replacement scope and prior-art confirmation remain human decisions.

| Item | Verdict | Basis |
|------|---------|-------|
| C1 Spec | NEEDS-HUMAN | Decide whether “every sound flat object” includes legacy records without `placement`—their deletion now works, but both overwrites still conflict and Complete refuses; this pre-existing limitation needs an explicit scope disposition (`brief.md:18`; `target/crates/custodian/tests/over_ceiling_flat_retirement.rs:1358`; `reviewer-legacy.log:14`). |
| C2 Reproduction (red pre-fix) | PASS | Independently stashing the fix reproduces seven failures, including Complete's 100,023-byte advanced value being held; five controls pass (`reviewer-red.log:198`; `reviewer-red.log:210`). |
| C3 Change | PASS | The previously stored generation can be removed without an operation-budget exception, while its entire reclamation obligation lands atomically with the removal (`target/crates/core/src/metadata/retirement.rs:410`; `target/crates/core/src/multipart/complete.rs:1950`). |
| C4 Verification (red→green) | PASS | Restoring the patch gives 12/12 regression passes; another 113 core unit tests, 25 routing tests, formatting, documentation lint and Clippy pass independently (`reviewer-green.log:20`; `reviewer-regressions.log:217`; `reviewer-regressions.log:250`; `reviewer-regressions.log:420`; `reviewer-static.log:1`). |
| C5 Causal adequacy | PASS | The store-envelope mismatch is removed at obligation construction for all four removal paths, with every chunk retained in readable records; this transforms the cause rather than adding a capability probe (`target/crates/core/src/metadata/retirement.rs:435`; `target/crates/custodian/tests/over_ceiling_flat_retirement.rs:1038`). |
| T1 Structure | PASS | Retirement and publication share the existing segment encoder and drain semantics without introducing a backend dependency or a second record format (`target/crates/core/src/staged_publication.rs:700`; `target/crates/core/src/metadata/retirement.rs:462`). |
| T2 Shape | PASS | The sole added integration-test file uses existing production entry points; living architecture documentation describes the new retirement representation and bounded cost (`target/crates/custodian/tests/over_ceiling_flat_retirement.rs:6`; `target/docs/design/architecture/06-runtime-view.md:98`). |
| T3 Runtime | PASS | The measured removals remain within 500 operations and 5,000,000 bytes; the worst stored legacy representation costs at most twenty segment records, so the former large-batch exception is gone (`target/crates/custodian/tests/over_ceiling_flat_retirement.rs:1034`; `target/crates/core/src/metadata/retirement/tests.rs:153`; `reviewer-regressions.log:208`). |
| T4 Contribution | NEEDS-HUMAN | Confirm the affected-path search of merged and closed/rejected work—the brief records its conclusion, but this artifact-only snapshot has one synthetic commit, no remote and no search transcript to independently settle it (`brief.md:88`; `reviewer-history.log:1`). |
| T5 Judgment | PASS | The previous repeated-reference and legacy-expansion defects are addressed with bounded records and regression coverage; the explicit seeded-DST deferral remains settled under #660 (`target/crates/custodian/tests/over_ceiling_flat_retirement.rs:1349`; `target/crates/core/src/metadata/retirement/tests.rs:153`; `target/crates/core/src/metadata/retirement.rs:59`). |
| Validation — fitness-to-purpose | NEEDS-HUMAN | Accept the operational scope of this repair—new oversized retirements drain with grace preserved, while obligations already stuck from earlier builds remain explicitly excluded (`target/crates/custodian/tests/over_ceiling_flat_retirement.rs:805`; `brief.md:74`). |

**The reproduced retirement defect is fixed.** The independent red run retained the new integration test while `git stash` restored production to the pre-fix tree. Its seven failures match the frozen evidence: the three ordinary removals refuse the oversized obligation, Complete publishes but its first drain step is held at 100,023 bytes, and the wide, repeated-reference and legacy cases fail. After `git stash pop`, all twelve tests pass. They exercise the production marker cleanup, actual redb commits, production removal paths, `reconcile_step`, grace boundaries, preservation of replacement fragments, and empty retirement/orphan/segment ledgers at completion. The exact-ceiling, damaged-placement, missing-segment and unrelated batch-budget cases also pass (`target/crates/custodian/tests/over_ceiling_flat_retirement.rs:896`, `:1013`, `:1097`, `:1112`, `:1240`).

Independent commands, run in `target` with build and temporary output confined to this review directory:

```text
cargo test --offline -p wyrd-custodian --test over_ceiling_flat_retirement
cargo test --offline -p wyrd-core --lib
cargo test --offline -p wyrd-custodian --test retirement_routing
cargo clippy --offline -p wyrd-core -p wyrd-custodian --all-targets -- -D warnings
cargo fmt --all -- --check
python3 docs/publishing/tools/lint_docs.py
git diff --check
```

**Legacy replacement needs a scope decision, not a regression accusation.** A separate scratch harness against the applied patch reproduced `Ok(Conflict)` for both overwrites and `Ok(Refused(OperationAborted))` for Complete over the near-ceiling legacy fixture; the original inode remained byte-identical and no generation obligation was installed (`reviewer-legacy.log:14`). A second probe on the stashed pre-fix tree reproduced the same three outcomes for a legacy record smaller than 200 bytes (`reviewer-legacy-base.log:8`). This establishes an existing serialization/CAS limitation independent of the retirement ceiling: omitted placement decodes to an empty vector, while replacement preconditions re-encode the prior (`target/crates/core/src/metadata/chunk_map.rs:45`; `target/crates/core/src/staged_publication.rs:1080`). The new test explicitly limits the legacy case to unlink. Sign-off must narrow the universal wording and record a separate tracked disposition, or re-enter Plan if legacy replacements belong in #1180; this review requests no unrelated in-PR repair.

**The supplied gate evidence supports its recorded results within its stated limits.** Instance-scoped gate wrappers were adjudicated from their frozen logs; their absence from this target is not a defect. The full workspace CI, coverage calculation, batched review and TiKV feature check below were not independently repeated as whole gates.

| Evidence | Verdict | Basis |
|----------|---------|-------|
| C4-ci | PASS | Captured formatting, lint, build, tests, dependency checks, guards and DST complete successfully; the full run ends with “all checks passed” (`gate-logs/C4-ci.log:6735`). |
| C4-verify | PASS | Its 7-red/12-green account is independently reproduced (`gate-logs/C4-verify.log:14`; `gate-logs/C4-verify.log:78`; `reviewer-green.log:20`). |
| C4-diff-cov | PASS | Recorded coverage is 69/72 instrumentable changed lines, 95.8%; 329 other changed lines are unscored, so this is not 95.8% of the entire diff (`gate-logs/C4-diff-cov.log:1147`; `gate-logs/C4-diff-cov.log:1163`). |
| T4-batch-review | PASS | All three recorded passes report no findings; the combined result has zero blocking findings (`gate-logs/T4-batch-review.log:10`). |
| T4-contribution | N/A | Contribution artifacts are absent by design at Check; the substantive artifact audit must rerun at publish (`gate-logs/T4-contribution.log:10`). |
| host-tikv | PASS | The log shows successful compilation/Clippy for TiKV and server selection features; it does not demonstrate live TiKV transaction latency (`gate-logs/host-tikv.log:2`; `gate-logs/host-tikv.log:213`). |

The mutation row is explicitly pending for the settled round and carries no log; no mutation result is credited here. It is not the contribution gate's publish-time `deferred` result. The target's rubric treats mutation testing as non-gating (`target/AGENTS.md:72`). The brief declares no external dependencies, and this iteration does not use the former oversized-batch workaround; redb execution is real, while distributed-backend timing is not claimed. No `INTEGRATION.md` was supplied or found in the target, so no additional human-only rules were inferred (`reviewer-history.log:18`).

All source citations ground on the supplied target. Both stashes were restored, the added integration test remains intact, and `git apply --reverse --check ../patch.diff` succeeds against the final target; there is no target-state caveat. Prior-art inspection was limited to the affected paths in that target, without consulting other checkouts or builder notes. No implementation-fixable concern is raised in this review.

<!-- pdca:leaf-complete -->
