**Would:** ready-for-accept — only follow-up issues remain.  
**Today's rule (auto-iterate, as `pdca flow` applies it) decides:** stop-for-human.  
**Success criterion met (model's view):** yes.

| Type | Prio | Finding | Where | Source |
|---|---|---|---|---|
| IMPL | P3 | The C5 mutation gate tested no mutants because \`cargo test\` failed or timed out on the unmutated baseline. | gate-logs/C5-mutants.log:12 | C5-mutants |
| IMPL | P3 | Nothing tests the rule that only \`malformed-placement\` ticks the counter: deleting the tick, or also ticking from \`emit\_malformed\_seen\`, leaves every test green. | crates/custodian/src/restore.rs:1808 | advisory-adversary |
| IMPL | P3 | The NEEDS-HUMAN paragraph and the runbook say a verdict on the same chunk comes from "another reference to it", which misleads when the same record was repaired between the two readings. | crates/server/src/cli/custodian\_role.rs:688 | advisory-adversary |

Proposed follow-up issues (IMPL P3):

* C5 mutants-in-diff: unmutated baseline fails/times out on wyrd workspace, no mutants tested
* Assert restore malformed-placement counter ticks only on attributed findings, not the first-read notice
* Clarify restore malformed-reference paragraph/runbook for a record repaired between the two readings

Notes: The two \[human\] items in §6 are the Plan-review findings. The brief's Plan-review response says both were addressed: the brief now has a chunk-only \`malformed-placement-seen\` notice plus attributed findings, and criterion \(5\) and the two shapes of criterion \(6\) cover the cases. The patch, reviewer and adversary confirm that behaviour, so the human should be able to tick both. Gating gates are green. C4-verify shows a genuine red→green \(7 assertion failures plus 1 control on base, 8/8 with the fix\). The reviewer's local CI failures, a missing advisory-db submodule and a blocked network, are snapshot limitations; the frozen C4-ci run passed. C4-verify's "8 test\(s\) ran red" summary counts tests run, not tests failed, which is cosmetic.
