# build-notes — #1264 meter-provider-drop-tracing-deadlock (iteration 3)

## Departure from the tracker (sign-off item, as the brief requires, first)

#1264's Expected Behavior says "This is a test-only change". The brief's Plan decision overrides
that, and this patch changes production code in `wyrd-telemetry` (`crates/telemetry/src/lib.rs`).
If the human declines the departure, the route is `iterate-plan` back to the tracker's test-only
shape. Do not rebuild this one.

**What production behaviour changed in the roles.** One thing changed: **which handle owns the
meter provider.** A `tracing` dispatch or a `metrics_layer()` bridge no longer keeps the provider
alive. Only `DurabilityTelemetry` handles do (`crates/telemetry/src/lib.rs:114`, `:147`, `:166-171`).
So the release (the SDK shutdown, the readers' shutdown and the final OTLP export) now starts when
the role's last `DurabilityTelemetry` handle is dropped:

- **`wyrd s3`.** The release starts at `crates/server/src/cli/s3_role.rs:132` (`drop(telemetry)`
  after `serve_s3_role` returns), inside `runtime.block_on`. On `main` it could start later: if a
  connection task still held a clone of the role's metrics dispatch at that line, the release ran
  when the runtime dropped that task. Consequence: a metric event a leftover connection task
  records through its dispatch *after* `s3_role.rs:132` is no longer exported. On `main` it could
  still have been folded into that later final export. (`wyrd s3` installs no Ctrl-C handler, so
  an s3 role stopped by SIGINT runs no release at all, on `main` or with this patch.)
- **`wyrd d-server`.** The same holds at `crates/server/src/cli/dserver_role.rs:248` (`drop(telemetry)`
  after `run_d_server` returns, which follows its Ctrl-C graceful shutdown at `:329`).
- **`wyrd custodian`.** No observable change. `CustodianService` holds the handle and the dispatch
  together (`crates/server/src/custodian.rs:356-363`). The release now starts in the drop of its
  `telemetry` field instead of its `dispatch` field. Both are inside the same `CustodianService`
  drop, on the same thread.
- Both server roles already state this contract: "Hold the handle for the role's whole life: it
  owns the readers" (`s3_role.rs:129-131`, `dserver_role.rs:246-247`). This patch makes that
  sentence true by construction.
- Everything else is unchanged. Exporters, readers, metric names and values are the same. The patch
  adds no thread, wait or budget. Both threads involved in a release (below) are the ones `main`
  already used.

**OpenTelemetry log lines this change stops: none.** v2's notes got the OTLP part of this wrong,
and the adversary caught it. Here is the corrected account of where each line is emitted. A
release runs on **two** threads, as it did on `main` (`opentelemetry_sdk-0.33.1`):

- **The thread that drops the last owner.** It logs `MeterProvider.Drop`, then
  `MeterProvider.Drop.ShutdownCompleted` or `.ShutdownFailed` (`src/metrics/meter_provider.rs:156-181`),
  through *its own* current subscriber, span context included. On `main` that thread was whichever
  one dropped the last owner, which could be a dispatch. With the patch it is whichever thread drops
  the last `DurabilityTelemetry`. In every role that is the same thread as before (bullets above).
  The Prometheus reader's shutdown is inline here and logs nothing
  (`opentelemetry_sdk-0.33.1/src/metrics/manual_reader.rs:117-128`, via
  `opentelemetry-prometheus-0.33.1/src/lib.rs:159-161`).
- **The OTLP `PeriodicReader`'s own thread** (`OpenTelemetry.Metrics.PeriodicReader`, spawned at
  `src/metrics/periodic_reader.rs:180`). On `Message::Shutdown` it runs the final
  `collect_and_export`, then the exporter's `shutdown` (`:256-264`). It logs
  `PeriodReaderThreadExportingDueToShutdown`, `PeriodReaderInvokedExport`,
  `PeriodReaderInvokedExporterShutdown`, the exporter's own export-failure line, and
  `PeriodReaderThreadShutdown.ResponseSendError` if the dropping thread has given up. That thread
  has no scoped default, so all of these go to the **process-global** subscriber, on `main` and
  with the patch alike. The `otel_*!` macros call `tracing` with no suppression check
  (`opentelemetry-0.33.1/src/global/internal_logging.rs:25-29`), so the reader's
  `enter_telemetry_suppressed_scope` (`periodic_reader.rs:182`) silences none of them.
