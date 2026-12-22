# build-notes — #1264 meter-provider-drop-tracing-deadlock (iteration 2)

## Departure from the tracker (sign-off item, as the brief requires, first)

#1264's Expected Behavior says "This is a test-only change". The brief's Plan decision overrides
that, and this patch changes production code in `wyrd-telemetry` (`crates/telemetry/src/lib.rs`).
If the human declines the departure, the route is `iterate-plan` back to the tracker's test-only
shape. Do not rebuild this one.

**What production behaviour changed in the roles.** One thing changed: **which handle owns the
meter provider.** A `tracing` dispatch or a `metrics_layer()` bridge no longer keeps the provider
alive. Only `DurabilityTelemetry` handles do (`lib.rs:100-105`, `:155-160`). So the release, meaning
the SDK shutdown, the final OTLP export and the SDK's drop log lines, now runs when the role's last
`DurabilityTelemetry` handle is dropped:

- **`wyrd s3`.** The release runs at `crates/server/src/cli/s3_role.rs:131` (`drop(telemetry)` after
  `serve_s3_role` returns), inside `runtime.block_on`. On `main` it could run later. If a connection
  task still held a clone of the role's metrics dispatch at that line, the release ran when the
  runtime dropped that task. Consequence: a metric event that a leftover connection task records
  through its dispatch *after* `s3_role.rs:131` is no longer exported. On `main` it could still have
  been folded into that later final export. Also note that `wyrd s3` installs no Ctrl-C handler
  (`ctrl_c` appears only at `cli/custodian_role.rs:252` and `cli/dserver_role.rs:329`). So an s3
  role stopped by SIGINT runs no release at all, on `main` or with this patch.
- **`wyrd d-server`.** The same applies at `crates/server/src/cli/dserver_role.rs:244`
  (`drop(telemetry)` after `run_d_server` returns, which follows its Ctrl-C graceful shutdown at
  `:329`).
- **`wyrd custodian`.** No observable change. `CustodianService` holds the handle and the dispatch
  together (`crates/server/src/custodian.rs:356-364`). The release now runs in the drop of its
  `telemetry` field instead of its `dispatch` field. Both drops happen inside the same
  `CustodianService` drop, on the same thread.
- Both server roles already state this contract in their own words: "Hold the handle for the
  role's whole life: it owns the readers" (`s3_role.rs:128-130`, `dserver_role.rs:242-243`). This
  patch makes that sentence true by construction.
- Everything else is unchanged. The release is still inline and synchronous on the dropping thread,
  with no thread, no wait and no budget. Exporters, readers, metric names and values are the same.

**OpenTelemetry log lines this change stops: none.** Every line a release emits still reaches the
log: `MeterProvider.Drop`, `MeterProvider.Drop.ShutdownCompleted` / `.ShutdownFailed`, the readers'
shutdown lines, and an OTLP export failure at shutdown. They are emitted on the thread that drops
the last handle, through that thread's current subscriber, *with its span context*. (v1's off-thread
release lost the span context, its P3 finding.) The patch can add one line,
`NoopMeterProvider.MeterCreation` (target `opentelemetry`, debug), if a meter is asked of an
already-released provider through `WeakMeterProvider` (`lib.rs:227-232`). The public API cannot
reach that path, because `metrics_layer(&self)` holds a handle while `tracing-opentelemetry` asks.

## The fix, and why it is cause-side

**Cause.** `tracing-opentelemetry`'s `MetricsLayer` stores its provider by value
(`_meter_provider: M`, `tracing-opentelemetry-0.34.0/src/metrics.rs:372-376`, set at `:398-401`).
On `main` that `M` was an `SdkMeterProvider` clone (base `lib.rs:127-132`), so every subscriber
built from `metrics_layer()` was an *owner* of the provider. `tracing-core` 0.1.36 drops subscribers
while it holds its dispatcher-list write lock: in `register_dispatch`'s `retain`
(`tracing-core-0.1.36/src/callsite.rs:561`) and in `Rebuilder::for_each`'s upgraded temporaries
(`:571-581`), both under the `Rebuilder::Write` guard (`:556-564`). A subscriber dropped there that
was the provider's last owner ran `SdkMeterProviderInner::drop`
(`opentelemetry_sdk-0.33.1/src/metrics/meter_provider.rs:156-181`). Its `otel_*!` macros call
`tracing` directly, with no suppression check (`opentelemetry-0.33.1/src/global/internal_logging.rs`,
`otel_info!` → `$crate::_private::info!`). A first-time callsite then takes the read lock
(`callsite.rs:308-320`, `:544-549`) and waits on its own thread.

