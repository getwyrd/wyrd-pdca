# Adversarial review — issue 1264 (meter-provider-drop-tracing-deadlock)

**Verdict: could not refute. No NEEDS-HUMAN items.** I tried to refute the evidence, the fix and the verdict. Each attempt and its result is below, with notes on how strong the evidence is.

## The evidence: re-run, not taken on trust

- **Red→green reproduced independently.** I built a scratch copy of `$PDCA_TARGET` with cargo 1.96.0, offline, against the pinned `Cargo.lock`.
  - GREEN (patch applied): both new unit tests and `a_provider_release_inside_a_dispatcher_rebuild_does_not_deadlock` pass.
  - RED (base `crates/telemetry/src/lib.rs`, added test kept): **3 of 3** runs fail through the child's watchdog at stage "the last user handle is dropped and the registration never returned".
  - This matches `gate-logs/C4-verify.log`, and its "1 test(s) ran red" is accurate.
  - The test drives the production API (`DurabilityTelemetry::new`, `metrics_layer()`), not a copy of it.
  - The green leg is not vacuous. The assertion at `crates/telemetry/tests/meter_drop_under_dispatch_rebuild.rs:266` holds only if the subscriber carrying the bridge was really dropped on the registering thread inside `Dispatch::new` (`:254`), under the dispatcher lock.

## The fix: inputs tried, none broke it

- **OTLP / Both, with first-time failure-path callsites. I could not refute this; it is the brief's explicit demand (brief.md:103-111).**
  - Setup: a throwaway copy of the forced race (not part of the patch), with `ExporterConfig::Otlp` and `ExporterConfig::Both` pointed at a closed port (`http://127.0.0.1:9`). The final export therefore fails, so `PeriodicReader.ExportError`, `PeriodReaderInvokedExporterShutdown` and `MeterProvider.Drop.ShutdownFailed` all fire for the first time in the process.
  - Base: both configs **deadlock** (watchdog).
  - With the patch: both pass. Those events arrive only on the `OpenTelemetry.Metrics.PeriodicReader` thread and on the thread that dropped the handle, never on the thread doing the rebuild.
  - Concurrent variant: the last `DurabilityTelemetry` is dropped on a third thread while the rebuild holds the write lock. That thread blocks on the read lock for its first callsite until the rebuild returns, then finishes the release (`ShutdownFailed` is logged on that thread). There is no wait cycle.
  - So the ownership move at `crates/telemetry/src/lib.rs:166-171` and `:230-244` covers every `ExporterConfig`. The argument rests on the mechanism, not on callsites having been registered earlier.
- **The teardown that still happens under the lock. I could not refute this.**
  - After the release, the dispatch still holds `Meter` → `Arc<SdkMeter>` → `Arc<Pipelines>` → the readers (`tracing-opentelemetry-0.34.0/src/metrics.rs:387-395`; `opentelemetry_sdk-0.33.1/src/metrics/meter_provider.rs:212`). So a dispatch dropped inside the rebuild is still where the pipelines, the readers and the OTLP exporter are finally freed.
  - I checked every `Drop` on that path. In the metrics SDK only `SdkMeterProviderInner` logs (`meter_provider.rs:156`). `WorkerTerminationGuard` also has a `Drop` (`periodic_reader.rs:556`), but it runs on the reader thread.
  - The tonic channel is taken at shutdown on the reader thread (`opentelemetry-otlp-0.33.1/src/exporter/tonic/metrics.rs:127-133`).
  - The OTLP variants confirm it: no SDK event fired during the race window.
- **A handle leaking into a dispatch. I could not refute this.**
  - I searched all 37 files that name `DurabilityTelemetry`, `metrics_layer()` or `metrics_dispatch()`. No `Layer` or subscriber owns a handle: the `Audit` and `Capture` layers hold only `Arc<Mutex<Vec<…>>>`.
  - `CustodianService` keeps `telemetry` beside `dispatch` (`crates/server/src/custodian.rs:357`, `:362`). The `s3` and `d-server` roles drop their handle only after serving returns (`crates/server/src/cli/s3_role.rs:132`, `crates/server/src/cli/dserver_role.rs:248`).
  - Nothing in the crates calls `global::set_meter_provider`.
  - `WeakMeterProvider`'s field is private (`lib.rs:231`). Its only upgrade happens inside `MetricsLayer::new`, while `metrics_layer(&self)` borrows a handle, so that temporary `Arc` is never the last one.

## The verdict: how strong the evidence is (informational, no rebuild warranted)

- **The C4-verify test does not tell the fix apart from the workaround the brief rejected (brief.md:73-77).**
  - I added `drop(SdkMeterProvider::builder().build());` at the top of the **base** `DurabilityTelemetry::new`. Ownership stays in the dispatch, so the release still runs under the lock.
  - With that change, `meter_drop_under_dispatch_rebuild` went **GREEN**.
  - The reason: in the fixed build, the SDK drop lines that the test collects at `meter_drop_under_dispatch_rebuild.rs:281` come from `drop(telemetry)` at `:236`, before the race. So the module doc's "nothing in it drops a provider first" (`:22-24`) holds only for the red leg.
  - This does not refute the patch. The ownership invariant is pinned elsewhere in it: `only_the_last_telemetry_handle_releases_the_provider` (the `lib.rs` unit test) and DST property 6b (`crates/dst/tests/custodian.rs:1450`) both fail if a dispatch still owns the provider.
  - What it does mean: C4-verify proves "the deadlock is gone", not "the invariant holds". A reviewer should not cite it as proof of the invariant.
  - Optional hardening: assert that the drop lines are already in `sdk_rx` before the gate is armed (before `:254`).
- **A remaining hazard that only a convention guards.**
  - `lib.rs:105-106` says "`tracing` never holds or drops a `DurabilityTelemetry`, because it is not a subscriber". That is true only because of the rule at `docs/design/architecture/08-crosscutting-concepts.md:59`.
  - `DurabilityTelemetry` is `Clone + Send + Sync + 'static`, so a future `Layer` that captured a clone would bring back exactly this deadlock. No such code exists today (see above).
  - Under the rubric, this becomes a gate only if it recurs. Not tagged.
- **Silent loss of metrics when a dispatch outlives its handles.**
  - A dispatch that outlives every handle now exports nothing and reports no error (`08-crosscutting-concepts.md:57`; `lib.rs:162-165`). That is the production-behaviour departure the brief already lists for the human at sign-off (brief.md:112-123), so I don't raise it again.
  - No current role or test reaches that state while it still needs exports: C4-ci is green, and every read-back test keeps its handle alive.
- **The C4-diff-cov MISS at `lib.rs:241` is not a gap in the patch.**
  - The `None =>` arm does run in `a_released_provider_answers_with_a_no_op_meter`: green in my run, and at `gate-logs/C4-ci.log:4308`. The miss comes from which tests the diff-cov gate selected.
  - That arm is unreachable from production, because the only upgrade happens while a handle is borrowed.

<!-- pdca:leaf-complete -->
