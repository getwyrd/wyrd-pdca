# Brief — issue 1264 / meter-provider-drop-tracing-deadlock

> The Plan artifact (docs 02 §PLAN). Do reads ONLY this file.

- **Slug:** meter-provider-drop-tracing-deadlock
- **Track:** alpha
- **Defect:** a process that builds and drops `wyrd-telemetry` meter providers can deadlock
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
- **Success criterion:** a new test, alone in its own test binary, forces the deadlock's timing
  deterministically against a `DurabilityTelemetry` provider, and the dispatcher registration
  completes. RED on `origin/main`: the registering thread deadlocks and the test's watchdog fails
  the process within its bound (≤ 10 s). GREEN with the fix: the test passes.
  `cargo xtask ci` stays green.
- **Falsifiability:** RED is reproducible on the plain cargo test runner with no service,
  measured at Plan with a throwaway crate pinned to the exact versions in wyrd's `Cargo.lock`.
  The forced-timing technique below deadlocked **3 of 3** runs. The controls behaved as
  expected: the same harness with no `MetricsLayer` in the dispatch never deadlocked, and it
  also did not deadlock when an extra clone kept the dispatch alive, or with
  `opentelemetry_sdk`'s `internal-logs` feature off. A **random stress loop does not work**
  (8 threads × ~10 M create/drop iterations, 5 runs, no deadlock). Do must not use one; it is
  a criterion that can never go red.
  **The technique.** One `#[test]` in the file, so nothing else in the process drops a
  provider first and registers the drop callsites:
  1. Build `t = DurabilityTelemetry::new(ExporterConfig::Prometheus)` and
     `d1 = Dispatch::new(registry().with(t.metrics_layer()).with(Gate))`, where `Gate` is a
     test `Layer` whose `register_callsite` blocks once, when armed, until signalled. Emit one
     metric event under `d1` (so a callsite exists to rebuild), then drop `t`, so `d1` holds the
     provider's last clone.
  2. Hand `d1` to thread B. B waits for "Gate entered", drops `d1`, then signals "dropped".
  3. On the test thread, arm the gate and call `Dispatch::new(registry())`. The rebuild upgrades
     `d1` to a temporary, calls `Gate::register_callsite`, and blocks. B drops its handle. The
     gate returns, and the temporary is now the last reference and drops under the write lock.
  4. A watchdog thread ends the process non-zero (`std::process::exit`) after ~5 s. A panic
     will not do: the deadlocked thread never observes it.
- **Invariant to restore:** **No final release of a meter provider that `wyrd-telemetry` builds
  may re-enter `tracing`'s dispatcher registry while that registry is locked.** This must hold
  for every `ExporterConfig` (Prometheus, OTLP, Both), whichever dispatch holds the last
  reference (`metrics_dispatch()`, a subscriber composed from `metrics_layer()`, or
  `CustodianService`'s), and in every process: each test binary and each deployed role. It must
  also hold for a callsite that has **never fired** in the process: for example the first OTLP
  shutdown-failure event, arriving after any number of earlier successful drops. A change that
  only registers ahead of time the callsites some known drop fires does not meet this
  invariant. It covers the callsites it fired and leaves every other shutdown path open, so it
  is the per-binary workaround below, moved into the constructor.
  Source: framework canon (Tier B). `tracing-core` 0.1.36 holds the dispatcher-list write lock
  across the rebuild and drops temporary `Dispatch` handles inside it (`callsite.rs:551-558`).
  This is the known upstream bug tokio-rs/tracing#3269 / #3644. The fix PR (#3275) has been
  open since 2025-05 with no release, and 0.1.37 (2026-12-11) does not contain it. #3644 names
  the downstream workaround class: the provider's last release must not happen under the lock.
  **Plan-exit gate (lifecycle category).** (1) Scope names no mechanism. (2) Guarding a single
  module cannot satisfy this. The invariant spans every provider, every dispatch shape and
  about 20 test binaries plus three roles. Fixing the repro file, or copying
  `crates/server/tests/custodian_gc.rs:1274`'s per-binary workaround into more test files,
  leaves every other binary and the roles open. The fix belongs where every provider is born
  and owned, which is the cause side, not a consumer.
- **Repo + branch target:** getwyrd/wyrd @ main
- **Ordering note:** no `Depends on` / `Conflicts with`. The batch's other briefs (560:
  `crates/core/src/write.rs`, `crates/server/src/lib.rs`; 674: traits, metadata backends,
  conformance, custodian and core walkers) share no file with this one. The choice of a
  production fix over the issue's test-only proposal is recorded under Scope as a sign-off
  item.
