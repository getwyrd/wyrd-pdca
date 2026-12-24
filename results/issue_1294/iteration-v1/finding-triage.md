**Would:** rebuild — 1 IMPL P0-P2 finding\(s\); gating gate red: T4 batched multi-pass rubric review \(3x codex, union, triaged\); 1 HUMAN finding\(s\) held for the handover.  
**Today's rule (auto-iterate, as `pdca flow` applies it) decides:** rebuild.  
**Success criterion met (model's view):** yes.

| Type | Prio | Finding | Where | Source |
|---|---|---|---|---|
| IMPL | P0 | The new test fixture \`Served\` discards the spawned server's JoinHandle, so dropping it removes the chunk directory while the server task keeps running; this keeps the gating T4 batch review red. | crates/server/tests/s3\_write\_conditions.rs:100 | T4 batched multi-pass rubric review \(gating\); also check-review T3/T4/T5 and the advisory code review |
| HUMAN | P2 | DeleteObject's two DELETE-only conditions \(\`x-amz-if-match-last-modified-time\`, \`x-amz-if-match-size\`\) rest on Plan's reading of the maintainer's approval; #1300 does not name them. | brief.md:58-61 | open-items §6 \(plan review\); reviewer Validation row |
| IMPL | P3 | With a large stock-SDK PUT body \(8–64 MiB\), a refusal from the head often loses its S3 error code, and sometimes all of its response; this is pre-existing and shared with KeyTooLongError. | crates/gateway-s3/src/dispatch.rs:305-312 | advisory adversary |
| IMPL | P3 | The patch's tests do not cover a Complete with an empty or unsigned condition, or the stock SDK \`complete\_multipart\_upload\(\).if\_none\_match\` and \`delete\_object\(\).if\_match\` forms; the adversary found them all refused by hand. | crates/server/tests/s3\_write\_conditions.rs | advisory adversary |
| IMPL | P3 | The C4-verify gate row says '7 test\(s\) ran red', but its log shows 1 passed and 6 failed; the passing one is the control, which is green by design. | — | advisory adversary \(about the C4-verify gate\) |

Proposed follow-up issues (IMPL P3):

* S3 gateway: head-time refusals lose the error code on large in-flight request bodies
* Add SDK and unsigned-header cases for Complete and DeleteObject to s3\_write\_conditions
* run-verify.sh: report failing tests, not all tests run, as the red count

Notes: The red→green proof was reproduced independently by the reviewer and the adversary: 6 of 7 tests fail on the base and 7 of 7 pass with the patch. Security review found nothing. The only gating failure is the test fixture's JoinHandle convention, reported three times by the batch gate and repeated by T3/T5 and the code review; it is one finding here. The §6 human item on Complete's withheld-body ordering appears resolved: brief criterion \(e\) now includes that case, and the adversary confirmed by mutation that the test catches a body read before the refusal. The human can tick it at sign-off. C5 mutants is pending and T4-contribution is deferred to publish; neither is a finding.
