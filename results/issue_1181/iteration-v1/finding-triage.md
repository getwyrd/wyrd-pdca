**Would:** rebuild — 3 IMPL P0-P2 finding\(s\); gating gate red: T4 batched multi-pass rubric review \(3x codex, union, triaged\); 1 HUMAN finding\(s\) held for the handover.  
**Today's rule (auto-iterate, as `pdca flow` applies it) decides:** rebuild.  
**Success criterion met (model's view):** no.

| Type | Prio | Finding | Where | Source |
|---|---|---|---|---|
| IMPL | P0 | Permanent drain/GC deadlock: when a \`reclaiming\` orphan mark sits beside a damaged \(undecodable or store-refused\) settlement record, the drain waits on GC forever and GC never settles the record. | crates/custodian/src/retirement/marks.rs:552-555 \(patch.diff:535\) | T4 batched multi-pass rubric review \(gating gate\); check-review C5/T3/T4; advisory code-review; advisory adversary |
| IMPL | P1 | New leak: when both the mark and the \`vacated:\` record at a position do not decode, the drain counts the position as answered and finishes the obligation; once the operator clears both rows, the fragment is never reclaimed. | crates/custodian/src/retirement/marks.rs:566-570 | advisory adversary |
| HUMAN | P1 | Criterion \(d\) holds only when the operator repairs the mark after the drain has met it; replacing it with an old mark before the drain reaches that position lets GC delete the fragment at 0 ms while the obligation is still owed. | crates/custodian/tests/unreadable\_mark\_on\_an\_owed\_position.rs:193-194 \(cause gc.rs:915\) | advisory adversary |
| IMPL | P2 | Diff coverage is 76.2% \(77/101 changed lines\), below the 80% floor, and the missed lines include the two defective arms \(marks.rs:553-554, 566-569\). | gate-logs/C4-diff-cov.log:1176 | C4 diff coverage gate \(non-gating\); check-review C4 |
| IMPL | P3 | Plan-review objection that the #1182 rollback-sentence correction is separate and overbroad. | brief.md:49-52 \(orphan\_identity.rs:172-179\) | open-items §6 \(plan review\) |
| IMPL | P3 | The brief's prior-art claim that no open PR touches these files is stale: PR #1409 \(#1180\) and #1411/#1408 overlap the architecture docs. | review-prior-art-github.json:1 | check-review |

Proposed follow-up issues (IMPL P3):

* Confirm the orphan\_identity.rs rollback sentence closes #1182 with the narrowed 8.7 wording
* Rebase/integrate issue 1181 docs hunks against PRs #1409, #1411, #1408

Notes: The main single-damaged-mark case is fixed and verified red→green \(4 tests\) with cargo xtask ci green, but the gating T4 review is red. Two damaged-settlement-record cases break the invariant 'every state has an actor that exits it' \(deadlock\) and 'every byte protected or evidenced' \(leak regression\), so the criterion is not met. The T4, C5 and code-review findings are one defect, listed once. Reviewers found $PDCA\_TARGET was a shared worktree with another bundle's uncommitted edits rather than the frozen build tree, so they replayed the patch elsewhere; worth fixing the harness setup. C5 mutants is still pending, and the builder left 7 surviving mutants with reasons. The plan-review HUMAN row in §6 was already settled by the human's Plan response; tick it if you agree.
