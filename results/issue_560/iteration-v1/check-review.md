Review #560: buffered PUT lease keepalive passes the core red→green reproduction, but lacks the required seeded concurrency regression.

| Item | Verdict | Basis |
|------|---------|-------|
| C1 Spec | PASS | The progressing-versus-stalled boundary is falsifiable and preserves the existing API and expiry contract; `brief.md:35`, `brief.md:86`, `crates/core/tests/buffered_lease_renewal.rs:149`. |
| C2 Reproduction (red pre-fix) | PASS | Independently stashing production changes made both progress cases return Conflict instead of Committed; the stall case stayed green, isolating the missing keepalive; `reviewer-red.log:179`, `crates/core/tests/buffered_lease_renewal.rs:149`. |
| C3 Change | PASS | All three buffered entry points reach the shared renewal rule without changing the existing helper signatures or streaming cadence; `crates/core/src/write.rs:501`, `crates/core/src/write.rs:574`, `crates/server/src/lib.rs:311`, `crates/core/src/write.rs:676`. |
| C4 Verification (red→green) | NEEDS-HUMAN | Decide whether to accept the unexercised slow-gateway timing/topology boundary — 25 targeted tests and feature compilation passed independently, but a Gateway PUT exceeding its real 30-second TTL remains inferred from shared code, and diff coverage produced no measurement; `brief.md:115`, `crates/server/src/lib.rs:311`, `gate-logs/C4-diff-cov.log:103`. |
| C5 Causal adequacy | PASS | The missing renewal is addressed at completed-chunk progress points across all buffered callers; no optional-capability probe masks a load-time cause, and expiry refusal remains conditional; `crates/core/src/write.rs:315`, `crates/core/src/write.rs:727`, `crates/core/src/metadata/pending.rs:240`. |
| T1 Structure | PASS | Runtime-independent core traits own the rule and the gateway delegates to them, preserving dependency direction and one clock per lease lifecycle; `crates/core/src/write.rs:297`, `crates/server/src/lib.rs:315`, `crates/server/src/lib.rs:424`. |
| T2 Shape | PASS | The public operation's living architecture documentation is updated, the new test forbids unsafe code, and formatting/docs/global-state scans pass; `docs/design/architecture/05-building-block-view.md:270`, `crates/core/tests/buffered_lease_renewal.rs:25`, `reviewer-scanners.log:1`. |
| T3 Runtime | PASS | Exercised cases preserve byte-identical publication, pending-entry release, stall refusal, and bucket-conflict outcomes; renewal reads the caller's clock and introduces no background keepalive task; `crates/core/tests/buffered_lease_renewal.rs:155`, `crates/core/src/write.rs:318`, `reviewer-green.log:5`, `reviewer-gateway.log:160`. |
| T4 Contribution | NEEDS-HUMAN | Confirm the affected-file merged and closed/rejected prior-art disposition — the brief records the search, but this one-commit snapshot has no remote or PR evidence to settle competing or previously rejected work; `brief.md:125`, `reviewer-target.log:1`. |
| T5 Judgment | NEEDS-HUMAN [impl] | Add the required seeded Tier-0 renewal/write/sweep regression — synchronous single-fragment tests leave the newly concurrent lifecycle unproved under reclamation interleavings; `AGENTS.md:203`, `crates/core/tests/buffered_lease_renewal.rs:68`, `crates/core/tests/buffered_lease_renewal.rs:176`, `crates/core/src/write.rs:315`. |
| Validation — fitness-to-purpose | NEEDS-HUMAN | Confirm that completed-chunk progress less than TTL/2 apart meets deployment needs — progress solely within one slow chunk remains expressly outside this fix, and passing the bounded reproduction cannot decide operational fitness; `brief.md:53`, `brief.md:97`. |

The review finds one builder-addressable test gap, not an observed production-logic failure. Independent execution confirms the core fix and existing refusal behavior. Gateway timing reach and prior-art disposition remain explicit sign-off decisions. Source citations above are relative to `$PDCA_TARGET`; brief, gate-log, and reviewer-log citations are relative to this review directory.

