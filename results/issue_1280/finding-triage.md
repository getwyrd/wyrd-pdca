**Would:** stop-for-human — 3 HUMAN finding\(s\).  
**Today's rule (auto-iterate, as `pdca flow` applies it) decides:** stop-for-human.  
**Success criterion met (model's view):** yes.

| Type | Prio | Finding | Where | Source |
|---|---|---|---|---|
| HUMAN | P2 | The full-diff mutation sweep is incomplete: only 23 of 150 mutants were reported before the budget ran out, and the reviewer asks the human whether its eight targeted mutations are enough evidence. | check-gates.json:69 | C5-mutants / reviewer \(C5 Causal adequacy\) |
| HUMAN | P2 | The advisory adversary leaf was killed \(exit status 143\) and produced no verdict. | check-advisory-adversary.error.log | advisory adversary |
| HUMAN | P2 | Five readers that were listed but not converted will answer differently for a refused value than for a damaged one once #1282 makes redb refuse \(commit.rs:1474, stage.rs slot/entry reads, create.rs:670, container\_delete.rs:212, abort.rs \`lost\` as called by the reaper\). | crates/core/src/multipart/commit.rs:1474 | build-notes.md \(NEEDS-HUMAN for #1282\) |
| IMPL | P3 | The automatic per-fix red→green gate is unverifiable because the red leg cannot compile without the net-new \`ValueCeilingExceeded\` type. | gate-logs/C4-verify.log:15 | C4-verify \(per-fix red-&gt;green\) |
| IMPL | P3 | Two existing tests, placement\_move.rs:457 and redb\_v4\_compat.rs:145, read oversized values back and go red once redb refuses them. | crates/core/src/metadata/placement\_move.rs:457 | build-notes.md \(NEEDS-HUMAN for #1282\) |
| IMPL | P3 | The size backstop fires again: the patch touches 23 production files against a threshold of 15. | size-signal.json | size backstop |

Proposed follow-up issues (IMPL P3):

* C4-verify: support a type-retaining red leg for patches that add a new type
* 1282: update placement\_move and redb\_v4\_compat fixtures that store values over the ceiling
* Size backstop: honour a recorded keep-whole decision instead of re-raising it

Notes: All gating gates pass: xtask ci, T4 batch review \(0 blocking\) and host-tikv. The 72 oversized-reader tests pass on both stores, and still pass on a temporary refusing redb. The reviewer, code review and security review found no implementation defects. The Bulk DeleteObjects behaviour change \(bulk\_delete.rs:252\) is unchanged from round 3 and nothing is deleted either way; it is not listed as a finding. A scratch directory left by an earlier round \(\`pdca-builder-1280-red\`\) still exists. The C5 gate row shows 'pass' in check-gates.md, but the reviewer describes it as pending; it is triaged here as a single HUMAN evidence question.
