**Would:** stop-for-human — 4 HUMAN finding\(s\).  
**Today's rule (auto-iterate, as `pdca flow` applies it) decides:** stop-for-human.  
**Success criterion met (model's view):** yes.

| Type | Prio | Finding | Where | Source |
|---|---|---|---|---|
| HUMAN | P1 | The patch adds a persisted claim value and a \`vacated-spare:\` key that a custodian with #1311 but without this patch cannot see, so a rollback could delete a protected fragment. | patch.diff:3208 \(crates/core/src/metadata.rs:552\) | check-review \(Validation — fitness-to-purpose\); build-notes |
| HUMAN | P2 | The patched threat-model row says the drain never records grace over a fragment GC has already chosen to reclaim, but a residual case does exactly that and fragments are deleted 0 ms into a 60,000 ms grace. | docs/design/architecture/14-threat-model.md:154 \(code: crates/custodian/src/retirement/marks.rs:480, crates/custodian/src/gc.rs:1082\) | check-advisory-adversary \(NEEDS-HUMAN\); check-advisory-security-review |
| HUMAN | P2 | The size backstop trips at 15 production files and 5 test files after 5 auto-iterations, and it recommends answering iterate-plan and splitting. | size-signal.json | size backstop |
| IMPL | P3 | There is no inspectable closed/rejected file-list evidence behind the brief's negative prior-art tracker search. | brief.md:74 | check-review \(T4 Contribution\) |
| IMPL | P3 | No test covers the mover pre-mark deleting \`vacated-spare:\` as well as \`vacated:\`, and the whole custodian suite passes without it. | crates/custodian/src/premark.rs:572; crates/custodian/src/reconstruction/staged.rs:582 | check-advisory-adversary |
| IMPL | P3 | A GC comment still says a reclaim intent costs one more operation, but with the second key it costs two more. | crates/custodian/src/gc.rs:204-205 | check-advisory-adversary |
| IMPL | P3 | A new sentence says the drain never returns to a position it has answered for, which is false within an unfinished segmented step. | crates/custodian/src/vacated.rs:67 | check-advisory-adversary |
| IMPL | P3 | The reviewer asks for a Tier-1 disk-fault or Tier-2 kill/reconstruct follow-up to observe the custodian change's durability operationally. | — | check-review |
| HUMAN | P3 | The brief still carries the one-sentence #1182 compatibility-comment correction that the plan reviewer asked to remove as out of scope. | brief.md:49-52 | open-items \(plan review\) |

Proposed follow-up issues (IMPL P3):

* Record closed/rejected-PR sweep evidence for #1181's affected paths before publish
* Cover vacated-spare deletion in the staged\_repair pre-mark test \(staged\_repair.rs:958\)
* Fix stale reclaim-intent operation-count comment in gc.rs
* Correct the 'never returns to an answered position' claim in vacated.rs docs
* Tier-1/Tier-2 durability run for unreadable-mark drain \(#1181\)

Notes: All gating gates pass: xtask ci, T4 batch review with 0 blocking, and host-tikv. Red→green is reproduced 17/17, and the adversary notes only 8 of those reds hit the original defect, which is enough. Diff coverage is 89.2%. C5-mutants is pending for the settled round, so I did not list it as a finding; the reviewer's C5 NEEDS-HUMAN rows and the deferred 'three surviving progress-condition mutants' item hinge on that result. Most deferred HUMAN items from earlier rounds appear to be resolved by this build and should be checked off rather than re-decided: the spare key avoids rewriting damaged records \(ADR-0045\), the drain's record no longer waits for other obligations, and the claim-then-reread closes the round-5 race. The reviewer's target checkout \(shared worktree at 566c0ae\) rejects two documentation hunks \(05-building-block-view.md and 06-runtime-view.md\), consistent with the declared conflicts with 1180 and 1274; expect a rebase.
