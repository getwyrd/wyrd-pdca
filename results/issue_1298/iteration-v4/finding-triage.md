**Would:** rebuild — 2 IMPL P0-P2 finding\(s\).  
**Today's rule (auto-iterate, as `pdca flow` applies it) decides:** rebuild.  
**Success criterion met (model's view):** yes.

| Type | Prio | Finding | Where | Source |
|---|---|---|---|---|
| IMPL | P2 | No test combines a lost commit with a sweep that needs several commits, so a regression that stops after the first losing batch and still answers Ok goes undetected. | crates/core/src/write.rs:985-999 \(tests at crates/custodian/tests/gc\_revoked\_lease\_sweep.rs:295, :340\) | check-advisory-adversary |
| IMPL | P2 | No test checks that the sweep's delete precondition uses the raw bytes it read rather than a re-encoding, so a non-canonical spelling of an expired lease is never exercised. | crates/core/src/write.rs:919-924, :971 | check-advisory-adversary |

Notes: All gating gates pass, and the reviewer, code and security advisories found nothing. C5 mutants is pending and T4-contribution is deferred to publish, so neither is a finding. Both open items are small test additions on production code the adversary confirmed correct, and they can go in one change: add a conflicting entry to the large leg \(e\)-style sweep, and add an expired lease in a non-canonical spelling. The §6 \[human\] item about revocation landing between the sweep's read and its delete was the plan-review finding. The brief has since been revised to cover it \(invariant, criterion \(d\), Scope\), and the patch closes it with per-entry byte preconditions. Leg \(d\) and the seeded DST race verify this, and that leg went red against the partial fix. The human can tick it as resolved rather than treat it as still open. This is the fourth auto-iteration \(auto\_iters=3\), so the max\_auto\_iters backstop may apply.
