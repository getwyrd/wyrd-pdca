**Would:** rebuild — 1 IMPL P0-P2 finding\(s\); 4 HUMAN finding\(s\) held for the handover.  
**Today's rule (auto-iterate, as `pdca flow` applies it) decides:** rebuild.  
**Success criterion met (model's view):** yes.

| Type | Prio | Finding | Where | Source |
|---|---|---|---|---|
| HUMAN | P1 | Decide the reserved staging semantics: a refused or damaged slot now gives \`SlotLost\` with nothing in doubt, yet a repaired slot can still let the held batch land, which contradicts \`commit.rs\`'s 'damage settles nothing' rule. | crates/core/src/multipart/stage.rs:1817 | check-review C5 Causal adequacy + deferred HUMAN finding from an earlier round |
| IMPL | P2 | The new architecture sentence, and the comments at \`create.rs:359\` and \`:665\`, wrongly claim that every later bucket read after a refusal answers \`NoSuchBucket\`; Complete after a won fence and Create after an identity collision still return the store error. | docs/design/architecture/06-runtime-view.md:104 | check-advisory-adversary |
| HUMAN | P2 | Approve the added object DELETE scope: single and bulk delete now answer \`NoSuchContainer\` on a refused bucket reread, beyond the three callers \(Create, Complete, PUT\) the sign-off named. | crates/server/src/lib.rs:1142 | check-review C3 Change \(also noted by check-advisory-adversary\) |
| HUMAN | P2 | Decide whether Complete's post-fence bucket read \(and Create's identity-collision re-read\) may keep two outcomes, refused = store error versus undecodable = success, or must compare against the earlier pin and answer \`NoSuchBucket\` on both stores. | crates/core/src/multipart/complete.rs:1041 | check-advisory-adversary |
| HUMAN | P2 | Complete the affected-path prior-art check: closed or rejected work for \`stored\_value.rs\` and for the expanded file set is not evidenced. | brief.md:73 | check-review T5 Judgment |
| IMPL | P3 | The C4-verify gate reports '21 test\(s\) ran red' when the log shows 9 failed and 12 passed on the base. | gate-logs/C4-verify.log | check-advisory-adversary |

Proposed follow-up issues (IMPL P3):

* run-verify.sh: report the count of tests that actually failed pre-fix, not the total run

Notes: All gating gates are green: CI, T4 batch review with 0 findings, and tikv. C2/C4 red→green was reproduced independently, including the server cases and the outside-\`mpu:\` guard. C5-mutants is pending and T4-contribution is deferred to publish. The §6 item 'bucket-delete plan relies on a guard that rows\_under does not provide' is a stale plan-review finding: the brief was revised and the prefix check plus its negative case are implemented and verified \(\`reviewer-prefix-guard.log\`\), so it can be ticked. The doc-sentence fix interacts with the human's decision on \`complete.rs:1041\`: if the human picks the compare-with-pin option, the sentence wording changes again. Deciding that first avoids an extra rebuild.
