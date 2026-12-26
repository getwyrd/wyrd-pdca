**Would:** rebuild — 3 IMPL P0-P2 finding\(s\); gating gate red: T4 batched multi-pass rubric review \(3x codex, union, triaged\); 3 HUMAN finding\(s\) held for the handover.  
**Today's rule (auto-iterate, as `pdca flow` applies it) decides:** stop-for-human.  
**Success criterion met (model's view):** no.

| Type | Prio | Finding | Where | Source |
|---|---|---|---|---|
| IMPL | P0 | GC can delete a live fragment: an older custodian's move-back lands after GC reads its placement snapshot, leaves the \`vacated:\` record behind, and settlement then writes the record's expired stamp on the now-named position, so the same pass reclaims it even under Defer. | crates/custodian/src/vacated.rs:377 | T4 batched multi-pass rubric review \(gating\); corroborated by reviewer C5, adversary, code-review and security-review |
| HUMAN | P1 | Decide whether old and new custodian versions may overlap or alternate \(rolling upgrade, rollback, older movers still in flight\) once a settlement record exists, or must be excluded by a declared ADR-0050 decision-7 break. | crates/custodian/src/vacated.rs:35-47 | check-advisory-adversary; check-advisory-code-review; check-advisory-security-review |
| IMPL | P2 | Several safety preconditions have no test: \`require\_absent\(vacated:P\)\` in \`Debt::owe\`, the pins on a mark as young as the move and on a \`reclaiming\` mark in \`Debt::settling\`, and the record delete for in-place rebuilds; \`h\_a\_refused\_record\_changes\_under\_a\_move\` also exits its loop without an assertion when the move lands. | crates/custodian/src/vacated.rs:176 | check-advisory-adversary |
| IMPL | P2 | The new operator messages promise the bytes are kept 'for their whole grace' after GC marks them, but GC settles with the original move's timestamp and may reclaim in the same pass. | crates/custodian/src/rebalance.rs:953 | check-advisory-code-review |
| HUMAN | P2 | Size backstop: about 196 KB of production logic across 16 production files, above the 150 KB / 15-file thresholds; the driver recommends iterate-plan and a split. | — | size backstop |
| IMPL | P3 | A stale §6 plan-review item says the expired-lease hold specifies only half of the read order \(debt read versus mark read\). | brief.md:99-102 | open-items \(earlier plan review\) |
| IMPL | P3 | A stale §6 plan-review item says the move-back guarantee includes an existing reclamation race under Reclaim with an expired pending entry. | brief.md:29-31 | open-items \(earlier plan review\) |
| HUMAN | P3 | Confirm that the recorded path-based prior-art search covered merged and closed/rejected work, since the reviewer's target holds only a synthetic base commit. | brief.md:94 | reviewer T5 Judgment |

Proposed follow-up issues (IMPL P3):

* Close stale plan-review row on expired-lease read order \(resolved by brief §2.1\)
* Track Reclaim/expired-lease deletion of a just-placed fragment in #1314

Notes: The gating T4 review is red on one finding, and four reviewers independently reproduced or corroborated it, so it should not be recorded-rejected. The adversary reports a trial fix \(GC holds as Partial any fragment under a mark it settled in the same pass\) that survived all 11 landing points with the suite green; it does not cover the older-vacater case or the stale mark left on a named position, which is why the mixed-version question goes to the human. Not raised as findings: the builder's choice that GC does not wait for a pending removal over a \`reclaiming\` mark \(made defensibly, to avoid a deadlock\), and the still-needed MAX\_BATCH\_OPS follow-up issue already named at sign-off. The C5 mutation gate is pending and contribution artifacts are deferred to publish. The two stale plan-review rows in §6 can be ticked as resolved.
