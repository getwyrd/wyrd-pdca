**Would:** stop-for-human — 1 HUMAN finding\(s\).  
**Today's rule (auto-iterate, as `pdca flow` applies it) decides:** stop-for-human.  
**Success criterion met (model's view):** yes.

| Type | Prio | Finding | Where | Source |
|---|---|---|---|---|
| HUMAN | P2 | The slow-client success criterion may still be read as promising storage-lease liveness, which is outside the idle-bound fix; the §6 row still needs the human's confirmation. | brief.md:25-26 | open-items \(§6, deferred human finding\) |
| IMPL | P3 | The C5 mutation campaign missed 5 mutants that replace CreateBucket, DeleteBucket or read\_intact\_body with unconditional results. | gate-logs/C5-mutants.log:15 | C5 surviving mutants \(cargo mutants --in-diff\), non-gating |
| IMPL | P3 | The threat model's §14.5 write-path DoS catalog and §14.7 test map do not describe the new shared body-idle bound. | docs/design/architecture/14-threat-model.md:113 | check-advisory-security-review |
| IMPL | P3 | A torn single-shot \(signed or unsigned\) PutObject still answers 500 InternalError rather than 400 IncompleteBody. | crates/gateway-s3/src/dispatch.rs:565 | build-notes \(builder's 'for your decision'\) |

Proposed follow-up issues (IMPL P3):

* Include the slow socket regression in the mutants baseline, or add fast unit tests killing the bucket body-read mutants
* Document the S3 request-body idle bound in threat model §14.5 and the §14.7 test map
* Answer torn single-shot PutObject bodies with 400 IncompleteBody instead of 500 InternalError

Notes: All gating gates pass, the T4 batch review is clean, and the reviewer and adversary independently reproduced red→green over real sockets. They also confirmed the round-3 upper-bound gap is closed \(30–45 s over the wire, exactly 30 s on a virtual clock\). The only item that needs the human is the long-standing lease-liveness row in §6, which the revised brief text appears to answer and which needs a tick. The contribution check is deferred to publish. The remaining items are follow-ups and do not hold the round.