- **The dropping thread waits at most 5 s** for the reader thread's answer
  (`periodic_reader.rs:483`, `:491-492`). After that it logs `MeterProvider.Drop.ShutdownFailed`
  and the drop returns, while the final export may still be in flight. That is SDK behaviour,
  unchanged from `main`.

The patch can add one line, `NoopMeterProvider.MeterCreation` (target `opentelemetry`, debug), if a
meter is asked of an already-released provider through `WeakMeterProvider` (`lib.rs:241`). The
public API cannot reach that path, because `metrics_layer(&self)` holds a handle while
`tracing-opentelemetry` asks (`tracing-opentelemetry-0.34.0/src/metrics.rs:387-391`).

## The fix (unchanged from iteration 2) and why it is cause-side

v2's design passed review: C5 Causal adequacy PASS, T1 Structure PASS, and the adversary "could not
refute the fix". This iteration keeps it and fixes only the implementation findings.

**Cause.** `tracing-opentelemetry`'s `MetricsLayer` stores its provider by value
(`tracing-opentelemetry-0.34.0/src/metrics.rs:372-376`). On `main` that was an `SdkMeterProvider`
clone (base `lib.rs:127-132`), so every subscriber built from `metrics_layer()` was an *owner*.
`tracing-core` 0.1.36 drops subscribers while it holds the dispatcher-list write lock (in
`register_dispatch`'s `retain`, and in `Rebuilder::for_each`'s upgraded temporaries,
`callsite.rs:551-581`). A subscriber dropped there that was the last owner ran
`SdkMeterProviderInner::drop`, whose first-time callsites take the read lock on the same thread
(`callsite.rs:308-340`, `:544-549`).

**Change**, cited against the worktree (base `origin/main` `6f1e868`):

- `DurabilityTelemetry.provider` becomes `Arc<SdkMeterProvider>` (`crates/telemetry/src/lib.rs:114`,
  built at `:147`). The `SdkMeterProvider` is never cloned out of that `Arc`.
- `metrics_layer()` hands the layer a `WeakMeterProvider(Weak<SdkMeterProvider>)` (`lib.rs:166-171`;
  type and `MeterProvider` impl at `:226-244`). The upgrade at `:239-240` happens once, inside
  `MetricsLayer::new`, while `&self` holds a strong reference, so its temporary is never the last
  owner. The `None` arm (`:241`) returns a no-op meter, the same answer the SDK gives once a
  provider is shut down (`meter_provider.rs:186-193`).
- `metrics_dispatch()` (`lib.rs:200-202`), `CustodianService::new` (`crates/server/src/custodian.rs:371`)
  and `with_logging_to` (`custodian.rs:398`) all build on `metrics_layer()`. So every dispatch shape
  the brief lists holds only the weak handle, and no caller outside the crate changes.
- **New this iteration.** The type's doc comment states the two-thread release correctly
  (`lib.rs:83-109`). So do the unit-test helper (`lib.rs:288-290`) and the unit test's doc
  (`lib.rs:298-301`). The living architecture doc now carries the contract
  (`docs/design/architecture/08-crosscutting-concepts.md:55-59`).

### Why the invariant holds, from the mechanism (every `ExporterConfig`, every dispatch, every process, never-fired callsites)

1. **`tracing-core` can only drop what a `Dispatch` owns: a subscriber.** No subscriber wyrd builds
   owns the provider any more. So the release starts only where a `DurabilityTelemetry` is dropped,
   which is user code and never inside `tracing-core`, because a `DurabilityTelemetry` is not a
   subscriber. No `Layer` in the tree holds one. The only `Layer` impls are the tests' capture
   layers and dserver's tower layers (`crates/server/src/dserver.rs:406`, `:507`, `:611`).
