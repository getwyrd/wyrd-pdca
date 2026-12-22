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
- C4 per-fix red->green: this patch's test red pre-fix, green post-fix: pass — run-verify.sh: PASS — red without the fix, green with it (2 test(s) ran red).
- C4 diff coverage: changed lines executed by the patch's tests: pass — diff coverage 87.5% — 7 of 8 instrumentable changed lines executed (floor 80%); 8 of 149 changed lines were instrumentab
- C5 surviving mutants on the bundle diff (cargo mutants --in-diff): pending — deferred to the settled round (rounds = "settled")

## 4. Conformance (Check — stack)
- T1 Structure: none — (no gate configured)
- T2 Shape: none — (no gate configured)
- T3 Runtime: none — (no gate configured)
- T4 batched multi-pass rubric review (3x codex, union, triaged): pass — review-branch: 0 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_1264/review-
- T4 contribution artifacts complete (user-impact opener + tracker id in both): deferred — pr-description.md not drafted yet — the substantive T4 audit of the contribution artifacts runs at publish
- T4 tikv feature compiles (crate + server selection arms): pass —     Finished `dev` profile [unoptimized + debuginfo] target(s) in 14.69s
- T5 Judgment: none — reviewer + human sign-off
- T5 judgment: → see §5.

## 5. Advisory review (artifact-only, decorrelated)
Reviewer ran without build-notes.md. Summary:

The #1264 fix prevents meter-provider teardown from deadlocking dispatcher registration: independent red→green passes, with a required architecture update and human scope/fitness decisions outstanding.

| Item | Verdict | Basis |
|------|---------|-------|
| C1 Spec | NEEDS-HUMAN | Approve the production lifecycle change instead of the tracker's test-only remedy—this departure remains explicitly reserved for sign-off, despite the precise, falsifiable deadlock criterion (`brief.md:42`, `brief.md:112`). |
| C2 Reproduction (red pre-fix) | PASS | With only the production fix stashed and the added test retained, the forced registration deadlocked at the expected stage and failed after 5.01 seconds (`reviewer-rerun.log:126`, `reviewer-rerun.log:134`). |
| C3 Change | PASS | Production changes stay at the shared telemetry seam; the added simulator campaign addresses the previous iteration's release-path failure without changing consumers (`crates/telemetry/src/lib.rs:103`, `crates/dst/tests/telemetry_release.rs:206`, `brief.md:170`). |
| C4 Verification (red→green) | PASS | Restoring the fix passes the regression and both unit tests; the independent 50-seed campaign also passes; complete CI is supported by frozen evidence, with the local target-copy caveat below (`reviewer-rerun.log:163`, `reviewer-rerun.log:170`, `reviewer-dst.log:338`, `gate-logs/C4-ci.log:6006`). |
| C5 Causal adequacy | PASS | Dispatch destruction cannot release the provider because the bridge has no owning reference; ownership is acquired only while constructing the layer with a live handle, so safety does not depend on preregistered shutdown callsites (`crates/telemetry/src/lib.rs:103`, `crates/telemetry/src/lib.rs:159`, `crates/telemetry/src/lib.rs:223`, `crates/telemetry/src/lib.rs:311`). |
| T1 Structure | PASS | The ownership rule is centralized for all exporters and both dispatch shapes, with no dependency, feature, or shared-global addition and no new release worker requiring a separate lifecycle (`crates/telemetry/src/lib.rs:135`, `crates/telemetry/src/lib.rs:189`, `patch.diff:217`). |
| T2 Shape | PASS | The regression verifies the forced drop location and bounds a stuck child; both new crate roots forbid unsafe code, and simulator coverage uses the established campaign macro (`crates/telemetry/tests/meter_drop_under_dispatch_rebuild.rs:26`, `crates/telemetry/tests/meter_drop_under_dispatch_rebuild.rs:89`, `crates/telemetry/tests/meter_drop_under_dispatch_rebuild.rs:265`, `crates/dst/tests/telemetry_release.rs:35`, `crates/dst/tests/telemetry_release.rs:206`). |
| T3 Runtime | PASS | Simulator teardown passes 50 seeds; supplemental real OTLP and Both shutdowns emit the first export failure after earlier successful drops and return in under one second while both dispatch shapes remain alive (`reviewer-dst.log:90`, `reviewer-dst.log:338`, `reviewer-otlp.log:225`, `reviewer-otlp.log:256`). |
| T4 Contribution | PASS | Merged history was queried by all three affected paths, and changed-file lists for all 28 returned closed/unmerged PRs contain no overlap; the frozen multi-pass review is clean, while contribution-artifact auditing is N/A until publish (`reviewer-prior-art.log:2`, `reviewer-prior-art.log:21`, `gate-logs/T4-batch-review.log:10`, `gate-logs/T4-contribution.log:10`). |
| T5 Judgment | NEEDS-HUMAN [impl] | Update the living architecture for the changed public metrics lifetime contract—retaining a dispatch alone now stops exports after the last telemetry handle drops, and the mandatory documentation update is absent (`crates/telemetry/src/lib.rs:151`, `AGENTS.md:169`, `docs/design/architecture/08-crosscutting-concepts.md:45`). |
| Validation — fitness-to-purpose | NEEDS-HUMAN | Accept the operational lifetime policy—callers must retain a telemetry handle until metrics are no longer needed, and its final drop synchronously shuts down readers; automated deadlock evidence cannot decide whether this contract suits intended integrations (`crates/telemetry/src/lib.rs:83`, `crates/telemetry/src/lib.rs:151`). |

