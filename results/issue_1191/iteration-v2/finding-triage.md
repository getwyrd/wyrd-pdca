**Would:** rebuild — 3 IMPL P0-P2 finding\(s\); gating gate red: T4 batched multi-pass rubric review \(3x codex, union, triaged\); 1 HUMAN finding\(s\) held for the handover.  
**Today's rule (auto-iterate, as `pdca flow` applies it) decides:** rebuild.  
**Success criterion met (model's view):** yes.

| Type | Prio | Finding | Where | Source |
|---|---|---|---|---|
| IMPL | P0 | The gating T4 batch-review gate is red, with three unchecked convention findings that reduce to the two test-fixture issues listed below. | crates/server/tests/s3\_request\_body\_idle.rs:137 | T4 batched multi-pass rubric review \(gate\) |
| IMPL | P2 | The test fixture discards the serving task's JoinHandle, so dropping \`Served\` removes its chunk directory without aborting the serve loop. | crates/server/tests/s3\_request\_body\_idle.rs:137 | T4 batch review; reviewer T5; advisory code-review |
| IMPL | P2 | The TCP connects, writes and shutdown in \`send\_paced\`/\`send\_part\` run before \`read\_reply\` starts its deadline and have no timeout of their own. | crates/server/tests/s3\_request\_body\_idle.rs:424 | T4 batch review; reviewer T5; advisory code-review |
| IMPL | P3 | The threat model's write-path DoS mitigation \(§14.5\) and §14.7 do not mention the new 30 s request-body inactivity bound or its regression test. | docs/design/architecture/14-threat-model.md:113 | advisory security-review |
| IMPL | P3 | No test leg covers a PutObject that stalls after a storage chunk is staged, or a stalled request on a keep-alive connection. | crates/server/tests/s3\_request\_body\_idle.rs:659 | advisory adversary |
| HUMAN | P3 | Round 1 deferred a §6 human item saying the slow-client success criterion implicitly promised storage-lease liveness outside the fix. | brief.md:25 | open-items §6 \(deferred from round 1\) |

Proposed follow-up issues (IMPL P3):

* Update threat model §14.5/§14.7 for the S3 request-body inactivity bound
* Add multi-chunk PutObject stall and keep-alive legs to s3\_request\_body\_idle

Notes: The reviewer and the adversary each independently reproduced red→green: all 13 quiet-client legs across the ten operations fail by assertion on the base and pass with the fix, and both slow-client controls succeed. Full xtask CI, the TiKV compile check and diff coverage \(97.5%\) pass. C5 mutants is pending and the contribution check is deferred to publish. The only gating failure is test-fixture hygiene, which both P2 IMPL findings cover; the adversary found no failure behind them in practice. Build notes raise a choice for the human: a torn single-shot PutObject keeps today's 500 InternalError, as the brief requires, with #1218 owning any change. The deferred lease-liveness §6 item appears to be settled by the revised brief and only needs the human's tick.
