Review of #1085’s marker-gated unlink/overwrite retirement routing and GC grace protection: one reproducible batch-budget defect remains.

| Item | Verdict | Basis |
|------|---------|-------|
| C1 Spec | PASS | The required reclamation, refusal, restore-race and budget boundaries are falsifiable, with explicit controls and exclusions (`brief.md:59`, `brief.md:181`). |
| C2 Reproduction (red pre-fix) | PASS | The pre-fix tree compiles with the new regression file retained: 14 assertion failures and five passing controls reproduce the missing behavior (`reviewer-red.log:268`). |
| C3 Change | PASS | The change addresses the declared lifecycle and documents its operational effect; the previous round’s discarded per-fragment allocations are removed from routed removals (`crates/core/src/metadata/retirement.rs:425`, `docs/design/architecture/06-runtime-view.md:92`). |
| C4 Verification (red→green) | PASS | Independent stash/restore runs on Rust 1.96.0 give 14 failures → 19 passes; broader core/custodian tests and clippy pass; the separate final-batch counterexample is recorded below (`reviewer-red.log:268`, `reviewer-green.log:28`, `reviewer-clippy.log:201`). |
| C5 Causal adequacy | NEEDS-HUMAN [impl] | Final routed batches still violate the transaction envelope: 495 replacement lease guards become 501 operations, so checking only the inline candidate does not establish bounded commits (`crates/core/src/metadata/retirement.rs:280`, `crates/core/src/metadata/retirement.rs:293`, `reviewer-budget.log:16`). |
| T1 Structure | PASS | Shared marker decoding and segment validation preserve dependency direction, and the production reconciliation path already dispatches the drain (`crates/core/src/metadata/identity_marker.rs:6`, `crates/core/src/metadata/resolve.rs:393`, `crates/custodian/src/reconciliation.rs:211`). |
| T2 Shape | PASS | Marker encoding remains canonical, the change adds no clock source or mutable global, and formatting, spelling, docs rendering and clippy checks pass (`crates/core/src/metadata/identity_marker.rs:71`, `crates/core/src/metadata/retirement.rs:163`, `reviewer-clippy.log:201`). |
| T3 Runtime | FAIL | Both flat and segmented leased overwrites dispatch an over-budget batch; 494 guards produce 500 operations, while 495 produce 501, exceeding the protocol’s safety margin (`reviewer-budget.log:14`, `reviewer-budget.log:22`, `crates/core/src/multipart/knobs.rs:238`). |
| T4 Contribution | FAIL | The frozen batch review’s one unresolved concern is independently confirmed; the contribution-artifact subgate is N/A until its mandatory publish rerun (`gate-logs/T4-batch-review.log:13`, `gate-logs/T4-contribution.log:10`, `reviewer-budget.log:34`). |
| T5 Judgment | PASS | The agreed opt-in expired-lease hold and tracked DST deferral remain settled; no redundant capability probe or load-time symptom guard was introduced (`brief.md:133`, `crates/custodian/src/gc.rs:521`, `crates/core/src/metadata/retirement.rs:44`). |
| Validation — fitness-to-purpose | NEEDS-HUMAN | Accept production fitness after the batch-budget defect is corrected — in-process reclamation evidence is strong, but rollout acceptance and appropriate Tier-1/Tier-2 follow-up remain human decisions (`brief.md:210`, `AGENTS.md:78`). |

**One implementation finding, reflected in C5, T3 and T4: validate the completed routed batch before committing it.** At `crates/core/src/metadata/ops.rs:509`, a leased overwrite carries one inode precondition, one inode put and one precondition per replacement chunk. `install` adds two gate preconditions, the obligation’s absence precondition and its put (`crates/core/src/metadata/retirement.rs:461`). With 495 replacement chunks, the otherwise fitting 497-operation batch becomes 501. Both routed return paths send it without checking the final operation or byte budget; `crates/core/src/metadata/ops.rs:526` commits it.

Independent probes used the delivered fixture in a separate scratch test crate, the production `write::commit_overwrite`, real in-memory redb, and a marker obtained through cleanup. Both prior-map shapes committed at 501 operations; their 494-chunk controls committed at exactly 500. The complete batches were under 78 KB, isolating the operation limit (`reviewer-budget.log:14`). This is within the stated scope: 495 lease guards alone fit one batch; the exclusion at `brief.md:189` concerns guards that alone exceed it. The existing B3 test checks the inline-to-routed transition with three/four replacement chunks, not the routed batch’s own limit (`crates/custodian/tests/retirement_routing.rs:1494`).

