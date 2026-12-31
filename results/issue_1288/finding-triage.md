**Would:** stop-for-human — 2 HUMAN finding\(s\).  
**Today's rule (auto-iterate, as `pdca flow` applies it) decides:** stop-for-human.  
**Success criterion met (model's view):** yes.

| Type | Prio | Finding | Where | Source |
|---|---|---|---|---|
| HUMAN | P1 | A published write still waits, with no limit of its own, for the pending-entry removal to answer, so a removal that stalls or hangs can withhold the success. | crates/core/src/write.rs:487 | open-items \(§6, three deferred HUMAN findings merged: hanging removal, unanswered removal, slow removal\); check-review.md; check-advisory-adversary.md |
| HUMAN | P2 | Closing #1288 with this patch is a partial fix: cleanup of leftover pending entries is left to #1301, nothing removes them in a default deployment, and the #1314 GC race stays outside this patch. | brief.md:40-54 | open-items \(§6, scope/tracker-requirement item\); check-review.md Validation row; build-notes.md |
| IMPL | P3 | The C5 mutation gate failed because the unmutated baseline's cargo test ran out of its 300 s budget, so no mutants were tested. | gate-logs/C5-mutants.log:1258 | C5 surviving mutants \(cargo mutants --in-diff\), advisory |
| IMPL | P3 | The edited doc of \`stream\_write\_data\` still names \`commit\_overwrite\` where a caller that found the object by name should use \`commit\_named\_overwrite\`. | crates/core/src/write.rs:972-975 | build-notes.md |

Proposed follow-up issues (IMPL P3):

* Raise or fix the cargo-mutants baseline timeout for the wyrd-server test suite
* Fix stream\_write\_data doc to name commit\_named\_overwrite for by-name overwrites

Notes: All gating gates pass, T4 batch review has zero findings, and the reviewer, adversary, code and security reviews find no defect. Red→green was reproduced independently \(5 red on base, 7 green with the fix\). Two older §6 items are left out because they are settled. The warning-criterion item was resolved by the brief revision and the patch tests both CommitUnknownResult forms. The deferred prior-art item is now independently evidenced: the T4 Contribution row passes. Still to check: T4 contribution \(PR text naming #1301, and ideally #1314\) runs at publish. The brief's statement that no open PR touches these files is out of date, since PR #1416 overlaps write.rs. The builder also reports that two Scope sentences in the brief do not hold with --gc-expired-pending on; the patch's text follows the code. Case \(e\) by design still answers an error when the publishing commit itself returns unknown but landed.
