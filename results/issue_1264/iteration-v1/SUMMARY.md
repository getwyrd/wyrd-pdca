# Result — issue 1264 / meter-provider-drop-tracing-deadlock

## 1. Spec (from brief.md)              ← Check verifies against THIS
- Defect: a process that builds and drops `wyrd-telemetry` meter providers can deadlock
  inside `tracing-core`, and then sits at zero CPU forever. Under `cargo xtask ci` nothing
  stops it, so the gate runs to its 7200 s outer bound (2 of 6 attempts on the 1246 cycle).
  Confirmed by gdb stacks for `crates/server/tests/request_capacity_planes.rs`. Seen in
  `custodian_day_one.rs` (13 tests frozen).
  The mechanism, verified against the pinned sources (`Cargo.lock`: `tracing-core` 0.1.36,
  `opentelemetry_sdk` 0.33.1, `tracing-opentelemetry` 0.34.0):
  1. `Dispatch::new` → `register_dispatch` takes the **write** lock on the global dispatcher
     list and holds it for the whole interest rebuild (`tracing-core-0.1.36/src/callsite.rs:551-558`,
     returns `Rebuilder::Write`).
  2. The rebuild upgrades each registered dispatcher to a temporary `Dispatch`. If another
     thread has just dropped its own handle, that temporary is the **last** reference, and
     dropping it drops the `MetricsLayer` and the `SdkMeterProvider` it owns.
  3. `SdkMeterProviderInner::drop` emits `tracing` events (`otel_info!` "MeterProvider.Drop",
     then the shutdown events; `opentelemetry_sdk-0.33.1/src/metrics/meter_provider.rs:156-181`).
  4. The first time a callsite fires in a process, `DefaultCallsite::register` calls
     `DISPATCHERS.rebuilder()`, which takes a **read** lock on the same list
     (`callsite.rs:308-340`, `:544-549`). The thread already holds it for writing, so it
     waits on itself. Every other thread that touches `tracing` then queues behind it.
  So the hazard is **a final drop under the write lock that fires any callsite not yet
  registered in this process** (once a callsite is registered, `register` takes no lock). For
  the common Prometheus drop that means the first final drop in each process, which is why it
  is rare and why it shows up as tests of one binary start and finish together. It is **not**
  limited to the first drop: the readers differ by `ExporterConfig` (`lib.rs:92-109`), and a
  later drop can take a shutdown path no earlier drop took (an OTLP or Both provider, or an
  export that fails at shutdown). That drop's callsites are still unregistered, so it can
  deadlock even after many successful drops.
  **Where providers come from.** Every provider is built by `DurabilityTelemetry::new`
  (`crates/telemetry/src/lib.rs:88-115`), and every dispatch that owns one goes through
  `metrics_layer()` (`lib.rs:127-132`). That covers `metrics_dispatch()` (`lib.rs:158-160`,
  used by `wyrd s3` at `crates/server/src/cli/s3_role.rs:88` and `d-server` at
  `cli/dserver_role.rs:235`), `CustodianService::new` / `with_logging_to`
  (`crates/server/src/custodian.rs:370-376`, `:393-402`), and about 20 test binaries that build
  a provider per test (e.g. `crates/custodian/tests/reconstruction.rs:1018`,
  `crates/server/tests/custodian_day_one.rs:674`, `crates/server/tests/request_capacity_planes.rs:380`).
- Success criterion: a new test, alone in its own test binary, forces the deadlock's timing
  deterministically against a `DurabilityTelemetry` provider, and the dispatcher registration
  completes. RED on `origin/main`: the registering thread deadlocks and the test's watchdog fails
  the process within its bound (≤ 10 s). GREEN with the fix: the test passes.
  `cargo xtask ci` stays green.
