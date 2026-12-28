**Would:** stop-for-human — 2 HUMAN finding\(s\).  
**Today's rule (auto-iterate, as `pdca flow` applies it) decides:** stop-for-human.  
**Success criterion met (model's view):** yes.

| Type | Prio | Finding | Where | Source |
|---|---|---|---|---|
| HUMAN | P2 | CI's path filter treats \`docs/\*\` as non-code, so a PR that changes only \`render\_site.py\` skips the \`rust\` job and never runs the new digest test. | .github/workflows/ci.yml:75 | check-advisory-adversary \(also carried in §6, deferred from earlier rounds\) |
| IMPL | P3 | The threat model's supply-chain sections do not yet record the new Mermaid digest check, its rejection and recovery behaviour, or its regression test. | docs/design/architecture/14-threat-model.md:116 | check-advisory-security-review |
| HUMAN | P3 | An earlier round's C4 \`cargo xtask ci\` run failed once and passed on re-run; it was recorded as a pass, and it is unconfirmed whether the failure was environmental. | gate-logs/C4-ci.log | §6 open items \(deferred C4 flaky sample\) |

Proposed follow-up issues (IMPL P3):

* Record the Mermaid digest check in threat model §14.5/§14.7

Notes: Every gating gate is green: C4-ci passes, C4-verify shows 6 red without the fix and 10 green with it, and the T4 batch review had 3 clean passes. The reviewer and the adversary both independently confirmed the success criterion for all three sources, the concurrent-cache fix, and the visible skip warning. The §6 list holds the CI path-filter gap three times \(one adversary row and two deferred rows from earlier rounds\); they are the same finding and can be ticked together. #284 edits \`render\_site.py\` next, so a decision on the CI filter matters soon. C5-mutants reports no mutants because the production change is Python, so it gives no mutation evidence. T4-contribution is deferred to publish.
