**Would:** rebuild — 1 IMPL P0-P2 finding\(s\).  
**Today's rule (auto-iterate, as `pdca flow` applies it) decides:** rebuild.  
**Success criterion met (model's view):** yes.

| Type | Prio | Finding | Where | Source |
|---|---|---|---|---|
| IMPL | P2 | No test covers a store fault on the one-at-a-time conflict retry: replacing the \`?\` at write.rs:973 so an Err counts as 'not deleted' keeps every test and both DST legs green. | crates/core/src/write.rs:973 \(test at crates/custodian/tests/gc\_revoked\_lease\_sweep.rs:582\) | check-advisory-adversary |

Notes: The \[human\] §6 item \(revocation between the sweep's read and delete\) comes from plan review. The brief has since been revised to cover it: the invariant, criterion \(d\) and the Scope. The patch now conditions each delete on the exact bytes read \(write.rs:1022\), and test \(d\) plus the seeded DST leg pass. It looks resolved, so I have not re-listed it, but the human should confirm and tick it at sign-off. All gating gates pass and every reviewer is clean apart from the adversary's test gap, so the shipped behaviour is correct. C5 mutants is still pending for the settled round; the reviewer's own native run found 0 surviving mutants out of 17. Diff coverage is 41 of 41 instrumentable lines, but 102 changed production lines were not scored. The reviewer's local full-CI rerun failed only because of the synthetic index's missing advisory-db; the frozen C4 run is green. This is auto-iteration 5, and the remaining item is a small test-only gap.