Require the final routed batch to satisfy both limits, returning a typed refusal before dispatch when it cannot; cover the 494/495 boundary for both shapes and assert no mutation on refusal. This establishes an envelope violation, **not a measured backend timeout**: 500 is the margin below the assumed deadline, as `crates/core/src/multipart/knobs.rs:238` states. Reproduce from this review directory:

```sh
CARGO_HOME="$PWD/pdca-reviewer-1085-cargo" \
CARGO_TARGET_DIR="$PWD/pdca-reviewer-1085-build" \
TMPDIR="$PWD/pdca-reviewer-1085-tmp" \
cargo +1.96.0 test --offline \
  --manifest-path pdca-reviewer-1085-harness/Cargo.toml \
  --test budget_probe reviewer_ -- --nocapture
```

**The asserted behavior is independently reproduced, with explicit limits on broader gate evidence.** Production changes were stashed while retaining the added regression file, then restored before the green run (`reviewer-rerun.log:1`). The full core/custodian test command passed 1,408 tests across 71 suites, with one ignored example (`reviewer-tests.log`); clippy with warnings denied passed. `cargo fmt --all -- --check`, `typos`, docs lint, and the actual docs renderer/link audit also passed. Thus both external dependencies named at `brief.md:198` were exercised. The source tree still matches `patch.diff`: reverse-apply checking and `git diff --check` pass. Source citations above resolve under `$PDCA_TARGET`; evidence citations resolve in the review directory.

- **C4-ci:** the frozen log shows the full workspace gate, conformance, statics and DST completing successfully (`gate-logs/C4-ci.log:4919`, `gate-logs/C4-ci.log:5581`). I reran the affected crates and scanners, not the entire workspace gate.
- **C4-verify:** independently confirmed; the log’s “19 test(s) ran red” means 19 executed, of which 14 failed (`gate-logs/C4-verify.log:135`).
- **C4-diff-cov:** not measured. Its failure is against `origin/main`, not this supplied stacked base (`gate-logs/C4-diff-cov.log:10`). The supplied target is readable, compiles and matches the patch; this is a base-alignment caveat, not a C4 patch defect or a coverage pass.
- **C5-mutants:** pending for the settled round, with no result/log supplied; no surviving-mutant verdict or claimed mutation runs are inferred (`check-gates.json:65`).
- **T4-batch-review:** the reported finding is reproduced above; no additional reviewers were spawned.
- **T4-contribution: N/A.** Publication artifacts are absent by design; the substantive audit must rerun at publish (`gate-logs/T4-contribution.log:10`).
- **host-tikv:** the frozen log shows actual feature-enabled crate and server compilation finishing successfully, not a code-read substitute (`gate-logs/host-tikv.log:2`, `gate-logs/host-tikv.log:210`). It does not show a live TiKV service test.

**Prior-art checks corroborate the relevant merged and rejected work.** Closed-PR searches ran for every affected path and the pre-split metadata path; queries/results are retained in `reviewer-prior-art.json`. File lists corroborate the [metadata split](https://github.com/getwyrd/wyrd/pull/1148), [Complete publication](https://github.com/getwyrd/wyrd/commit/10f03fd540f197eaa5dd528dc75ff24f6f7a55ef), and [retirement drain/GC changes](https://github.com/getwyrd/wyrd/commit/3a392c8feab6d2ed8a36ab6fbac7d6257d248304). The [recorded rejection of #636](https://github.com/getwyrd/wyrd/issues/636#issuecomment-5137419805) explicitly identifies routing without production dispatch; this target dispatches the drain and the passing tests exercise it. The brief records #1014’s unpublished attempts; their patches were not available, so no independent comparison with those patches is claimed. The corresponding missing-row, placement and gate-pin regression cases were exercised here.

Seeded DST remains deferred to #660, as explicitly recorded in source; it is not re-raised. Observing the existing Tier-1 disk-fault and Tier-2 kill/reconstruct campaigns is warranted for this custodian change, without turning those non-gating campaigns into acceptance gates (`AGENTS.md:78`). This report is advisory and does not change any gate or accept decision.

<!-- pdca:leaf-complete -->