- **Surfaces:** data
- **Difficulty:** medium (one crate's code plus one new test file, but its effect reaches every
  process that builds telemetry: all three roles and about 20 test binaries)
- **Do model:** opus
- **Scope:** remove the deadlock at the telemetry seam (`crates/telemetry/src/lib.rs`), so that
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
- **Repro instruction:** on `origin/main`, write the test described under Falsifiability as
  `crates/telemetry/tests/meter_drop_under_dispatch_rebuild.rs` and run
  `cargo test -p wyrd-telemetry --test meter_drop_under_dispatch_rebuild`. It exits non-zero
  via the watchdog. The organic repro is
  `cargo test -p wyrd-server --test request_capacity_planes` in a loop (hangs 1 in 20 to
  1 in 200 runs; never with `--test-threads=1`).
- **External dependencies:** none
- **Test file:** `crates/telemetry/tests/meter_drop_under_dispatch_rebuild.rs` (NEW file, exactly
  one `#[test]`, crate root `#![forbid(unsafe_code)]` per xtask #616). It must call only API
  that exists on `origin/main` (`DurabilityTelemetry::new`, `metrics_layer`, `ExporterConfig`,
  `tracing` / `tracing-subscriber`, all already `wyrd-telemetry` dependencies). C4-verify's
  red leg reverts every changed file except the added test. A test that names a symbol the
  fix adds will not compile there and is scored UNVERIFIABLE, not red. Put no helper the fix
  needs under any `tests/` directory: an added `*/tests/*.rs` file is kept in the red leg, so a
  fix living there would make the red leg green.
- **Citations expected:** Do must cite path:line on the target branch for every change. The
  in-tree peer that already reasons about this exact deadlock is
  `crates/server/tests/custodian_gc.rs:1258-1276` (`register_meter_drop_callsites` and its
  doc comment). Do MAY open it to read the analysis. It is a per-binary workaround, not the
  shape to copy (see the Plan-exit gate above).
- **Prior-art check (triage cycles):** searched by path (`crates/telemetry/src/lib.rs`,
  `crates/server/tests/request_capacity_planes.rs`, `crates/server/tests/custodian_gc.rs`,
  `crates/server/tests/custodian_day_one.rs`) across merged history and open/closed PRs.
  - Merged: `6714558` "custodian: run the multipart reaper on every startup shape" (PR #1102)
    added `register_meter_drop_callsites` to `custodian_gc.rs` only. That is the same
    diagnosis, fixed for one binary.
  - Open: no PR touches these paths. Dependabot PRs #829/#831/#832 bump otel crates that are
    already at those versions on `main`.
  - Closed-unmerged: none relevant.
  - Upstream: tokio-rs/tracing#3269, #3644 (reported), #3275 (fix, unmerged).
- **Disposition hint:** likely-fix
- **Plan-review response:** both findings taken, brief revised in place. The causal claim now covers any never-fired shutdown callsite (OTLP/Both, export failure), the invariant rules out a callsite pre-registration fix, and `build-notes.md` must argue the first-failure-after-successful-drops case from the mechanism. The production-code scope is now an explicit departure from the tracker's "test-only" line, stated with its reasons and left for the human to confirm at sign-off.

## STOP discipline

Draft only until Check sign-off. Pushing to a feature/draft branch and opening a
draft PR MAY happen during the cycle (useful for CI feedback). The PR MUST NOT be
marked ready before sign-off accepts.

## Iteration 1 — carry-forward (from the previous attempt)
- Sign-off rationale: Auto-iterate (round 1): rebuilding for the implementation-level findings — C5 Causal adequacy — Make teardown safe under madsim and add seeded coverage—the new concurrent release path panics before its promised error fallback, and existing DST coverage never constructs this provider (crates/telemetry/src/lib.rs:301, crates/telemetry/src/lib.rs:313; crates/dst/tests/custodian.rs:455; reviewer-madsim.log:148).; T4 Contribution — Confirm closed/rejected changed-file history for both affected paths—merged-history queries and closed-PR text searches ran, but text search cannot establish exhaustive rejected-file coverage (brief.md:150; reviewer-prior-art.log:2, reviewer-prior-art.log:8).; `crates/telemetry/src/lib.rs:313-322` (with the spawn at `:301`). The `Err` arm says "madsim did: … a DST run that dropped a provider would land here". That is false.; `crates/telemetry/src/lib.rs:410-430`. `release_budget_follows_the_otlp_reader` compares `release_budget()` with the same constants it returns. It pins which branch is taken, not the budget's value.; `crates/telemetry/src/lib.rs:301`: Dropping the last Prometheus provider handle inside a madsim runtime now attempts to create an OS thread. The frozen `gate-logs/T4-batch-review.log` reports that madsim rejects `pthread_attr_init` and Rust asserts its success, so this call panics instead of returning the `Err` handled at `crates/telemetry/src/lib.rs:316`. Consequently, the documented leak fallback is bypassed; dropping telemetry during unwinding can abort the process. Provide a simulator-safe final-release path and a seeded DST regression for it. The three batch-review entries are duplicates of this one defect; the existing DST metric capture avoids the OpenTelemetry runtime (`crates/dst/tests/custodian.rs:458`), so the green CI run does not exercise this case.; T4 batched multi-pass rubric review (3x codex, union, triaged) FAILED (gating) — review-branch: 3 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_1264/review-. Deferred, not addressed here: 5 finding(s) that need human judgment, held in deferred-findings.json for the human at handover — not build work
- Failing gate: T4 batched multi-pass rubric review (3x codex, union, triaged) — review-branch: 3 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_1264/review-
- Full previous attempt preserved in `iteration-v1/` (patch.diff, build-notes.md, SUMMARY.md, check-*).
- Address the above; do NOT re-attempt the rejected approach unchanged. Satisfy the brief's Success criterion (the end result).

## Iteration 2 — carry-forward (from the previous attempt)
- Sign-off rationale: Auto-iterate (round 2): rebuilding for the implementation-level findings — T5 Judgment — Update the living architecture for the changed public metrics lifetime contract—retaining a dispatch alone now stops exports after the last telemetry handle drops, and the mandatory documentation update is absent (`crates/telemetry/src/lib.rs:151`, `AGENTS.md:169`, `docs/design/architecture/08-crosscutting-concepts.md:45`).; `crates/telemetry/src/lib.rs:83-86`: the new doc comment says the release "sends the final OTLP export and logs the SDK's drop lines, all on the dropping thread, before the drop returns". That is wrong for OTLP and Both. The final export, the exporter shutdown and their log lines run on the `OpenTelemetry.Metrics.PeriodicReader` thread (`opentelemetry_sdk-0.33.1/src/metrics/periodic_reader.rs:179-181`, `:256-268`). The dropping thread waits at most 5 s (`periodic_reader.rs:483`, `:491-492`), so the drop can return with `ShutdownFailed` while the export is still in flight. My OTLP variant saw the `PeriodReader*` and `PeriodicReader.ExportError` lines only through the global subscriber. A thread-scoped capture like the unit tests' `sdk_events_during` would miss them. The fix is still safe, because that thread never holds the registry lock. But this comment is where a later reader checks the mechanism the brief requires for OTLP, so it should state it correctly.; `crates/dst/tests/telemetry_release.rs:156-195`: the seeded campaign records whether each drop came from a `DurabilityTelemetry` and whether it was the last one (`:156`). It uses those values only to word the failure message (`:185`). It asserts only that exactly one drop released (`:179`) and that both drop lines appeared (`:190`). **That property also holds on `origin/main`.** `gate-logs/C4-verify.log` shows `telemetry_release` at `1 passed` in the RED leg. So check-gates.json's C4-verify summary "2 test(s) ran red" is wrong: only the forced-race test ran red, and the reviewer should not count the DST campaign as red→green evidence. Fix: assert `(release.telemetry, release.last_handle) == (true, true)`. That is cheap and exact under madsim, where tasks run one at a time. The seeded campaign would then pin the ownership move itself, and the base would fail it for every seed where a dispatch drops last.; `crates/telemetry/src/lib.rs:155`: The public `metrics_layer()` API now returns `WeakMeterProvider`, and layers/dispatches no longer keep the provider alive; callers must retain a `DurabilityTelemetry` handle or exports stop. Rustdoc explains this changed contract, but the diff updates no living architecture document, contrary to the rubric's **Docs currency** requirement. Add the ownership, shutdown, and caller-lifetime contract to the observability section at `docs/design/architecture/08-crosscutting-concepts.md:45`.. Deferred, not addressed here: 4 finding(s) that need human judgment, held in deferred-findings.json for the human at handover — not build work
- Full previous attempt preserved in `iteration-v2/` (patch.diff, build-notes.md, SUMMARY.md, check-*).
- Address the above; do NOT re-attempt the rejected approach unchanged. Satisfy the brief's Success criterion (the end result).
