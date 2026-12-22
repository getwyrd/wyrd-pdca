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
- C4 per-fix red->green: this patch's test red pre-fix, green post-fix: pass — run-verify.sh: PASS — red without the fix, green with it (1 test(s) ran red).
- C4 diff coverage: changed lines executed by the patch's tests: pass — diff coverage 87.5% — 7 of 8 instrumentable changed lines executed (floor 80%); 8 of 162 changed lines were instrumentab
- C5 surviving mutants on the bundle diff (cargo mutants --in-diff): pass —  WARN No mutants were viable: perhaps there is a problem with building in a scratch directory. Look in mutants.out/log/*

## 4. Conformance (Check — stack)
- T1 Structure: none — (no gate configured)
- T2 Shape: none — (no gate configured)
- T3 Runtime: none — (no gate configured)
- T4 batched multi-pass rubric review (3x codex, union, triaged): pass — review-branch: 0 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_1264/review-
- T4 contribution artifacts complete (user-impact opener + tracker id in both): deferred — pr-description.md not drafted yet — the substantive T4 audit of the contribution artifacts runs at publish
- T4 tikv feature compiles (crate + server selection arms): pass —     Finished `dev` profile [unoptimized + debuginfo] target(s) in 14.58s
- T5 Judgment: none — reviewer + human sign-off
- T5 judgment: → see §5.

## 5. Advisory review (artifact-only, decorrelated)
Reviewer ran without build-notes.md. Summary:

No implementation defect found in #1264's fix for meter-provider teardown deadlocking tracing registration; production scope and operational fitness remain human sign-off decisions.

| Item | Verdict | Basis |
|------|---------|-------|
| C1 Spec | NEEDS-HUMAN | Approve the production telemetry change instead of the tracker's test-only remedy — the brief deliberately leaves that scope departure unsettled (`brief.md:112`); declining it requires Plan re-entry. |
| C2 Reproduction (red pre-fix) | PASS | The original provider ownership deterministically blocks registration: with tracked changes stashed and the added test retained, the watchdog failed after 5.01 s, exit 101 (`reviewer-red-green.log:122`; `crates/telemetry/tests/meter_drop_under_dispatch_rebuild.rs:249`). |
| C3 Change | PASS | The change addresses the shared telemetry ownership boundary, with lifecycle tests and living architecture documentation; no unrelated production surface changed (`crates/telemetry/src/lib.rs:114`, `crates/telemetry/src/lib.rs:170`, `docs/design/architecture/08-crosscutting-concepts.md:55`). |
| C4 Verification (red→green) | PASS | Independent stash/restore runs changed the deadlock test from watchdog failure to a 0.02 s pass and the seeded ownership test from failure to pass; frozen full CI also completed successfully (`reviewer-red-green.log:159`, `reviewer-dst-red-green.log:15`, `reviewer-dst-red-green.log:58`, `gate-logs/C4-ci.log:6000`). |
| C5 Causal adequacy | PASS | Releasing a dispatch no longer releases the provider, removing the reentrant-drop cause across exporter configurations; the exact last-owner assertion rejects the old ownership, and real OTLP/Both first-error probes complete (`crates/telemetry/src/lib.rs:83`, `crates/dst/tests/custodian.rs:1449`, `reviewer-otlp.log:137`, `reviewer-otlp.log:154`). |
| T1 Structure | PASS | Ownership stays at the shared telemetry seam without a new dependency, background release task, or global mutable owner; independent dependency/global-state guards passed (`crates/telemetry/src/lib.rs:111`, `reviewer-checks.log:110`, `reviewer-checks.log:122`). |
| T2 Shape | PASS | The exported layer's changed lifetime contract is documented in Rustdoc and the living architecture; formatting, warnings-denied telemetry clippy, documentation lint, and crate-root checks passed (`crates/telemetry/src/lib.rs:162`, `docs/design/architecture/08-crosscutting-concepts.md:55`, `reviewer-checks.log:101`, `reviewer-checks.log:119`). |
| T3 Runtime | PASS | Current roles retain their owner while serving; real metrics reach Prometheus, seeded teardown runs safely in madsim, and OTLP/Both shutdown errors remain observable without hanging (`crates/server/src/cli/s3_role.rs:132`, `crates/server/src/cli/dserver_role.rs:248`, `crates/server/src/custodian.rs:357`, `reviewer-dst.log:250`, `reviewer-otlp.log:146`, `reviewer-otlp.log:163`). |
| T4 Contribution | PASS | Merged history was queried for all four affected paths and changed-file lists were checked for all 28 returned closed/unmerged PRs; overlapping #336/#647 concern other behavior. The frozen three-pass review is clean; contribution-artifact audit is N/A until publish (`reviewer-prior-art.json:2`, `reviewer-prior-art.json:821`, `gate-logs/T4-batch-review.log:13`, `gate-logs/T4-contribution.log:10`). |
| T5 Judgment | PASS | Prior implementation concerns are addressed: release needs no new OS thread, the seeded test now checks the actual last owner and goes red on the base, and the public lifetime and two-thread OTLP shutdown contract are documented (`crates/dst/tests/custodian.rs:1450`, `crates/telemetry/src/lib.rs:88`, `docs/design/architecture/08-crosscutting-concepts.md:57`). |
| Validation — fitness-to-purpose | NEEDS-HUMAN | Accept the owner-lifetime contract for deployment and callers — retaining only a layer/dispatch now silently stops exports after the last telemetry handle drops; current roles retain handles, but operational acceptance of that behavior remains a human decision (`docs/design/architecture/08-crosscutting-concepts.md:57`, `crates/telemetry/src/lib.rs:198`). |

Source citations resolve against `$PDCA_TARGET`; bundle and reviewer-evidence citations resolve beside this report. The supplied target is usable: reverse-application checking matches `patch.diff`, both stashes were restored, and no patch source was edited. Builder notes were not read.

Independent evidence establishes both the deadlock repair and its ownership mechanism:

- `cargo test --offline --locked -p wyrd-telemetry --test meter_drop_under_dispatch_rebuild`: production reverted with the new test retained gives the intended five-second watchdog failure; restored production passes. The test additionally checks that the subscriber really dropped inside registration and that provider release completed (`crates/telemetry/tests/meter_drop_under_dispatch_rebuild.rs:264`, `crates/telemetry/tests/meter_drop_under_dispatch_rebuild.rs:280`).
- `RUSTFLAGS='--cfg madsim' MADSIM_TEST_NUM=50 MADSIM_TEST_SEED=1264 cargo test --offline --locked -p wyrd-dst --test custodian telemetry_provider_released_by_its_last_owner -- --exact --nocapture`: the campaign passes with the fix. Keeping this changed test while stashing only production fails at seed 1265 because a dispatch releases the provider; restoring production passes the sweep (`reviewer-dst-red-green.log:19`, `reviewer-dst-red-green.log:58`).
- Both telemetry unit tests, telemetry clippy with `-D warnings`, workspace formatting, docs lint, the statics scanner, and all three real repository guards exercised through `ci-dry-run` passed (`reviewer-checks.log:10`, `reviewer-checks.log:101`, `reviewer-checks.log:129`). The dry run's printed workspace build/test commands are not counted as executed.

The exporter-specific check exercised the previously unregistered failure path. The scratch probe uses the real patched telemetry library, performs three successful Prometheus releases, then runs the forced dispatch-drop scenario separately with OTLP and Both against a closed loopback port. Each process observes `PeriodicReader.ExportError` and `MeterProvider.Drop.ShutdownFailed`, verifies the forced dispatch drop, and exits successfully in under one second (`reviewer-otlp.log:130`). This verifies release and error visibility, not delivery to a live collector; the brief requires no external collector (`brief.md:136`). Earlier scratch-probe failures were compiler/feature-selection mistakes and an incorrect successful-shutdown assertion for an intentionally failing exporter; the corrected run is explicitly identified in the log. No production workaround was introduced for them.

The weak-reference fallback is not a capability probe concealing the deadlock: removing provider ownership from the layer removes the cause. The pinned layer obtains its meter during construction while the telemetry owner is borrowed; the normal dispatch-drop path does not upgrade the weak reference (`crates/telemetry/src/lib.rs:234`). SDK log filtering is unchanged. The architecture now explicitly requires keeping owners outside subscribers (`docs/design/architecture/08-crosscutting-concepts.md:59`).

Frozen gate evidence supports only the results it records:

- **C4-ci — PASS from frozen evidence:** the log includes formatting, compilation, tests, dependency checks and DST, ending with all checks passed (`gate-logs/C4-ci.log:6000`). The full instance-scoped wrapper was not independently rerun.
- **C4-verify — PASS:** the frozen log shows one real failing regression in the red leg and a green fixed leg; independently reproduced above (`gate-logs/C4-verify.log:40`).
- **C4-diff-cov — PASS from frozen evidence:** 7 of 8 instrumentable changed lines executed, 87.5%; 154 other changed lines were unscored. This is not a claim that 87.5% of all 162 changed lines executed (`gate-logs/C4-diff-cov.log:253`, `gate-logs/C4-diff-cov.log:267`).
- **T4-batch-review — PASS from frozen evidence:** all three review passes report no findings (`gate-logs/T4-batch-review.log:10`).
- **host-tikv — PASS from frozen evidence:** both requested feature compilation checks finish successfully; this is compilation evidence, not a live TiKV service test (`gate-logs/host-tikv.log:2`, `gate-logs/host-tikv.log:213`).
- **T4-contribution — N/A:** publication artifacts are absent by design; the substantive audit must rerun at publish (`gate-logs/T4-contribution.log:10`).
- **C5-mutants — pending:** explicitly scheduled for the settled round; no mutation result or captured log exists in this round, and no mutation evidence is credited (`check-gates.json:69`).

The path-based prior-art evidence is retained in `reviewer-prior-art.json`. It covers merged history for the telemetry implementation, new regression path, DST campaign, and architecture document, plus the complete returned closed/unmerged PR set. The only overlaps are #336's crash/reader DST additions and #647's segmented-map tests/documentation; neither supplies this provider-lifetime fix (`reviewer-prior-art.json:654`, `reviewer-prior-art.json:761`, `reviewer-prior-art.json:821`). No implementation iteration is requested.

<!-- pdca:leaf-complete -->

### Advisory — adversary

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

### Advisory — code-review

- No introduced correctness bugs found. Reviewed the weak provider bridge and caller lifetime contract (`crates/telemetry/src/lib.rs:166`, `crates/telemetry/src/lib.rs:238`), the forced dispatch-drop regression (`crates/telemetry/tests/meter_drop_under_dispatch_rebuild.rs:254`), and the DST assertion identifying the last telemetry owner as the releasing handle (`crates/dst/tests/custodian.rs:1449`).
- No actionable reuse, simplification, or efficiency findings. The provider upgrade occurs during layer construction (`crates/telemetry/src/lib.rs:170`, `crates/telemetry/src/lib.rs:239`); this diff adds no per-event upgrade or shutdown worker.

Validation used the frozen gate evidence; tests were not rerun. `gate-logs/C4-verify.log` records the forced-race test failing before the fix at its five-second watchdog and passing afterward. `gate-logs/C4-ci.log` records passing telemetry unit tests, the DST ownership campaign, and the complete CI gate. This is an advisory review, not an acceptance decision.

<!-- pdca:leaf-complete -->

### Advisory — security-review

Assets and boundaries: process-internal telemetry in the gateway (L1), D-server and custodian (L4) roles (§14.2); the audit/event-log asset (§14.1) was checked and remains unchanged. No trust boundary changes.

No security findings. No adverse security effect or weakened defence identified in this diff.

- `crates/telemetry/src/lib.rs:114`, `crates/telemetry/src/lib.rs:166`: provider ownership moves from dispatches to telemetry handles. The roles retain those handles while serving (`crates/server/src/cli/s3_role.rs:132`, `crates/server/src/cli/dserver_role.rs:248`, `crates/server/src/custodian.rs:357`). Audit logging remains independently composed at `crates/server/src/logging.rs:287`; the change does not weaken the audit asset or repudiation defence (§14.1, §14.4). No input-validation, admission, fencing, transport, tenant-isolation or dependency changes affect §14.5 mitigations.
- `crates/telemetry/tests/meter_drop_under_dispatch_rebuild.rs:265` checks the forced dispatcher-drop timing and `crates/telemetry/tests/meter_drop_under_dispatch_rebuild.rs:280` checks completed provider release; `crates/dst/tests/custodian.rs:1449` requires release by the last telemetry owner. Existing §14.6–§14.7 abuse-case assertions are unchanged. Frozen `gate-logs/C4-verify.log` records the regression failing before the fix and passing afterward; `gate-logs/C4-ci.log` records the seeded ownership test passing. The changed lifetime contract is documented at `docs/design/architecture/08-crosscutting-concepts.md:55`; no §14 threat-model update is needed.

Read-only review of the target and frozen gate evidence; no build or tests run.
<!-- pdca:leaf-complete -->

### Finding triage — shadow mode, does not route (docs/finding-triage.md)

**Would:** stop-for-human — 2 HUMAN finding\(s\).  
**Today's rule (auto-iterate, as `pdca flow` applies it) decides:** stop-for-human.  
**Success criterion met (model's view):** yes.

| Type | Prio | Finding | Where | Source |
|---|---|---|---|---|
| HUMAN | P1 | The production change to \`wyrd-telemetry\` departs from the tracker's explicit test-only remedy, and that departure still needs the human's approval. | brief.md:112 | reviewer C1 Spec \(NEEDS-HUMAN\); §6 open items \(C1 rows and the tracker-scope row\) |
| HUMAN | P2 | A layer or dispatch kept without a \`DurabilityTelemetry\` handle now silently exports nothing; only rustdoc and the architecture doc enforce the caller-lifetime contract. | crates/telemetry/src/lib.rs:198 | reviewer Validation \(NEEDS-HUMAN, concrete objection\); §6 deferred item \(lib.rs:151-154, :187-188\) |
| IMPL | P3 | The binding C4-verify test also goes green with the rejected pre-registration workaround, so it proves the deadlock is gone but not the ownership invariant. | crates/telemetry/tests/meter\_drop\_under\_dispatch\_rebuild.rs:254 | advisory adversary |
| IMPL | P3 | Nothing in the types stops a future Layer from capturing a \`DurabilityTelemetry\` clone, which would reintroduce the deadlock; only a documented convention prevents it. | crates/telemetry/src/lib.rs:105 | advisory adversary |

Proposed follow-up issues (IMPL P3):

* Assert SDK drop lines are already captured before arming the gate in meter\_drop\_under\_dispatch\_rebuild
* Consider a lint or guard against holding DurabilityTelemetry inside a tracing Layer

Notes: All gating gates pass. The reviewer and all three advisory reviewers found no implementation defect, and red→green was reproduced independently \(binding test red at the 5 s watchdog on base, green with the fix; DST 6b red→green\). Several §6 rows are stale and should be ticked rather than carried forward. Two refer to the v1/v2 release thread, its 1s/6s budgets and the bounded-wait re-entry; v3 has no thread or budget. One is the C4-verify 'unverifiable' row, which now passes with one real red test. One is the plan-review root-cause-boundary row, which the revised brief already absorbed. The tracker-scope row duplicates the C1 departure. The C5-mutants row reads 'pass', but its evidence warns that no mutants were viable, while the reviewer calls it pending and size-signal reports mutants\_found: 2. No mutation evidence should be credited until that harness output is checked.

## 6. NEEDS-HUMAN — items the human must clear before sign-off
- [x] C1 Spec — Approve the production telemetry change instead of the tracker's test-only remedy — the brief deliberately leaves that scope departure unsettled (`brief.md:112`); declining it requires Plan re-entry.
- [x] Validation — fitness-to-purpose — Accept the owner-lifetime contract for deployment and callers — retaining only a layer/dispatch now silently stops exports after the last telemetry handle drops; current roles retain handles, but operational acceptance of that behavior remains a human decision (`docs/design/architecture/08-crosscutting-concepts.md:57`, `crates/telemetry/src/lib.rs:198`).
- [x] **The root-cause boundary is narrower than the promised fix.** `brief.md:26–28` limits the hazard to “the first final drop of a meter provider in each process,” but `brief.md:97–99` itself acknowledges different OTLP/Both shutdown callsites, including failure paths. On the target, `crates/telemetry/src/lib.rs:92–109` conditionally wires different readers; the existing warm-up at `crates/server/tests/custodian_gc.rs:1274–1275` drops only a Prometheus provider. An earlier successful Prometheus drop therefore does not establish that every later shutdown path's callsites have registered. The Prometheus-only binding test (`brief.md:52`, `:96–99`) would accept moving that warm-up into the shared constructor without demonstrating the all-exporter invariant. Revise the causal claim to cover any still-unregistered shutdown callsite, and make the requested OTLP/Both review evidence explicitly establish safety for a first failure-path invocation after earlier successful drops, or add deterministic coverage of that case.
- [x] **The production scope overrides an explicit tracker constraint without supporting decision evidence.** `notes.json`'s Expected Behavior says “This is a test-only change”; its Production section says exposure is “limited to shutdown. Not checked.” The final maintainer correction (comment `7889238649`) ends “The recommended fix is unchanged.” In contrast, `brief.md:82–85` attributes a production-code decision to the Plan session, and `:93–96` permits losing OpenTelemetry log lines subject to sign-off. No superseding decision appears in the supplied tracker record. This changes deployed behavior as well as fixing tests: the target builds the same providers in `crates/server/src/cli/s3_role.rs:87`, `crates/server/src/cli/dserver_role.rs:223`, and `crates/server/src/cli/custodian_role.rs:194`. Cite the human decision authorizing that expansion, or explicitly leave the production scope and permitted diagnostic loss for human adjudication instead of treating the expansion as settled; retain the tracker’s test-only boundary if it is declined.
- [x] T5 Judgment — Approve the production-lifecycle departure from the tracker's test-only request—every provider gains a release thread, bounded 1s/6s waiting, possible completion after Drop returns, and a leak on thread-creation refusal (brief.md:112; crates/telemetry/src/lib.rs:218, crates/telemetry/src/lib.rs:299).
- [x] `crates/telemetry/tests/meter_drop_under_dispatch_rebuild.rs:143`. The `C4-verify` row in `check-gates.json` says `unverifiable`. That is the harness misreading the output: the red leg did fail.
- [x] `crates/telemetry/src/lib.rs:225`, `:243-246`, `:311`. The fix bounds the wait; it does not remove the re-entry. The brief's invariant says no final release "may re-enter tracing's dispatcher registry while that registry is locked". The release thread still does: it blocks on the read lock. The thread holding the lock is freed only because it gives up waiting once the budget runs out.
- [x] C1 Spec — Approve the production lifecycle change instead of the tracker's test-only remedy—this departure remains explicitly reserved for sign-off, despite the precise, falsifiable deadlock criterion (`brief.md:42`, `brief.md:112`).
- [x] `crates/telemetry/src/lib.rs:151-154`, `:187-188`: a layer or dispatch no longer keeps its provider alive, and only a doc comment enforces that. Failing case: `let m = DurabilityTelemetry::new(ExporterConfig::Otlp { endpoint })?.metrics_dispatch();`. On `origin/main` this was a working OTLP-push sink, because the dispatch owned the provider. On the patch the provider is released when the statement ends. Every metric later recorded through `m` lands in a shut-down pipeline, with no error and no warning: the rubric's "silent success". No caller in the tree does this today. Removing the footgun would mean changing APIs outside `wyrd-telemetry` (for example a dispatch type that bundles its handle, held beside the subscriber rather than inside it), which the brief puts out of scope. So the human should accept the documented trade-off or ask for a guard.

## 7. Proven / not proven
- Proven by which oracle: gates overall = pass (stub oracles).
- Unproven / needs manual run: anything flagged in §6.

## 8. Ready-to-ship attachments
- patch.diff
- tracker-comment.md     (ALWAYS, every tracker item)
- build-notes.md         (builder rationale — for the human, not the reviewer)

## 9. Check sign-off                     ← human completes Check here
- Disposition confirmed / overridden:
- Outcome: merged-wider
- Iteration delta (if iterating):
- By / date: Eduard Ralph / 2026-12-21

## 10. Act candidates (hints for the next Act review)
- Plan advisory: 2 finding(s); brief revised: yes (plan-advisory-*.md)
- (empty is the common case)
