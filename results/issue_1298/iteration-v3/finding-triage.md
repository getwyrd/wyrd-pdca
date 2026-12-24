**Would:** stop-for-human — 1 HUMAN finding\(s\).  
**Today's rule (auto-iterate, as `pdca flow` applies it) decides:** rebuild.  
**Success criterion met (model's view):** yes.

| Type | Prio | Finding | Where | Source |
|---|---|---|---|---|
| IMPL | P3 | No test covers a conflict in one batch followed by a later batch; a sweep that stops after the lone retries would still pass every test. | crates/core/src/write.rs:973-978 | advisory adversary |
| IMPL | P3 | No test covers a store error during a lone per-entry retry; a variant that treats that error as 'not deleted' and answers Ok passes every test. | crates/core/src/write.rs:974 | advisory adversary |
| HUMAN | P3 | Prior-art clearance for the affected paths, including merged history and closed or rejected work, cannot be independently confirmed from the supplied target. | brief.md:104 | reviewer \(check-review T4 Contribution NEEDS-HUMAN\) |

Proposed follow-up issues (IMPL P3):

* Test sweep\_expired\_leases with a conflict in an early batch followed by later batches
* Test that a store error on a lone conflict retry ends sweep\_expired\_leases with Err

Notes: All gating gates pass: xtask ci, T4 batch review \(0 blocking\) and the tikv feature build. Red-to-green was reproduced independently, 5/5 red on the base and 5/5 green with the patch, and diff coverage is 100%. C5 mutants is pending and T4-contribution is deferred to publish, so neither is listed. The §6 \[human\] item about revocation landing between the sweep's read and its delete looks already resolved, so I did not re-list it. The brief was revised to bring that case into scope as criterion \(d\), and the patch now deletes only when the entry still holds the exact bytes it read. The reviewer \(C5\) and the adversary both confirm this, and the seeded DST leg covers it. The human can tick it at sign-off. The reviewer's local CI rerun failed only because the synthetic target lacks the .github/advisory-db gitlink; the frozen full-CI log passes. Production does not call the sweep yet, so the human's fitness-to-purpose decision still stands.