Source citations are relative to `$PDCA_TARGET`; brief, patch, and evidence-log citations are relative to this review directory. The judged source was restored after the red leg; no implementation edits were made.

**One builder-fixable finding: document the new ownership contract.** The public `metrics_layer()` return type and lifetime semantics change at `crates/telemetry/src/lib.rs:155`; `metrics_dispatch()` inherits the same requirement at `crates/telemetry/src/lib.rs:187`. Previously a dispatch kept its provider alive; now a dispatch that outlives every `DurabilityTelemetry` handle exports nothing. Rustdoc describes this, but the patch changes only the telemetry implementation and two test files. `AGENTS.md:169` requires the living architecture to accompany an API change. Add the owner, shutdown timing, and caller-lifetime requirement to the observability section at `docs/design/architecture/08-crosscutting-concepts.md:45`. This is a documentation repair, not a request to change the ownership solution.

**The evidence supports the causal fix and resolves the previous simulator defect.** The provider's final release is now ordinary handle destruction, outside dispatch ownership. The forced rebuild test independently failed before the production change and passed afterward; the unit test additionally proves that the last telemetry handle releases the provider while two dispatches remain alive (`crates/telemetry/src/lib.rs:311`). The `Weak::upgrade` fallback does not conceal an eager capability failure: the change removes the owning reference responsible for the original teardown, so the symptom-guard trigger does not apply.

The 50-seed simulator campaign passed independently. Its frozen pre-fix run also passes (`gate-logs/C4-verify.log:24`): it checks simulator-safe release, not the original deadlock. Consequently, the gate's final “2 test(s) ran red” wording must not be interpreted as two failing tests; only the forced registration regression failed. The standalone OTLP/Both checks used the actual SDK, Tokio, and tonic exporter against a closed loopback port. Each observed `PeriodicReader.ExportError` and `MeterProvider.Drop.ShutdownFailed`, then verified that dropping the remaining dispatches caused no second provider release (`reviewer-otlp.log:219`, `reviewer-otlp.log:250`). These supplement the Prometheus forced-interleaving test; they do not claim to force that interleaving independently for OTLP. Existing S3 and d-server roles explicitly retain the owner until serving finishes (`crates/server/src/cli/s3_role.rs:132`, `crates/server/src/cli/dserver_role.rs:248`); `CustodianService` owns it beside its dispatch (`crates/server/src/custodian.rs:356`).

