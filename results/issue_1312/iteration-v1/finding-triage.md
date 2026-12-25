**Would:** rebuild — 1 IMPL P0-P2 finding\(s\); gating gate red: T4 batched multi-pass rubric review \(3x codex, union, triaged\); 1 HUMAN finding\(s\) held for the handover.  
**Today's rule (auto-iterate, as `pdca flow` applies it) decides:** rebuild.  
**Success criterion met (model's view):** no.

| Type | Prio | Finding | Where | Source |
|---|---|---|---|---|
| IMPL | P0 | Bucket delete still gives different answers for a refused and a damaged session on a store whose \`scan\` is not in key order; the patch has no sort and no descending-scan regression. | crates/server/src/container\_delete.rs:226 | T4-batch-review \(gating, 2 entries for one defect\); reviewer C5; adversary; advisory code-review |
| HUMAN | P2 | The brief's reason for dropping the doubt \('no batch that required those bytes can land'\) is false if the slot is repaired: staging answers SlotLost with nothing in doubt, yet the held batch can later commit, and \`commit.rs\` applies the opposite rule. | crates/core/src/multipart/stage.rs:2374-2376 | advisory adversary |

Notes: The literal criterion is met: the new tests go red to green, bucket-delete and outside-\`mpu:\` cases reproduce independently, and \`cargo xtask ci\` passes. The invariant still breaks under unordered scans, and the gating T4 batch review is red. The live scan-order risk is low, because redb, TiKV and FDB all scan in key order today. The fix is to sort the session rows by key before judging them, as \`multipart.rs:742\`/\`:806\` already do, and to add a descending-scan case. The last §6 item \(rows\_under prefix guard\) is the plan-review finding the brief already accepted. The patch implements the prefix check and the negative case, both verified red to green by the reviewer and the adversary, so I left it out as resolved; untick it in §6. The C4-verify 'ran red' count is overstated: 7 of 14 failed without the fix, not 14, though the red is genuine. C5-mutants is still pending, and T4-contribution is deferred to publish.
