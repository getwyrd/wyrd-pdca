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
- T4 batched multi-pass rubric review (3x codex, union, triaged): fail — review-branch: 3 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/development/wyrd/wyrd-pdca/results/issue_
- T4 contribution artifacts complete (user-impact opener + tracker id in both): deferred — pr-description.md not drafted yet — the substantive T4 audit of the contribution artifacts runs at publish
- T4 tikv feature compiles (crate + server selection arms): pass —     Finished `dev` profile [unoptimized + debuginfo] target(s) in 10.82s
- T5 Judgment: none — reviewer + human sign-off
- T5 judgment: → see §5.

## 5. Advisory review (artifact-only, decorrelated)
Reviewer ran without build-notes.md. Summary:

Issue #1125: the test-only health-probe port-race fix passes independent red→green stress, with one shutdown-wait defect remaining in its new regression test.

| Item | Verdict | Basis |
|------|---------|-------|
| C1 Spec | PASS | Reliable parallel tests must retain configured-address probing and intentional bind refusals; the brief defines a falsifiable, bounded test-only scope (brief.md:10, brief.md:17, brief.md:25). |
| C2 Reproduction (red pre-fix) | PASS | With the patch stashed, real loopback port churn caused the reported connection-timeout symptom in 10/20 complete suite runs, establishing the pre-fix failure independently (reviewer-red-stress.log:23, reviewer-red-stress.log:519). |
| C3 Change | PASS | The change stays within the permitted test file and preserves both the occupied-port registration-revocation test and the ephemeral-address refusal (patch.diff:1; crates/server/tests/health_probe.rs:995, crates/server/tests/health_probe.rs:1128). |
| C4 Verification (red→green) | PASS | Identical stress conditions changed 10/20 failures to 0/20 after restoration; all 14 patched tests ran each time, and independent lint/validator checks passed (reviewer-red-stress.log:519; reviewer-green-stress.log:419; reviewer-checks.log:234). |
| C5 Causal adequacy | PASS | A foreign listener cannot supply this attempt's store witness: the production health bind precedes the first store read, and only AddrInUse permits retry; the occupied-data-port regression also checks this store's status transition (crates/server/src/dserver.rs:993, crates/server/src/dserver.rs:1087; crates/server/tests/health_probe.rs:316, crates/server/tests/health_probe.rs:331, crates/server/tests/health_probe.rs:1104). |
| T1 Structure | PASS | The ownership witness is local to the test helper and preserves the store seam; no production API, dependency direction, or global synchronization changes (crates/server/tests/health_probe.rs:161, crates/server/tests/health_probe.rs:274; patch.diff:1). |
| T2 Shape | PASS | Formatting, spelling, scoped clippy, and actual repository-hygiene scans pass; the changed test retains its unsafe-code prohibition (reviewer-checks.log:1, reviewer-checks.log:234, reviewer-checks.log:252; crates/server/tests/health_probe.rs:32). |
| T3 Runtime | FAIL | A shutdown regression can hang the new test indefinitely because both new serve-task joins lack deadlines, contrary to the standing await rule (crates/server/tests/health_probe.rs:1118, crates/server/tests/health_probe.rs:1120; AGENTS.md:196). |
| T4 Contribution | FAIL | The batch review's three entries reduce to one grounded, unresolved await-discipline finding, so its disposition is still owed; path-based prior-art checks are complete and contribution-artifact auditing is N/A until publish (gate-logs/T4-batch-review.log:13; AGENTS.md:221; reviewer-prior-art.json:2; gate-logs/T4-contribution.log:10). |
| T5 Judgment | NEEDS-HUMAN [impl] | Bound the new shutdown joins and retain cancellation control on timeout/drop — a server that fails to stop must fail this regression promptly instead of hanging CI (crates/server/tests/health_probe.rs:1117; AGENTS.md:196). |
| Validation — fitness-to-purpose | NEEDS-HUMAN | Accept whether the demonstrated parallel-CI reliability improvement satisfies #1125 — real port churn changed 10/20 failures to 0/20 while configured-address and negative-case coverage remained exercised (brief.md:10; reviewer-red-stress.log:519; reviewer-green-stress.log:423). |

