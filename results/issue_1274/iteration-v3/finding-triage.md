**Would:** rebuild — 2 IMPL P0-P2 finding\(s\); gating gate red: T4 batched multi-pass rubric review \(3x codex, union, triaged\); 2 HUMAN finding\(s\) held for the handover.  
**Today's rule (auto-iterate, as `pdca flow` applies it) decides:** rebuild.  
**Success criterion met (model's view):** yes.

| Type | Prio | Finding | Where | Source |
|---|---|---|---|---|
| HUMAN | P1 | After a metadata fault, the new drain waits without limit, so one connected but silent D server keeps the PUT from ever returning the metadata error it used to return at once. | crates/core/src/write.rs:581 | T3 Runtime \(reviewer\); T4 batched multi-pass review \(3 of 4 blocking entries\); advisory adversary; advisory code review; advisory security review; deferred earlier-round HUMAN rows |
| IMPL | P2 | The seeded GC coverage check reads \`reclaimed\` after awaiting the deferred commit, so a deletion made after the PUT returned can count as reclamation before return. | crates/dst/tests/network.rs:2155 | T5 Judgment \(reviewer\); T4 batched multi-pass review \(TEST-GAP entry\); advisory adversary; advisory code review; advisory security review |
| IMPL | P2 | The doc says that a failed fragment write with no failed metadata call returns the fragment's error, but with more than 30 fragments a metadata fault arriving while lower-numbered fragments are still open returns the metadata error instead. | crates/core/src/write.rs:500-502 | advisory adversary |
| IMPL | P3 | The gateway's \`put\_object\` doc says a lost lease 'waits out the writes already in flight', but leased chunks not yet begun are written too. | crates/server/src/lib.rs:304-306 | build-notes \(builder\) |
| HUMAN | P3 | The prior-art and rejected-work clearance cannot be verified independently, because the supplied history is one synthetic commit with no remote or PR records. | brief.md:62 | T4 Contribution \(reviewer\) |

Proposed follow-up issues (IMPL P3):

* Tighten gateway put\_object doc on what a lost lease waits for

Notes: The T4 batch-review gate is red, but all four of its entries are the unbounded-drain HUMAN item and the GC-sampling IMPL item above, not a test or compile failure. It will stay red until the drain finding is either fixed or recorded-rejected in review-rejected.md with a tracked issue, and the builder cannot write that file. The reviewer and the adversary both confirm the success criterion: red→green reproduced, six hand mutants caught, \`cargo xtask ci\` green. Two §6 \[human\] rows, 'mixed-failure criterion overlooks cancellation inside each chunk' and 'store-quiescence invariant exceeds what the test can establish', were resolved by the 2026-12-28 plan-review revision of the brief, so I left them out as stale. The Validation row repeats that same already-decided trade-off, so I treated it as the standing reminder. C5 mutants are pending and the contribution check is deferred; neither is a finding. Leftover pending leases are already tracked as #1301.
