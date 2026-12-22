# Build notes — issue 1264 / meter-provider-drop-tracing-deadlock

## Departure from the tracker (sign-off item): what changed in the roles, and which OTel log lines it stops

This is a **production change in `wyrd-telemetry`**, not the tracker's test-only shape. The brief
records why (Scope, "Departure from the tracker"), and the human confirms or declines it at sign-off.

**What changed in production behaviour.** Every final release of a meter provider that
`DurabilityTelemetry::new` builds now runs on a new short-lived thread named `wyrd-meter-drop`,
not on the thread that dropped the last handle. A "final release" is `SdkMeterProviderInner::drop`:
the SDK's drop log lines, `shutdown()` of every reader, the OTLP reader's final export, and the
drop of the readers and exporters. The dropping thread hands the provider over and then **waits for
it**, up to a budget:

- 1 s for a Prometheus-only provider. The release is in-memory work that takes microseconds.
- 6 s for an `Otlp` or `Both` provider. The SDK itself waits at most 5 s for the reader's final
  export (`PeriodicReader::shutdown`, `opentelemetry_sdk-0.33.1/src/metrics/periodic_reader.rs:475-497`, its `recv_timeout` at `:483`).

So for the roles:

| Case | Before | After |
|---|---|---|
| **Ordinary drop.** No `tracing` registry lock is held, and the release ends within its budget. This is every role stop that doesn't hit the race. | Inline. Returns after shutdown. Lines go to the dropping thread's current subscriber. | The same observable behaviour. The drop returns only after shutdown. The final OTLP export happens before the drop returns, as before. The release's lines go to **the same subscriber**: `release_off_thread` captures the dropping thread's current dispatch (`crates/telemetry/src/lib.rs:294`) and re-installs it on the release thread. Two things differ. The work runs on another OS thread, and wyrd's fmt layer prints no thread names or ids (no `with_thread_names` or `with_thread_ids` in `crates/server/src/logging.rs`), so this is invisible in role logs. A panic inside the SDK drop now stays on the release thread instead of reaching the dropper. |
| **The defect.** The final release happens inside `tracing-core`'s rebuild, under its lock. | Permanent deadlock at 0 % CPU. Every thread that touches `tracing` queues behind it. | The dropper stalls for **at most its budget** (1 s or 6 s) while the release thread waits for the lock. Then the dropper finishes its registration and releases the lock, and the release completes. The release's lines still go to the dropper's subscriber, but **after** the drop returned. If the process exits inside that window, the tail can be cut. |
| **A slow release on the ordinary path.** It outruns its budget, which needs an OTLP release slower than the SDK's own 5 s bound plus 1 s of scheduling. | Inline. | The rest of the release continues on the detached thread. If the process exits first, its tail (the remaining lines and the exporter shutdown) can be cut. I know of no SDK path that does this. |
| **The OS refuses a thread** (`EAGAIN`), or madsim does. madsim refuses system threads inside a simulation (`madsim-0.2.34/src/sim/task/mod.rs:768-783`). | Inline release. | The provider is **leaked**: never shut down, and never released inline. One line goes to stderr: `wyrd-telemetry: no thread to release a meter provider on (…); leaking it rather than releasing it inline`. |

**OpenTelemetry internal log lines this change stops: none on the ordinary path.** In the last
two rows above the lines are still emitted, only after the drop returns, so they can be cut short
by a process exit that follows at once. In the **thread-refused** row the provider is never shut
down, so these lines are **not emitted**:

- `MeterProvider.Drop`, `MeterProvider.Drop.ShutdownFailed`, `MeterProvider.Drop.ShutdownCompleted`
  (`opentelemetry_sdk-0.33.1/src/metrics/meter_provider.rs:156-181`).
- For OTLP readers, the worker thread's shutdown lines: `PeriodReaderThreadExportingDueToShutdown`,
  `PeriodReaderInvokedExport`, `PeriodReaderInvokedExporterShutdown`,
  `PeriodReaderThreadShutdown.ResponseSendError`, `PeriodReaderThreadExiting`
  (`periodic_reader.rs:256-298`).

The final OTLP export is not sent either, although the leaked reader's periodic exports continue
until the process exits. No role runs under madsim, and no DST campaign builds a provider
(`crates/dst` never names `DurabilityTelemetry`).