One implementation finding remains: **P2 — bound both new shutdown joins.** At `crates/server/tests/health_probe.rs:1118` and `crates/server/tests/health_probe.rs:1120`, bare `handle.await` and `foreign_handle.await` can wait forever if either serve task stops honoring shutdown. The first wait also prevents the foreign server's shutdown signal from being sent. Give both waits finite deadlines, retain handles so unfinished tasks can be aborted, and surface join/serve failures. The nearby existing shutdown test demonstrates a bounded join at `crates/server/tests/health_probe.rs:615`. This is one finding, represented in T3/T4 and routed for builder iteration through T5; the three frozen batch entries are duplicates, not three defects. No recorded tracked-issue deferral for this finding appears in the supplied evidence.

The independent execution supports the port-race fix. `python3 reviewer-stress.py` stashed only the supplied change, built the base, ran 20 complete binaries with `--test-threads=16`, restored the patch, rebuilt, and repeated the same 20 runs. Four competing processes each held 512 real `127.0.0.1:0` sockets and continually closed/rebound them; each binary had a 30-second watchdog. The base failed 10/20 runs with the five-second health-connect timeout; the patched suite passed 20/20, including its foreign-data-plane regression. No watchdog fired. The script verified the restored diff was byte-identical to the initial diff (`reviewer-stress.py:93`, `reviewer-stress.py:104`; `reviewer-stress-summary.json:1`). This exercises the forbidden port theft on the real socket stack, with no tool alias or simulated topology substituting for it.

Independent checks also passed: `git diff --check`, workspace format checking, spelling of the changed file, `cargo clippy -p wyrd-server --test health_probe --locked --offline`, the actual hygiene guards invoked by `cargo xtask ci-dry-run`, `cargo xtask conformance`, `cargo xtask statics`, and `cargo machete` (`reviewer-checks.log:1`, `reviewer-checks.log:236`, `reviewer-checks.log:255`, `reviewer-checks.log:259`, `reviewer-checks.log:265`). The dry-run executed its guards; its printed workspace build/test commands are not counted as executions.

The frozen gates support the following narrower conclusions; their instance-root wrappers were not available in this target, and their logs were inspected:

| Gate | Verdict | Basis |
|------|---------|-------|
| C4-ci | PASS | Frozen full CI output includes all 14 health-probe tests passing and ends with all checks passed (gate-logs/C4-ci.log:3287, gate-logs/C4-ci.log:3305, gate-logs/C4-ci.log:5298). |
| C4-verify | PASS | Frozen evidence proves green only and explicitly disclaims an isolated red run; the independent stress above supplies red→green without moving the regression out of the brief's required file (gate-logs/C4-verify.log:293; reviewer-red-stress.log:519; reviewer-green-stress.log:423). |
| C4-diff-cov | N/A | No production Rust lines changed, so the gate measured no diff coverage (gate-logs/C4-diff-cov.log:10). |
| C5-mutants | N/A | No mutants were available to filter; this supplies no mutation-based adequacy claim (gate-logs/C5-mutants.log:11). |
| T4-batch-review | FAIL | All three entries identify the same two unbounded joins, independently grounded above (gate-logs/T4-batch-review.log:13; crates/server/tests/health_probe.rs:1118). |
| T4-contribution | N/A | Contribution artifacts are absent by design; their substantive audit must re-run at publish (gate-logs/T4-contribution.log:10). |
| host-tikv | PASS | Frozen output shows both requested feature builds finishing successfully; it does not claim a live TiKV integration run (gate-logs/host-tikv.log:111, gate-logs/host-tikv.log:210). |