**The local full-CI limitation belongs to the disposable target, not this patch.** Its Git index omits `.github/advisory-db`, so the unchanged index assertion fails and the dependency audit cannot obtain its pin (`reviewer-ci.log:4735`, `reviewer-ci.log:4754`, `xtask/tests/advisory_db.rs:66`). The frozen original-worktree evidence shows the exact RustSec pin fetched and all three dependency-wall invocations succeeding (`gate-logs/C4-ci.log:5280`, `gate-logs/C4-ci.log:5304`, `gate-logs/C4-ci.log:5323`, `gate-logs/C4-ci.log:5326`). The local run completed with exactly those two reported failures; the full simulator suite, including this campaign, passed (`reviewer-ci.log:5175`, `reviewer-ci.log:5194`). This does not establish a C4 patch defect, nor is the local full run being represented as green.

| Gate evidence | Verdict | Basis |
|---------------|---------|-------|
| C4-ci | PASS | Frozen original-worktree CI reaches “all checks passed”; independent formatting, telemetry clippy/tests, seeded release coverage, conformance, statics, and repository guards pass, subject to the target-copy audit caveat (`gate-logs/C4-ci.log:6006`, `reviewer-rerun.log:3`, `reviewer-dst.log:89`, `reviewer-ci.log:4755`). |
| C4-verify | PASS | Actual pre-fix watchdog failure and post-fix success agree with the independent rerun; the DST test is green on both sides (`gate-logs/C4-verify.log:16`, `gate-logs/C4-verify.log:26`, `gate-logs/C4-verify.log:41`, `reviewer-rerun.log:170`). |
| C4-diff-cov | PASS | Frozen coverage records 7/8 instrumentable changed lines, 87.5%; the unexecuted integration-test branch is the expired weak-handle fallback, separately exercised by the passing unit test (`gate-logs/C4-diff-cov.log:111`, `reviewer-rerun.log:160`). |
| C5-mutants | N/A | Scheduled for the settled round and still pending; no mutation result is claimed for this round (`check-gates.json:69`). |
| T4-batch-review | PASS | Frozen evidence records three clean review passes and zero blocking findings (`gate-logs/T4-batch-review.log:10`). |
| T4-contribution | N/A | The PR description is absent by design; the substantive artifact audit must rerun at publish (`gate-logs/T4-contribution.log:10`). |
| host-tikv | PASS | Frozen output records real feature-enabled clippy compilation through both the metadata backend and server; this review did not independently repeat that optional feature build (`gate-logs/host-tikv.log:2`, `gate-logs/host-tikv.log:213`). |

<!-- pdca:leaf-complete -->

### Advisory — adversary

# Adversarial review — issue 1264 / meter-provider-drop-tracing-deadlock

Verdict: **I could not refute the fix.** The deadlock mechanism is closed for every
`ExporterConfig` and every dispatch shape I could build. I re-ran the evidence myself in a
scratch clone of the target, with patch.diff applied on `0e98d75`. Three residual findings
follow: two small `[impl]` items and one API trade-off for the human.

## Attempts that failed to refute

- **The red→green evidence holds.** On the base with only the test kept, `crates/telemetry/tests/meter_drop_under_dispatch_rebuild.rs` failed 2 of 2 runs. Each time the watchdog fired at 5.0 s at stage `STAGE_LAST_HANDLE_DROPPED` ("released under the dispatcher lock and deadlocked"). On the patch it passed 3 of 3 runs in about 0.02 s, and the two new unit tests passed. The test runs the production path. It uses the real `DurabilityTelemetry::metrics_layer()`, not a copy, and it asserts the race really was forced: the subscriber that held the bridge was dropped by the registering thread from inside `Dispatch::new` (`meter_drop_under_dispatch_rebuild.rs:254`, `:266`). It cannot pass for the wrong reasons I tried:
  - A leak-based fix fails it, because the drop lines must arrive (`:281`).
  - A fix where the drop calls `shutdown()` explicitly fails it, because the dispatch's later drop would fire the never-registered `MeterProvider.Drop.AlreadyShutdown` under the lock.
  - The rejected per-binary callsite pre-registration would pass this test. That gap is covered by the unit test `only_the_last_telemetry_handle_releases_the_provider` (`crates/telemetry/src/lib.rs:290-327`), which fails on the base's ownership model.