**Change** (`crates/telemetry/src/lib.rs` on `origin/main` `6f1e868`). The owning reference moves
out of the subscriber:

- `DurabilityTelemetry.provider` becomes `Arc<SdkMeterProvider>` (`lib.rs:101-103`, built at
  `:136`). The `SdkMeterProvider` is never cloned out of that `Arc`. Clones of the handle share the
  `Arc`, and the last one to drop runs the SDK's release, inline.
- `metrics_layer()` now hands the layer a `WeakMeterProvider(Weak<SdkMeterProvider>)` (`lib.rs:155`,
  `:159`; type and `MeterProvider` impl at `:215-233`). `tracing-opentelemetry` calls
  `meter_with_scope` once, in `MetricsLayer::new` (`metrics.rs:387-391`), while `&self` holds a
  strong reference. So the upgrade at `lib.rs:228` succeeds, and the temporary it creates is never
  the last owner. Once the provider is gone, the answer (`:230`) is a no-op meter, the same thing the
  SDK returns from a shut-down provider (`meter_provider.rs:186-193`).
- `metrics_dispatch()` (`lib.rs:189-191`), `CustodianService::new` (`custodian.rs:371`) and
  `with_logging_to` (`custodian.rs:398`) all build on `metrics_layer()`, so every dispatch shape the
  brief lists holds only the weak handle. No caller outside the crate changes. No in-tree code names
  `MetricsLayer<_, SdkMeterProvider>` (grep), and `logging::dispatch` is generic over
  `L: Layer<Registry> + Send + Sync + 'static` (`crates/server/src/logging.rs:286-290`).
- Docs: the contract and its reason are in the doc comments (`lib.rs:83-98`, `:101-102`, `:151-154`,
  `:186-188`, `:215-226`). Nothing to update in the living architecture doc. No file under
  `docs/design/architecture/` mentions `metrics_layer` or provider ownership (grep), and this is not
  a port, API operation, RPC, CLI flag or persisted field.

### Why the invariant holds, from the mechanism (every `ExporterConfig`, every dispatch, every process, never-fired callsites)

1. **`tracing-core` can only drop what a `Dispatch` owns: a subscriber.** After the patch, no
   subscriber that wyrd builds owns the provider (above). So a release runs only where a
   `DurabilityTelemetry` is dropped. That is user code, never inside `tracing-core`, because a
   `DurabilityTelemetry` is not a subscriber. No `Layer` in the tree holds one. The only `Layer`
   impls are the tests' `Capture` layers and dserver's tower layers (`crates/server/src/dserver.rs:406`,
   `:507`, `:611`).
2. **A dispatch dropped under the lock now runs nothing that logs or waits.** It drops the
   `WeakMeterProvider` (a weak count) and the `InstrumentLayer`'s `Meter` → `Arc<SdkMeter>` →
   `Arc<Pipelines>` → readers. I grepped every `impl Drop` in `opentelemetry_sdk-0.33.1/src`,
   `opentelemetry-prometheus-0.33.1`, `opentelemetry-otlp-0.33.1` and `tracing-opentelemetry-0.34.0`.
   On a normal path only `SdkMeterProviderInner::drop` logs. `WorkerTerminationGuard`
   (`periodic_reader.rs:556-565`) logs only while panicking, on the reader's own worker thread, and
   the `Bound*Handle` drops are feature-gated counter decrements. By the time a layer's `Meter` can
   hold the last `Pipelines` reference, the provider inner (which holds `pipes` until it drops,
   `meter_provider.rs:40-44`) has already shut the readers down.
3. **None of this depends on which callsites are registered, or on the exporter.** Take the brief's
   hard case: an OTLP or Both provider whose final export fails, after any number of successful
   drops. The release runs on the thread that drops the last handle, and that thread holds no
   dispatcher lock. `MeterProvider.Drop.ShutdownFailed` registers by taking the read lock, as do
   the `PeriodicReader` worker's export-failure lines on the worker thread. At worst they wait for
   *another* thread's rebuild. That rebuild completes, because by (2) it runs no release and so
   waits on nothing this thread holds. So there is no cycle. `PeriodicReader::shutdown`'s wait for
   its worker is the SDK's own bounded wait (5 s), unchanged from `main`. The argument uses only
   *where* the release runs, never which callsites fired earlier, so it covers callsites no earlier
   drop has fired. The binding test exercises Prometheus only, as the brief allows. The OTLP / Both
   coverage rests on this argument, not on a test.