The complete local CI command was not claimed as re-run: the disposable target also omits the `.github/advisory-db` gitlink needed by its advisory-pin step (`git ls-files -s -- .github/advisory-db` returned no entries; `xtask/src/main.rs:2012`). That is a snapshot limitation, not a patch defect; the frozen CI log records the actual dependency wall succeeding (`gate-logs/C4-ci.log:4592`, `gate-logs/C4-ci.log:4637`). The source otherwise matches the supplied patch, reverse-application checking succeeds, the independent compile succeeds, and the final target retains exactly its original uncommitted patch. Source citations above are relative to `$PDCA_TARGET`; evidence-file citations are relative to this review directory.

Prior art was checked by affected path, beyond the brief's open-PR statement. GitHub's commits endpoint filtered by `crates/server/tests/health_probe.rs` at base `c4644a2d92a3a4058684ecf9b65172e86ca5b54b` returned 11 history entries, including the original health-probe work and its readiness/shutdown corrections. The closed/unmerged PR query returned 25 PRs; their paginated changed-file lists contained no occurrence of the affected path (`reviewer-prior-art.json:4`, `reviewer-prior-art.json:61`). No rejected alternative for this path was found. The brief names no external dependency, and real compilation and socket execution discharged the dependencies of this test-only fix. The C5 capability-probe smell does not apply: the retry handles an address-allocation race explicitly allowed by the brief, rather than guarding a capability guaranteed to exist. No `INTEGRATION.md` was present in the supplied target; mandatory human fitness sign-off remains in the table.

<!-- pdca:leaf-complete -->

### Advisory — adversary

# Adversarial review — issue 1125 / health-probe-port-race

**Verdict: I could not refute the fix.** I tried to break the red→green evidence, the witness reasoning, and the edge cases, and none of it held. The one actionable item is the T4 gate's existing blocking finding (third-from-last bullet). The fix is test-only, so all line references are in `crates/server/tests/health_probe.rs` unless another file is named. I rebuilt everything in a throwaway scratch copy, which I have since deleted.

- **The gate never proved the red leg, so I ran it myself (not a refutation).** The C4-verify log says `PASS (green-only) … the per-fix RED can't be isolated`, so its "pass" row shows nothing about red. To test the claim at `health_probe.rs:1044-1045`, I replaced the body of `serve_controllable_trying_first` (`health_probe.rs:267-347`) with the pre-#1125 behaviour: one attempt, no witness, same signature. Against that version, `a_taken_health_port_is_retried_on_a_fresh_address` failed 3 out of 3 runs. Each failure was at the `wait_for_check` expect (`health_probe.rs:386`) with `Status { code: Unimplemented }`, which is the claimed symptom. The patched helper passes. The deterministic red claim holds.
- **The brief's stress test (posture (b)) also checks out.** The origin/main binary failed 2 of 30 runs with no outside load, and the two failures are the two #1125 symptoms: `Watch … Unimplemented` (pre-fix `:494`) and `connect to the configured health endpoint within budget: transport error`. With a port churner running (4 processes × 2 threads, each holding a rotating set of 1500 listening `127.0.0.1:0` sockets), it failed 28 of 30 runs, across 10 of the 12 server tests. The patched binary passed 100 of 100 runs without the churner and 100 of 100 with it. In 15 `--nocapture` runs under churn, the helper printed `retrying on a fresh address (#1125)` 71 times and never failed. So the race does happen, and the retry path is what turns it green.
- **The witness claim holds (`health_probe.rs:158-163`).** The claim is: if the witness fires, this server holds the configured port. In production, the only `health()` read in `serve` is the refresher at `crates/server/src/dserver.rs:1087`. That task is spawned at `dserver.rs:1041`, after the probe bind at `dserver.rs:993`, and the bind-failure `return` at `dserver.rs:995-997` comes before it.
  - The only other `store.health()` caller is the data-plane RPC at `crates/chunkstore-grpc/src/server.rs:209`. It needs a client, and none can exist before the helper returns: each attempt has its own `MemCoordination` (`health_probe.rs:286`), so nothing else can discover the endpoint.
  - The `ChunkStore` trait has exactly the five methods `WitnessedStore` forwards (`crates/traits/src/lib.rs:1147-1180`), so no default method behaves differently.
  - `send_replace` (`health_probe.rs:194`) cannot fail after the receiver is dropped.
  - The `AddrInUse` downcast at `health_probe.rs:331` works because `dserver.rs:997` boxes the `io::Error` directly. The 71 observed retries confirm this.
  - The helper depends on production binding before it spawns the refresher. The new regression test pins that order: if production reversed it, the helper would hand back the taken port, and the test would go red with `Unimplemented`.
