**Would:** stop-for-human — 1 DESIGN P0/P1 finding\(s\) for the human.  
**Today's rule (auto-iterate, as `pdca flow` applies it) decides:** rebuild.  
**Success criterion met (model's view):** yes.

| Type | Prio | Finding | Where | Source |
|---|---|---|---|---|
| DESIGN | P1 | A drain-left settlement record at a cleared position is never settled while any unrelated \`retire:bytes:\` obligation exists, because \`settle\_all\` refuses to settle anything while any obligation is present. | crates/custodian/src/vacated.rs:413-421 \(post-patch 445\); crates/custodian/src/gc.rs:2258-2261 | check-advisory-adversary |
| HUMAN | P1 | \`Debt::supersede\` overwrites an unreadable settlement record with no precondition on its old bytes, which contradicts ADR-0045 decision 3 and the runtime view's earlier 'never rewritten'. | crates/custodian/src/vacated.rs:219-234 \(post-patch\); docs/design/adr/0045-metadata-validation-boundaries.md | check-advisory-adversary |
| IMPL | P2 | The threat-model row claims seeded \`wyrd-dst\` coverage for the drain's unreadable-mark case, but that DST covers moves only and the patch itself defers drain coverage to #660. | docs/design/architecture/14-threat-model.md:154 | check-advisory-adversary |
| HUMAN | P2 | Criterion \(d\) is proven only for an operator who acts after the drain has met the mark; an old mark put in place before the drain arrives lets GC delete the fragment at once, as on the base. | crates/custodian/tests/unreadable\_mark\_on\_an\_owed\_position.rs:193-194 | open-items \(HUMAN, deferred from an earlier round\) |
| IMPL | P3 | Three surviving mutants on the idle/progress conjunctions in \`finish\` are neither killed by the 933-test suite nor shown to be equivalent. | patch.diff:660 | check-review \(C5 Causal adequacy\) |
| IMPL | P3 | The objection that the #1182 rollback-comment correction is a separate, overbroad compatibility change repeats a plan-review finding already answered. | crates/custodian/src/orphan\_identity.rs:172-181 | open-items \(plan review\) |
| IMPL | P3 | The new test's header claims a damaged settlement record is covered for flat and segmented objects, but that leg runs only \`Shape::Segmented\`; in a flat object two corruptions can still leave a fragment named by nothing. | crates/custodian/tests/unreadable\_mark\_on\_an\_owed\_position.rs:20-22, 1052 | check-advisory-adversary |
| IMPL | P3 | A unit-test comment still says the drain waits for a reclaim while a settlement record stands, which is no longer true after this patch. | crates/custodian/src/vacated.rs:827-829 | check-advisory-adversary |

Proposed follow-up issues (IMPL P3):

* Kill or document as equivalent the three surviving \`finish\` progress-condition mutants in retirement/marks.rs
* Confirm the orphan\_identity.rs rollback sentence closes #1182
* Correct the unreadable\_mark\_on\_an\_owed\_position header and cover the flat-object damaged-record case
* Update the stale drain-waits-for-reclaim comment in vacated.rs unit tests

Notes: All gating gates pass, the T4 multi-pass review is clean, red-to-green was reproduced independently, and diff coverage is 94.8%. So the criterion's test scenarios, each with exactly one obligation, are met. The adversary shows \(d\) can fail when an unrelated obligation is present \(DESIGN P1 above\), which should stop the round for the human. In the red leg all six tests fail on one assertion \('the drain never finishes'\), so legs \(b\) to \(d\) were never seen red on their own; the pending C5 mutation row may settle this. The reviewer found the shared \`$PDCA\_TARGET\` worktree did not match the patch base and tested against an archived exact base. The patch is large \(about 187 KB across 14 files\).
