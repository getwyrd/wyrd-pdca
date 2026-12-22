- NEEDS-HUMAN [impl] — `crates/telemetry/src/lib.rs:155`: The public `metrics_layer()` API now returns `WeakMeterProvider`, and layers/dispatches no longer keep the provider alive; callers must retain a `DurabilityTelemetry` handle or exports stop. Rustdoc explains this changed contract, but the diff updates no living architecture document, contrary to the rubric's **Docs currency** requirement. Add the ownership, shutdown, and caller-lifetime contract to the observability section at `docs/design/architecture/08-crosscutting-concepts.md:45`.

No introduced correctness bugs or actionable reuse/simplification/efficiency findings identified. Reviewed the target source and frozen gate evidence; no builds were rerun. The recorded CI, forced-race red→green check, ownership unit tests, and seeded simulator campaign passed.

<!-- pdca:leaf-complete -->