Nothing outside `crates/telemetry` changed. `metrics_layer()`'s return type changed from
`MetricsLayer<S, SdkMeterProvider>` to `MetricsLayer<S, SharedMeterProvider>`
(`crates/telemetry/src/lib.rs:152`). Every caller infers the type
(`crates/server/src/custodian.rs:371`, `:398` through the generic `logging::dispatch<W, L>`,
`crates/custodian/src/orphan_identity/tests.rs:655`, and the test binaries). `cargo xtask ci`
builds and clippies the whole workspace with no change outside the crate.

## The fix (cite: `crates/telemetry/src/lib.rs` on the patched tree, base `6f1e868`)

- `SharedMeterProvider` (`lib.rs:249`) is a public newtype over `Arc<ReleasedOffThread>`. It is the
  only way to hold the provider. `DurabilityTelemetry.provider` is one (`lib.rs:101`, built at
  `:134`), and so is every `metrics_layer()`'s `M` (`lib.rs:152`). It implements
  `opentelemetry::metrics::MeterProvider` by delegating to the SDK provider (`lib.rs:268`).
  `meter()` keeps working through that trait, and `flush()` reaches the SDK provider through
  `sdk()` (`lib.rs:191`, `:259`).
- `ReleasedOffThread` (`lib.rs:276`) is the provider's single owner. It holds
  `Option<SdkMeterProvider>`, and its `Drop` (`lib.rs:282`) is the provider's last release. It calls
  `release_off_thread` (`lib.rs:291`), which:
  1. captures the dropping thread's current dispatch, which takes no `tracing` lock (`:294`);
  2. wraps the provider in `ManuallyDrop` (`:297`), so that a closure `spawn` cannot start leaks
     the provider rather than releasing it here (`spawn` drops such a closure on the calling
     thread);
  3. spawns `wyrd-meter-drop`, which drops the provider inside `with_default(captured)` and then
     closes a channel;
  4. waits for that close with `recv_timeout(budget)` (`:311`). On spawn failure it writes one
     stderr line, not a `tracing` event (`:316`).
- `ExporterConfig::release_budget()` (`lib.rs:82`) maps the config to a budget:
  `IN_PROCESS_RELEASE_BUDGET = 1 s` (`:218`), and `OTLP_RELEASE_BUDGET = 6 s` (`:225`) when an
  OTLP reader is wired. Clock: `recv_timeout`'s std monotonic clock. It is liveness-only and
  decides nothing about correctness, which the doc comment says per the ADR-0009 rubric line.
- Ownership check. Nothing else holds the SDK provider. `MetricsLayer::new` calls
  `meter_with_scope` once and keeps the `Meter` plus our handle
  (`tracing-opentelemetry-0.34.0/src/metrics.rs:383-402`). An `SdkMeter` holds only `pipes`, not
  the provider (`opentelemetry_sdk-0.33.1/src/metrics/meter_provider.rs:212`). The layer's
  fields drop `inner` (with its `Meter`) before `_meter_provider` (`metrics.rs:372-376`). So the
  layer's `Meter` is never the last `Arc<Pipelines>`, and no reader or exporter drop runs inline
  on the dropping thread.

## Why this covers OTLP / Both, and a first failure-path event after earlier successful drops (from the mechanism)

The binding test uses Prometheus. The argument for the other configs does not depend on which
callsites any drop fires, or on whether they have fired before.

1. **The dropping thread executes no SDK drop code.** After the hand-off it runs only
   `get_default` (thread-local), `thread::Builder::spawn`, and `recv_timeout`. None of these is a
   `tracing` callsite or takes the dispatcher lock. This is true for every config and every
   handle shape: `metrics_dispatch()`, a subscriber composed from `metrics_layer()`,
   `CustodianService`'s dispatch, or a `DurabilityTelemetry` clone. Every one of them holds a
   `SharedMeterProvider`, and the SDK provider is owned only by `ReleasedOffThread`.
2. **Every SDK callsite on the release path fires on a thread that holds no registry lock.** That
   is either `wyrd-meter-drop` (`MeterProvider.Drop`, `…ShutdownFailed` and `…ShutdownCompleted`,
   whether or not they ever fired before in the process) or the OTLP `PeriodicReader` worker
   (its shutdown lines, and `PeriodicReader.ExportError`). When such a callsite is new, its
   registration may **wait** for the lock (`callsite.rs:308-320`, `:544-549`), but it cannot
   deadlock, by step 3.