- **OTLP / Both, including a first-ever failure-path event.** I wrote a variant of the forced race in the scratch clone only, using `ExporterConfig::Both { otlp_endpoint: "http://127.0.0.1:9" }` built on a tokio runtime.
  - On the base it **deadlocked**: the watchdog fired at 25 s, at the same stage.
  - On the patch it **passed in 0.9 s**. The release fired never-before-seen failure callsites (`PeriodicReader.ExportError`, `MeterProvider.Drop.ShutdownFailed`), all outside the lock.
  - Then the residual under-lock drop ran: the layer's `SdkMeter` → `Arc<Pipelines>` → `PeriodicReaderInner` and the exporter. It logged nothing. The tonic client was already taken by the exporter's shutdown (`opentelemetry-otlp-0.33.1/src/exporter/tonic/metrics.rs:127-131`). The only `Drop` impls in `opentelemetry_sdk` that log are `SdkMeterProviderInner` and the worker-thread guard, which logs only on a panic. `Pipelines`, the readers, `opentelemetry-prometheus` and `tracing-opentelemetry` have none.
  - This confirms from mechanism, not from a pre-registered callsite, that the invariant holds for the failure path.
- **A temporary `Arc` from `WeakMeterProvider::meter_with_scope` becoming the last owner** (`crates/telemetry/src/lib.rs:227-231`). The only caller is `MetricsLayer::new` (`tracing-opentelemetry-0.34.0/src/metrics.rs:387`), and it runs while `metrics_layer(&self)` holds a strong handle. The tuple field is private, so no outside code can build one. Not reachable.
- **The last `DurabilityTelemetry` dropped from inside `tracing`.** No `Layer` or `Subscriber` in the tree owns a `DurabilityTelemetry` or a `CustodianService`. I checked every `impl … Layer` site. `CustodianService`'s dispatch clones never escape into spawned tasks (`crates/server/src/custodian.rs:441`, `:480`). Every construction site holds its handle beside its dispatch (`cli/s3_role.rs:87-132`, `cli/dserver_role.rs:223-248`, `custodian.rs:356-402`, and the test binaries). `tracing-core`'s other under-lock temporary drop, `register_dispatch`'s `retain(upgrade)`, is covered by the same ownership argument.

## Findings

- NEEDS-HUMAN [impl] — `crates/telemetry/src/lib.rs:83-86`: the new doc comment says the release "sends the final OTLP export and logs the SDK's drop lines, all on the dropping thread, before the drop returns". That is wrong for OTLP and Both. The final export, the exporter shutdown and their log lines run on the `OpenTelemetry.Metrics.PeriodicReader` thread (`opentelemetry_sdk-0.33.1/src/metrics/periodic_reader.rs:179-181`, `:256-268`). The dropping thread waits at most 5 s (`periodic_reader.rs:483`, `:491-492`), so the drop can return with `ShutdownFailed` while the export is still in flight. My OTLP variant saw the `PeriodReader*` and `PeriodicReader.ExportError` lines only through the global subscriber. A thread-scoped capture like the unit tests' `sdk_events_during` would miss them. The fix is still safe, because that thread never holds the registry lock. But this comment is where a later reader checks the mechanism the brief requires for OTLP, so it should state it correctly.
- NEEDS-HUMAN [impl] — `crates/dst/tests/telemetry_release.rs:156-195`: the seeded campaign records whether each drop came from a `DurabilityTelemetry` and whether it was the last one (`:156`). It uses those values only to word the failure message (`:185`). It asserts only that exactly one drop released (`:179`) and that both drop lines appeared (`:190`). **That property also holds on `origin/main`.** `gate-logs/C4-verify.log` shows `telemetry_release` at `1 passed` in the RED leg. So check-gates.json's C4-verify summary "2 test(s) ran red" is wrong: only the forced-race test ran red, and the reviewer should not count the DST campaign as red→green evidence. Fix: assert `(release.telemetry, release.last_handle) == (true, true)`. That is cheap and exact under madsim, where tasks run one at a time. The seeded campaign would then pin the ownership move itself, and the base would fail it for every seed where a dispatch drops last.
- NEEDS-HUMAN [human] — `crates/telemetry/src/lib.rs:151-154`, `:187-188`: a layer or dispatch no longer keeps its provider alive, and only a doc comment enforces that. Failing case: `let m = DurabilityTelemetry::new(ExporterConfig::Otlp { endpoint })?.metrics_dispatch();`. On `origin/main` this was a working OTLP-push sink, because the dispatch owned the provider. On the patch the provider is released when the statement ends. Every metric later recorded through `m` lands in a shut-down pipeline, with no error and no warning: the rubric's "silent success". No caller in the tree does this today. Removing the footgun would mean changing APIs outside `wyrd-telemetry` (for example a dispatch type that bundles its handle, held beside the subscriber rather than inside it), which the brief puts out of scope. So the human should accept the documented trade-off or ask for a guard.

