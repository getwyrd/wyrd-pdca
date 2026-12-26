**Would:** rebuild — 2 IMPL P0-P2 finding\(s\); 2 HUMAN finding\(s\) held for the handover.  
**Today's rule (auto-iterate, as `pdca flow` applies it) decides:** rebuild.  
**Success criterion met (model's view):** yes.

| Type | Prio | Finding | Where | Source |
|---|---|---|---|---|
| IMPL | P2 | No test covers the new counter \`rebalance\_unreadable\_drain\_records\` or the action \`unreadable-drain-record\`, though the runtime-view doc publishes both names; \`Audit::naming\` accepts any event with any field equal to the key. | crates/custodian/src/rebalance.rs:882 | check-advisory-adversary |
| IMPL | P2 | The unreadable-drain audit message says the pass certifies nothing "until the record is written again or deleted", which is wrong for a key that names no server: only deleting it clears the block. | crates/custodian/src/rebalance.rs:888 | check-advisory-adversary |
| HUMAN | P2 | The deployed custodian never runs rebalance, so this fix does not yet reach an operator, and the PR's user-impact line must not imply that running clusters are affected. | crates/server/src/custodian.rs:547-556 | deferred-findings \(earlier round\) / check-advisory-adversary |
| IMPL | P3 | \`reconciliation\_status\` disagrees with the loop for a held server: it answers \`Pending\` \(documented as "will finish"\) or \`Satisfied\` while rebalance answers \`Blocked\`. | crates/custodian/src/desired\_state.rs:115 | check-advisory-adversary |
| IMPL | P3 | No test pins that unreadable rows are named before a later store fault \(an \`inode:\` scan error\) aborts the pass, as the comment at rebalance.rs:187 claims. | crates/custodian/src/rebalance.rs:187 | check-advisory-adversary |
| HUMAN | P3 | The prior-art conclusion \(no earlier attempt, including closed or rejected PRs by affected path\) could not be independently confirmed from the supplied evidence. | brief.md:72 | check-review \(T4 Contribution\) |

Proposed follow-up issues (IMPL P3):

* reconciliation\_status reports Pending/Satisfied for a server held by an unreadable drain record
* Test that unreadable drain rows are named before a store fault aborts the rebalance pass

Notes: The criterion test runs 8/8 red on the base and 8/8 green with the patch, \`cargo xtask ci\` passes, and diff coverage is 96.1%. The two IMPL P2 items are operator-signal gaps the builder can fix without new decisions: a counter/action assertion in \`blocked\_pass\` and corrected message wording for no-server keys. The §6 item on two keys naming one server is already settled by the brief \(Decision 1: the readable row wins, tested by case \(f\)\) and the patch covers it, so it is not listed as open; the human can close it. C5-mutants is pending for the settled round, so it is not a finding. The adversary's own \`cargo mutants\` run gave 4 caught and 7 unbuildable out of 11, so a clean C5 row will cover few mutants. The validation row's limit \(the oversized refusal is exercised only via a synthetic wrapper\) is owned by #1282.
