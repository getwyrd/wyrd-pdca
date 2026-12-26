**Would:** rebuild — 0 IMPL P0-P2 finding\(s\); gating gate red: T4 batched multi-pass rubric review \(3x codex, union, triaged\); 1 HUMAN finding\(s\) held for the handover.  
**Today's rule (auto-iterate, as `pdca flow` applies it) decides:** stop-for-human.  
**Success criterion met (model's view):** yes.

| Type | Prio | Finding | Where | Source |
|---|---|---|---|---|
| HUMAN | P1 | The adoption commit at premark.rs:605 omits the refused vacated mark's precondition before \`settle\` runs at :617, so a raced or expired mark can let GC reclaim the vacated fragment inside its reader grace, and a crash or an unknown adoption outcome can leave it unsettled for good. | crates/custodian/src/premark.rs:605 | T4-batch-review \(gating gate, 3 blocking rows\) + check-review C5 + advisory adversary + advisory security |
| IMPL | P3 | The threat model \(14-threat-model.md:103 and §14.9 at :186\) still states the reader-safe grace mitigation without the adoption/settle exception that 06-runtime-view.md:44 now documents. | docs/design/architecture/14-threat-model.md:103 | advisory security review |
| IMPL | P3 | The size backstop flags 232 KB of production logic across 16 files and recommends a split. | — | size backstop |

Proposed follow-up issues (IMPL P3):

* Record the premark adoption/settle grace gap and limited §14.7 coverage in the threat model
* Make the size backstop count added and removed production lines, not diff context

Notes: The new test file goes red→green \(63 fail before the fix, 123 pass after\), \`cargo xtask ci\` is green, and all three round-2 bugs are fixed and mutation-checked by the adversary. The only gating red, T4-batch-review, consists entirely of the adoption/settle gap that the brief excludes from this round. A rebuild cannot clear it: the human must accept it and supply a tracking issue number for a \`deferred:\` marker at premark.rs:605 \(which would settle the rows\), or record rejections. The live route's red-gate rule would otherwise rebuild pointlessly. Reach looks latent: no shipped store emits the refusal yet, and the adversary found no shipped writer that races such a mark. The validation row's point that only test-local wrappers exercise the refusal matches the brief's stated production reach \(#674 wires the stores\). C4-verify's '123 ran red' overstates the result: 63 failed and 60 passed, as expected. C5-mutants is still pending.
