**Would:** stop-for-human — 3 HUMAN finding\(s\).  
**Today's rule (auto-iterate, as `pdca flow` applies it) decides:** rebuild.  
**Success criterion met (model's view):** yes.

| Type | Prio | Finding | Where | Source |
|---|---|---|---|---|
| HUMAN | P1 | A removal that stalls rather than fails still holds back a published write's success until the store's own deadline \(50 s on TiKV, 10 s on FoundationDB\), so a client with a shorter timeout may still retry over a later write. | crates/core/src/write.rs:487 | check-advisory-adversary \(also two findings deferred from earlier rounds, at crates/core/src/write.rs:484/:487 and crates/server/src/lib.rs:483-484\) |
| HUMAN | P2 | Prior art \(merged history, and closed or rejected PRs by the five affected paths\) cannot be confirmed from the one-commit synthetic target with no remote. | brief.md:63 | check-review T4 Contribution \(also T5 prior-art finding deferred from an earlier round\) |
| HUMAN | P2 | The patch is a partial fix: leftover pending entries are not cleaned up, the cleanup is assigned to #1301, and a default deployment never removes them. | brief.md:40-50 | open-items §6 \(plan-review finding, carried to sign-off by the brief\) |
| IMPL | P3 | The C5 mutants gate obtained no verdict because the unmutated baseline cargo test timed out after 300 s. | gate-logs/C5-mutants.log:10 | C5 surviving mutants \(cargo mutants --in-diff\) |
| IMPL | P3 | The new warning logs only the error's top line \(error = %error\), losing the cause\_chain the S3 front door logged before, for example the underlying reason of a TiKV transport error. | crates/core/src/write.rs:494 | check-advisory-adversary |

Proposed follow-up issues (IMPL P3):

* Raise or scope the C5 mutants baseline timeout so whole-crate in-diff runs complete
* Log the full error cause chain in release\_published's warning

Notes: All gating gates pass \(xtask ci, batch review clean, tikv compile\). Red→green was reproduced independently \(5 of 7 tests red before the fix, 7 green after\), and the reviewer, code review and security review found no implementation defect. Three §6 items are left out of the list: the plan-review item on the unknown-outcome warning wording, which the revised brief resolved and the patch implements \("attempted" count, "may have been left"\); and the two deferred stalled-removal findings, which are merged into the single P1 HUMAN finding above. The builder notes that two statements in the brief's Scope do not hold with --gc-expired-pending on: GC can delete a live object's entry after a repair, and a leftover can cost a fragment during a move \(#1314\). The patch's text follows the code. The PR should name #1301 and #1314. Contribution artifacts are deferred to publish.
