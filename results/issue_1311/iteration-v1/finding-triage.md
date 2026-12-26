**Would:** rebuild — 2 IMPL P0-P2 finding\(s\); gating gate red: T4 batched multi-pass rubric review \(3x codex, union, triaged\); 6 HUMAN finding\(s\) held for the handover.  
**Today's rule (auto-iterate, as `pdca flow` applies it) decides:** stop-for-human.  
**Success criterion met (model's view):** no.

| Type | Prio | Finding | Where | Source |
|---|---|---|---|---|
| IMPL | P1 | The new GC-overlap simulation arm is green on the base \(0 of 576 runs red\), and its coverage flags certify a window the base survives. | crates/dst/tests/custodian.rs:9917 | advisory adversary |
| HUMAN | P1 | The gating T4 batched rubric review failed: all three codex passes and their retries failed because the login token was revoked, so nothing was reviewed. | gate-logs/T4-batch-review.log:10 | T4-batch-review gate \(also raised by the adversary\) |
| HUMAN | P1 | The Check reviewer leaf failed with transient infra, so this bundle has no advisory review and must not be accepted until one exists. | check-review.md | Check reviewer |
| HUMAN | P1 | A vacated mark that is readable but does not decode still gets no settlement record, so an operator repair loses the grace \(fragment gone 2 ms after the move\) or leaks it for ever, on shipped stores. | crates/custodian/src/premark.rs:626 | advisory adversary |
| IMPL | P2 | No test checks GC's answer after a pass that only settles, only holds an expired-lease fragment, or only leaves a waiting record; disabling all three answer paths leaves every wyrd-custodian test green. | crates/custodian/src/gc.rs:682 | advisory adversary |
| HUMAN | P2 | The advisory 'code-review' leaf failed with transient infra and produced no findings. | check-advisory-code-review.md | advisory code-review |
| HUMAN | P2 | The advisory 'security-review' leaf failed with transient infra and produced no findings. | check-advisory-security-review.md | advisory security-review |
| HUMAN | P2 | The size backstop fired: the patch touches 16 production files and 7 test files, over the 15-file threshold. | — | size backstop |
| IMPL | P3 | An unreadable standing record is reported as \`Unsettled\`, with operator text saying a GC pass will mark the bytes, although GC never settles such a record. | crates/custodian/src/rebalance.rs:924 | advisory adversary |

Proposed follow-up issues (IMPL P3):

* Correct unsettled-vacated-mark operator text for an unreadable settlement record

Notes: The core test file goes red to green, and cargo xtask ci, C4-verify and diff coverage pass. However, the criterion also requires the GC-overlap simulation arm to be red on the base and its window to be reached, which the adversary refuted, and the gating T4 review never ran. The two older §6 items, the expired-lease read order and the move-back race, are plan-review findings already resolved: the brief now fixes the read order and tests it in \(f\) under Reclaim, which the adversary confirmed by mutation, and the race is tracked as #1314 and out of scope. I left both off the list, but they still need ticking in §6. The builder reports that a second read of the brief was refused by the permission check, so its claim that the criterion is met rests on notes from a single read. C5-mutants is pending and should also catch the untested answer paths.
