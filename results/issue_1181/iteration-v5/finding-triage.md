**Would:** stop-for-human — 1 DESIGN P0/P1 finding\(s\) for the human.  
**Today's rule (auto-iterate, as `pdca flow` applies it) decides:** rebuild.  
**Success criterion met (model's view):** no.

| Type | Prio | Finding | Where | Source |
|---|---|---|---|---|
| IMPL | P1 | An unrelated stuck retire:bytes obligation anywhere in the store now holds the repaired fragment and its vacated: row forever, where the base reclaimed it. | crates/custodian/src/vacated.rs:413-424 | advisory adversary \(also the deferred HUMAN items on criterion \(d\) under other bytes obligations\) |
| DESIGN | P1 | Under overlapping drain and GC passes, an operator repair followed by GC's reclaim-intent commit lets the drain's fresh settlement record land after deletion is already authorized, so the fragment is deleted at 0 of 60,000 ms of its recorded grace. | crates/custodian/src/retirement/marks.rs:484 | T4 batched multi-pass rubric review \(gating, 2 blocking\); reviewer C5/T3/T5; advisory code-review; advisory security-review; advisory adversary |
| IMPL | P2 | The threat-model row and the new test's header claim whole grace for repairs made just before the drain's step lands, which the GC interleaving falsifies. | docs/design/architecture/14-threat-model.md:154 | advisory adversary |
| IMPL | P3 | The #1182 compatibility-comment correction was challenged as out of scope and overbroad, but the human already decided at plan review to keep it, narrowed to the settlement-record, pre-release rule. | crates/custodian/src/orphan\_identity.rs:171-172 | open-items §6 \(earlier plan-review objection\) |
| HUMAN | P3 | Criterion \(d\) is tested only for an operator who acts after the drain's step that met the mark, never earlier. | crates/custodian/tests/unreadable\_mark\_on\_an\_owed\_position.rs:193-194 | deferred HUMAN finding \(earlier round\) |
| HUMAN | P3 | Whether the surviving progress-condition mutants are equivalent or need a regression is still unsettled. | patch.diff:660 | deferred HUMAN finding \(earlier round, C5\) |

Proposed follow-up issues (IMPL P3):

* Verify orphan\_identity.rs rollback comment cites only the section 8.7 settlement-record rule

Notes: This is round 5, after 4 auto-iterations, with a 225 KB patch. The red T4 gate's two blocking findings are the single race above, and the reviewer, code-review and security-review all say so. The adversary argues convincingly that no drain-side change can fix it and that it pre-exists on the base, so another rebuild aimed at the drain's commit would likely waste a round. The human should choose between accepting it as a stated limit \(then record-reject the T4 items in review-rejected.md and narrow the docs\) and opening a GC-side issue. The deferred ADR-0045 items \(Debt::supersede overwriting malformed records, the scoped-exception decision, the 'rule conflict but no data loss' item\) appear resolved by this attempt's spare-key design; the reviewer and adversary both confirm damaged rows are preserved, so the human can likely tick them off. The spare key vacated:&lt;position&gt;:spare is a new persisted format addition, covered by the section 8.7 pre-release rule, that ADR-0050 decision 7 wants in the release notes; the human should accept that consciously at sign-off. In serial operation the gates are green: CI, red to green \(7 of 8 red pre-fix, 8 of 8 green\) and diff coverage at 92.2%.
