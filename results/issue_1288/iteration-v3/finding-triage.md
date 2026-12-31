**Would:** stop-for-human — 2 HUMAN finding\(s\).  
**Today's rule (auto-iterate, as `pdca flow` applies it) decides:** rebuild.  
**Success criterion met (model's view):** yes.

| Type | Prio | Finding | Where | Source |
|---|---|---|---|---|
| HUMAN | P1 | A pending-entry removal that never answers still holds back a published write's success until the store's own deadline \(50 s on TiKV, 10 s on FoundationDB\), so a client with a shorter timeout sees a failure and may retry. | crates/core/src/write.rs:487 | advisory adversary; deferred finding from an earlier round \(§6\) |
| HUMAN | P2 | 1288 is only partly fixed on purpose: cleanup of leftover pending entries is assigned to #1301, and in the default deployment \(no \`--gc-expired-pending\`\) nothing ever removes them. | brief.md:40-46 | §6 open item \(plan review\); reviewer Validation row |
| IMPL | P3 | The patch makes the existing doc comment on \`sweep\_expired\_leases\` false: it says the module has no \`tracing\` seam, but the patch now adds \`tracing::warn\!\` at write.rs:489. | crates/core/src/write.rs:1080 | advisory adversary |

Proposed follow-up issues (IMPL P3):

* Reword sweep\_expired\_leases doc: drop the stale 'no tracing seam' claim in core::write

Notes: All gating gates pass. C5 mutants is pending for the settled round, and the contribution check is deferred to publish. The reviewer, code-review and security advisories found no implementation defects. The adversary re-ran the red→green check per call site and could not refute the fix. Two §6 items look already discharged and are left out of the findings. First, the warning-criterion objection: the brief was revised, and the patch reports "may have been left" with the attempted count, tested in both CommitUnknownResult forms. Second, the T5 prior-art concern: the reviewer and builder checked merged history and all 595 closed PRs by path. The human may want to tick both off in §6. Separately, the brief's Scope overstates that a leftover "costs no bytes": with \`--gc-expired-pending\` on, #1314 can delete a named fragment. The patch's text is correct here, and the PR text should name both #1301 and #1314. Finally, a publishing commit that lands but answers CommitUnknownResult still returns an error, as criterion \(e\) requires; the human should know that this residual form of #1288's symptom remains.
