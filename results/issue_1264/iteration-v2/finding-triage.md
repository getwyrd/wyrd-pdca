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