<!-- pdca:leaf-complete -->

### Advisory — code-review

- NEEDS-HUMAN [impl] — `crates/telemetry/src/lib.rs:155`: The public `metrics_layer()` API now returns `WeakMeterProvider`, and layers/dispatches no longer keep the provider alive; callers must retain a `DurabilityTelemetry` handle or exports stop. Rustdoc explains this changed contract, but the diff updates no living architecture document, contrary to the rubric's **Docs currency** requirement. Add the ownership, shutdown, and caller-lifetime contract to the observability section at `docs/design/architecture/08-crosscutting-concepts.md:45`.

No introduced correctness bugs or actionable reuse/simplification/efficiency findings identified. Reviewed the target source and frozen gate evidence; no builds were rerun. The recorded CI, forced-race red→green check, ownership unit tests, and seeded simulator campaign passed.

<!-- pdca:leaf-complete -->

### Advisory — security-review

Assets/boundaries touched: telemetry availability within the gateway (L1), D-server and custodian (L4) processes (§14.2–§14.4); no trust boundary is added or widened.

No security findings. No adverse security effect identified against the target's threat model and SECURITY.md.

- `crates/telemetry/src/lib.rs:155`: the metrics bridge now holds a weak provider reference. The roles retain the owning handle while serving (`crates/server/src/cli/s3_role.rs:132`, `crates/server/src/cli/dserver_role.rs:248`, `crates/server/src/custodian.rs:357`). Audit logging remains a separate layer (`crates/server/src/logging.rs:293`), preserving the §14.1 audit/event-log asset and §14.4 repudiation defence (ADR-0011/0012). The diff introduces no untrusted-input path, credential disclosure, admission bypass, dependency or workflow change affecting §14.5 mitigations.
- `crates/telemetry/tests/meter_drop_under_dispatch_rebuild.rs:265` checks the forced dispatch-drop timing, and `:280` checks completed provider release; `crates/dst/tests/telemetry_release.rs:178` checks exactly one release under seeded simulation. No §14.6–§14.7 abuse-case assertion is removed or weakened. Frozen `gate-logs/C4-verify.log` records the deadlock regression failing pre-fix at its five-second watchdog and passing post-fix, plus the simulator test passing with `--cfg madsim` and 50 seeds.

Read-only review; no builds or tests were run. No threat-model wording update is required by this diff.
<!-- pdca:leaf-complete -->

### Finding triage — shadow mode, does not route (docs/finding-triage.md)

