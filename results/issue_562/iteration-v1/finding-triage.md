**Would:** rebuild — 4 IMPL P0-P2 finding\(s\); gating gate red: T4 batched multi-pass rubric review \(3x codex, union, triaged\); 1 HUMAN finding\(s\) held for the handover.  
**Today's rule (auto-iterate, as `pdca flow` applies it) decides:** rebuild.  
**Success criterion met (model's view):** yes.

| Type | Prio | Finding | Where | Source |
|---|---|---|---|---|
| IMPL | P0 | The T4 batched rubric review gate is red \(gating\), with 6 blocking entries that reduce to two concerns: missing seeded DST coverage and unbounded fixture awaits. | — | T4-batch-review gate |
| IMPL | P1 | The new concurrent redial and fleet re-entry path has no seeded Tier-0 DST coverage for mixed retry outcomes, staggered recovery, later probe failure, and GC preserving evidence until the whole fleet is back. | crates/server/src/custodian.rs:281 | reviewer C5 / T4-batch-review / advisory code-review / advisory security-review |
| IMPL | P1 | No test covers a redial pass in which one absent server connects and another does not, so a mutant that adds a break after the first connect, and brings #562 back, passes every test. | crates/server/src/custodian.rs:289 | advisory adversary |
| IMPL | P2 | The fixture helpers put, lose and write\_object await gRPC connects and RPCs without any deadline, outside every BOUND check. | crates/server/tests/custodian\_reconnects\_a\_peer.rs:220 | reviewer T5 / T4-batch-review / advisory code-review |
| IMPL | P3 | Several comments are stale or unformatted: custodian\_gc.rs:968-971, :1024 and :1556 still say connect\_fleet drops a down server; custodian\_role.rs:398 is an unwrapped 140-column line; the pass-bound doc at custodian.rs:797-799 omits health probes; reconstruction.rs:108-120 still describes unreachable as probe-only. | crates/server/tests/custodian\_gc.rs:968 | advisory adversary / build-notes |
| HUMAN | P3 | The brief's prior-art claim \(no commit names #562, no open PR, no rejected attempt\) could not be confirmed, because the review snapshot has no remote or history. | brief.md:76 | reviewer T4 Contribution |

Proposed follow-up issues (IMPL P3):

* Refresh stale connect\_fleet/unreachable comments and the pass-bound doc after #562

Notes: The behavioural success criterion is met: red→green is independently reproduced \(3 of 5 legs red on base, 5 of 5 green\), legs \(a\)-\(d\) and the restore leg pass, and cargo xtask ci is green in the frozen evidence. The round is held by the red T4 gate and the adversary's mutant gap. The §6 \[human\] item on the multi-peer timeout scope is stale: the Plan-review revision already limited the bound to retry dials and added leg \(d\), and C1 passes. The adversary measured that peers which accept connections but never answer now push passes from 1 s to about 7 s apart \(about 30 s at the default timeout\), because they rejoin the serial health probes. Build-notes mention this only loosely; it falls under the human's fitness/latency acceptance, and no issue yet asks for concurrent probes. Build-notes also warn that 13 existing test calls in five test files changed, so the brief's 'shares no file with another bundle' may not hold. Build-notes say a DST test is not possible because the simulator drives passes rather than the run loop; the adversary disputes this.