2. **A dispatch dropped under the lock runs nothing that logs or waits.** It drops the
   `WeakMeterProvider` (a weak count) and the layer's `Meter` → `Arc<SdkMeter>` → `Arc<Pipelines>`
   → readers. Across `opentelemetry_sdk-0.33.1`, `opentelemetry-prometheus-0.33.1`,
   `opentelemetry-otlp-0.33.1` and `tracing-opentelemetry-0.34.0`, the only `Drop` that logs on a
   normal path is `SdkMeterProviderInner::drop`. `WorkerTerminationGuard` logs only while
   panicking, on the reader's own thread. By the time a layer's `Meter` can hold the last
   `Pipelines` reference, the provider inner has already shut the readers down. The adversary
   independently confirmed this for OTLP/Both: "the residual under-lock drop … logged nothing".
3. **The OTLP / Both case, including a first failure-path event after earlier successful drops.**
   The release involves exactly two threads, and **neither holds the dispatcher lock**:
   - the thread dropping the last `DurabilityTelemetry`, which is user code (point 1);
   - the SDK's `PeriodicReader` thread, which only ever runs the SDK's export loop.

   So when either thread fires a callsite for the first time in the process, for example the
   exporter's export-failure line, `PeriodReaderInvokedExport` with an `Err`, or
   `MeterProvider.Drop.ShutdownFailed`, it takes the read lock *as a client*. At worst it waits for
   *another* thread's rebuild, and that rebuild completes, because by point 2 it runs no release and
   waits on nothing these threads hold. There is no cycle. The dropping thread's wait on the reader
   thread is the SDK's own bounded 5 s, the same as on `main`. Nothing in this argument depends on
   which callsites were registered earlier. It uses only *where* the release runs, so it holds for a
   callsite no earlier drop has fired. The brief rules out any argument from pre-registration, and
   this one makes none. The binding test exercises Prometheus only, as the brief allows. The
   v2 adversary's scratch OTLP/Both variant (base: deadlocked at 25 s; patch: passed in 0.9 s, with
   first-ever `PeriodicReader.ExportError` and `MeterProvider.Drop.ShutdownFailed`) is
   supplementary, not the argument.
4. **Residual hazard, stated** (now also in the architecture doc, `08-crosscutting-concepts.md:59`).
   A future change that moved a `DurabilityTelemetry` *into* a layer would reopen the deadlock.
   Making that a type error would mean making the handle `!Sync`, which would break
   `CustodianService` (shared across tasks).

**Size of the change** (`git diff --numstat`). `crates/telemetry/src/lib.rs` is +162/−4. Of that,
18 non-comment production lines sit outside `mod tests` (the `Arc` field, `Arc::new`, the
`downgrade`, the imports and the 13-line `WeakMeterProvider`). The rest is doc comments and the two
unit tests. The other files: the binding test +287, `crates/dst/tests/custodian.rs` +211/−4, and the
architecture doc +6.

## Iteration-2 carry-forward, item by item

| Finding | What I did |
|---|---|
| **T5 / Docs currency**: the public `metrics_layer()` / `metrics_dispatch()` lifetime contract changed, and the living architecture was not updated (`08-crosscutting-concepts.md:45`) | Added **"Who owns the metrics provider"** to §8.3 Observability (`docs/design/architecture/08-crosscutting-concepts.md:55-59`). It covers the owner (only `DurabilityTelemetry`; the bridge and dispatches are weak), the caller-lifetime rule (hold a handle as long as metrics must export; a dispatch that outlives every handle exports nothing and reports no error), shutdown timing (inline for Prometheus; OTLP final export on its reader thread, ≤5 s wait, may still be in flight), and the never-in-a-layer rule with its reason. I checked the role claims against `s3_role.rs:87-132`, `dserver_role.rs:223-248` and `custodian.rs:356-363`. |
| **Wrong OTLP comment** (`lib.rs:83-86` said the final export and all drop lines run on the dropping thread before the drop returns) | Rewritten (`lib.rs:83-109`). It now says which thread logs what, that the Prometheus reader shuts down inline, that the OTLP reader hands the final export to its own thread, which logs through the global subscriber, and the ≤5 s wait. It also spells out the mechanism the brief asks for: neither releasing thread holds the registry lock, so a first-ever OTLP failure callsite registers without waiting on itself. Corrected the two test-helper comments that repeated the claim (`lib.rs:288-290`, `:298-301`) and the matching claim in these notes (above). |
| **DST campaign never asserts who released** (v2 `telemetry_release.rs:156-195`; green on `main`, so not red→green evidence) | The property now asserts `release.owner && release.last_owner` (`crates/dst/tests/custodian.rs:1449-1460`), the adversary's `(true, true)`. **It is red on base**: with production reverted, it fails at exactly that assertion, "the provider was released by the drop of a `tracing` dispatch, not of its last DurabilityTelemetry…" (`MADSIM_TEST_SEED=1797860674795651743`). It is green with the fix at 50 seeds. Where it lives, and why, is in the next section. |
| HUMAN items (departure; dispatch-outlives-handle footgun) | Not build work, held for the human. The footgun is now stated in the architecture doc's first rule (`08-crosscutting-concepts.md:57`), so it is a documented contract, not only rustdoc. Whether it also needs a guard is the human's call. Removing it would mean changing APIs outside `wyrd-telemetry`, which the brief puts out of scope. |
| Stale deferred v1 items (release thread, 1 s/6 s budgets, "unverifiable" C4-verify) | Resolved since v2: no thread, no budget. C4-verify red-leg evidence below. |

