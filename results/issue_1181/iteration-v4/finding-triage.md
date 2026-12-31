**Would:** stop-for-human — 1 DESIGN P0/P1 finding\(s\) for the human.  
**Today's rule (auto-iterate, as `pdca flow` applies it) decides:** rebuild.  
**Success criterion met (model's view):** no.

| Type | Prio | Finding | Where | Source |
|---|---|---|---|---|
| DESIGN | P1 | After the operator repairs the mark, the fragment is reclaimed only once a GC pass finds no \`retire:bytes:\` obligation anywhere in the store, so an unrelated undecodable obligation, or steady healthy deletes, delays or blocks it; on the base this did not happen. | crates/custodian/src/vacated.rs:413 | advisory adversary; deferred HUMAN findings from earlier rounds |
| HUMAN | P1 | \`Debt::supersede\` overwrites a settlement \(\`vacated:\`\) record that does not decode, or that the store refuses to return, which conflicts with ADR-0045 decision 3 \('never act on or rewrite a malformed record'\); the patch leaves ADR-0045 unchanged. | crates/custodian/src/vacated.rs:234 | T4 batched multi-pass rubric review \(gating\); check-review T5 Judgment; advisory code-review; advisory security-review; advisory adversary |
| HUMAN | P2 | Criterion \(d\) is proven only for an operator who acts after the drain has met the mark; an old mark put in place before the drain arrives lets GC delete the fragment at once, as on the base. | crates/custodian/tests/unreadable\_mark\_on\_an\_owed\_position.rs:193 | deferred HUMAN finding from an earlier round; build-notes item 3 |
| HUMAN | P2 | A settlement row damaged on its own beside a repaired mark needs a second operator repair, and damage after the drain has passed a position for good is never repaired by the drain. | patch.diff:1394 | check-review Validation — fitness-to-purpose; build-notes item 4 |
| IMPL | P3 | Three surviving progress-condition mutants are not distinguished by the 933-test suite, and the C5 mutants gate for this round is still pending. | patch.diff:660 | deferred C5 Causal adequacy finding from an earlier round |
| IMPL | P3 | The rule that no batch both answers for a position and deletes the record naming it has no test: removing \`run.evidenced = false\` for settlement records passes all 186 relevant tests. | crates/custodian/src/retirement/marks.rs:96 | advisory adversary |
| IMPL | P3 | A replaced damaged record goes unreported by the drain when the commit landed but its answer was lost, because \`emit\_owed\` runs only on \`Committed\`; this contradicts the comment that such damage is 'never passed over in silence'. | crates/custodian/src/retirement.rs:1058 | advisory adversary |
| IMPL | P3 | An earlier objection that the #1182 rollback-comment correction is a separate, overbroad compatibility change that should leave this brief. | brief.md:49 | §6 open-items \(plan review\) |

Proposed follow-up issues (IMPL P3):

* Settle surviving progress-condition mutants in the retirement drain
* Add a test pinning that no drain batch both evidences and deletes a position's record
* Report replaced vacated records when a drain commit's answer is lost
* Confirm the orphan\_identity rollback comment cites only the section 8.7 settlement-record rule

Notes: The T4 gating gate is red only because of the ADR-0045 rewrite finding. Under the routing rule a red gating gate triggers a rebuild, but a rebuild cannot settle it: the human must authorize the exception \(and amend ADR-0045 or record-reject the T4 finding in review-rejected.md\) or choose a preserving design. The adversary also shows criterion \(d\) failing once a second obligation is present, which is a regression from the base; a narrowed per-obligation settlement check was prototyped but not proven safe. Production logic is unchanged since iteration 3, auto-iterations are at 3, and the patch is about 198 KB across 14 files, so further auto-rebuilds are unlikely to help before these two decisions are made.
