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