### Where the ownership-pinning DST lives, and why (cost shown)

The obvious fix was to add the assertion to v2's new file, `crates/dst/tests/telemetry_release.rs`.
**That would hide the binding test's red leg in C4-verify.** The frozen v2 gate log shows the
mechanism. `run-verify.sh` runs every *added* `*/tests/*.rs` in **one** fail-fast `cargo test`
(`run-verify.sh:141-144`, `_added_files` / `_is_test_file`):
`cargo test -p wyrd-dst --test telemetry_release -p wyrd-telemetry --test meter_drop_under_dispatch_rebuild`
(`iteration-v2/gate-logs/C4-verify.log:12`, red leg `:22`). cargo sorts test binaries by package, so `wyrd-dst`
runs first (in the red leg its result, `C4-verify.log:26`, precedes the binding test's, `:49`). An ownership-pinning DST is red on base, so in
the red leg it fails first, cargo stops, and the forced-deadlock test the Success criterion names
never runs. The gate would still print PASS, on the wrong test's red.

So the property lives in the **existing** DST file, as **property 6b** of the custodian campaign
(`crates/dst/tests/custodian.rs:1272-1469`). Its sweep entry is at `:12524-12528`, and it is appended
to the committed-seed replay at `:12929`. That file is its domain home. Property 6 (`:1193-1270`) is
the custodian's durability-plane emission, read through `MetricCapture` (`:454-505`), a stand-in that
builds no provider. Property 6b builds the real provider that a custodian role owns (through the
`wyrd_custodian` re-export, `crates/custodian/src/lib.rs:54`). Because the file is *modified*, not
added, C4-verify's red leg reverts it and does not run it, and it runs only the binding test.
`run-verify.sh --classify patch.diff` confirms the patch has exactly one discriminator:

```
ADDED_TEST crates/telemetry/tests/meter_drop_under_dispatch_rebuild.rs
CRATE crates/dst
CRATE crates/telemetry
```

That also fixes the overstated "2 test(s) ran red" in v2's C4-verify summary. Only the binding test
runs there now. Property 6b's red→green is my manual evidence below, plus C4-ci's green.

Alternatives ruled out:

- **Assert in a new DST file, and accept the masking.** Rejected for the reason above. It costs the
  Success criterion's own red evidence in the gate.
- **Keep v2's fix-agnostic DST, and pin ownership only in the unit test.** That is v2's rejected
  approach, so the carry-forward rules it out.
- **Put the DST in `wyrd-telemetry`.** It needs `madsim` and `wyrd-dst`'s `dst_campaign_test!`
  barrier as dev-dependencies of `wyrd-telemetry`, which inverts the dependency direction (ADR-0010).
  `cargo xtask dst` also runs only `-p wyrd-dst` (`xtask/src/main.rs:1811-1816`), so the property
  would never run in the gate.
- **Size, for comparison.** Moving the property into `custodian.rs` costs +211/−4 there, and all
  four removed lines are rewritten import lines. v2's standalone file was +210. So the move is cost-neutral. The new
  thing is the assertion that makes the property red on base (`custodian.rs:1449-1460`, 12 lines).
- **Replay placement.** I appended 6b to the *end* of `committed_regression_seeds_stay_green`
  (`custodian.rs:12929`), not after property 6. That test threads one `rng` through every property in
  order (`:12899-12932`). Inserting mid-list would shift the draws of every later property under the
  committed seeds, so those seeds would stop replaying the inputs that found their bugs (ADR-0009).
  Every property since 8 was appended for that reason.
- The property draws with `rng.next_u32() % n` and a hand Fisher-Yates (`custodian.rs:1369-1407`),
  in the file's own style (47 `next_u32`/`next_u64` uses, no `RngExt`/`SliceRandom` import).

## Tests

1. **Binding:** `crates/telemetry/tests/meter_drop_under_dispatch_rebuild.rs`, byte-identical to
   v2's, which drew no findings. One `#[test]` (`:76`), `#![forbid(unsafe_code)]` (`:26`). It
   uses only API on `main`. The race runs in a child process (the same binary, re-run on the one
   test), so a watchdog `process::exit(1)` (`:208`, 5 s, `:55`) becomes an ordinary libtest
   failure in the parent. The parent kills the child at 10 s (`:58`) and requires its sentinel
   (`:111`).
2. **Unit tests** (`lib.rs:270-363`). `only_the_last_telemetry_handle_releases_the_provider`
   (`:303`) and `a_released_provider_answers_with_a_no_op_meter` (`:345`). These are unchanged from
   v2 apart from the corrected comments.
3. **DST property 6b** (`custodian.rs:1360-1469`). Per seed: 2–6 writer tasks record through both
   dispatch shapes, and every count must reach the Prometheus surface. Then 0–3 spare handles plus
   the two dispatches are dropped in their own tasks, in seed-drawn order after seed-drawn delays.
   The release must run **exactly once, in the drop of the last `DurabilityTelemetry`**, and
   completely (`MeterProvider.Drop` … `ShutdownCompleted`), inside the simulator.

### Red → green evidence (every run under `timeout`)

- **Binding test, the brief's repro command** `cargo test -p wyrd-telemetry --test meter_drop_under_dispatch_rebuild`:
  - RED (`crates/telemetry/src/lib.rs` restored to `HEAD` = base, every test kept), **3 of 3**:
    `watchdog: no progress after 5s (the last user handle is dropped and the registration never
    returned: the meter provider was released under the dispatcher lock and deadlocked)`, then
    `test result: FAILED. 0 passed; 1 failed … finished in 5.02s`, exit 101.
  - GREEN (fix applied): `cargo test -p wyrd-telemetry`, **10 of 10** runs green (binding test
    `ok … 0.02s`, unit tests 2/2).
  - This is C4-verify's red leg exactly. It reverts every changed file except the added test, and
    `custodian.rs` and the doc cannot affect a `wyrd-telemetry` test, so its only input that differs
    is `lib.rs` = base.
- **DST property 6b**, `RUSTFLAGS="--cfg madsim" MADSIM_TEST_NUM=50 cargo test -p wyrd-dst --test custodian -- telemetry_provider_released_by_its_last_owner`:
  - RED (production reverted): `FAILED` at `custodian.rs:1449`, "the provider was released by the
    drop of a `tracing` dispatch, not of its last DurabilityTelemetry … SDK events:
    ["MeterProvider.Drop", "MeterProvider.Drop.ShutdownCompleted"]"
    (`MADSIM_TEST_SEED=1797860674795651743`).
  - GREEN (fix): `ok`, 50 seeds, together with `committed_regression_seeds_stay_green` (6b
    appended): `2 passed`.
  - Caveat, base only. The red run filtered to 6b alone. In the *full* custodian binary on base,
    64 tests run on parallel libtest threads, and another thread's `Dispatch::new` could in
    principle overlap 6b's dispatch drop, which is #1264's own hazard. So on base 6b could hang
    instead of failing. That window is the one the brief calls unreachable by random stress, and
    C4-verify never runs this file on base. With the fix, a dispatch drop under the lock releases
    nothing, so the full binary is safe (C4-ci: 64 passed).
  - **The madsim-safety claim was demonstrated, not asserted.** With a temporary probe (not shipped),
    an `impl Drop for DurabilityTelemetry` that spawns a thread when the last handle goes, 6b fails
    with madsim's "attempt to spawn a system thread in simulation", then std's panic at
    `library/std/src/sys/thread/unix.rs:49` (`MADSIM_TEST_SEED=1797860695041129646`). That is the
    v1 P0 class. With the probe removed (`cmp` against the saved patched file), 6b is green again.

### Refute-your-own-test (forced)

- **(a) Genuine red? Yes.** I reverted production (`git show HEAD:crates/telemetry/src/lib.rs >
  crates/telemetry/src/lib.rs`) and re-ran. The binding test was red 3/3 at stage
  `STAGE_LAST_HANDLE_DROPPED`. DST 6b was red at its ownership assertion. Then I restored the fix
  (`cmp`-verified) and both were green.
- **(b) Production path? Yes.** Both drive `DurabilityTelemetry::new(ExporterConfig::Prometheus)`
  and the production `metrics_layer()` / `metrics_dispatch()`, with the real SDK provider, the real
  `tracing-opentelemetry` `MetricsLayer` and the real `tracing-core` 0.1.36 registry. Nothing is
  mocked. The binding test's `Gate` only *times* the real rebuild. The DST reaches the same API
  through the `wyrd_custodian` re-export.
- **(c) Fixture includes the fault? Yes.** The binding test asserts the race was actually forced:
  `gate_dropped == Some((test thread, true))` (`meter_drop_under_dispatch_rebuild.rs:266`), so the
  subscriber was dropped on the registering thread *inside* `Dispatch::new`, under the write lock.
  It runs alone in a child that dropped no provider before, so the drop callsites are unregistered,
  as in the hang. It also requires the release to finish (`:281`), so a leak cannot pass. DST 6b
  includes the faulting shape: seeds where a dispatch is dropped last (that is the seed that went red
  on base), and both dispatch shapes the roles use.

## Commit-readiness and gates run here

- `cargo fmt --all` applied; `cargo fmt --all -- --check` clean.
- **C4-ci's own command, `./engine/xtask.sh ci`** (the project runner → `cargo xtask ci`, run against
  this worktree under the gate's 1800 s bound, on the final code after the probe was removed):
  **`xtask ci: all checks passed`, exit 0.** That one run covered typos and the repo guards
  (unsafe-guard, gitlink, blackbox), fmt, workspace clippy, build and the whole test suite. In the
  suite, `a_provider_release_inside_a_dispatcher_rebuild_does_not_deadlock ... ok` and
  `only_the_last_telemetry_handle_releases_the_provider ... ok`. Then cargo-deny (advisories,
  bans, licenses, sources, and the all-features advisories wall), conformance vectors, statics
  ("no DST-reachable shared mutable global state"), deploy-guard, and the DST leg (madsim clippy
  plus `cargo test -p wyrd-dst` at 50 seeds). `tests/custodian.rs` there: `64 passed; 0 failed;
  1 ignored`, including `telemetry_provider_released_by_its_last_owner ... ok` and
  `committed_regression_seeds_stay_green ... ok`.
- `typos` on the four touched files: clean.
- `patch.diff` is byte-identical to `git diff` of the worktree (new test via `git add -N`), and
  applies cleanly to `origin/main` `6f1e868` (`git apply --check` against a scratch index).

## Rubric self-review

- **Clock (ADR-0009):** no new clock read in production. The binding test's `Instant` /
  `recv_timeout` bound only its own waits, which it states (`:52-54`). DST 6b uses only
  `madsim::time::sleep`.
- **Statics (ADR-0035):** none added. 6b uses scoped dispatches only, under the campaign barrier.
  The binding test's `set_global_default` (`:215`) runs in its own child process, in a crate the
  statics gate does not scan.
- **`#![forbid(unsafe_code)]`:** on the new test crate root. `custodian.rs` already has it.
- **Docs currency:** the §8.3 update above.
- **Absent / unsupported:** the `None` arm returns a no-op meter (logged by the SDK), unreachable
  through the public API. The silent no-export of a dispatch that outlives every handle is the
  documented contract and a HUMAN item (above).
- **Await discipline:** the parent bounds the child at 10 s, and the child bounds itself at 5 s.
  Every DST task is awaited.
- **Test fidelity:** the release path has seeded Tier-0 DST coverage that is now red→green on
  ownership, and it builds the real provider rather than a capture stand-in.
- **Determinism of committed seeds:** preserved by appending to the replay (above).
