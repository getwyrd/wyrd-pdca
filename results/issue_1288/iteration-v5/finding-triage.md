**Would:** stop-for-human — 2 HUMAN finding\(s\).  
**Today's rule (auto-iterate, as `pdca flow` applies it) decides:** rebuild.  
**Success criterion met (model's view):** yes.

| Type | Prio | Finding | Where | Source |
|---|---|---|---|---|
| HUMAN | P2 | A published write still awaits the pending-entry removal before it answers. A removal that stalls withholds success until the store's own deadline \(50 s on TiKV, 10 s on FoundationDB\), so a client with a shorter timeout sees a failure and may retry. | crates/core/src/write.rs:484 | deferred findings \(earlier rounds, three duplicate entries\) |
| HUMAN | P2 | Closing #1288 with this patch accepts a deliberately partial fix. Leftover \`pending:\` entries are only cleaned up by #1301, and a default deployment \(no \`--gc-expired-pending\`\) never removes them. | brief.md:40-46 | open-items \(plan review\) / check-review Validation |
| IMPL | P3 | The doc of \`stream\_write\_data\` still tells callers to drive phase 4 with \`release\` as the buffered path does, but after this patch every write path calls \`release\_published\`, so the comment now contradicts the new doc of \`release\`. | crates/core/src/write.rs:971-974 | check-advisory-adversary |

Proposed follow-up issues (IMPL P3):

* Point stream\_write\_data's phase-4 doc at release\_published instead of release

Notes: All gating gates pass; T4 batch review is clean; C5 mutants is pending and T4-contribution is deferred to publish. Two items in §6 look resolved this round and are left off the list. The earlier 'warning asserts confirmed leftovers' finding is resolved: the brief was revised and the patch's warning reports attempted removals as 'may have been left', tested in both unknown-result forms. The deferred prior-art finding is resolved: the reviewer checked remote history by all five paths and all 31 closed PRs \(T4 PASS\). The build notes add three points for the human. First, the brief's claim that 'no open PR touches these files' no longer holds, because #1416 \(issue 1274, already declared a conflict\) touches write.rs. Second, two of the brief's scope statements do not hold with \`--gc-expired-pending\` on \(see #1314\); the patch's text follows the code. Third, the mermaid write-path diagram still says 'Crash 3→4 → custodian sweep'. That wording predates the patch and is worth a line if the docs are reopened. The round has run 4 auto-iterations; the only build-level item left is a one-line doc fix, classified as a follow-up.