- Repo + branch target: getwyrd/wyrd @ main
- Scope: remove the deadlock at the telemetry seam (`crates/telemetry/src/lib.rs`), so that
  no process that builds `wyrd-telemetry` providers can deadlock in `tracing-core` when a
  provider's last reference is released, for every `ExporterConfig` and every dispatch shape
  above. Production code in `wyrd-telemetry` is in scope; production behaviour outside the
  crate must not change. **If the chosen change stops any OpenTelemetry internal log line
  (e.g. an exporter's shutdown failure) from reaching a role's log, `build-notes.md` must say so
  and name what is lost.** That is a sign-off item, not a silent trade. The binding test
  exercises the Prometheus provider only. `build-notes.md` must state how the change also
  covers the OTLP / Both providers, whose shutdown paths fire different callsites. In
  particular it must show the change is safe for **a first failure-path event (an OTLP export
  error at shutdown) after earlier successful drops**, from the mechanism, not from a test
  that happens to pass. An argument that rests on those callsites having been registered
  earlier does not count (see the invariant).
  **Departure from the tracker (sign-off item, not settled here).** #1264's Expected Behavior
  says "This is a test-only change", and the maintainer's last comment keeps that
  recommendation. This brief changes production code in `wyrd-telemetry` instead, for three
  reasons. (1) A test-only fix leaves no production change for C4-verify to revert, so its
  regression test cannot be scored red→green. (2) It must be repeated per test file and
  leaves the next binary that builds a provider open. (3) The roles build the same providers
  (`crates/server/src/cli/s3_role.rs:87`, `cli/dserver_role.rs:223`, `cli/custodian_role.rs:194`).
  The Plan session of 2026-12-21 chose this; the human confirms or declines it at sign-off.
  So `build-notes.md` must **open** with this departure: what production behaviour changed in
  the roles, and every OpenTelemetry log line the change stops (or "none"). If the human
  declines it, the route is `iterate-plan` back to the tracker's test-only shape, not a
  rebuild of this one. /
  out of scope: patching, vendoring or `[patch.crates-io]`-overriding `tracing-core`, or
  pinning another `tracing-core` release (0.1.37 does not fix it); a per-test or per-binary time
  limit in `cargo xtask ci` (separate follow-up named in #1264); editing the about 20 test
  files that build providers; removing the existing workaround in
  `crates/server/tests/custodian_gc.rs:1246-1276` (leave it; it is redundant once this lands);
  any change to what the roles log beyond what the fix strictly needs.

## 2. Disposition claimed               ← sign-off confirms or overrides
- Outcome: likely-fix
- Confidence: medium
- Recommendation: (set by Do)

## 3. Correctness (Check — chain)
- C1 Spec: none — brief.md
- C2 Reproduction (red pre-fix): none — (no gate configured)
- C3 Change: none — patch.diff
- C4 Wyrd gate: cargo xtask ci (fmt/clippy/build/test/deny/conformance): pass — xtask ci: all checks passed
- C4 per-fix red->green: this patch's test red pre-fix, green post-fix: unverifiable —                why this slice has no isolable red (the cargo output is above).
- C4 diff coverage: changed lines executed by the patch's tests: pass — diff coverage 82.4% — 42 of 51 instrumentable changed lines executed (floor 80%); 51 of 229 changed lines were instrumen
- C5 surviving mutants on the bundle diff (cargo mutants --in-diff): pending — deferred to the settled round (rounds = "settled")

## 4. Conformance (Check — stack)
- T1 Structure: none — (no gate configured)
- T2 Shape: none — (no gate configured)
- T3 Runtime: none — (no gate configured)
- T4 batched multi-pass rubric review (3x codex, union, triaged): fail — review-branch: 3 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_1264/review-
- T4 contribution artifacts complete (user-impact opener + tracker id in both): deferred — pr-description.md not drafted yet — the substantive T4 audit of the contribution artifacts runs at publish
- T4 tikv feature compiles (crate + server selection arms): pass —     Finished `dev` profile [unoptimized + debuginfo] target(s) in 14.64s
- T5 Judgment: none — reviewer + human sign-off
- T5 judgment: → see §5.

## 5. Advisory review (artifact-only, decorrelated)
Reviewer ran without build-notes.md. Summary:

Review #1264: remove telemetry-provider teardown deadlocks; the intended red→green is confirmed, but a new madsim teardown panic requires revision.

| Item | Verdict | Basis |
|------|---------|-------|
| C1 Spec | PASS | The hang, forced timing, ≤10-second failure bound, and all-exporter ownership invariant are explicit and falsifiable; production scope has an explicit sign-off reservation (brief.md:42, brief.md:68, brief.md:112). |
| C2 Reproduction (red pre-fix) | PASS | With production stashed and the added test retained, the test compiled, reached the last-handle-dropped stage, and exited nonzero at its five-second watchdog (reviewer-red.log:7; crates/telemetry/tests/meter_drop_under_dispatch_rebuild.rs:123). |
| C3 Change | PASS | Both changed blobs match the supplied patch; ownership is centralized at the telemetry seam and the discriminator uses pre-existing APIs, with no consumer workaround or dependency change (crates/telemetry/src/lib.rs:134, crates/telemetry/src/lib.rs:152; patch.diff:292). |
| C4 Verification (red→green) | PASS | Restoring production makes the discriminator pass in 1.00s; independent telemetry tests, clippy, fmt, docs lint and statics pass; the frozen CI log records success (reviewer-green.log:10; reviewer-checks.log:95; gate-logs/C4-ci.log:5996). |
| C5 Causal adequacy | NEEDS-HUMAN [impl] | Make teardown safe under madsim and add seeded coverage—the new concurrent release path panics before its promised error fallback, and existing DST coverage never constructs this provider (crates/telemetry/src/lib.rs:301, crates/telemetry/src/lib.rs:313; crates/dst/tests/custodian.rs:455; reviewer-madsim.log:148). |
| T1 Structure | PASS | The shared seam retains ownership across telemetry and layer clones without introducing mutable globals or reversing dependency direction; the statics scanner passes (crates/telemetry/src/lib.rs:249, crates/telemetry/src/lib.rs:267; reviewer-checks.log:128). |
| T2 Shape | PASS | The binding race stays isolated in one test binary, forbids unsafe code, asserts the forced last-drop timing, and has a process-exiting watchdog; formatting and lint checks pass (crates/telemetry/tests/meter_drop_under_dispatch_rebuild.rs:25, crates/telemetry/tests/meter_drop_under_dispatch_rebuild.rs:194; reviewer-checks.log:2). |
| T3 Runtime | FAIL | Seed-1 simulator teardown regresses from exit 0 on the base to exit 101 with the patch; this is the same defect routed through C5, not a second finding (crates/telemetry/src/lib.rs:301; reviewer-madsim-base.log:9; reviewer-madsim.log:153). |
| T4 Contribution | NEEDS-HUMAN | Confirm closed/rejected changed-file history for both affected paths—merged-history queries and closed-PR text searches ran, but text search cannot establish exhaustive rejected-file coverage (brief.md:150; reviewer-prior-art.log:2, reviewer-prior-art.log:8). |
| T5 Judgment | NEEDS-HUMAN | Approve the production-lifecycle departure from the tracker's test-only request—every provider gains a release thread, bounded 1s/6s waiting, possible completion after Drop returns, and a leak on thread-creation refusal (brief.md:112; crates/telemetry/src/lib.rs:218, crates/telemetry/src/lib.rs:299). |
| Validation — fitness-to-purpose | NEEDS-HUMAN | Accept the resulting shutdown latency and telemetry-retention tradeoffs for deployed roles—local forced-race proofs establish progress, while operational fitness and successful delivery to a live collector remain unassessed (brief.md:103; reviewer-otlp.log:8; reviewer-both.log:7). |

Source citations beginning `crates/` or `AGENTS.md` refer to the supplied `$PDCA_TARGET`. The target is readable and the changed source matches `patch.diff`; both stash controls restored the supplied patch. The frozen gate checkout and the supplied snapshot have some different transitive lockfile versions; the three mechanism-critical versions remain tracing-core 0.1.36, opentelemetry_sdk 0.33.1 and tracing-opentelemetry 0.34.0. No target-state compilation failure is being attributed to this patch.

The implementation finding is a reproducible simulator regression. `thread::Builder::spawn` at `crates/telemetry/src/lib.rs:301` panics when madsim rejects system-thread creation, before the `Err` arm at line 316 can report and leak the provider. A scratch executable links the actual target crate and madsim 0.2.34, constructs a Prometheus provider inside `Runtime::with_seed_and_config(1, ...)`, and drops it. The patched run reports the system-thread refusal and Rust's `left: -1, right: 0` assertion, exiting 101; stashing only production makes the identical executable return normally, exit 0 (`reviewer-madsim.log:148`; `reviewer-madsim-base.log:8`). This validates the batch-review report as **one distinct issue**, despite its three duplicate entries (`gate-logs/T4-batch-review.log:13`). No recorded rejection or tracked-issue deferral accompanies it. The standing requirement for seeded coverage of new concurrent paths applies (`AGENTS.md:203`).

The supplied DST suite's green result does not cover this destructor: its metric capture deliberately avoids the OpenTelemetry runtime (`crates/dst/tests/custodian.rs:455`). To repeat the independent failing probe from this review directory:

```sh
cd pdca-reviewer-1264-simprobe
RUSTFLAGS='--cfg madsim' CARGO_TARGET_DIR=../pdca-reviewer-1264-build TMPDIR="$PWD/../pdca-reviewer-1264-scratch" cargo run --offline
```

The ordinary-runtime causal repair is supported beyond the binding Prometheus test. The ownership change moves final SDK release off the registry-lock-owning thread; it neither probes optional callsites nor relies on pre-registering a known set (`crates/telemetry/src/lib.rs:240`, `crates/telemetry/src/lib.rs:303`). Separate reviewer probes retain the original gate and last-drop assertion, first complete a Prometheus release, then force an OTLP or Both release with a failing local collector endpoint. Both registrations return after approximately 6.000s, and both capture `MeterProvider.Drop.ShutdownFailed` before exiting 0 (`reviewer-otlp.log:7`; `reviewer-both.log:6`). These exercise a later failure path using the real exporter; they do not prove successful collector delivery. The original source and regression test were not modified by these probes.

The verification wrapper misclassifies a valid red leg. Its own log says `running 1 test`, reports the requested watchdog stage, and records the process's nonzero exit; its subsequent assertion that no test executed is contradicted by that output (`gate-logs/C4-verify.log:17`, `gate-logs/C4-verify.log:23`). The independent stash/restore run confirms red→green. This is a gate-classification issue, not a compile failure or a defect in the discriminator.

The remaining frozen evidence is accounted for without upgrading it to independent reruns:

- **C4-ci: PASS in the frozen log.** It records fmt, clippy, build, tests, deny, conformance, statics and DST, ending with all checks passed (`gate-logs/C4-ci.log:5996`). Independent reruns covered fmt, telemetry clippy/tests, documentation lint and statics (`reviewer-checks.log:2`, `reviewer-checks.log:95`, `reviewer-checks.log:121`). The full instance-scoped CI wrapper was not rerun.
- **C4-diff-cov: PASS in the frozen log.** Coverage is 42/51 instrumentable changed lines, 82.4%; the thread-refusal branch is missed and 178 other changed lines are unscored (`gate-logs/C4-diff-cov.log:40`, `gate-logs/C4-diff-cov.log:53`). This is no proof of simulator fallback behavior.
- **T4-batch-review: FAIL in the frozen log.** Its duplicate simulator finding is independently confirmed above; its deterministic result is not waived (`gate-logs/T4-batch-review.log:13`).
- **T4-contribution: N/A this round.** The contribution artifacts are absent by design; their substantive audit must rerun at publish (`gate-logs/T4-contribution.log:10`). No human clearance is requested for this deferral.
- **host-tikv: PASS in the frozen log.** Both requested feature-compilation commands completed; this is compilation evidence, not a live-service claim (`gate-logs/host-tikv.log:2`, `gate-logs/host-tikv.log:213`).
- **C5-mutants: N/A this round.** The row is pending for the settled round, with no execution result to assert (`check-gates.json:69`).

Prior-art checking was performed by affected path. The brief records merged and closed/rejected searches and identifies the existing per-binary workaround (`brief.md:150`; `crates/server/tests/custodian_gc.rs:1258`). Independent main-history queries returned two earlier commits for `crates/telemetry/src/lib.rs` and none for the new regression-test path; closed/unmerged PR text queries returned no matches for either path (`reviewer-prior-art.log:3`). The remaining T4 decision is specifically exhaustive closed/rejected changed-file coverage, which these text queries and the synthetic single-commit local history cannot establish.

The production-policy decision remains explicit. Normal SDK drop diagnostics reached the recorder in the binding and unit tests, and the later shutdown-failure diagnostic reached it in both exporter probes. Nevertheless, timeout can let Drop return before release finishes, and actual OS thread-creation refusal intentionally prevents SDK shutdown and its associated final export/drop diagnostics (`crates/telemetry/src/lib.rs:295`, `crates/telemetry/src/lib.rs:311`, `crates/telemetry/src/lib.rs:316`). The brief declares no external service dependency (`brief.md:136`); no collector-backed success test is claimed. `INTEGRATION.md` is absent from the supplied target, so no additional project-specific human-only checklist could be inspected. Human fitness sign-off remains outstanding.

<!-- pdca:leaf-complete -->

### Advisory — adversary

# Adversarial review: issue 1264 (meter-provider-drop-tracing-deadlock)

**What I did.** I re-ran the binding red→green myself, in a scratch clone of `$PDCA_TARGET` (offline cargo, toolchain 1.96.0). I then attacked the fix three ways:

1. The same forced race with an **OTLP** provider.
2. A **madsim** drop probe.
3. Two **release-budget mutants**.

**Result.** I could not break the deadlock fix on real OS threads. It does break inside madsim. Two of the evidence and verdict claims are also wrong, and I list them below.

- NEEDS-HUMAN [human]: `crates/telemetry/tests/meter_drop_under_dispatch_rebuild.rs:143`. The `C4-verify` row in `check-gates.json` says `unverifiable`. That is the harness misreading the output: the red leg did fail.
  - **What happened.** The red leg compiled and ran (`running 1 test`) and reached `STAGE_LAST_HANDLE_DROPPED`. The watchdog then called `process::exit(1)`, the exit the brief's Falsifiability step 4 requires. That exit comes before libtest's summary line, and `run-verify.sh` reads the missing line as "no test ran".
  - **My reproduction.** With production reverted and the test kept, it failed 3 of 3 runs, exit 1, each with `watchdog: no progress after 5s (the last user handle is dropped and the registration never returned: …deadlocked)`. With the fix applied it passed in 1.00 s.
  - **Why it is not a false pass.** The test goes through the production path (`DurabilityTelemetry::new` + `metrics_layer`). Its `gate_dropped == Some((this thread, true))` assertion (`:195-197`) proves the last drop happened inside `Dispatch::new` on the registering thread.
  - **What to record.** Record C4 red→green as established, and file the misclassification against the pdca harness.

- NEEDS-HUMAN [impl]: `crates/telemetry/src/lib.rs:313-322` (with the spawn at `:301`). The `Err` arm says "madsim did: … a DST run that dropped a provider would land here". That is false.
  - **The failing case.** I built with `RUSTFLAGS="--cfg madsim"` and ran `#[madsim::test] async fn t() { drop(DurabilityTelemetry::new(ExporterConfig::Prometheus).unwrap()) }`.
    - With the patch it **panics**: `assertion left == right failed, left: -1, right: 0` at std `library/std/src/sys/thread/unix.rs:49`. madsim-0.2.34 `src/sim/task/mod.rs:771-781` makes `pthread_attr_init` return -1, and std asserts on that value instead of returning `Err`.
    - The **same probe passes on the pre-fix base**. The Prometheus path was safe under madsim before and is now a panic in `ReleasedOffThread::drop`, which becomes an abort if the drop runs during unwinding.
  - **A second problem.** With `MADSIM_ALLOW_SYSTEM_THREAD=1`, madsim's `pthread_attr_init` fires `tracing::warn!` (`mod.rs:774`) on the dropping thread, inside `spawn`. That is a first-time callsite on the very thread that may hold the dispatcher write lock, which is exactly the re-entry this function exists to avoid.
  - **Exposure today.** Nothing in `crates/dst` builds a `DurabilityTelemetry` today. Diff-cov also reports `:316-322` as MISS: no test runs this arm.
  - **What to change.** Add a `#[cfg(madsim)]` arm that does not spawn, and correct the comment.
  - This confirms all 3 blocking T4 findings: the T4 row is a real defect, not noise.

- NEEDS-HUMAN [human]: `crates/telemetry/src/lib.rs:225`, `:243-246`, `:311`. The fix bounds the wait; it does not remove the re-entry. The brief's invariant says no final release "may re-enter tracing's dispatcher registry while that registry is locked". The release thread still does: it blocks on the read lock. The thread holding the lock is freed only because it gives up waiting once the budget runs out.
  - **Measurement.** I took the binding test's harness, switched it to `ExporterConfig::Otlp { endpoint: "http://127.0.0.1:1" }` inside a tokio runtime, and raised the watchdog to 30 s.
    - `Dispatch::new` held the dispatcher **write lock for 6.000 s**.
    - An unrelated thread's first `tracing::info!` **blocked 5.95 s**.
    - The release then finished, and `MeterProvider.Drop` + `MeterProvider.Drop.ShutdownFailed` (a failure-path callsite that had never fired) reached the recorder.
  - **What this shows.** The OTLP case and the "first failure after successful drops" case are safe from deadlock.
  - **The cost.** Each time this happens, every thread that registers a new callsite or builds a `Dispatch` freezes for 1 s (Prometheus; the green run's 1.00 s is exactly this budget) or 6 s (OTLP/Both).
    - 6 s is longer than the binding test's own 5 s watchdog (`tests/meter_drop_under_dispatch_rebuild.rs:40`). Run with an OTLP provider, the binding test would print its "deadlocked" message.
  - **Decision needed.** Does a bounded, process-wide stall meet the invariant?
    - Not waiting at all would give up the synchronous OTLP final export at role shutdown, so this is a real trade-off, not a builder slip.
    - The patch meets the invariant's intent (no unbounded hang) but not its wording.

- NEEDS-HUMAN [impl]: `crates/telemetry/src/lib.rs:410-430`. `release_budget_follows_the_otlp_reader` compares `release_budget()` with the same constants it returns. It pins which branch is taken, not the budget's value.
  - **Surviving mutant.** With `OTLP_RELEASE_BUDGET = Duration::from_millis(1)`, I ran both the lib tests and the binding test, and all **pass**. cargo-mutants (C5, deferred) does not usually mutate constant values, so it would not catch this either.
  - **What is left untested.** The claim at `:219-223`: an OTLP release, shutdown-failure line included, ends before the drop returns. That claim is what keeps the final OTLP export and the `ShutdownFailed` line from being lost when a role exits.
  - **For contrast.** `IN_PROCESS_RELEASE_BUDGET = ZERO` is killed by `last_release_finishes_before_the_drop_returns` (`:379`).
  - **Suggested test.** An OTLP version of `:379` against a listener that accepts connections and never answers, so the SDK's 5 s shutdown wait governs. Assert that a `MeterProvider.Drop.Shutdown*` line arrives before `drop` returns. This needs a `tokio` dev-dependency.

- Minor note (no action needed): `crates/telemetry/src/lib.rs:294`, `:303`. `with_default(&current, …)` passes the dropping thread's *subscriber* to the release thread, but not its current *span*: tracing-subscriber's `Registry` tracks the current span per thread. So a `MeterProvider.Drop*` line formatted by a role's fmt/json layer loses the enclosing span fields it had when the release ran inline. The line is still logged. The one-sentence mention this deserves belongs in build-notes' departure section.

- **Attacks that failed (the fix holds):**
  - **First failure-path callsite after earlier drops.** The release thread is new and holds no `tracing` lock. Whatever callsite it fires can only wait on another thread's lock, and that wait is bounded by the dropper's budget. The OTLP run above confirmed this.
  - **Final drop under the read lock** (`Rebuilder::Read`, tracing-core-0.1.36 `callsite.rs:544-549`). It gets the same bounded behaviour.
  - **Field drop order.** `MetricsLayer` drops `inner` (the `Meter`) before `_meter_provider` (tracing-opentelemetry-0.34.0 `src/metrics.rs:372-376`). The provider's inner value holds the `meters` map, so the last `SdkMeter`/`Pipelines` references go with the provider on the release thread. The only SDK `Drop` impls that log are `SdkMeterProviderInner` (released off-thread) and `WorkerTerminationGuard`, which runs on the reader's own thread.
  - **Sole ownership.** No other `SdkMeterProvider` is built or cloned anywhere in the workspace, and `sdk()` (`lib.rs:259`) is private.
  - **Real OS spawn failure.** std drops the closure on the calling thread (`unix.rs:96-101`), and `ManuallyDrop` leaks the provider rather than releasing it inline, which is correct.
  - **Flakiness.** The lib unit tests passed 5 of 5 runs.
  - **Review rubric.** The budgets only bound waits and decide nothing (ADR-0009 is fine). The new test crate root has `#![forbid(unsafe_code)]`. No new statics. Nothing under `docs/` names `metrics_layer`'s type, so there is no docs-currency finding.
<!-- pdca:leaf-complete -->

### Advisory — code-review

- NEEDS-HUMAN [impl] — `crates/telemetry/src/lib.rs:301`: Dropping the last Prometheus provider handle inside a madsim runtime now attempts to create an OS thread. The frozen `gate-logs/T4-batch-review.log` reports that madsim rejects `pthread_attr_init` and Rust asserts its success, so this call panics instead of returning the `Err` handled at `crates/telemetry/src/lib.rs:316`. Consequently, the documented leak fallback is bypassed; dropping telemetry during unwinding can abort the process. Provide a simulator-safe final-release path and a seeded DST regression for it. The three batch-review entries are duplicates of this one defect; the existing DST metric capture avoids the OpenTelemetry runtime (`crates/dst/tests/custodian.rs:458`), so the green CI run does not exercise this case.

No additional correctness or reuse/simplification/efficiency findings.

Validation note: `gate-logs/C4-verify.log` shows GREEN passing in 1.00 s and RED running one test, reaching the forced last-handle-drop stage, and exiting through the five-second watchdog (`crates/telemetry/tests/meter_drop_under_dispatch_rebuild.rs:143`). Its subsequent “WITHOUT running a test” classification contradicts that output; this is not evidence that the regression test failed to compile or execute. Review used the frozen evidence; no builds were rerun and no target files were changed.

<!-- pdca:leaf-complete -->

### Advisory — security-review

Assets/boundaries: telemetry-related availability within gateway (L1), D-server and custodian (L4) processes (§14.2, §14.4); no new trust-boundary crossing.

- No security findings. The provider ownership and bounded teardown changes (`crates/telemetry/src/lib.rs:134`, `crates/telemetry/src/lib.rs:152`, `crates/telemetry/src/lib.rs:291`) affect lifecycle reliability, with no identified weakening of §14.5 mitigations. The timeout and thread-creation failure paths release no storage authority and bypass no admission, ACL, lease or fencing check. No dependency, transport configuration, input parser or sensitive-data logging surface is added.
- The audit/event-log asset (§14.1; §14.4 Repudiation; ADR-0011) retains its existing routing: the metrics wrapper still feeds the custodian's combined logging subscriber (`crates/server/src/custodian.rs:398`). The added regression asserts both completion of dispatcher registration and delivery of SDK shutdown events (`crates/telemetry/tests/meter_drop_under_dispatch_rebuild.rs:195`, `crates/telemetry/tests/meter_drop_under_dispatch_rebuild.rs:211`). No §14.6–14.7 abuse-case assertion is removed or weakened, and no newly exposed security surface requires an additional abuse-case test or threat-model update.

Reading-only review; no builds or tests run. Frozen C4-ci evidence includes passing telemetry and audit-sink tests. C4-verify shows the fixed test passing and the reverted test reaching its watchdog, despite its `unverifiable` classification. T4 remains failed on the reported madsim thread-spawn panic; that compatibility finding is outside this security lens, and this report does not override it.
<!-- pdca:leaf-complete -->

### Finding triage — shadow mode, does not route (docs/finding-triage.md)

**Would:** rebuild — 2 IMPL P0-P2 finding\(s\); gating gate red: T4 batched multi-pass rubric review \(3x codex, union, triaged\); 3 HUMAN finding\(s\) held for the handover.  
**Today's rule (auto-iterate, as `pdca flow` applies it) decides:** rebuild.  
**Success criterion met (model's view):** yes.

| Type | Prio | Finding | Where | Source |
|---|---|---|---|---|
| IMPL | P0 | Dropping the last provider handle inside a madsim runtime panics in \`thread::Builder::spawn\` \(madsim's \`pthread\_attr\_init\` returns -1 and std asserts\) instead of reaching the documented \`Err\`/leak fallback. The \`Err\`-arm comment claiming madsim lands there is false, and no seeded DST test covers this path. | crates/telemetry/src/lib.rs:301 | T4-batch-review \(gating, 3 duplicate entries\); reviewer C5/T3; advisory adversary; advisory code-review |
| HUMAN | P1 | The release budget makes \`Dispatch::new\` hold the dispatcher write lock for up to 1 s \(Prometheus\) or 6 s \(OTLP/Both\), stalling every thread that registers a callsite. So the release thread still re-enters the locked registry, and the patch meets the invariant's intent \(no unbounded hang\) but not its wording. | crates/telemetry/src/lib.rs:225 | advisory adversary |
| HUMAN | P1 | Approve or decline the production-lifecycle departure from the tracker's test-only request. Every provider now gets a release thread, bounded 1 s/6 s waits, possible completion after Drop returns, and a leak \(with lost shutdown lines and final export\) when thread creation is refused. | crates/telemetry/src/lib.rs:299 | reviewer T5 Judgment; plan-review \(production scope vs tracker\) |
| IMPL | P2 | \`release\_budget\_follows\_the\_otlp\_reader\` compares \`release\_budget\(\)\` with the same constants it returns, so a 1 ms \`OTLP\_RELEASE\_BUDGET\` mutant survives every test. | crates/telemetry/src/lib.rs:410-430 | advisory adversary |
| IMPL | P3 | The C4-verify gate reports \`unverifiable\` although the red leg ran one test and exited non-zero through the watchdog. \`run-verify.sh\` reads the missing libtest summary line as 'no test ran'. | crates/telemetry/tests/meter\_drop\_under\_dispatch\_rebuild.rs:143 | C4-verify gate; advisory adversary; advisory code-review |
| IMPL | P3 | On the release thread, \`MeterProvider.Drop\*\` lines lose the dropping thread's current span fields, because \`with\_default\` carries the subscriber but not the per-thread span. Build-notes' departure section does not mention this. | crates/telemetry/src/lib.rs:294 | advisory adversary \(minor note\) |
| HUMAN | P3 | Exhaustive closed/rejected changed-file prior-art coverage for both affected paths cannot be established by the closed-PR text searches that were run. | brief.md:150 | reviewer T4 Contribution |

Proposed follow-up issues (IMPL P3):

* run-verify.sh: classify a watchdog process::exit red leg as red, not 'no test ran'
* build-notes: note lost span context on off-thread MeterProvider.Drop lines

Notes: The binding test is independently confirmed red \(watchdog exit\) → green \(1.00 s\), and C4-ci is green, so the success criterion as stated holds. However, the gating T4 batch review is red on the madsim spawn panic, and T3 fails on that same defect. The adversary also flags that with MADSIM\_ALLOW\_SYSTEM\_THREAD=1, madsim's \`tracing::warn\!\` inside spawn fires a first-time callsite on the possibly lock-holding thread; the madsim fix \(a \`#\[cfg\(madsim\)\]\` non-spawning arm\) should cover that too. The plan-review finding that the root-cause boundary is narrower than the fix was already absorbed into the revised brief \(causal claim, invariant and build-notes requirement\), and the OTLP/Both first-failure-after-drops case is supported by reviewer probes, so it is not listed. The plan-review production-scope finding is merged into the T5 departure row. The Validation row's shutdown-latency and retention trade-off is covered by the two HUMAN P1 rows.

## 6. NEEDS-HUMAN — items the human must clear before sign-off
- [ ] C5 Causal adequacy — Make teardown safe under madsim and add seeded coverage—the new concurrent release path panics before its promised error fallback, and existing DST coverage never constructs this provider (crates/telemetry/src/lib.rs:301, crates/telemetry/src/lib.rs:313; crates/dst/tests/custodian.rs:455; reviewer-madsim.log:148).
- [ ] T4 Contribution — Confirm closed/rejected changed-file history for both affected paths—merged-history queries and closed-PR text searches ran, but text search cannot establish exhaustive rejected-file coverage (brief.md:150; reviewer-prior-art.log:2, reviewer-prior-art.log:8).
- [ ] T5 Judgment — Approve the production-lifecycle departure from the tracker's test-only request—every provider gains a release thread, bounded 1s/6s waiting, possible completion after Drop returns, and a leak on thread-creation refusal (brief.md:112; crates/telemetry/src/lib.rs:218, crates/telemetry/src/lib.rs:299).
- [ ] Validation — fitness-to-purpose — Accept the resulting shutdown latency and telemetry-retention tradeoffs for deployed roles—local forced-race proofs establish progress, while operational fitness and successful delivery to a live collector remain unassessed (brief.md:103; reviewer-otlp.log:8; reviewer-both.log:7).
- [ ] `crates/telemetry/tests/meter_drop_under_dispatch_rebuild.rs:143`. The `C4-verify` row in `check-gates.json` says `unverifiable`. That is the harness misreading the output: the red leg did fail.
- [ ] `crates/telemetry/src/lib.rs:313-322` (with the spawn at `:301`). The `Err` arm says "madsim did: … a DST run that dropped a provider would land here". That is false.
- [ ] `crates/telemetry/src/lib.rs:225`, `:243-246`, `:311`. The fix bounds the wait; it does not remove the re-entry. The brief's invariant says no final release "may re-enter tracing's dispatcher registry while that registry is locked". The release thread still does: it blocks on the read lock. The thread holding the lock is freed only because it gives up waiting once the budget runs out.
- [ ] `crates/telemetry/src/lib.rs:410-430`. `release_budget_follows_the_otlp_reader` compares `release_budget()` with the same constants it returns. It pins which branch is taken, not the budget's value.
- [ ] `crates/telemetry/src/lib.rs:301`: Dropping the last Prometheus provider handle inside a madsim runtime now attempts to create an OS thread. The frozen `gate-logs/T4-batch-review.log` reports that madsim rejects `pthread_attr_init` and Rust asserts its success, so this call panics instead of returning the `Err` handled at `crates/telemetry/src/lib.rs:316`. Consequently, the documented leak fallback is bypassed; dropping telemetry during unwinding can abort the process. Provide a simulator-safe final-release path and a seeded DST regression for it. The three batch-review entries are duplicates of this one defect; the existing DST metric capture avoids the OpenTelemetry runtime (`crates/dst/tests/custodian.rs:458`), so the green CI run does not exercise this case.
- [ ] C4 per-fix red->green: this patch's test red pre-fix, green post-fix unverifiable —                why this slice has no isolable red (the cargo output is above).
- [ ] C5 surviving mutants on the bundle diff (cargo mutants --in-diff) NEVER RAN — deferred to the settled round, which did not run on this patch; `pdca run <id>` runs it
- [ ] T4 batched multi-pass rubric review (3x codex, union, triaged) FAILED (gating) — review-branch: 3 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_1264/review-
- [ ] **The root-cause boundary is narrower than the promised fix.** `brief.md:26–28` limits the hazard to “the first final drop of a meter provider in each process,” but `brief.md:97–99` itself acknowledges different OTLP/Both shutdown callsites, including failure paths. On the target, `crates/telemetry/src/lib.rs:92–109` conditionally wires different readers; the existing warm-up at `crates/server/tests/custodian_gc.rs:1274–1275` drops only a Prometheus provider. An earlier successful Prometheus drop therefore does not establish that every later shutdown path's callsites have registered. The Prometheus-only binding test (`brief.md:52`, `:96–99`) would accept moving that warm-up into the shared constructor without demonstrating the all-exporter invariant. Revise the causal claim to cover any still-unregistered shutdown callsite, and make the requested OTLP/Both review evidence explicitly establish safety for a first failure-path invocation after earlier successful drops, or add deterministic coverage of that case.
- [ ] **The production scope overrides an explicit tracker constraint without supporting decision evidence.** `notes.json`'s Expected Behavior says “This is a test-only change”; its Production section says exposure is “limited to shutdown. Not checked.” The final maintainer correction (comment `7889238649`) ends “The recommended fix is unchanged.” In contrast, `brief.md:82–85` attributes a production-code decision to the Plan session, and `:93–96` permits losing OpenTelemetry log lines subject to sign-off. No superseding decision appears in the supplied tracker record. This changes deployed behavior as well as fixing tests: the target builds the same providers in `crates/server/src/cli/s3_role.rs:87`, `crates/server/src/cli/dserver_role.rs:223`, and `crates/server/src/cli/custodian_role.rs:194`. Cite the human decision authorizing that expansion, or explicitly leave the production scope and permitted diagnostic loss for human adjudication instead of treating the expansion as settled; retain the tracker’s test-only boundary if it is declined.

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
- Iteration delta (if iterating): Auto-iterate (round 1): rebuilding for the implementation-level findings — C5 Causal adequacy — Make teardown safe under madsim and add seeded coverage—the new concurrent release path panics before its promised error fallback, and existing DST coverage never constructs this provider (crates/telemetry/src/lib.rs:301, crates/telemetry/src/lib.rs:313; crates/dst/tests/custodian.rs:455; reviewer-madsim.log:148).; T4 Contribution — Confirm closed/rejected changed-file history for both affected paths—merged-history queries and closed-PR text searches ran, but text search cannot establish exhaustive rejected-file coverage (brief.md:150; reviewer-prior-art.log:2, reviewer-prior-art.log:8).; `crates/telemetry/src/lib.rs:313-322` (with the spawn at `:301`). The `Err` arm says "madsim did: … a DST run that dropped a provider would land here". That is false.; `crates/telemetry/src/lib.rs:410-430`. `release_budget_follows_the_otlp_reader` compares `release_budget()` with the same constants it returns. It pins which branch is taken, not the budget's value.; `crates/telemetry/src/lib.rs:301`: Dropping the last Prometheus provider handle inside a madsim runtime now attempts to create an OS thread. The frozen `gate-logs/T4-batch-review.log` reports that madsim rejects `pthread_attr_init` and Rust asserts its success, so this call panics instead of returning the `Err` handled at `crates/telemetry/src/lib.rs:316`. Consequently, the documented leak fallback is bypassed; dropping telemetry during unwinding can abort the process. Provide a simulator-safe final-release path and a seeded DST regression for it. The three batch-review entries are duplicates of this one defect; the existing DST metric capture avoids the OpenTelemetry runtime (`crates/dst/tests/custodian.rs:458`), so the green CI run does not exercise this case.; T4 batched multi-pass rubric review (3x codex, union, triaged) FAILED (gating) — review-branch: 3 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_1264/review-. Deferred, not addressed here: 5 finding(s) that need human judgment, held in deferred-findings.json for the human at handover — not build work
- By / date: auto-iterate / 2026-12-21

## 10. Act candidates (hints for the next Act review)
- Plan advisory: 2 finding(s); brief revised: yes (plan-advisory-*.md)
- (empty is the common case)
