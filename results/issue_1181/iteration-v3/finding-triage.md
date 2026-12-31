**Would:** rebuild — 1 IMPL P0-P2 finding\(s\); 4 HUMAN finding\(s\) held for the handover.  
**Today's rule (auto-iterate, as `pdca flow` applies it) decides:** rebuild.  
**Success criterion met (model's view):** yes.

| Type | Prio | Finding | Where | Source |
|---|---|---|---|---|
| HUMAN | P1 | After the operator repairs the mark, the fragment is reclaimed only when a GC pass finds no retire:bytes: obligation anywhere in the store, so one held obligation or a steady stream of deletes can starve it indefinitely. | crates/custodian/src/vacated.rs:445-453 | check-advisory-adversary \(also deferred HUMAN finding, vacated.rs:413-421 / gc.rs:2258-2261\) |
| IMPL | P2 | The new test's header claims criteria \(a\)–\(d\) hold when the drain's settlement record is damaged mid-drain, but its case table omits the Clear/OldLegacy/OldStructured repairs, and those three fail. | crates/custodian/tests/unreadable\_mark\_on\_an\_owed\_position.rs:22-27 | check-advisory-adversary |
| HUMAN | P2 | Criterion \(d\) is not met when an operator puts an old mark in place before the drain reaches the position: GC judges it by its old stamp and can delete the fragment at once. | crates/custodian/tests/unreadable\_mark\_on\_an\_owed\_position.rs:193-194 | deferred HUMAN finding / build-notes §For the human 3 |
| HUMAN | P2 | Debt::supersede overwrites a settlement record it cannot read, although ADR-0045 decision 3 says maintenance loops never act on or rewrite a malformed record. | crates/custodian/src/vacated.rs:219-234 | deferred HUMAN finding / check-advisory-adversary |
| IMPL | P3 | The code comment cites ADR-0045 decision 3 as only 'never acted on' and omits 'or rewrite', so the citation understates the ADR. | crates/custodian/src/vacated.rs:227 | check-advisory-adversary |
| IMPL | P3 | An earlier finding called the #1182 rollback correction a separate, overbroad compatibility change. | brief.md:49-52 | open-items \(plan-review finding\) |
| HUMAN | P3 | Three surviving progress-condition mutants in finish: an earlier round asked whether they are equivalent or need a regression test. | patch.diff:660 | deferred HUMAN finding \(C5 Causal adequacy\) |

Proposed follow-up issues (IMPL P3):

* Quote ADR-0045 decision 3 in full at Debt::supersede and note the deliberate deviation
* Confirm orphan\_identity.rs rollback comment matches section 8.7 wording exactly

Notes: All gating gates pass, red→green is reproduced independently \(6/6\), and the reviewer and two advisory reviewers find no implementation defect in the core fix, so criterion \(d\) holds as tested. It holds only in a store with a single obligation: in a store with other or continuous obligations the repaired fragment may never be reclaimed, which is the HUMAN P1 item. The C5 mutants gate is still pending for the settled round; the adversary expects it to report the four budget-arithmetic survivors at marks.rs:733-734 and argues they are equivalent. The builder also discloses a pre-existing limit: if damage happens after the drain has passed a position for good and an operator clears both rows, nothing names the fragment. The patch is large \(192 KB across 14 files\) after 2 auto-iterations.
