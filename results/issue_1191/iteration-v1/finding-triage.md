**Would:** stop-for-human — 1 HUMAN finding\(s\).  
**Today's rule (auto-iterate, as `pdca flow` applies it) decides:** rebuild.  
**Success criterion met (model's view):** yes.

| Type | Prio | Finding | Where | Source |
|---|---|---|---|---|
| IMPL | P3 | The idle bound counts only decoded body bytes, so a Transfer-Encoding: chunked client that trickles framing bytes without body bytes is refused 400 RequestTimeout, while the docs say a client that keeps sending is never cut off. | crates/gateway-s3/src/multipart\_body.rs:7 | check-advisory-adversary |
| IMPL | P3 | The threat model \(§14.5 write-path DoS and the §14.7 threat-to-test map\) does not record the new 30 s request-body inactivity defence or its regression test. | docs/design/architecture/14-threat-model.md:113 | check-advisory-security-review |
| IMPL | P3 | A torn single-shot PutObject still answers 500 InternalError, kept on purpose through RequestBodyError::untyped\_if\_torn, where 400 IncompleteBody would be the better answer. | crates/gateway-s3/src/dispatch.rs | build-notes |
| IMPL | P3 | The module is still named multipart\_body.rs although it now serves every route, because run-verify.sh cannot revert a patch that renames a source file. | crates/gateway-s3/src/multipart\_body.rs | build-notes |
| HUMAN | P3 | The completeness of the prior-art search \(merged and closed/rejected work on crates/gateway-s3\) cannot be independently confirmed, because the review target has one synthetic base commit, no remote and none of the cited commits. | brief.md:91 | check-review \(T4 Contribution NEEDS-HUMAN\) |

Proposed follow-up issues (IMPL P3):

* Say 'body bytes' rather than 'bytes' where the request-body idle bound is described \(multipart\_body.rs, 06-runtime-view.md:26\)
* Record the S3 request-body idle bound in threat model §14.5 and map s3\_request\_body\_idle in §14.7
* Answer a torn single-shot PutObject with 400 IncompleteBody instead of 500 \(confirm #1218 covers it\)
* Rename gateway-s3 multipart\_body.rs to request\_body.rs \(and teach run-verify.sh to handle renames\)

Notes: The patch meets the success criterion. Every gating gate passes, and the reviewer independently reproduced red \(17/17 silent clients unanswered\) and green \(4/4 new tests, 21/21 UploadPart tests\). C5 mutants is pending for the settled round, and T4-contribution is deferred to publish. The §6 \[human\] row about storage-lease liveness in the slow-client criterion looks already addressed by the current brief: the criterion now says "never cut off by this bound", 'What this does not promise' assigns lease liveness to #1363, and the PutObject control must stay under one storage chunk, which the test honours \(24,000 bytes under a 64 KiB chunk\). The human can likely tick that row, but must still do so before accepting. The only item that needs human authority this round is confirming the prior-art search.