**Would:** rebuild — 2 IMPL P0-P2 finding\(s\); 2 HUMAN finding\(s\) held for the handover.  
**Today's rule (auto-iterate, as `pdca flow` applies it) decides:** rebuild.  
**Success criterion met (model's view):** yes.

| Type | Prio | Finding | Where | Source |
|---|---|---|---|---|
| HUMAN | P1 | The human must approve or decline the brief's departure from the tracker's 'test-only' remedy, since this patch changes production lifecycle code in wyrd-telemetry. | brief.md:112 | reviewer C1 Spec \(also the plan-review scope finding and the deferred T5 departure item\) |
| IMPL | P2 | The public metrics\_layer\(\)/metrics\_dispatch\(\) lifetime contract changed \(a dispatch no longer keeps the provider alive\), but the living architecture observability section was not updated. | docs/design/architecture/08-crosscutting-concepts.md:45 | reviewer T5 Judgment; advisory code-review |
| IMPL | P2 | The new doc comment, and the matching build-notes claim, say the OTLP/Both release, final export and drop log lines all run on the dropping thread before drop returns, which is false. | crates/telemetry/src/lib.rs:83-86 | advisory adversary |
| HUMAN | P2 | A layer or dispatch that outlives every DurabilityTelemetry handle now silently records into a shut-down pipeline, for example \`DurabilityTelemetry::new\(..\)?.metrics\_dispatch\(\)\` used as a temporary. | crates/telemetry/src/lib.rs:151-154 | advisory adversary; reviewer Validation row \(operational lifetime policy\) |
| IMPL | P3 | The seeded DST campaign records which handle released the provider but never asserts it, so it passes on origin/main and is not red→green evidence. | crates/dst/tests/telemetry\_release.rs:156-195 | advisory adversary |

Proposed follow-up issues (IMPL P3):

* Pin provider ownership in the telemetry\_release DST campaign without masking C4-verify's binding red leg

Notes: The forced-race regression is independently red on base \(watchdog at 5 s\) and green on the patch, and C4-ci, T4 and host-tikv pass. The reviewer also confirmed that OTLP/Both first-failure-after-successful-drops is safe from the mechanism. C4-verify's summary '2 test\(s\) ran red' overstates the evidence: only the binding test ran red, and the DST campaign is green on both sides. Several §6 items are stale and are not listed as findings: \(1\) the plan-review 'root-cause boundary' item, already addressed by the revised brief and the C5 PASS; \(2\) the deferred v1 items about C4-verify 'unverifiable' and the bounded-wait re-entry, resolved because this iteration spawns no thread and C4-verify now passes; \(3\) the deferred v1 departure item describing release threads and 1s/6s budgets, folded into the departure finding since that mechanism no longer exists. The human may want to tick these off explicitly. The T4 prior-art check of exhaustive closed-PR changed files was done by the reviewer \(28 PRs, no overlap\).

## 6. NEEDS-HUMAN — items the human must clear before sign-off
- [ ] C1 Spec — Approve the production lifecycle change instead of the tracker's test-only remedy—this departure remains explicitly reserved for sign-off, despite the precise, falsifiable deadlock criterion (`brief.md:42`, `brief.md:112`).
- [ ] T5 Judgment — Update the living architecture for the changed public metrics lifetime contract—retaining a dispatch alone now stops exports after the last telemetry handle drops, and the mandatory documentation update is absent (`crates/telemetry/src/lib.rs:151`, `AGENTS.md:169`, `docs/design/architecture/08-crosscutting-concepts.md:45`).
- [ ] Validation — fitness-to-purpose — Accept the operational lifetime policy—callers must retain a telemetry handle until metrics are no longer needed, and its final drop synchronously shuts down readers; automated deadlock evidence cannot decide whether this contract suits intended integrations (`crates/telemetry/src/lib.rs:83`, `crates/telemetry/src/lib.rs:151`).
- [ ] `crates/telemetry/src/lib.rs:83-86`: the new doc comment says the release "sends the final OTLP export and logs the SDK's drop lines, all on the dropping thread, before the drop returns". That is wrong for OTLP and Both. The final export, the exporter shutdown and their log lines run on the `OpenTelemetry.Metrics.PeriodicReader` thread (`opentelemetry_sdk-0.33.1/src/metrics/periodic_reader.rs:179-181`, `:256-268`). The dropping thread waits at most 5 s (`periodic_reader.rs:483`, `:491-492`), so the drop can return with `ShutdownFailed` while the export is still in flight. My OTLP variant saw the `PeriodReader*` and `PeriodicReader.ExportError` lines only through the global subscriber. A thread-scoped capture like the unit tests' `sdk_events_during` would miss them. The fix is still safe, because that thread never holds the registry lock. But this comment is where a later reader checks the mechanism the brief requires for OTLP, so it should state it correctly.
- [ ] `crates/dst/tests/telemetry_release.rs:156-195`: the seeded campaign records whether each drop came from a `DurabilityTelemetry` and whether it was the last one (`:156`). It uses those values only to word the failure message (`:185`). It asserts only that exactly one drop released (`:179`) and that both drop lines appeared (`:190`). **That property also holds on `origin/main`.** `gate-logs/C4-verify.log` shows `telemetry_release` at `1 passed` in the RED leg. So check-gates.json's C4-verify summary "2 test(s) ran red" is wrong: only the forced-race test ran red, and the reviewer should not count the DST campaign as red→green evidence. Fix: assert `(release.telemetry, release.last_handle) == (true, true)`. That is cheap and exact under madsim, where tasks run one at a time. The seeded campaign would then pin the ownership move itself, and the base would fail it for every seed where a dispatch drops last.
- [ ] `crates/telemetry/src/lib.rs:151-154`, `:187-188`: a layer or dispatch no longer keeps its provider alive, and only a doc comment enforces that. Failing case: `let m = DurabilityTelemetry::new(ExporterConfig::Otlp { endpoint })?.metrics_dispatch();`. On `origin/main` this was a working OTLP-push sink, because the dispatch owned the provider. On the patch the provider is released when the statement ends. Every metric later recorded through `m` lands in a shut-down pipeline, with no error and no warning: the rubric's "silent success". No caller in the tree does this today. Removing the footgun would mean changing APIs outside `wyrd-telemetry` (for example a dispatch type that bundles its handle, held beside the subscriber rather than inside it), which the brief puts out of scope. So the human should accept the documented trade-off or ask for a guard.
- [ ] `crates/telemetry/src/lib.rs:155`: The public `metrics_layer()` API now returns `WeakMeterProvider`, and layers/dispatches no longer keep the provider alive; callers must retain a `DurabilityTelemetry` handle or exports stop. Rustdoc explains this changed contract, but the diff updates no living architecture document, contrary to the rubric's **Docs currency** requirement. Add the ownership, shutdown, and caller-lifetime contract to the observability section at `docs/design/architecture/08-crosscutting-concepts.md:45`.
- [ ] C5 surviving mutants on the bundle diff (cargo mutants --in-diff) NEVER RAN — deferred to the settled round, which did not run on this patch; `pdca run <id>` runs it
- [ ] **The root-cause boundary is narrower than the promised fix.** `brief.md:26–28` limits the hazard to “the first final drop of a meter provider in each process,” but `brief.md:97–99` itself acknowledges different OTLP/Both shutdown callsites, including failure paths. On the target, `crates/telemetry/src/lib.rs:92–109` conditionally wires different readers; the existing warm-up at `crates/server/tests/custodian_gc.rs:1274–1275` drops only a Prometheus provider. An earlier successful Prometheus drop therefore does not establish that every later shutdown path's callsites have registered. The Prometheus-only binding test (`brief.md:52`, `:96–99`) would accept moving that warm-up into the shared constructor without demonstrating the all-exporter invariant. Revise the causal claim to cover any still-unregistered shutdown callsite, and make the requested OTLP/Both review evidence explicitly establish safety for a first failure-path invocation after earlier successful drops, or add deterministic coverage of that case.
- [ ] **The production scope overrides an explicit tracker constraint without supporting decision evidence.** `notes.json`'s Expected Behavior says “This is a test-only change”; its Production section says exposure is “limited to shutdown. Not checked.” The final maintainer correction (comment `7889238649`) ends “The recommended fix is unchanged.” In contrast, `brief.md:82–85` attributes a production-code decision to the Plan session, and `:93–96` permits losing OpenTelemetry log lines subject to sign-off. No superseding decision appears in the supplied tracker record. This changes deployed behavior as well as fixing tests: the target builds the same providers in `crates/server/src/cli/s3_role.rs:87`, `crates/server/src/cli/dserver_role.rs:223`, and `crates/server/src/cli/custodian_role.rs:194`. Cite the human decision authorizing that expansion, or explicitly leave the production scope and permitted diagnostic loss for human adjudication instead of treating the expansion as settled; retain the tracker’s test-only boundary if it is declined.
- [ ] T5 Judgment — Approve the production-lifecycle departure from the tracker's test-only request—every provider gains a release thread, bounded 1s/6s waiting, possible completion after Drop returns, and a leak on thread-creation refusal (brief.md:112; crates/telemetry/src/lib.rs:218, crates/telemetry/src/lib.rs:299).
- [ ] `crates/telemetry/tests/meter_drop_under_dispatch_rebuild.rs:143`. The `C4-verify` row in `check-gates.json` says `unverifiable`. That is the harness misreading the output: the red leg did fail.
- [ ] `crates/telemetry/src/lib.rs:225`, `:243-246`, `:311`. The fix bounds the wait; it does not remove the re-entry. The brief's invariant says no final release "may re-enter tracing's dispatcher registry while that registry is locked". The release thread still does: it blocks on the read lock. The thread holding the lock is freed only because it gives up waiting once the budget runs out.

## 7. Proven / not proven
- Proven by which oracle: gates overall = pass (stub oracles).
- Unproven / needs manual run: anything flagged in §6.

## 8. Ready-to-ship attachments
- patch.diff
- tracker-comment.md     (ALWAYS, every tracker item)
- build-notes.md         (builder rationale — for the human, not the reviewer)

## 9. Check sign-off                     ← human completes Check here
- Disposition confirmed / overridden:
- Outcome: iterated-to-Do
- Iteration delta (if iterating): Auto-iterate (round 2): rebuilding for the implementation-level findings — T5 Judgment — Update the living architecture for the changed public metrics lifetime contract—retaining a dispatch alone now stops exports after the last telemetry handle drops, and the mandatory documentation update is absent (`crates/telemetry/src/lib.rs:151`, `AGENTS.md:169`, `docs/design/architecture/08-crosscutting-concepts.md:45`).; `crates/telemetry/src/lib.rs:83-86`: the new doc comment says the release "sends the final OTLP export and logs the SDK's drop lines, all on the dropping thread, before the drop returns". That is wrong for OTLP and Both. The final export, the exporter shutdown and their log lines run on the `OpenTelemetry.Metrics.PeriodicReader` thread (`opentelemetry_sdk-0.33.1/src/metrics/periodic_reader.rs:179-181`, `:256-268`). The dropping thread waits at most 5 s (`periodic_reader.rs:483`, `:491-492`), so the drop can return with `ShutdownFailed` while the export is still in flight. My OTLP variant saw the `PeriodReader*` and `PeriodicReader.ExportError` lines only through the global subscriber. A thread-scoped capture like the unit tests' `sdk_events_during` would miss them. The fix is still safe, because that thread never holds the registry lock. But this comment is where a later reader checks the mechanism the brief requires for OTLP, so it should state it correctly.; `crates/dst/tests/telemetry_release.rs:156-195`: the seeded campaign records whether each drop came from a `DurabilityTelemetry` and whether it was the last one (`:156`). It uses those values only to word the failure message (`:185`). It asserts only that exactly one drop released (`:179`) and that both drop lines appeared (`:190`). **That property also holds on `origin/main`.** `gate-logs/C4-verify.log` shows `telemetry_release` at `1 passed` in the RED leg. So check-gates.json's C4-verify summary "2 test(s) ran red" is wrong: only the forced-race test ran red, and the reviewer should not count the DST campaign as red→green evidence. Fix: assert `(release.telemetry, release.last_handle) == (true, true)`. That is cheap and exact under madsim, where tasks run one at a time. The seeded campaign would then pin the ownership move itself, and the base would fail it for every seed where a dispatch drops last.; `crates/telemetry/src/lib.rs:155`: The public `metrics_layer()` API now returns `WeakMeterProvider`, and layers/dispatches no longer keep the provider alive; callers must retain a `DurabilityTelemetry` handle or exports stop. Rustdoc explains this changed contract, but the diff updates no living architecture document, contrary to the rubric's **Docs currency** requirement. Add the ownership, shutdown, and caller-lifetime contract to the observability section at `docs/design/architecture/08-crosscutting-concepts.md:45`.. Deferred, not addressed here: 4 finding(s) that need human judgment, held in deferred-findings.json for the human at handover — not build work
- By / date: auto-iterate / 2026-12-21

## 10. Act candidates (hints for the next Act review)
- Plan advisory: 2 finding(s); brief revised: yes (plan-advisory-*.md)
- (empty is the common case)
