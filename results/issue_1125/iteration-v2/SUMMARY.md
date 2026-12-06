# Result — issue 1125 / health-probe-port-race

## 1. Spec (from brief.md)              ← Check verifies against THIS
- Defect: `crates/server/tests/health_probe.rs` hands each server a health-probe address from `reserve_addr()` (`health_probe.rs:73-80`). That function binds `127.0.0.1:0`, reads the port, then **drops the listener**. The server binds that address later, inside the spawned `serve` task (`crates/server/src/dserver.rs:993`). The tests in this binary run in parallel, and every `DServer::bind(store, "127.0.0.1:0")` (`health_probe.rs:202`) and every other `reserve_addr()` call can be handed the freed port in that window. Then the health bind fails in the background task, and the test sees one of two things:
  - "cannot connect" for the whole 5 s retry budget of `health_client` (`:235`). This is getwyrd/wyrd#1125: `shutdown_publishes_not_serving_before_draining`, PR #1093 run 44992084078.
  - gRPC `Unimplemented` for `Watch`, when another test's data-plane server holds the port, so the client reaches a server without the health service. This happened in `checks_still_answer_with_watch_streams_held_open` (`:684`) on bundle 1142's C4-verify run (comment on #1125).

  Both failures are intermittent and unrelated to the change under test. Wyrd's CI is red for no reason, and the PDCA red→green gate needs a manual re-run.
- Success criterion: no test in `crates/server/tests/health_probe.rs` can be hit by another test taking its health port. Concretely: either (a) a test whose health bind fails retries with a fresh address, transparently, before it asserts anything; or (b) the address handed to the server cannot be taken in the window. The tests must still prove what they prove today: the server binds the probe **on the configured address** (`with_health_bind`, asserted at `:211-215`; not an OS-assigned port read back). `an_ephemeral_health_bind_refuses_at_the_builder` (`:939`) and `a_health_bind_failure_revokes_the_registration` (`:883`) keep their meaning. Every test passes in `cargo xtask ci`, and the binary passes under a stress run that reliably failed before the fix (see Verification posture).
- Repo + branch target: getwyrd/wyrd @ main (line numbers are origin/main c4644a2)
- Scope: prefer a **test-only** fix in `crates/server/tests/health_probe.rs`, for example:
  - `serve_controllable_bounded` (`:190`) notices that the serve task ended with the health bind's `AddrInUse`, and retries with a new `reserve_addr()`, a bounded number of times;
  - or the helper confirms the health endpoint it dials is this server's own, before returning.

  Treat a production change to `crates/server/src/dserver.rs` as a last resort: only if no test-side fix can make the race impossible, and only as a small additive builder method, for example one taking a pre-bound `std::net::TcpListener` for the health probe. Say in build-notes why the test-side fix wasn't enough. Do not change the `--health-bind` CLI, the default health-bind policy, or any other test file. Do not hide the race by lengthening timeouts or by running the tests serially (`--test-threads=1`, a global mutex): parallelism is how the suite runs in CI.

## 2. Disposition claimed               ← sign-off confirms or overrides
- Outcome: likely-fix
- Confidence: medium
- Recommendation: (set by Do)

## 3. Correctness (Check — chain)
- C1 Spec: none — brief.md
- C2 Reproduction (red pre-fix): none — (no gate configured)
- C3 Change: none — patch.diff
- C4 Wyrd gate: cargo xtask ci (fmt/clippy/build/test/deny/conformance): pass — xtask ci: all checks passed
- C4 per-fix red->green: this patch's test red pre-fix, green post-fix: pass —                as its own file to earn the full red->green.
- C4 diff coverage: changed lines executed by the patch's tests: pass — diff coverage n/a — no production Rust lines changed
- C5 surviving mutants on the bundle diff (cargo mutants --in-diff): pass —  INFO No mutants to filter

## 4. Conformance (Check — stack)
- T1 Structure: none — (no gate configured)
- T2 Shape: none — (no gate configured)
- T3 Runtime: none — (no gate configured)
- T4 batched multi-pass rubric review (3x codex, union, triaged): pass — review-branch: 0 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/development/wyrd/wyrd-pdca/results/issue_
- T4 contribution artifacts complete (user-impact opener + tracker id in both): deferred — pr-description.md not drafted yet — the substantive T4 audit of the contribution artifacts runs at publish
- T4 tikv feature compiles (crate + server selection arms): pass —     Finished `dev` profile [unoptimized + debuginfo] target(s) in 10.83s
- T5 Judgment: none — reviewer + human sign-off
- T5 judgment: → see §5.

## 5. Advisory review (artifact-only, decorrelated)
Reviewer ran without build-notes.md. Summary:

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

### Advisory — adversary

# Adversarial review — issue 1125 / health-probe-port-race

I tried to show the red→green evidence is wrong and that some input breaks the fix. I re-ran everything in a scratch copy of `$PDCA_TARGET` (toolchain available; scratch since removed). The fix held up. I found one weakness in the regression test. It does not affect correctness.

## Finding

- NEEDS-HUMAN [impl] — **The regression test can pass without the retry it is named for ever running** (`crates/server/tests/health_probe.rs:277`, `:1088`, `:1112`). `a_taken_health_port_is_retried_on_a_fresh_address` checks only the outcome: the returned address is not `taken`, and it tracks this test's store. It never checks that `taken` was tried and lost. Concrete case, built and run: in the helper I replaced `match first.take() { Some(addr) => addr, None => reserve_addr().await }` with `let _ = first.take(); reserve_addr().await`. The test still **passes 1/1**: the helper never touches the foreign port, and the retry path goes unexercised. C4-verify is green-only (see below), so this test is the only deterministic guard of the retry, and a later refactor could empty it silently. Low-severity fix: have the helper expose its `lost` addresses (or attempt count), and assert `lost == [taken]` in the regression test. Low severity, and a reasonable candidate for rejecting with a recorded reason: the helper the 13 other tests use is correct as written.

## Evidence I re-derived (the gates did not show red)

- **check-gates.json overstates C4-verify, but red is real.** The row is labelled "red pre-fix, green post-fix / pass". Its log ends `PASS (green-only) … the per-fix RED can't be isolated`, so the harness never showed red. I supplied it myself:
  - **Deterministic red:** I put the pre-#1125 single-attempt helper (no witness, no retry) under the new test. It fails at `health_probe.rs:386` with `Check RPC succeeds …: Status { code: Unimplemented }`, which is #1125's second symptom exactly. With the patch, the same test passes, and with `--nocapture` it prints the retry line for the taken port.
  - **Statistical red→green:** the brief's posture (b), run with 4 background processes each holding a rotating ring of 400 loopback listeners on `127.0.0.1:0`:
    - origin/main binary: **9/40 runs failed**. 8 of the failures were `ConnectionReset` (the test dialed a foreign listener on its stolen port); 1 was `Connection refused` on the reserved port (#1125's first symptom).
    - patched binary, same conditions: **0/40**.
    - patched binary, heavier churn (8 processes × 600 held): **0/60**.
    - 25 more patched runs with `--nocapture` printed 31 retry lines, 6 more than the 25 from the regression test alone. So the retry absorbed 6 real steals in normal tests, with 0 failures.

## Attacks that did not refute the fix

- **Is the witness sound?** The only `health()` reads are:
  - the refresher at `crates/server/src/dserver.rs:1087`, which is spawned only after the probe bind at `dserver.rs:993-999` succeeds;
  - the data-plane `Health` RPC at `crates/chunkstore-grpc/src/server.rs:209`, which needs a client, and the helper creates none.

  `WitnessedStore` (`health_probe.rs:164-197`) forwards all five methods of the `ChunkStore` trait (`crates/traits/src/lib.rs:1074-1181`), so wrapping the store changes no behaviour.
- **What if production starts reading health before the bind?** In scratch I added `let _ = store.health().await;` just before `dserver.rs:993`. The regression test goes **red** (`Unimplemented`). So this dependency on production ordering is guarded: it cannot quietly make the witness unsound.
- **Could the error type mask a failure?** `serve` returns the bind's `io::Error` as `Err(e.into())` (`dserver.rs:997`) into a `BoxError` (`traits/src/lib.rs:74`). The `downcast_ref` at `health_probe.rs:331` matches it. Any other error panics at `:341`, so the retry masks only `AddrInUse`. If a future change wraps the error, the regression test fails loudly; it does not loop.
- **Can the server steal its own port?** The attempt's own data-plane bind on `127.0.0.1:0` can be handed the port it just reserved. That is the same `AddrInUse` → retry path, so it is handled.
- **Scope and rubric:**
  - Only `health_probe.rs` changed: no change to `dserver.rs`, the CLI, or any other test file.
  - No serialisation or mutex.
  - `health_client`'s 5 s budget is unchanged.
  - Each new await is bounded (`:318` and the join after it at 5 s; `:1124` and `:1130` at 10 s), which meets the rubric's *Await discipline*.
  - The iteration-1 carry-forward is done: both shutdown joins are bounded, and their results are checked.
- **Do the other tests keep their meaning?** `a_health_bind_failure_revokes_the_registration` now holds its blocker from the moment it binds (`:995`, released at `:1034`), so its bind failure is deterministic. `an_ephemeral_health_bind_refuses_at_the_builder` is untouched. `with_health_bind` is still asserted on every attempt (`:298`). No other test file uses this reserve-then-bind pattern.

No `[human]` items: the approach is test-only, as the brief prefers, and in my runs it removes the race.
<!-- pdca:leaf-complete -->

### Advisory — code-review

- No findings on either lens: no introduced correctness bugs or actionable reuse, simplification, or efficiency issues found. Reviewed the per-attempt witness and retry handling (`crates/server/tests/health_probe.rs:164`, `crates/server/tests/health_probe.rs:267`), held-port setup (`crates/server/tests/health_probe.rs:995`), and collision regression with bounded, checked shutdown joins (`crates/server/tests/health_probe.rs:1047`, `crates/server/tests/health_probe.rs:1124`). Citations were verified against `$PDCA_TARGET`.

Validation used source inspection and frozen gate evidence. `C4-ci` records all 14 health-probe tests passing; `C4-verify` explicitly reports green-only validation. No tests were rerun.

<!-- pdca:leaf-complete -->

### Advisory — security-review

Assets/boundaries touched: test-only coordination registrations/leases (§14.1), D-server availability, supervisor/admin → D-server health probe, and D server → L5 coordination (§14.2); no production boundary changes.

- No security findings or production security effect identified. The test helper forwards the underlying health result unchanged, bounds its attempts, and retries only `AddrInUse`; other failures fail the test (`crates/server/tests/health_probe.rs:192`, `crates/server/tests/health_probe.rs:276`, `crates/server/tests/health_probe.rs:316`, `crates/server/tests/health_probe.rs:331`). It preserves the configured-address assertion and introduces no production input, credential, TLS, or dependency changes (§14.2 trust boundaries; §14.5 attack catalog).
- Existing defensive assertions remain: unhealthy/erroring/stalled stores become NOT_SERVING, excess Watch traffic is refused, connected watchers cannot pin shutdown, and a failed bind revokes registration (`crates/server/tests/health_probe.rs:494`, `crates/server/tests/health_probe.rs:677`, `crates/server/tests/health_probe.rs:746`, `crates/server/tests/health_probe.rs:615`, `crates/server/tests/health_probe.rs:1029`). The new collision regression also verifies that the returned probe tracks its own store (`crates/server/tests/health_probe.rs:1104`). No weakened abuse-case assertion, new missing security test, or threat-model update is indicated (§14.4 Denial of service; §14.6–14.7 abuse-case verification).

Reading-only review; no builds or tests run. Frozen `gate-logs/C4-ci.log` records all 14 health-probe tests passing; `C4-verify` reports green-only evidence, not an isolated red→green run.
<!-- pdca:leaf-complete -->

## 6. NEEDS-HUMAN — items the human must clear before sign-off
- [ ] C5 Causal adequacy — Decide whether four churn processes holding 16,000 ports belong to the required envelope — 11/50 patched runs exhaust the permitted eight-attempt retry budget; brief.md:18, crates/server/tests/health_probe.rs:202, crates/server/tests/health_probe.rs:343, reviewer-evidence/green-stress.log:67.
- [ ] Validation — fitness-to-purpose — Confirm that this test-only recovery and the observed stress results are representative of CI needs — local runs establish behavior under measured workloads, not the eventual CI flake rate; brief.md:10, brief.md:25, reviewer-evidence/light-green-stress.log:52.
- [ ] **The regression test can pass without the retry it is named for ever running** (`crates/server/tests/health_probe.rs:277`, `:1088`, `:1112`). `a_taken_health_port_is_retried_on_a_fresh_address` checks only the outcome: the returned address is not `taken`, and it tracks this test's store. It never checks that `taken` was tried and lost. Concrete case, built and run: in the helper I replaced `match first.take() { Some(addr) => addr, None => reserve_addr().await }` with `let _ = first.take(); reserve_addr().await`. The test still **passes 1/1**: the helper never touches the foreign port, and the retry path goes unexercised. C4-verify is green-only (see below), so this test is the only deterministic guard of the retry, and a later refactor could empty it silently. Low-severity fix: have the helper expose its `lost` addresses (or attempt count), and assert `lost == [taken]` in the regression test. Low severity, and a reasonable candidate for rejecting with a recorded reason: the helper the 13 other tests use is correct as written.

## 7. Proven / not proven
- Proven by which oracle: gates overall = pass (stub oracles).
- Unproven / needs manual run: anything flagged in §6.

## 8. Ready-to-ship attachments
- patch.diff
- tracker-comment.md     (ALWAYS, every tracker item)
- build-notes.md         (builder rationale — for the human, not the reviewer)

## 9. Check sign-off                     ← human completes Check here
- Disposition confirmed / overridden:
- Outcome: iterated-to-Do
- Iteration delta (if iterating): Make the regression test a_taken_health_port_is_retried_on_a_fresh_address (health_probe.rs:1088) prove that the retry happened, not just the outcome. Assert that the first attempt was handed the taken port and was refused, and that the helper then retried on a fresh address: for example, have the helper report its attempt count or the addresses it tried, and assert attempts >= 2 with the first equal to `taken`. A version without the retry must fail this test. Keep the rest: the retry design, the bounded joins, and the stress evidence. The extreme 4-churner envelope (11/50 exhausting the 8-attempt budget) is accepted as outside the requirement; do not raise the budget for it.
- By / date: Eduard Ralph / 2026-12-06

## 10. Act candidates (hints for the next Act review)
- (empty is the common case)
