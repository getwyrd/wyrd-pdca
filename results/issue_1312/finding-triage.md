**Would:** stop-for-human — 4 HUMAN finding\(s\).  
**Today's rule (auto-iterate, as `pdca flow` applies it) decides:** stop-for-human.  
**Success criterion met (model's view):** yes.

| Type | Prio | Finding | Where | Source |
|---|---|---|---|---|
| HUMAN | P2 | Object DELETE \(single and bulk\) now answers NoSuchBucket after a lost unlink or an absent-key reread, which goes beyond the Create/Complete/PUT callers the iteration-2 extension names. | crates/server/src/lib.rs:1142 | reviewer T5 Judgment \(NEEDS-HUMAN\); deferred C3 Change; advisory-adversary \(info\) |
| HUMAN | P2 | Staging treats a damaged or refused slot as SlotLost with nothing in doubt, yet a later repair of the slot can let the held batch land, which contradicts commit.rs's rule that damage settles nothing. | crates/core/src/multipart/stage.rs:2374 | deferred human finding \(earlier round\); deferred C5 Causal adequacy; reviewer Validation row |
| HUMAN | P2 | Bucket reads that take a pin \(Complete behind its fence at complete.rs:1041, and Create after an identity collision\) still answer differently on the refusing store \(store error\) and on plain redb \(Published/Created\). | crates/core/src/multipart/complete.rs:1041 | deferred human finding \(earlier round\); build-notes For the human #1 |
| IMPL | P3 | The C4-verify gate reports '22 test\(s\) ran red' when only 9 of the 22 failed on the base \(13 were plain-redb legs and guards that are green by design\). | gate-logs/C4-verify.log | advisory-adversary |
| HUMAN | P3 | The mutation gate ran no mutants: cargo test failed or timed out on the unmutated baseline, so none of the 32 candidates was tested. | gate-logs/C5-mutants.log:11 | C5-mutants gate / reviewer C5 Causal adequacy \(NEEDS-HUMAN\) |

Proposed follow-up issues (IMPL P3):

* run-verify.sh: report failed-on-base count separately from tests run

Notes: All gating gates pass \(C4-ci, T4 batch review, tikv\), and all reviewers found no builder-fixable defect; T4-contribution is deferred to publish. I left out two §6 items as resolved. The plan-review rows\_under guard item is closed: the brief was revised, the patch adds the prefix check and the outside-mpu: negative case, and independent reversion shows it binds. The prior-art T5 item is closed: the reviewer checked all 11 paths and the 28 closed or unmerged PRs. The reviewer notes that the five deferred human findings were not supplied as deferred-findings.json, so the human should tick them from §6 directly. The local CI failure the reviewer saw comes from the synthetic checkout missing the advisory-db gitlink, not from the patch. The size is notable \(about 104 KB over 11 files, 4 rounds\).