- **Edge cases I tried (none broke the fix):**
  - *Self-theft:* the server's own data-plane bind on `:0` (`health_probe.rs:287`) is given the port just reserved for health. The bind then fails with `AddrInUse` and the helper retries, as designed.
  - *Retries running out:* under heavy churn I measured about 0.4 retries per helper call. The chance of losing all 8 attempts (`HEALTH_BIND_ATTEMPTS`, `health_probe.rs:202`) is negligible.
  - *Production ignores `with_health_bind`:* the witness still fires, but the test dials the configured address and fails, so the regression is still caught.
  - *Non-`AddrInUse` failure:* it panics at `health_probe.rs:340`. No test covers that branch. A mutant that retried on every error would still end in the panic at `health_probe.rs:343`, only with a less specific message, so this is not a defect.
  - *Cleanup of failed attempts:* `serve` takes ownership of the server, so a failed attempt releases its data listener and its store reference.
- **The brief's meanings are kept.**
  - The "configured address" assertion stays at `health_probe.rs:297-301`.
  - `a_health_bind_failure_revokes_the_registration` now holds its blocker continuously from `health_probe.rs:995` to `:1034`, which also closes that test's own reserve-then-rebind window.
  - `an_ephemeral_health_bind_refuses_at_the_builder` is untouched.
  - One behaviour change: the helpers now return only after the first `health()` read has started, so no test can see the initial fail-closed NOT_SERVING state any more. No test asserted that state before the fix either (`health_probe.rs:861-863` already tolerated it), so no coverage is lost.
- NEEDS-HUMAN [impl] — This repeats the T4-batch-review gate's blocking finding, which is the only failing gating row in `check-gates.json`. The two joins at `health_probe.rs:1118` and `:1120` (`let _ = handle.await;`, `let _ = foreign_handle.await;`) have no timeout. That breaks the letter of the rubric's *await discipline* rule.
  - In practice neither join can hang. The patched server's health drain is capped by `HEALTH_SHUTDOWN_GRACE` (`dserver.rs:1256-1259`, `:1331`). The foreign server has no probe surface, and after the fix no client ever connects to it.
  - Nine older tests use the same unbounded pattern (for example `health_probe.rs:437` and `:504`); changing those is out of scope.
  - The cheapest fix is to wrap both joins in `tokio::time::timeout(..)`, as `health_probe.rs:615` already does, rather than record a rejection.
- **Three "pass" rows prove nothing about this fix (not a defect).** C4-diff-cov reports "no production Rust lines changed", C5-mutants reports "No mutants to filter", and C4-verify is green-only. The fix rests on C4-ci (14/14 `health_probe` tests, including the new one, at `gate-logs/C4-ci.log:3287-3298`) plus the red and stress runs I reproduced above.

To summarise: I tried to break (1) the red leg, (2) the statistical red→green, (3) the witness logic against `DServer::serve`, and (4) the edge cases above. I could not break any of them. The only open item is the T4 timeout nit.
<!-- pdca:leaf-complete -->

### Advisory — code-review

- NEEDS-HUMAN [impl] — `crates/server/tests/health_probe.rs:1118` and `crates/server/tests/health_probe.rs:1120`: Bound the new regression test's shutdown joins. Both raw `JoinHandle` awaits can hang the test binary indefinitely if shutdown stops progressing, and `let _ =` silently discards task panics and server errors. This violates the standing await-discipline rubric. Apply a timeout and assert both result layers, following the existing pattern at `crates/server/tests/health_probe.rs:615`; retain handles so timed-out tasks can be aborted. The three frozen batch-review entries describe this same finding.

No additional introduced correctness defects or substantive reuse, simplification, or efficiency findings identified. Reviewed the target source and frozen gate evidence; tests were not rerun.