4. **Residual hazard, stated.** A future change that moved a `DurabilityTelemetry` *into* a layer
   would reopen it. That is documented on the type (`lib.rs:96-98`). It cannot be made a type error
   without making the handle `!Sync`, and that would break `CustodianService`, which is shared
   across tasks.

### Alternatives ruled out, with the cost shown

- **v1: release on a spawned thread, with a bounded wait** (`iteration-v1/patch.diff`). Rejected by
  review. madsim refuses the thread, and std asserts on that and panics (P0). The dispatcher lock was
  held for up to 1 s / 6 s (HUMAN P1). The span context was lost (P3). This patch spawns nothing, so
  none of those can occur.
- **Spawned thread, fire-and-forget (no wait).** It has the same madsim panic. In addition, the drop
  returns before the final OTLP export, so a role that returns from `main` right after
  `drop(telemetry)` can exit before the export: a production change. Rejected on those two grounds.
- **Pre-register the drop callsites in `new()`.** The brief's invariant excludes this: it misses
  callsites that have never fired.
- **Turn off `internal-logs`.** This would mean `default-features = false` on `opentelemetry_sdk`,
  `opentelemetry-prometheus` and `opentelemetry-otlp` in the workspace `Cargo.toml:246-249`, plus
  the lockfile churn. `opentelemetry-prometheus` enables the SDK's `internal-logs` itself
  (`cargo tree -e features -i opentelemetry_sdk`), so all three would have to change. It removes
  *every* OTel internal line process-wide, for example periodic OTLP export failures while a role
  runs. That goes beyond what the fix needs, and the brief puts it out of scope.
- **Keep the layer as owner, and detect "inside tracing's lock".** Not possible. `LOCKED_DISPATCHERS`
  is private, there is no try-lock, and the `retain` drop (`callsite.rs:561`) calls no subscriber
  hook.
- **Size of the chosen change.** `lib.rs` is +149/−4. Production code is ~20 lines (the `Arc`
  field, `Arc::new`, the `downgrade`, the 13-line `WeakMeterProvider`); doc comments are ~35 lines;
  the two unit tests are ~95 lines.

## Iteration-1 carry-forward, item by item

