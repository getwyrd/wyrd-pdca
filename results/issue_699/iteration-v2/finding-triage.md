**Would:** ready-for-accept — only follow-up issues remain.  
**Today's rule (auto-iterate, as `pdca flow` applies it) decides:** rebuild.  
**Success criterion met (model's view):** yes.

| Type | Prio | Finding | Where | Source |
|---|---|---|---|---|
| IMPL | P3 | The property header says the two P3 mutations fail because the move requires a root the store no longer holds, but no such commit is ever sent. | crates/dst/tests/custodian.rs:7859-7862 | check-advisory-adversary |
| IMPL | P3 | The C4 diff-coverage gate is unverifiable because no changed line carries an lcov record. | crates/custodian/src/backfill.rs:119 | C4-diff-cov |

Proposed follow-up issues (IMPL P3):

* Correct the property 27 header: P3 mutations fail because the old version lacks the chunk at the planned offset
* Have run-diff-cov.sh report N/A instead of unverifiable for comment-only production diffs

Notes: Two §6 rows carried from earlier rounds look superseded, and the human can tick them with evidence. \(1\) The 'concurrency-coverage requirement unanswered' row targeted the earlier close-only brief; this brief now adds the seeded property, which the patch delivers. \(2\) The deferred C5 row asked for P3 mutant reds with seeds; the builder, the reviewer and the adversary each reproduced them independently \(repair seed 6/1, drain seed 1, at :8386\), plus the resolver mixed-version mutant. The reviewer's NEEDS-HUMAN validation row only restates the brief's own sign-off note: accepting adopts the rule for all passes and closes #699. Worth a look from the builder's notes: after 'move first', a repair can leave the new version a fragment short with nothing queued; this is a fixture artifact the builder did not check against real writers. Two '#682' deferral comments in reconstruction.rs and rebalance.rs were left out of scope. The committed regression seeds do not cover a restarted repair, but the reach leg does on every seed. The reviewer's independent full CI failed only because the snapshot omitted the advisory-db submodule; the frozen C4-ci is green.