<!-- pdca:leaf-complete -->

### Advisory — security-review

Assets/boundaries touched: test-only D-server fragment availability and coordination registration leases (§14.1), exercising the D-server, operator-probe, and coordination boundaries (§14.2); no production boundary changes.

- No security findings; this test-only diff has no production security effect. The retry helper accepts only `AddrInUse` failures and bounds attempts (`crates/server/tests/health_probe.rs:276`, `crates/server/tests/health_probe.rs:331`); the witness preserves backend health results (`crates/server/tests/health_probe.rs:192`). Existing assertions still require fail-closed readiness after errors and stalls, rejection beyond the probe concurrency bound, and registration revocation after a failed bind (`crates/server/tests/health_probe.rs:494`, `crates/server/tests/health_probe.rs:677`, `crates/server/tests/health_probe.rs:746`, `crates/server/tests/health_probe.rs:1029`). No defence is weakened under §14.4 Denial of service or §14.5 Write-path DoS / resource exhaustion; no abuse-case assertion is removed or newly required by this change (§14.6–§14.7). No dependency, credential handling, transport policy, or threat-model update is introduced.

Read-only review against the target threat model, SECURITY.md, and relevant ADRs. Frozen `gate-logs/C4-ci.log` records all 14 health-probe tests passing. No builds or tests were run for this review.

<!-- pdca:leaf-complete -->

## 6. NEEDS-HUMAN — items the human must clear before sign-off
- [ ] T5 Judgment — Bound the new shutdown joins and retain cancellation control on timeout/drop — a server that fails to stop must fail this regression promptly instead of hanging CI (crates/server/tests/health_probe.rs:1117; AGENTS.md:196).
- [ ] Validation — fitness-to-purpose — Accept whether the demonstrated parallel-CI reliability improvement satisfies #1125 — real port churn changed 10/20 failures to 0/20 while configured-address and negative-case coverage remained exercised (brief.md:10; reviewer-red-stress.log:519; reviewer-green-stress.log:423).
- [ ] This repeats the T4-batch-review gate's blocking finding, which is the only failing gating row in `check-gates.json`. The two joins at `health_probe.rs:1118` and `:1120` (`let _ = handle.await;`, `let _ = foreign_handle.await;`) have no timeout. That breaks the letter of the rubric's *await discipline* rule.
- [ ] `crates/server/tests/health_probe.rs:1118` and `crates/server/tests/health_probe.rs:1120`: Bound the new regression test's shutdown joins. Both raw `JoinHandle` awaits can hang the test binary indefinitely if shutdown stops progressing, and `let _ =` silently discards task panics and server errors. This violates the standing await-discipline rubric. Apply a timeout and assert both result layers, following the existing pattern at `crates/server/tests/health_probe.rs:615`; retain handles so timed-out tasks can be aborted. The three frozen batch-review entries describe this same finding.
- [ ] T4 batched multi-pass rubric review (3x codex, union, triaged) FAILED (gating) — review-branch: 3 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/development/wyrd/wyrd-pdca/results/issue_

## 7. Proven / not proven
- Proven by which oracle: gates overall = fail (stub oracles).
- Unproven / needs manual run: anything flagged in §6.

## 8. Ready-to-ship attachments
- patch.diff
- tracker-comment.md     (ALWAYS, every tracker item)
- build-notes.md         (builder rationale — for the human, not the reviewer)

## 9. Check sign-off                     ← human completes Check here
- Disposition confirmed / overridden:
- Outcome: iterated-to-Do
- Iteration delta (if iterating): Bound the new regression test's two shutdown joins (health_probe.rs:1118 `handle.await`, :1120 `foreign_handle.await`) with a timeout (tokio::time::timeout, a few seconds), and check their results instead of discarding them with `let _ =`: a panic or an error from either task must fail the test. Keep everything else, including the reserve/retry design and the stress evidence.
- By / date: Eduard Ralph / 2026-12-05

## 10. Act candidates (hints for the next Act review)
- (empty is the common case)