3. **There is no wait cycle.** The lock holder's only wait on this path is
   `recv_timeout(budget)`. The chain is: lock holder → (≤ 1 s or 6 s) `wyrd-meter-drop` →
   (≤ 5 s, the SDK's `recv_timeout`) the OTLP worker → the lock. The first edge is bounded, so the
   holder always goes on, finishes, and releases the lock. Then the release thread and the worker
   go on.
4. **The OTLP export error at shutdown, first time ever, after N successful drops.** The first
   `MeterProvider.Drop.ShutdownFailed` (error level) fires on `wyrd-meter-drop`, so its first-hit
   registration happens there. Under the defect timing, that registration blocks until the holder
   releases the lock, at most 6 s later. Under ordinary timing it happens at once, and the line
   reaches the dropper's subscriber before the drop returns. That is the 6 s budget's purpose: it
   outlasts the SDK's 5 s export wait. N does not appear anywhere in the argument.
5. **The read-lock variant is covered too.** A final drop inside `DefaultCallsite::register`'s
   read-locked rebuild, with a writer queued, deadlocked before (std's futex `RwLock` makes a
   recursive `read()` wait behind a queued writer). Now the release thread waits instead. The
   holder's budget expires, it drops its read guard, the writer goes, then the release goes.
   The `retain` upgrade in `register_dispatch` (`callsite.rs:553`) drops a temporary under the
   write lock with no layer callback at all. It is covered the same way, because the hook is the
   provider handle's own `Drop` and not a `tracing` callback.

## Test evidence — red → green

Test: `crates/telemetry/tests/meter_drop_under_dispatch_rebuild.rs`. It is a new file with one
`#[test]` and a `#![forbid(unsafe_code)]` crate root, and it uses only API that exists on
`origin/main`. It follows the brief's technique:

- `Gate` (`:76`) parks the rebuild in `register_callsite` (`:79`).
- The dropper thread drops `d1` (`:165`).
- The test thread calls `Dispatch::new(registry())` (`:183`).
- A watchdog calls `std::process::exit(1)` after 5 s (`:40`). It writes to the stderr handle
  directly, because libtest captures `eprintln!`.

It adds two assertions:

- `Gate`'s `Drop` (`:89`) records the dropping thread, and whether `Dispatch::new` was still
  running. The assertion at `:195` proves the fixture forced the fault: the subscriber holding the
  provider was dropped **by the registering thread, inside `Dispatch::new`**.
- A recorder dispatch is current around the registration. It must receive `MeterProvider.Drop`
  and `…ShutdownCompleted` (`:211`). This proves the release finished after the lock was free,
  and that its lines reached the dropper's subscriber.

Runner. I ran the brief's repro command, `cargo test -p wyrd-telemetry --test
meter_drop_under_dispatch_rebuild`, bounded by `timeout` and by the test's own watchdog. I could
not use the harness's per-fix runner, `engine/scripts/run-verify.sh`: it creates a `../wyrd-verify`
worktree outside this leaf's writable roots. `~/.cargo` is read-only in this sandbox, and 10
locked crates were not cached (`hyper 1.13.1`, `hyper-util 0.1.22`, `serde 1.0.230`, `tonic 0.14.11`,
and others). So `CARGO_HOME` was a scratch directory that symlinks the existing registry; it
fetched those 10 from crates.io.

| Leg | Result |
|---|---|
| RED, base `6f1e868` plus the test | 3/3 exit 1 at ~5.1 s. Watchdog message: `the last user handle is dropped and the registration never returned: the meter provider was released under the dispatcher lock and deadlocked`. |
| RED, the strengthened test with the fix reverted (`git show HEAD:crates/telemetry/src/lib.rs`) | 2/2 exit 1 at 5.1–5.8 s, the same message. |
| GREEN, with the fix | 3/3 pass, `finished in 1.00s`. The 1 s is the Prometheus budget, which the forced timing uses up. |
| Unit tests (`lib.rs:350`) | `last_release_finishes_before_the_drop_returns` (`:379`): the ordinary-path drop is still synchronous, and the layer records into the seam's provider (Prometheus read-back). `release_budget_follows_the_otlp_reader` (`:410`) pins the budget mapping for `Otlp` and `Both`, which no test could build without a Tokio runtime. |

gdb stack of the RED hang (test thread; the watchdog was trapped at `std::process::exit`;
generics trimmed):

```
#3  std::sys::sync::rwlock::futex::RwLock::read
#5  tracing_core::callsite::dispatchers::Dispatchers::rebuilder
#6  tracing_core::callsite::DefaultCallsite::register
#8  opentelemetry_sdk::metrics::meter_provider::{impl#3}::drop      <- SdkMeterProviderInner::drop
#14 drop_in_place<tracing_opentelemetry::metrics::MetricsLayer<Registry, SdkMeterProvider>>
#16 drop_in_place<Layered<meter_drop_under_dispatch_rebuild::Gate, …>>
#23 tracing_core::callsite::dispatchers::{impl#1}::for_each::{closure#0}
#30 tracing_core::callsite::rebuild_callsite_interest
#33 tracing_core::callsite::Callsites::rebuild_interest
#34 tracing_core::callsite::register_dispatch
```

### Refuting my own test

- **(a) Genuine red? Yes.** I reverted the fix to the base `lib.rs` and kept the test. It went red
  2/2, killed by the watchdog with the deadlock stage, and the stack above shows that exact frame
  chain. I restored the fix and checked it byte-for-byte with `cmp`.
- **(b) Production path? Yes.** The test builds the real `DurabilityTelemetry::new(Prometheus)` and
  the real `metrics_layer()`, inside a real `tracing` `Dispatch`. The fix runs because the
  layer's real `SharedMeterProvider` is the last handle. There is no mock or stand-in: the `Gate`
  only controls timing. Two mutants of the production code were caught:
  - Without the subscriber capture (release with no `with_default`), the recorder assertion fails
    with `SDK events seen: []`.
  - With a zero wait (`recv_timeout(budget.min(ZERO))`), the unit test fails 3/3 with `the
    release had not finished when the drop returned`.

  A `drop(done_rx)` mutant did not compile (warnings are denied, and `budget` became unused), so
  it was not counted.
- **(c) Fixture includes the fault? Yes.** The fixture drops the provider's last handle under the
  dispatcher write lock: the assertion at `:195` shows the subscriber was dropped on the
  registering thread inside `Dispatch::new`. The drop callsites are unregistered when this
  happens: this is the binary's only test, and `t`'s drop was not final. The stack above shows the
  fault occurring.

## What I ruled out, with costs

- **Fire-and-forget release thread (no wait).** About 25 fewer lines: no budgets, no
  `release_budget()`, no `recv_timeout`, no unit test. Rejected because it makes the final release
  asynchronous wherever the dispatch outlives the telemetry handle. That is **always** the case in
  the custodian role: `CustodianService` declares `telemetry` before `dispatch`
  (`crates/server/src/custodian.rs:357`, `:362`), so the dispatch's layer drops last. On a graceful
  ctrl-c stop, the role's `block_on` returns, the Tokio runtime is dropped, and `main` exits. All of
  that races a detached release. Under OTLP, the release needs that runtime: the tonic channel's
  worker runs on it. So the custodian's final OTLP export and its shutdown lines would become
  best-effort, which is a role behaviour change the brief would have me declare. The zero-wait
  mutant above is that design, and the synchronous-drop unit test rejects it.
- **Registering the drop callsites ahead of time** (the `custodian_gc.rs:1258-1276` workaround,
  moved into `new()`). The brief's invariant rules it out: it covers only the callsites that a
  known drop fires, and not, for example, the first OTLP `ShutdownFailed`.
- **The layer holds a weak handle, and `DurabilityTelemetry` owns the provider.** This changes
  semantics. The provider would shut down when the last telemetry handle drops, while dispatches
  still use it: `CustodianService` drops `telemetry` first, and `metrics_dispatch()` callers would
  have to keep the handle. It also makes the layer's `Meter` able to drop the last
  `Arc<Pipelines>` (readers and exporters) inline under the lock.
- **Turning off `internal-logs`.** It is a default feature of `opentelemetry`, `opentelemetry_sdk`,
  `opentelemetry-otlp` and `opentelemetry-prometheus`, so four workspace dependencies would need
  `default-features = false` plus a re-listing of the features they do use. It would stop **every**
  OTel internal log line in every role, including the exporter failure lines the brief asks about.
  That breaks "no change to what the roles log beyond what the fix strictly needs".
- **Probing the lock from the release thread** (for example `callsite::rebuild_interest_cache()`)
  to detect the hazard and skip the wait. It has side effects: it recomputes every callsite's
  interest and upgrades every dispatch. It is also unsound when the dropper holds a *read* guard
  and a writer is queued: the probe passes, and an unbounded join then deadlocks three ways.
- **One process-wide reaper thread.** It needs a `static` (`OnceLock<Sender>`): process-global
  mutable state, which ADR-0035 asks us to avoid even though `crates/telemetry` is not in the
  statics scan list. A thread per final release costs one `spawn` (tens of µs) once per provider:
  once per role, and once per test that builds one.
- **Out of scope per the brief:** patching or pinning `tracing-core`; per-test timeouts in `xtask
  ci`; editing the ~20 test files; removing `custodian_gc.rs:1246-1276`. I left that workaround in
  place; it is redundant now.

## Rubric self-review

- **One clock.** The two budgets are the only new time reads (`recv_timeout`'s monotonic clock).
  They are liveness bounds, and the doc comment at `lib.rs:211-217` says which clock and that no
  correctness lifecycle reads them.
- **No global state.** There is no `static`, `thread_local!` or `set_global_default`.
  `forbid(unsafe_code)` is on both crate roots (`ManuallyDrop::into_inner` is safe).
- **Await discipline.** The only new wait is bounded. The release thread is finite: it is bounded
  by the lock holder's budget plus the SDK's own 5 s bound. It is detached only when it overruns,
  by design (see the table).
- **Absent or unsupported cases are never silent.** If the thread can't start, one stderr line
  names the leak.
- **Test fidelity / DST.** The new concurrent path is a `std` thread for telemetry teardown. It is
  not DST-reachable: no campaign builds a provider, and madsim refuses system threads, which
  leads to the leak branch. Its interleaving is covered **deterministically** by the barrier-forced
  test, not by a random loop. The brief forbids a random loop, which can never go red.
- **Docs currency.** No port, API operation, RPC, CLI flag or persisted field changed. The only
  public-API change is `metrics_layer()`'s type parameter, plus the new `SharedMeterProvider`. The
  architecture docs (`docs/design/architecture/08-crosscutting-concepts.md` §8.3) describe the
  telemetry seam at the planes level only, and don't name this signature. So no architecture-doc
  edit is needed.
- **Formatting.** `cargo fmt --all -- --check` and `cargo clippy -p wyrd-telemetry --all-targets
  -- -D warnings` are clean. So is `RUSTDOCFLAGS=-D warnings cargo doc -p wyrd-telemetry
  --no-deps`.

## Gate run in this sandbox: `cargo xtask ci` (through `engine/xtask.sh ci` on the patched worktree)

Every step passed except one, which failed only because of this sandbox's network allowlist.

- **Passed:** `typos`, `lint_docs`, gitlink-guard, unsafe-guard, blackbox-guard, `cargo fmt --check`,
  workspace `clippy --all-targets`, workspace `build`, and workspace `test`. That last one had 260
  `test result: ok` lines, including all three new tests: the forced-race test, at ~1.0 s, and the
  two unit tests. Also passed: `cargo-machete`, all of `cargo deny` (advisories, all-features
  advisories, bans, licenses, sources), `xtask statics` (ADR-0035), `deploy-guard`, and DST
  `clippy` and `test` under `--cfg madsim`. The leak line (`no thread to release a meter
  provider`) never appeared, DST included.
- **Failed in the sandbox only:** `python3 docs/publishing/tools/render_site.py --check`. It downloads
  mermaid from `cdn.jsdelivr.net`, which this sandbox's proxy refused with a 403. This patch touches
  no docs. I re-ran the same step on its own with that host allowed, and it passed (`wrote 100
  page(s)`, `link audit OK`). The harness's real `C4-ci` gate runs outside this sandbox and is not
  affected. This is an environment gap, not a dependency of the fix, so I raise no NEEDS-HUMAN for
  it.
