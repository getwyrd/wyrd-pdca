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
