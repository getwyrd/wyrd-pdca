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
- C4 Wyrd gate: cargo xtask ci (fmt/clippy/build/test/deny/conformance): unverifiable — gate exceeded its 7200s timeout
- C4 per-fix red->green: this patch's test red pre-fix, green post-fix: pass —                as its own file to earn the full red->green.
- C4 diff coverage: changed lines executed by the patch's tests: pass — diff coverage n/a — no production Rust lines changed
- C5 surviving mutants on the bundle diff (cargo mutants --in-diff): pass —  INFO No mutants to filter

## 4. Conformance (Check — stack)
- T1 Structure: none — (no gate configured)
- T2 Shape: none — (no gate configured)
- T3 Runtime: none — (no gate configured)
- T4 batched multi-pass rubric review (3x codex, union, triaged): pass — review-branch: 0 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/development/wyrd/wyrd-pdca/results/issue_
- T4 contribution artifacts complete (user-impact opener + tracker id in both): deferred — pr-description.md not drafted yet — the substantive T4 audit of the contribution artifacts runs at publish
- T4 tikv feature compiles (crate + server selection arms): pass —     Finished `dev` profile [unoptimized + debuginfo] target(s) in 11.00s
- T5 Judgment: none — reviewer + human sign-off
- T5 judgment: → see §5.

## 5. Advisory review (artifact-only, decorrelated)
Reviewer ran without build-notes.md. Summary:

The #1125 test-only fix for stolen health-probe ports passes independent red→green stress testing; complete repository CI and human fitness acceptance remain outstanding.

| Item | Verdict | Basis |
|------|---------|-------|
| C1 Spec | PASS | The accepted scope preserves configured-address assertions and parallel execution, with the eight-attempt design and extreme-load exclusion already settled (`brief.md:10`, `brief.md:21`, `brief.md:41`). |
| C2 Reproduction (red pre-fix) | PASS | Stashing the patch reproduced 3 failures in 50 parallel runs: two `Unimplemented` responses and one connection reset (`pdca-reviewer-1125-work/red-02.log:15`, `pdca-reviewer-1125-work/red-16.log:15`, `pdca-reviewer-1125-work/red-27.log:15`). |
| C3 Change | PASS | The change stays within the authorized test file and preserves both the configured-address contract and intentional bind-failure coverage (`patch.diff:1`, `target/crates/server/tests/health_probe.rs:305`, `target/crates/server/tests/health_probe.rs:1003`). |
| C4 Verification (red→green) | NEEDS-HUMAN | Obtain a complete CI result from an intact checkout — patch-specific stress is green, but frozen CI timed out and local CI encountered a missing RustSec gitlink before reaching the reviewer's time limit during DST (`gate-logs/C4-ci.log:7`, `pdca-reviewer-1125-work/ci.log:3968`, `pdca-reviewer-1125-work/ci.log:4769`). |
| C5 Causal adequacy | PASS | Port ownership is established before dialing, and only an actual `AddrInUse` retries; the regression requires the occupied first attempt and subsequent recovery, addressing the allocation race without an optional-capability fallback (`target/crates/server/src/dserver.rs:993`, `target/crates/server/tests/health_probe.rs:324`, `target/crates/server/tests/health_probe.rs:339`, `target/crates/server/tests/health_probe.rs:1111`). |
| T1 Structure | PASS | State remains local to each test/attempt through the existing `ChunkStore` seam; no production API, dependency, global state, or architecture-document surface changes (`target/crates/server/tests/health_probe.rs:164`, `target/crates/server/tests/health_probe.rs:282`). |
| T2 Shape | PASS | Existing cases share one retry implementation while retaining their assertions; formatting and workspace clippy pass (`target/crates/server/tests/health_probe.rs:240`, `pdca-reviewer-1125-work/fmt.log:2`, `pdca-reviewer-1125-work/ci.log:282`). |
| T3 Runtime | PASS | All 14 patched tests passed in every one of 50 parallel stress runs; startup waits and both new shutdown joins are bounded and checked (`pdca-reviewer-1125-work/stress-summary.log:3`, `target/crates/server/tests/health_probe.rs:324`, `target/crates/server/tests/health_probe.rs:1154`, `target/crates/server/tests/health_probe.rs:1160`). |
| T4 Contribution | N/A | Contribution artifacts are intentionally drafted after Check; their substantive audit must rerun at publish (`gate-logs/T4-contribution.log:10`). |
| T5 Judgment | PASS | Both carry-forward corrections are satisfied; affected-path history and every returned closed/unmerged PR candidate's changed-file list were checked, with no rejected work touching this path (`brief.md:35`, `brief.md:41`, `target/crates/server/tests/health_probe.rs:1111`, `pdca-reviewer-1125-work/prior-art.log:3`, `pdca-reviewer-1125-work/prior-art.log:16`). |
| Validation — fitness-to-purpose | NEEDS-HUMAN | Confirm the demonstrated recovery meets ordinary parallel-CI reliability needs — real-socket evidence supports the accepted workload, but operational fitness remains a maintainer decision (`brief.md:10`, `pdca-reviewer-1125-work/stress-summary.log:1`). |

