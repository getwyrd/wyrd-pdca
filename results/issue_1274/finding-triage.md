**Would:** stop-for-human — 2 HUMAN finding\(s\).  
**Today's rule (auto-iterate, as `pdca flow` applies it) decides:** stop-for-human \(auto-iterate budget spent, 5/5\).  
**Success criterion met (model's view):** yes.

| Type | Prio | Finding | Where | Source |
|---|---|---|---|---|
| HUMAN | P1 | The patch gives every fragment write of \`wyrd put --endpoints\` a fixed 60 s client limit with no flag to raise it, although the brief puts 'a deadline on these writes' out of scope. | crates/server/src/cli/store.rs:156 | check-advisory-adversary \(also Validation NEEDS-HUMAN row in check-review; deferred findings from rounds 2–5\) |
| IMPL | P3 | The doc of the gateway's buffered \`put\_object\` still says it 'dispatches no further chunk' at a lost lease and says nothing about a failed metadata call. | crates/server/src/lib.rs:305 | check-advisory-adversary |
| IMPL | P3 | No test would notice \`cluster\_put\` going back to a dial without a timeout. | crates/server/src/cli/put\_get.rs:230 | build-notes \(carried from round-4/5 findings\) |
| HUMAN | P3 | Prior-art clearance \(merged history and closed or rejected work\) for all ten affected paths cannot be independently confirmed from the supplied target. | brief.md:62 | check-review T4 Contribution \(NEEDS-HUMAN\) |

Proposed follow-up issues (IMPL P3):

* Align gateway put\_object doc with the buffered-write ending semantics \(lost lease, metadata error\)
* Add a test pinning that \`wyrd put --endpoints\` dials through the timed cluster\_put\_object

Notes: All gating gates pass, and the reviewer, code review, security review and adversary all failed to find an implementation defect. C5-mutants is still pending for the settled round. The §6 items on fragment cancellation within a chunk and on store quiescence were answered by the plan-review revision of the brief: the per-chunk exception is now named, and the promise covers client calls only. The patch and docs follow that revision, so these items look resolved, but the human still has to tick them. The several deferred 'unbounded drain / hang' items are resolved by the 60 s whole-call timeout if the human accepts it. If the human drops the timeout, they come back as an accepted risk needing a tracked issue. Two side effects the list does not show: the client fix also bounds the custodian's repair writes \(connector.rs:17\). And \`get\_fragment\`, \`delete\_fragment\`, \`health\`, \`wyrd get\` and the S3 role still lack whole-call bounds, which the builder proposes as separate issues. This is round 6 with five auto-iterations and a large patch \(about 104 KB\), so splitting the timeout into its own issue is a reasonable option.
