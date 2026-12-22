**Would:** rebuild — 2 IMPL P0-P2 finding\(s\); gating gate red: T4 batched multi-pass rubric review \(3x codex, union, triaged\); 4 HUMAN finding\(s\) held for the handover.  
**Today's rule (auto-iterate, as `pdca flow` applies it) decides:** rebuild.  
**Success criterion met (model's view):** yes.

| Type | Prio | Finding | Where | Source |
|---|---|---|---|---|
| IMPL | P0 | The gating T4 batch review is red: the new concurrent buffered renewal path has no seeded Tier-0 DST test that interleaves due renewal, in-flight fragment writes and a concurrent custodian sweep. | crates/core/tests/buffered\_lease\_renewal.rs:176 | T4-batch-review gate \(3 passes\); also reviewer T5 Judgment, advisory code-review, advisory security-review, advisory adversary |
| HUMAN | P1 | With full concurrent fan-out on a bandwidth-bound link, chunks can all complete near the end of the data phase, so no progress point arrives before the TTL and a large gateway PUT still answers Conflict. | crates/core/src/write.rs:310 | advisory adversary |
| IMPL | P2 | The patch's early return on a refused renewal is untested: a mutant that keeps writing after refusal passes every test, because the commit-instant check still answers Conflict. | crates/core/src/write.rs:318 | advisory adversary |
| HUMAN | P2 | The brief's production-reach claim is wrong: both \`wyrd put\` CLI callers pass a frozen \`// 0\` clock and never had this defect, and the only real-clock caller, \`Gateway::put\_object\`, serves just the 11-byte demo. | crates/server/src/cli/put\_get.rs:124 | advisory adversary |
| HUMAN | P2 | Decide whether to accept that a Gateway PUT running past its real 30-second TTL is unexercised and rests only on shared-code reading and compile evidence. | crates/server/src/lib.rs:311 | reviewer C4 Verification \(red→green\) |
| IMPL | P3 | The C4 diff-coverage gate is unverifiable: it hit its 7200 s timeout while measuring wyrd-server, so no changed-line coverage figure exists. | gate-logs/C4-diff-cov.log:103 | C4-diff-cov gate |
| IMPL | P3 | The C4-verify gate message reports '3 test\(s\) ran red', but only 2 did; the stall guard is green on both legs by design. | gate-logs/C4-verify.log | advisory adversary |
| HUMAN | P3 | Confirm the prior-art disposition \(merged and closed/rejected work on the affected files\), which the one-commit review snapshot cannot corroborate. | brief.md:125 | reviewer T4 Contribution |

Proposed follow-up issues (IMPL P3):

* Fix C4 diff-cov timeout on wyrd-server measurement
* C4-verify: count only tests that actually failed on the red leg

Notes: The binding criterion is met: both helpers go red→green \(independently reproduced\), the reads are byte-identical, and the existing buffered\_lease\_lapse tests pass unmodified. The round still fails on the gating T4 coverage gap. Five sources report that same Tier-0 DST gap; it is listed once above. The two brief-level \[human\] items in §6 \(streaming liveness band and fragment-vs-chunk progress\) are plan-review findings that the revised brief already absorbed: it now states the TTL/2–TTL band and defines a progress point as a completed chunk. They are therefore not listed again, but the human may want to tick them off. The build notes also observe that the commit-instant lease check is no longer independently exercised through the helpers, a possible follow-up. C5 mutants are still pending for the settled round.