No confirmed implementation defect was found. The two outstanding decisions concern complete repository verification and operational acceptance; neither is a request to change the accepted retry design.

- **Independent reproduction and recovery:** `pdca-reviewer-1125-work/stress.py` stashed the supplied patch, rebuilt the original suite, restored the patch, and rebuilt the fixed suite. Each leg ran 50 times with `--test-threads=16 --nocapture` against one competing process repeatedly binding 256 loopback listening sockets, holding each batch for 1 ms, then closing it. The original suite failed 3/50 times (6%); the patched suite passed 50/50, including the forced occupied-port regression every time. Green logs contain 52 successful-retry notices, including the 50 deliberately forced collisions. The restored source hash matches the original patched source (`pdca-reviewer-1125-work/stress-summary.log:4`). This supplies the red leg missing from the frozen verifier's explicitly green-only result (`gate-logs/C4-verify.log:293`).
- **CI limitation, not a patch defect:** the independent `WYRD_TIKV_TOOLCHAIN=1 cargo xtask ci` rerun passed formatting, workspace lint/build, all 14 health-probe tests, both feature compilation checks, dependency-usage scanning, conformance vectors, and static-state/deployment scans (`pdca-reviewer-1125-work/ci.log:3112`, `pdca-reviewer-1125-work/ci.log:4084`, `pdca-reviewer-1125-work/ci.log:4185`, `pdca-reviewer-1125-work/ci.log:4187`). The snapshot's `git ls-files -s -- .github/advisory-db` returns empty; this causes the unmodified advisory-index test and pin preparation to fail, leaving the dependency audit unexercised (`pdca-reviewer-1125-work/target-state.log:2`, `target/xtask/tests/advisory_db.rs:67`, `pdca-reviewer-1125-work/ci.log:4192`). The rerun then reached its explicit 300-second review bound during `drain_ceiling_refusal_is_confirmed_on_the_segment`; DST did not finish. The frozen run instead timed out after 7,200 seconds in `request_capacity_planes` (`gate-logs/C4-ci.log:3430`). To discharge C4, obtain completing `WYRD_TIKV_TOOLCHAIN=1 cargo xtask ci` output from the authoritative checkout with its RustSec gitlink intact. Neither environment limitation establishes a defect in this test-only patch.
- **Remaining evidence:** all seven supplied gate logs were readable. Diff coverage is N/A because no production Rust lines changed (`gate-logs/C4-diff-cov.log:10`). An independent `cargo mutants --in-diff patch.diff --list` also found no mutants, so this is not mutation-based proof of test strength (`pdca-reviewer-1125-work/mutants.log:2`). The frozen batched review reports three clean passes (`gate-logs/T4-batch-review.log:10`). The path-specific history query returned 11 commits; the full-path closed-PR search found merged [#587](https://github.com/getwyrd/wyrd/pull/587), and changed-file lists for all 25 returned closed/unmerged search candidates contained no affected-path match (`pdca-reviewer-1125-work/prior-art.log:15`). No additional `INTEGRATION.md` was present in the supplied target. Source citations above resolve within the supplied target; its affected file matches both patch blob identities. The missing advisory gitlink is a snapshot caveat, not stale source evidence against this patch.

<!-- pdca:leaf-complete -->

### Advisory — adversary

# Adversarial review: issue 1125 / health-probe-port-race

**Verdict: I tried to refute the evidence, the fix and the regression test, and could not.** I re-ran red→green myself: I built the test binary from a copy of `$PDCA_TARGET` and ran it under a process that keeps taking ephemeral ports. I also built origin/main (`HEAD` = c4644a2), ran it the same way, and broke the helper in three ways (mutants). The one open item is about the gates, not the code.

## The evidence

- **Stress run, red→green, reproduced here.** The test binary runs with full parallelism while one churner process keeps 2000 `127.0.0.1:0` listeners bound and replaces them in a tight loop. origin/main `crates/server/tests/health_probe.rs` failed **23/40** runs. The failures were spread over 9 different tests, so the race is real and affects the whole binary. With the patch it passed **40/40**. That is the brief's falsifiability criterion, confirmed by my own run rather than taken from build-notes.
- **The regression test checks the retry, not just the outcome.** `a_taken_health_port_is_retried_on_a_fresh_address` (`crates/server/tests/health_probe.rs:1059`) failed against each of three broken helpers:
  - M1: `HEALTH_BIND_ATTEMPTS = 1` (`:202`) panics at `:351`, "lost all 1 addresses".
  - M2: the helper ignores `first` (`:287`) and reserves a fresh port. `lost.first()` is `None` and the assert at `:1112` fails.
  - M3: the witness wait (`:324`) is replaced by `bound = true`, which is the origin/main behaviour. The same assert at `:1112` fails, with `lost=[]`.

  The test drives the same helper chain the other 12 tests use (`serve_controllable` → `serve_controllable_bounded` → `serve_controllable_trying_first(.., None)`), not a copy, and runs the real `DServer::serve`.

## The fix

I looked for an input that breaks it and found none.

- **Is the witness sound?** I checked whether `health()` can fire before or without the probe bind. It cannot:
  - In `serve`, `health()` is called in exactly one place, the readiness refresher (`crates/server/src/dserver.rs:1087`).
  - The refresher is spawned only after `TcpListener::bind(health_bind)` succeeds (`dserver.rs:993-999` → `:1041`).
  - On a bind failure, `serve` returns before the refresher exists, and that drops the only `Arc` holding the witness sender. So `wait_for` returns `Err` only when the bind failed.
  - `bind` (`dserver.rs:729-744`) and `register` (`dserver.rs:897-906`) never call `health()`.
  - The data-plane `Health` RPC (`crates/chunkstore-grpc/src/server.rs:203-209`) needs a client, and none exists while the helper waits.
- **Does the wrapper drop behaviour?** `ChunkStore` has exactly five required methods, ending with `health` at `crates/traits/src/lib.rs:1180`, and `WitnessedStore` (`health_probe.rs:164`) forwards all five. Nothing that `ControllableStore` overrides falls back to a trait default.
- **Other attacks I tried:**
  - Another socket holding the port (a reservation, another test's data plane, a client's outbound port, a `0.0.0.0` or `[::]` bind): on Linux each of these makes the probe bind fail with `AddrInUse`, which is retried at `:340`.
  - Any other `serve` error still panics.
  - The witness fires when `health()` is entered, so a `Stalling` store cannot hang the helper.
  - No test asserts the server's initial NOT_SERVING state (it fails closed until the first health read), so waiting for the first `health()` read hides nothing a test checks. `:870` already tolerates that state.
  - `a_health_bind_failure_revokes_the_registration` (`:1003`, `:1042`) now holds its blocker port the whole time and keeps its meaning.
  - The only remaining caller of `reserve_addr` is the retry loop (`:287`).
- **Heavier load fails only where iteration 2 accepted it.** With two churners holding about 12k ports, the patched binary failed 3/30 runs. All 4 failing tests in those runs exhausted the 8-attempt retry budget (`:351`); I saw no witness timeout, no non-`AddrInUse` error, no `Unimplemented`, and no "cannot connect". Iteration 2 accepted this extreme-load envelope, so I am not raising it. One detail: some failure lists contain the same port twice in a row, for example `34421, 34421`. When the kernel is nearly out of ports it hands back the port just lost, so even skipping already-lost ports in the reservation would not change this envelope.

## The verdict and gate claims

- NEEDS-HUMAN [human] — The C4-ci row is gating and `unverifiable` (`check-gates.json:33-42`, timed out at 7200 s), yet `overall` is `pass`. So the brief's "every test passes in `cargo xtask ci`" is not shown by any gate.
  - What did run: fmt and clippy passed, and `health_probe` passed 14/14 in the partial run (`gate-logs/C4-ci.log:3287-3305`).
  - Where it stopped: the run hung in `request_capacity_planes`, after its tests had run for more than 60 s (`C4-ci.log:3430+`).
  - That hang does not come from this diff: the file is untouched, and that binary passed 7/7 in 0.21 s here.
  - But cargo-deny, cargo-machete and conformance never ran.

  Decide whether to re-run C4-ci before sign-off, or accept the partial run for a test-only diff. The builder has nothing to fix.
- None of the passing rows shows the regression test going red:
  - C4-verify says "green-only… per-fix RED can't be isolated" (`gate-logs/C4-verify.log`).
  - C5-mutants reports "No mutants to filter", as expected for a diff that only changes a test file.
  - C4-diff-cov is n/a.

  Read alone, the gate table proves green only. The mutant and stress runs above supply the red, so I am not raising this as a separate item.

<!-- pdca:leaf-complete -->

### Advisory — code-review

- No findings on either lens: no introduced correctness bugs or actionable reuse, simplification, or efficiency issues found. Reviewed the per-attempt witness and retry lifecycle (`crates/server/tests/health_probe.rs:164`, `crates/server/tests/health_probe.rs:275`), held-port setup (`crates/server/tests/health_probe.rs:1003`), and regression assertions and bounded shutdown joins (`crates/server/tests/health_probe.rs:1111`, `crates/server/tests/health_probe.rs:1154`) against the target source.

Frozen validation evidence: all 14 health-probe tests passed in `gate-logs/C4-ci.log`; the full CI run later timed out in `request_capacity_planes`. `gate-logs/C4-verify.log` records a green-only pass, not an isolated red-to-green result. No tests were rerun for this advisory review.

<!-- pdca:leaf-complete -->

### Advisory — security-review

Assets/boundaries: D-server fragment availability and coordination registration leases (§14.1); operator-to-D-server probes and D-server-to-L5 coordination (§14.2), exercised only in tests.

No security findings. This test-only diff has no production security effect and requires no threat-model update.

- `crates/server/tests/health_probe.rs:275` preserves the configured-address assertion, bounds retries, and retries only `AddrInUse`. The health-read witness delegates the backend result unchanged (`:192`); the target binds the probe before starting that reader (`crates/server/src/dserver.rs:993`). The new regression verifies the refused first address and subsequent retry (`crates/server/tests/health_probe.rs:1111`). No boundary check is weakened (§14.2; §14.6 abuse-case regression principle).
- Existing defensive assertions remain effective: unhealthy/erroring and stalled probes fail closed (`crates/server/tests/health_probe.rs:502`, `:685`), held Watch streams exhaust the concurrency limit (`:754`), connected watchers cannot pin shutdown (`:623`), and a failed bind revokes registration (`:1037`). The changed setup does not bypass these assertions (§14.4 Denial of service; §14.5 Write-path DoS / resource exhaustion; §14.6–14.7). No new abuse-case coverage gap was identified.

Reading review only; no builds or tests run. Frozen `gate-logs/C4-ci.log` records all 14 health-probe tests passing, but the overall CI gate timed out. `gate-logs/C4-verify.log` reports green-only verification, not an isolated red-to-green proof.

<!-- pdca:leaf-complete -->

## 6. NEEDS-HUMAN — items the human must clear before sign-off
- [x] C4 Verification (red→green) — Obtain a complete CI result from an intact checkout — patch-specific stress is green, but frozen CI timed out and local CI encountered a missing RustSec gitlink before reaching the reviewer's time limit during DST (`gate-logs/C4-ci.log:7`, `pdca-reviewer-1125-work/ci.log:3968`, `pdca-reviewer-1125-work/ci.log:4769`).
- [x] Validation — fitness-to-purpose — Confirm the demonstrated recovery meets ordinary parallel-CI reliability needs — real-socket evidence supports the accepted workload, but operational fitness remains a maintainer decision (`brief.md:10`, `pdca-reviewer-1125-work/stress-summary.log:1`).
- [x] The C4-ci row is gating and `unverifiable` (`check-gates.json:33-42`, timed out at 7200 s), yet `overall` is `pass`. So the brief's "every test passes in `cargo xtask ci`" is not shown by any gate.
- [x] C4 Wyrd gate: cargo xtask ci (fmt/clippy/build/test/deny/conformance) unverifiable — gate exceeded its 7200s timeout

## 7. Proven / not proven
- Proven by which oracle: gates overall = pass (stub oracles).
- Unproven / needs manual run: anything flagged in §6.

## 8. Ready-to-ship attachments
- patch.diff
- tracker-comment.md     (ALWAYS, every tracker item)
- build-notes.md         (builder rationale — for the human, not the reviewer)

## 9. Check sign-off                     ← human completes Check here
- Disposition confirmed / overridden: accepted. §6 cleared:
  (1) C4-ci never finished: it was killed at 7,200 s, stuck in request_capacity_planes (five tests "running for over 60 seconds"). That is the known hang #835, which no job timeout guards. The patch only touches crates/server/tests/health_probe.rs, and all 14 health-probe tests passed inside that same CI run. The PR's own CI runs the full suite.
  (2) The "overall pass while C4-ci is unverifiable" item is the same cause as (1). The rollup flaw is a harness issue, not a defect in this contribution.
  (3) The C4 verification red→green was shown independently. The reviewer's stress run gave 3/50 failures on main and 50/50 passes with the patch. The adversary's run gave 23/40 failures on main, and the regression test failed against all three broken helpers, including the no-retry one.
  (4) Fitness for purpose: accepted. A bounded retry (8 attempts) that fires only on AddrInUse fixes the port race under ordinary parallel CI. The extreme churn envelope was accepted as out of scope in round 2.
- Outcome: merged-wider
- Iteration delta (if iterating):
- By / date: Eduard Ralph / 2026-12-06

## 10. Act candidates (hints for the next Act review)
- (empty is the common case)
