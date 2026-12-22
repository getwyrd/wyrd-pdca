## Summary
**User impact:** a process that sets up metrics and later shuts them down can freeze for good, using no CPU and printing no error. It has mostly shown up as test runs that hang until the CI time limit, about two hours later.

This PR changes who owns the metrics provider, so that shutting it down can no longer happen at the moment that causes the freeze.

The issue expected a test-only change. This PR changes production code in `wyrd-telemetry` instead. A test-only workaround would have to be repeated in every test file that builds a provider, and would leave the server roles and any new test open to the same hang.

Reported in [#1264](https://github.com/getwyrd/wyrd/issues/1264).

## What to look at
The change is in the telemetry crate. Before, the logging pipeline that records metrics also kept the metrics system alive. Now only the telemetry handle does.

That changes what callers must do:

- Keep the handle for as long as metrics must be exported. A recording pipeline kept without any handle now exports nothing and reports no error. The current server roles all keep their handle while serving.
- In the `s3` and `d-server` roles, a metric recorded by a leftover task after the role has dropped its handle is no longer exported.

To check the fix, run `cargo test -p wyrd-telemetry`. Without the change to the library, the new forced-timing test fails after about five seconds.

## Root cause
The `MetricsLayer` held an `SdkMeterProvider` clone, so every `tracing` dispatch built over it was an owner. `tracing-core` 0.1.36 can drop the last handle to a dispatch while holding its dispatcher-registry write lock ([tokio-rs/tracing#3269](https://github.com/tokio-rs/tracing/issues/3269)); the provider's shutdown then logs through `tracing`, and a log callsite firing for the first time asks for a read lock on the same list, on the same thread.

## Fix
- `DurabilityTelemetry` holds the provider in an `Arc`. `metrics_layer()` hands the layer a new `WeakMeterProvider`, so dropping a dispatch never releases the provider. The return type of `metrics_layer()` changes to match, and no caller outside the crate needed editing.
- The release now runs where the last `DurabilityTelemetry` is dropped. For OTLP, the final export still runs on the SDK's reader thread. Neither thread holds the registry lock, so this does not depend on which log callsites have fired before, including a first OTLP export failure.
- The architecture document (§8.3) records the ownership rules. One of them is a convention the types do not enforce: never put a handle inside a `tracing` layer or subscriber.
- No OpenTelemetry log lines are removed.

## Verification
- **Claim:** releasing a provider inside `tracing`'s registry rebuild no longer deadlocks.
- **Test:** `crates/telemetry/tests/meter_drop_under_dispatch_rebuild.rs:76` forces the timing. It fails through its 5 s watchdog without the library change and passes with it. It uses the Prometheus exporter. It shows that this hang is gone, not that ownership is correct; the next two tests cover that.
- **Claim:** only the last telemetry handle releases the provider.
- **Checked:** `crates/telemetry/src/lib.rs:114`, `:166-171` and `:231` (strong owner on the handle, weak one in the layer); unit test at `:303`.
- **Test:** seeded simulation test at `crates/dst/tests/custodian.rs:1360`, with the ownership assertion at `:1450`. It fails when a dispatch can release the provider and passes with the fix (50 seeds).
- **Claim:** the server roles still hold their handle while serving.
- **Checked:** `crates/server/src/cli/s3_role.rs:132` and `crates/server/src/cli/dserver_role.rs:248` drop it only after serving returns; `CustodianService` keeps it beside its dispatch.
- **Claim:** OTLP and Both are covered.
- **Checked:** temporary variants of the forced-timing test (not committed), pointed at a closed port, deadlocked without the fix and passed with it, logging the export and shutdown failures. Delivery to a live collector was not tested.
- **Full gate:** `cargo xtask ci` passed.

Fixes #1264
