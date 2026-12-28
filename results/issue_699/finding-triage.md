**Would:** ready-for-accept — only follow-up issues remain.  
**Today's rule (auto-iterate, as `pdca flow` applies it) decides:** stop-for-human.  
**Success criterion met (model's view):** yes.

| Type | Prio | Finding | Where | Source |
|---|---|---|---|---|
| IMPL | P3 | Two production comments still defer the seeded property for the repoint/supersede move to #682, which this patch's property 27 now partly supplies, so they go stale on merge. | crates/custodian/src/reconstruction.rs:1379-1381 | check-advisory-adversary |
| IMPL | P3 | The C4 diff-coverage gate could not run: no changed line carries an lcov record, so diff coverage was not measured. | — | C4-diff-cov |

Proposed follow-up issues (IMPL P3):

* Update stale 'deferred: #682' comments in reconstruction.rs:1379 and rebalance.rs:725 to cite DST property 27
* Make C4-diff-cov report N/A instead of unverifiable when the only production changes are comments

Notes: Gating gates are green: C4-ci, T4 batch review with three clean passes, and the TiKV build. Two §6 rows carried from earlier rounds now look answered by this patch, but the human still has to tick them. \(1\) The 'concurrency-coverage requirement unanswered' row was raised against the close-only brief, and property 27 is now exactly the seeded Tier-0 coverage it asked for. \(2\) The C5 row deferred in an earlier round asked for P3 mutant evidence. The reviewer and the adversary each reproduced both mutations red against a non-stale target, with seeds and assertion output, and the reviewer recorded no stale-target caveat. C5-mutants found no viable mutant, which is expected because the diff has no executable production code. C4-verify is green-only by design. Sign-off also accepts the rule for all passes, including read-only passes and backfill, as the brief states. Build-notes flag something worth a look: after 'move first', a repair can leave the new version short a fragment with nothing queued. That follows from the fixture the brief asks for, but nobody has checked whether a real writer can cause it.
