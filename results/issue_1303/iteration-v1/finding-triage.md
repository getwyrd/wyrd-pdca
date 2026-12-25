**Would:** rebuild — 1 IMPL P0-P2 finding\(s\).  
**Today's rule (auto-iterate, as `pdca flow` applies it) decides:** rebuild.  
**Success criterion met (model's view):** yes.

| Type | Prio | Finding | Where | Source |
|---|---|---|---|---|
| IMPL | P2 | No test puts two unreadable drain records in one pass, so a regression that names and holds only the first one still passes all seven new tests. | crates/custodian/tests/unreadable\_drain\_record.rs:318 | advisory adversary |
| IMPL | P3 | The deployed custodian never runs rebalance: all three server reconcile\_pass calls pass None for it, so the new report-and-hold behaviour does not yet reach an operator. | crates/server/src/custodian.rs:547-556 | advisory adversary |

Proposed follow-up issues (IMPL P3):

* Wire rebalance into the deployed custodian's reconcile\_pass \(server passes None today\)

Notes: All gating gates pass. Red→green holds for 7 tests, and the independent reviewer, the code review and the security review all found no defects. The §6 \[human\] item about two keys naming one server is stale: it was the plan-review finding, and the brief now settles it in Decision 1 \(the readable row wins\) and case \(f\), which the patch implements and tests. I left it out as an open finding. Because the deployed server never calls rebalance, the PR's user-impact opener should describe this as a fix to the reconciliation loop and not promise operators a visible alert. The new 06-runtime-view.md:45 sentence \('named to the operator on the audit seam each pass'\) should be read the same way. The refused-value leg uses only a test wrapper until #1282, as the brief planned. C5 mutants is pending and the contribution check is deferred to publish.
