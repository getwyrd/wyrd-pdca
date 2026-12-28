**Would:** ready-for-accept — only follow-up issues remain.  
**Today's rule (auto-iterate, as `pdca flow` applies it) decides:** stop-for-human.  
**Success criterion met (model's view):** yes.

| Type | Prio | Finding | Where | Source |
|---|---|---|---|---|
| IMPL | P3 | The \`WriteError::LeaseLapsed\` Display text still says the lease "could not be renewed" and that the upload is "refusing to resurrect a swept lease", which misdescribes the new cause: a renewal that applied after the deadline. | crates/core/src/write.rs:1073 | check-advisory-adversary |

Proposed follow-up issues (IMPL P3):

* Reword WriteError::LeaseLapsed message to cover renewals that landed after the deadline

Notes: All gating gates pass. The batched review, reviewer and every advisory reviewer report no implementation defect, and independent red→green runs confirm both deadline legs, including the partial-tail case missed in iteration 1. The two §6 items look settled by this round's evidence, but only the human can tick them. First, the brief now requires an applied late renewal \(\`at &gt;= deadline\`\), and the fixed-seed sweep records 28 of them \(\`network.rs:2303\`\). Second, the reviewer ran a mechanical prior-art search over merged history and closed PRs \(\`prior-art.json\`\) and found only PR #647, which is unrelated. The builder also noticed a pre-existing doc/code mismatch in \`brink\(\)\`'s delay ranges \(\`network.rs:2017-2020\`\); it is outside this patch and worth a follow-up at most. The mutants-wrapper run is still pending, and the contribution check is deferred to publish.