| Finding | Where it stands |
|---|---|
| P0: madsim `pthread_attr_init` panic in the release path (v1 `lib.rs:301`) | Fixed: no thread at all. Added the seeded DST regression `crates/dst/tests/telemetry_release.rs` (`dst_campaign_test!`, 50 seeds under `cargo xtask dst`). It builds a provider inside the simulator and releases it there. **Demonstrated against the final DST:** with a thread spawn injected into the last-handle drop (temporary probe, not shipped), it fails with madsim's "attempt to spawn a system thread in simulation", then std panics at `std/src/sys/thread/unix.rs:49` (`MADSIM_TEST_SEED=1797858186103732498`). With the fix it passes. |
| The false `Err`-arm comment (v1 `lib.rs:313-322`) | Removed along with the approach. |
| Tautological `release_budget_follows_the_otlp_reader` (v1 `lib.rs:410-430`) | Removed. No budget exists. |
| HUMAN P1 (deferred): the fix bounds a stall under the lock rather than removing re-entry | Resolved by construction. Nothing releases under the lock (mechanism point 2), so nothing waits there and nothing re-enters. |
| P3: C4-verify said "unverifiable" because the watchdog's `process::exit` left no libtest summary | The race now runs in a child process (the same binary, re-run on the one test). The parent turns the child's watchdog exit into an ordinary failure, so the red leg prints `test result: FAILED. 0 passed; 1 failed`, which `run-verify.sh`'s `_tests_ran` counts. See the C4-verify simulation below. |
| P3: span context lost off-thread | Gone. The release is inline on the dropping thread. |
| T4 prior-art: exhaustive closed/rejected changed-file history | Not closable from the Do sandbox. `gh` has no credentials here ("You are not logged into any GitHub hosts"), and I did not work around that. Local evidence: across **all** local refs only three commits ever touched `crates/telemetry/` (`9cf4e8e`, `e65cf69` = #450, `ab01947` = a pdca integration fold), and no `refs/pull/*` are fetched. Exhaustive check for the human: `gh pr list -R getwyrd/wyrd --state closed --limit 2000 --json number,mergedAt,files --jq '.[] \| select(.mergedAt==null) \| select(any(.files[]; .path \| startswith("crates/telemetry/") or startswith("crates/dst/tests/telemetry"))) \| .number'`. |

## Tests

1. **Binding:** `crates/telemetry/tests/meter_drop_under_dispatch_rebuild.rs`, one `#[test]`,
   `#![forbid(unsafe_code)]`. It uses only API that exists on `main` (`DurabilityTelemetry::new`,
   `metrics_layer`, `gather_prometheus`, `ExporterConfig`, `tracing` / `tracing-subscriber`). It
   follows the brief's technique: a `Gate` layer, thread B drops `d1`, and the test thread calls
   `Dispatch::new(registry())` (`race()` at `:178`). The child's watchdog is 5 s and
   `process::exit(1)`s (`:55`, `:208`). The parent kills the child at 10 s as a backstop (`:58`) and
   requires the child's completion sentinel (`:111`). A global recorder in the child (`:215`)
   captures the SDK's drop lines from whichever thread runs the release, so the test does not
   assume *where* the fix releases.
2. **Unit tests** (`lib.rs:258-350`).
   - `only_the_last_telemetry_handle_releases_the_provider` (`:290`): a dispatch and a composed
     subscriber outlive the handles. Dropping a non-last handle runs nothing. Dropping the last
     handle runs `MeterProvider.Drop` … `ShutdownCompleted` before it returns. Dropping the
     dispatches afterwards runs nothing. **Red under main's ownership:** with the layer's handle
     temporarily made a strong `Arc` (main's model; probe, not shipped), it fails at "the last
     handle's drop did not release the provider before returning, with two dispatches still alive;
     SDK events seen: []".
   - `a_released_provider_answers_with_a_no_op_meter` (`:332`) covers the `None` arm (`:230`).
3. **DST:** `crates/dst/tests/telemetry_release.rs`. Per seed: 2–6 writer tasks record through both
   dispatch shapes, and the total is read back from Prometheus. Then 0–3 extra handle clones and
   the two dispatches are dropped in their own tasks after seed-drawn delays, so some seeds drop a
   dispatch last. It asserts every count arrived, and that the release ran exactly once and
   completely, with no panic, inside the simulator.
   - **It is fix-agnostic by design** (green on `main` too). My first version also asserted *which*
     handle released, and that version was red on `main` ("the release ran in the drop of a
     dispatch…", `MADSIM_TEST_SEED=1797857592290049926`). But `run-verify.sh` runs both added tests
     in one fail-fast `cargo test`, and cargo runs `wyrd-dst` before `wyrd-telemetry`. So in the
     red leg the DST failure stopped cargo before the binding test ran, and the gate's red evidence
     would have been the DST, not the deadlock the Success criterion names.
   - So the ownership assertion now lives only in the unit test, which is in-process and red under
     main's model. The DST keeps what only a simulation can check: the release path is
     simulator-safe. That is the exact v1 P0 class, demonstrated red above.

### Red → green evidence (all under `timeout`)

- **Binding test, the brief's repro command**
  `cargo test -p wyrd-telemetry --test meter_drop_under_dispatch_rebuild`:
  - RED (production `lib.rs` = base, test added), **3 of 3**: `watchdog: no progress after 5s (the
    last user handle is dropped and the registration never returned: the meter provider was
    released under the dispatcher lock and deadlocked)`, then `test result: FAILED. 0 passed; 1
    failed … finished in 5.02s`, exit 101.
  - GREEN (fix applied), **15 of 15**: `test result: ok. 1 passed … finished in 0.02s`.
- **C4-verify, simulated.** I could not run `run-verify.sh` itself: it creates a git worktree
  outside this session's writable roots. I ran its exact cargo invocation for this patch instead.
  The patch adds two `tests/*.rs` files, one `#![cfg(madsim)]`, so that invocation is
  `RUSTFLAGS="--cfg madsim" MADSIM_TEST_NUM=50 cargo test --quiet -p wyrd-telemetry --test
  meter_drop_under_dispatch_rebuild -p wyrd-dst --test telemetry_release`.
  - RED (production reverted, tests kept): the DST passes (`1 passed`), then the binding test fails
    with the watchdog deadlock line (`1 failed … 5.02s`). Exit 101 with 2 tests run, which is
    `_red_verdict` RED.
  - GREEN: `1 passed` and `1 passed`, exit 0.
  - `wyrd-telemetry` links no madsim, so `--cfg madsim` changes nothing in its test.

### Refute-your-own-test (forced)

- **(a) Genuine red? Yes.** I reverted production (`git show HEAD:crates/telemetry/src/lib.rs >
  crates/telemetry/src/lib.rs`) and re-ran: red 3/3, at the exact stage `STAGE_LAST_HANDLE_DROPPED`,
  and red again in the simulated C4-verify leg. The unit test is red under main's ownership (probe
  above).
- **(b) Production path? Yes.** The test drives `wyrd_telemetry::DurabilityTelemetry::new(
  ExporterConfig::Prometheus)` and `metrics_layer()`: the real SDK provider, the real
  `tracing-opentelemetry` `MetricsLayer` and the real `tracing-core` 0.1.36 registry. Nothing is
  mocked, and the `Gate` only *times* the real rebuild. The DST drives the same API through the
  `wyrd_custodian` re-export (`crates/custodian/src/lib.rs:54`).
- **(c) Fixture includes the fault? Yes.** The test asserts that the race was actually forced:
  `gate_dropped == Some((test thread, true))` (`:265-269`), so the subscriber was dropped on the
  registering thread *inside* `Dispatch::new`, under the write lock. A green run in which the race
  did not happen fails. It also asserts the provider was released completely (`:280-284`: the SDK's
  `Drop` and `ShutdownCompleted` lines), so a "fix" that leaks the provider fails. The race runs
  alone in a child process that drops no provider before it, so the drop callsites are unregistered,
  exactly as in the hang. A child that ran zero tests fails on the missing sentinel.

## Commit-readiness and gates run here

- `cargo fmt --all -- --check`: clean (rustfmt applied to the three touched files). `typos` on the
  three files: clean.
- `cargo clippy -p wyrd-telemetry -p wyrd-custodian -p wyrd-server -p wyrd-gateway-s3 --all-targets`
  (workspace lint levels, warnings are errors): clean. `RUSTFLAGS="--cfg madsim" cargo clippy -p
  wyrd-dst --all-targets`: clean, after forcing a re-check of the new files.
- `./engine/xtask.sh ci` (the C4-ci gate's own command, run in this worktree): **`xtask ci: all
  checks passed`, exit 0.**
  - That run covers fmt, clippy, build, the whole test suite (every telemetry consumer:
    `custodian_day_one` 15/15, `request_capacity_planes` 7/7, `custodian_gc` 17/17,
    `reconstruction` 15/15, `s3_multipart_durability_gate`, …), DST with 50 seeds, deny, statics,
    unsafe-guard, typos and docs.
  - It ran before three late edits: the DST's narrowing to fix-agnostic assertions plus a rename,
    and a doc comment in the binding test. I re-checked each of those individually: fmt, typos,
    madsim clippy, the DST at 50 seeds green, and the binding test green.
- `patch.diff` applies cleanly to `origin/main` `6f1e868` (`git apply --cached --check` on a scratch
  index), and it is byte-identical to the worktree's diff.

## Rubric self-review notes

- **Clock (ADR-0009):** no new clock read in production. The tests' `Instant` / `recv_timeout`
  reads bound only the tests' own waits, which the binding test states (`:52-54`). The DST uses
  `madsim::time::sleep`.
- **Statics (ADR-0035):** no static anywhere in the diff. The binding test's
  `set_global_default` runs in a test of `crates/telemetry`, in its own child process. That crate
  is neither scanned (`xtask/src/main.rs:1230-1246`, `src/` dirs only) nor DST-reachable.
- **`#![forbid(unsafe_code)]`:** present on both new test crate roots.
- **Await discipline:** the parent bounds the child (kill at 10 s). The child bounds itself
  (watchdog at 5 s). Every DST task is awaited.
- **Absent / unsupported:** the `None` arm returns a no-op meter, not a panic. The public API cannot
  reach it, it logs `NoopMeterProvider.MeterCreation` ("No metrics will be recorded"), and it
  matches the SDK's own post-shutdown answer.
- **Test fidelity:** the new teardown path is not concurrent and adds no thread. It still gets
  seeded Tier-0 DST coverage, because the reviewer asked for it, and the existing campaigns never
  built a provider (`crates/dst/tests/custodian.rs:455-458`).
