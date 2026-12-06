Review of #1125: health-probe port-race recovery passes the single-process stress check; the required contention envelope still needs human judgment.

| Item | Verdict | Basis |
|------|---------|-------|
| C1 Spec | PASS | The intended contract preserves configured-address coverage, parallel execution, and negative bind tests while allowing bounded retries; brief.md:10, brief.md:18, brief.md:21. |
| C2 Reproduction (red pre-fix) | PASS | With the patch stashed, real loopback churn made the original suite fail 39/50 runs with one churn process and 50/50 with four; reviewer-evidence/light-red-stress.log:1510, reviewer-evidence/red-stress.log:2625. |
| C3 Change | PASS | The authorized test-only scope and configured-address/negative-test contracts remain intact; crates/server/tests/health_probe.rs:297, crates/server/tests/health_probe.rs:995, crates/server/tests/health_probe.rs:1142; patch.diff:1. |
| C4 Verification (red→green) | PASS | The same one-process/8,000-port workload changed from 39/50 failures to 50/50 passes on Rust 1.96.0; standalone tests and local scanners also pass; reviewer-evidence/light-green-stress.log:52, reviewer-evidence/green-pinned.log:21, reviewer-evidence/scanners.log:1. |
| C5 Causal adequacy | NEEDS-HUMAN | Decide whether four churn processes holding 16,000 ports belong to the required envelope — 11/50 patched runs exhaust the permitted eight-attempt retry budget; brief.md:18, crates/server/tests/health_probe.rs:202, crates/server/tests/health_probe.rs:343, reviewer-evidence/green-stress.log:67. |
| T1 Structure | PASS | Port recovery remains local to the test harness and delegates the existing store behavior through the same trait boundary; crates/server/tests/health_probe.rs:164, crates/server/tests/health_probe.rs:169, patch.diff:1. |
| T2 Shape | PASS | The patched test target passes pinned-toolchain Clippy, formatting, spelling, and diff checks without serializing tests; reviewer-evidence/clippy.log:223, reviewer-evidence/scanners.log:1, crates/server/tests/health_probe.rs:1046. |
| T3 Runtime | PASS | All 14 real-loopback tests pass without churn, including readiness, liveness, saturation, shutdown, and occupied-port recovery; reviewer-evidence/green-pinned.log:5, reviewer-evidence/green-pinned.log:21; the contention limit is recorded in C5. |
| T4 Contribution | N/A | Contribution artifacts are intentionally drafted after Check; their substantive audit is owed to the publish rerun, not a human waiver; gate-logs/T4-contribution.log:10. |
| T5 Judgment | PASS | The carry-forward shutdown concern is discharged: both new joins have ten-second bounds and propagate task panics and serve errors, while retaining the requested retry design; brief.md:35, crates/server/tests/health_probe.rs:1124, crates/server/tests/health_probe.rs:1130. |
| Validation — fitness-to-purpose | NEEDS-HUMAN | Confirm that this test-only recovery and the observed stress results are representative of CI needs — local runs establish behavior under measured workloads, not the eventual CI flake rate; brief.md:10, brief.md:25, reviewer-evidence/light-green-stress.log:52. |

The outstanding judgment is the required contention envelope. The brief expressly permits bounded retries and the carry-forward asks to retain that design. Under four churn processes holding 16,000 listeners, 38/50 patched runs passed, 11 exhausted all eight health-address attempts, and one failed an OS-selected data-listener bind with AddrInUse. The last failure is a host allocation caveat, not evidence that the patch broke data binding (reviewer-evidence/green-stress.log:24). The eleven retry-exhaustion failures are a measured limit of the chosen design, not an unconditional green result. C5 therefore asks for a scope decision rather than automatically demanding a different implementation. Source grounding: crates/server/tests/health_probe.rs:276, crates/server/tests/health_probe.rs:287, crates/server/tests/health_probe.rs:343.

Independent execution supports recovery within the demonstrated workload:

| Workload, always --test-threads=16 | Pre-fix | Patched | Evidence |
|---|---|---|---|
| One process continuously replacing 8,000 bound/listening loopback sockets | 39/50 failed | 50/50 passed | reviewer-evidence/light-red-stress.log:1510; reviewer-evidence/light-green-stress.log:52 |
| Four processes, each replacing 4,000 sockets | 50/50 failed | 38/50 passed | reviewer-evidence/red-stress.log:2625; reviewer-evidence/green-stress.log:526 |

Both comparisons used actual TCP listeners and the real health_probe binary compiled with Rust 1.96.0. The churn workers reported zero bind errors. The pre-fix runs used git stash in the disposable target; git stash pop restored the supplied patch. The source blob hashes match patch.diff: e250bfd before and 1e16123 after, with only the intended test file modified and no stash left behind. The saved patched executable was compiled before the second stash. The reusable driver is reviewer-evidence/stress.py:11; invoke it with binary, run count, output directory, process count, and held sockets per process. For example, from this review directory:

```bash
TMPDIR="$PWD/reviewer-evidence" python3 reviewer-evidence/stress.py reviewer-evidence/health-probe-green 50 reviewer-evidence/recheck 1 8000
```

The ownership witness addresses the wrong-server symptom: production binds the configured health socket before spawning the readiness reader (crates/server/src/dserver.rs:993, crates/server/src/dserver.rs:1041), and the wrapper signals on entry even when the underlying health read stalls (crates/server/tests/health_probe.rs:192). The deterministic regression also changes this store to unhealthy and observes its own probe change, rather than accepting any responsive listener (crates/server/tests/health_probe.rs:1104). The capability-probe/load-time-guard smell test does not apply: this is recovery from an observed bind collision, with no optional-capability fallback.

The frozen evidence supports its recorded verdicts, with these limits:

- C4-ci records the full gate passing, including all 14 health-probe tests; host-tikv records both feature-enabled Clippy invocations finishing. These whole-gate results were read from the frozen logs, not independently rerun in full (gate-logs/C4-ci.log:3287, gate-logs/C4-ci.log:5298, gate-logs/host-tikv.log:111, gate-logs/host-tikv.log:210).
- C4-verify explicitly records green-only execution; it supplies no pre-fix result. The independent statistical comparison above supplies that evidence (gate-logs/C4-verify.log:293).
- Diff coverage is N/A for this test-only patch; mutation coverage is N/A because no mutants were selected. Neither proves causal adequacy (gate-logs/C4-diff-cov.log:10, gate-logs/C5-mutants.log:11).
- All three frozen rubric-review passes report no findings. The deferred contribution audit remains N/A until publish (gate-logs/T4-batch-review.log:10, gate-logs/T4-contribution.log:10).
- Independent repository guard execution, the statics scanner, and all 11 conformance vectors pass. The ci-dry-run command ran the repository guards only; its printed build/test commands are not claimed as executed (reviewer-evidence/validators.log:3, reviewer-evidence/validators.log:16, reviewer-evidence/validators.log:21).

Prior art was checked by affected file path. The [path-filtered merged history](https://api.github.com/repos/getwyrd/wyrd/commits?path=crates%2Fserver%2Ftests%2Fhealth_probe.rs&sha=c4644a2d92a3a4058684ecf9b65172e86ca5b54b&per_page=100) contains 11 commits through the supplied base. The complete [closed, unmerged PR search](https://github.com/getwyrd/wyrd/pulls?q=is%3Apr+is%3Aclosed+is%3Aunmerged) returned 25 PRs; their actual changed-file lists contain no health_probe.rs entry, with no truncated file listing. The audit is retained in reviewer-evidence/prior-art.json:2 and reviewer-evidence/prior-art.json:53. No rejected implementation of this file was found.

All source citations above are relative to the restored PDCA_TARGET; evidence citations are relative to the review directory. No stale-target or unmet external-dependency caveat was encountered.
<!-- pdca:leaf-complete -->