- **Seeded concurrency coverage is missing.** The new store wrapper advances time after an inline filesystem write (`crates/core/tests/buffered_lease_renewal.rs:68`), and the tests run through `pollster::block_on` (`crates/core/tests/buffered_lease_renewal.rs:177`). They exercise elapsed time, but no concurrent custodian or suspended fragment completion. I searched the existing DST callers: the buffered helpers use constant `|| 0` clocks in `crates/dst/tests/network.rs:354`, `crates/dst/tests/network.rs:412`, and `crates/dst/tests/custodian.rs:601`, so those tests never reach a due renewal. The network sweep test operates after an aborted standalone `write_fragments` call (`crates/dst/tests/network.rs:454`, `crates/dst/tests/network.rs:482`). Add seeded coverage that actually reaches due renewal while other writes remain pending, interleaves reclamation with renewal, checks readable committed bytes, and verifies refused/stalled writes never publish or resurrect reclaimed leases. This is one concern: all three entries in `gate-logs/T4-batch-review.log:13` describe the same gap. No tracked-issue deferral for it is present in the supplied evidence.

- **The independent red→green result is real.** In the disposable target I stashed the three tracked production/documentation changes, retained the untracked binding test, ran the red leg, restored the stash, and ran the green leg. Exactly two tests failed red with Conflict versus Committed; one stall test passed (`reviewer-red.log:179`). All 15 core lease tests then passed (`reviewer-green.log:3`). The existing gateway lease-expiry test and nine bucket-existence tests also passed (`reviewer-gateway.log:151`). These checks exercise the actual patched code with the pinned Rust 1.96.0 toolchain. They do not exercise a slow gateway request across its fixed TTL or a distributed metadata service.

- **The remaining evidence has clear limits.** The brief declares no external dependencies (`brief.md:107`); the core reproduction required none, and the feature checks compiled real crates without a tool shim. The production gateway renewal timing still rests on core-fixture execution plus shared-helper source/compile evidence. The target contains only one synthetic base commit and no remotes (`reviewer-target.log:1`), so the brief's path-based prior-art claims cannot be independently corroborated from this artifact bundle. No `INTEGRATION.md` is present in the target; the supplied standing rubric was applied. All four final file hashes match the patch's new blobs and reverse-apply checking succeeds; the patch is restored and no stash remains (`reviewer-target.log:9`).

Independent commands run from the disposable target, with `CARGO_TARGET_DIR` and `TMPDIR` pointing inside this review directory:

```sh
# Production changes stashed, new binding test retained:
cargo test --offline --locked -p wyrd-core --test buffered_lease_renewal
# After restoring the patch:
cargo test --offline --locked -p wyrd-core --test buffered_lease_renewal --test buffered_lease_lapse --test stream_lease_renewal --test stream_lease_lapse
cargo test --offline --locked -p wyrd-server --test gateway_lease_expiry --test s3_bucket_existence
cargo fmt --all -- --check
python3 docs/publishing/tools/lint_docs.py
cargo xtask statics
cargo clippy --locked -p wyrd-metadata-tikv --features tikv --tests
cargo clippy --locked -p wyrd-server --features tikv,etcd --tests
git diff --check
```

Frozen gate adjudication, distinguished from the independent runs:

- **C4-ci — PASS, log evidence:** the log records actual fmt/clippy/build/tests, dependency checks and DST, ending with all checks passed (`gate-logs/C4-ci.log:5996`). Full CI was not independently repeated; the relevant tests, feature checks and scanners above were. The instance-root wrapper is not a target-checkout tool.
- **C4-verify — PASS:** the log shows three green tests, followed by two failed progress cases and one passing stall case without the production fix (`gate-logs/C4-verify.log:14`, `gate-logs/C4-verify.log:43`); independently reproduced.
- **C4-diff-cov — no completed measurement:** the runner timed out after 7,200 seconds (`gate-logs/C4-diff-cov.log:7`). Its core instrumented tests passed, then output stopped as server measurement began (`gate-logs/C4-diff-cov.log:102`). No changed-line coverage figure or patch defect follows from that output.
- **C5-mutants — N/A this round:** explicitly pending until the settled round (`check-gates.json:69`); no mutation result is claimed.
- **T4-batch-review — FAIL:** the captured output reports the unresolved Tier-0 test gap three times (`gate-logs/T4-batch-review.log:13`). Independently grounded and consolidated into the single T5 implementation item above.
- **T4-contribution — N/A:** the contribution artifacts are intentionally drafted later; substantive auditing is owed at publish, not to human clearance now (`gate-logs/T4-contribution.log:10`).
- **host-tikv — PASS:** both feature compilations complete in the frozen log (`gate-logs/host-tikv.log:114`, `gate-logs/host-tikv.log:213`) and in the independent replay (`reviewer-clippy.log:211`, `reviewer-clippy.log:386`). This proves compilation, not a live TiKV deployment.

<!-- pdca:leaf-complete -->
