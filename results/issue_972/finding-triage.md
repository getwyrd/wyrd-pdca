**Would:** stop-for-human — 1 HUMAN finding\(s\).  
**Today's rule (auto-iterate, as `pdca flow` applies it) decides:** stop-for-human.  
**Success criterion met (model's view):** yes.

| Type | Prio | Finding | Where | Source |
|---|---|---|---|---|
| HUMAN | P2 | The brief's prior-art claim \(merged history and closed/rejected work for every affected path\) cannot be independently confirmed: the snapshot has one synthetic commit and no remotes. | brief.md:46 | check-review.md T5 Judgment \(NEEDS-HUMAN\); also carried as three duplicate rows in the §6 open-items list |
| IMPL | P3 | A doc comment in answer.rs says \`get\_object\` refuses a body-framing \`204\` by its framing, but the method now refuses that \`204\` for its status. | crates/validate/src/s3/answer.rs:208-210 | check-advisory-adversary.md |

Proposed follow-up issues (IMPL P3):

* Update answer.rs doc comment: get\_object now refuses a 204 by status, not framing

Notes: All gating gates pass, including the T4 batch review \(three clean passes\) and \`cargo xtask ci\`. Both earlier carry-forward findings are confirmed fixed: the architecture doc now states the 200-only rule, and the ranged/conditional \`204\` framing coverage is restored. The adversary showed that coverage binds with a targeted mutant. The three §6 T5 rows are the same prior-art item and are merged above into one finding. When drafting the PR text at publish, note that no production code calls \`get\_object\` today \(smoke uses \`get\_object\_fetched\`, which the capability matrix judges\). The PR should therefore present this as a library-contract fix, not a change in what the shipped binary reports. A \`200\` carrying \`Content-Range\` is still accepted; this is by design, because the brief limits the rule to status. The reviewer's C5-mutants row says 'pending', but check-gates shows it passed: 3 caught, 1 unviable.
