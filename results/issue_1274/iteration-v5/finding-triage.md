**Would:** rebuild — 1 IMPL P0-P2 finding\(s\); 2 HUMAN finding\(s\) held for the handover.  
**Today's rule (auto-iterate, as `pdca flow` applies it) decides:** rebuild.  
**Success criterion met (model's view):** yes.

| Type | Prio | Finding | Where | Source |
|---|---|---|---|---|
| HUMAN | P1 | \`wyrd put --endpoints\` now has a fixed 60 s timeout per fragment write, with no flag to change it, though the brief puts a deadline on these writes out of scope; PUTs to a D server allowed more than 60 s now fail where they used to succeed. | crates/server/src/cli/store.rs:156 | check-advisory-adversary; §6 deferred HUMAN rows \(unbounded drain / fixed time limit\) |
| IMPL | P2 | The regression test for the whole-call write limit almost always passes with the fix removed, because the paused clock lets the channel timer fire before response headers arrive. | crates/server/tests/gateway\_cluster.rs:381 | check-advisory-adversary |
| IMPL | P3 | No test would notice the redb arm of \`wyrd put\` going back to a timeout-free \`connect\_fanout\` dial. | crates/server/src/cli/put\_get.rs:230 | check-advisory-adversary |
| HUMAN | P3 | Prior-art clearance \(merged history and closed or rejected work\) for the affected paths cannot be independently confirmed from the synthetic single-commit history. | brief.md:62 | check-review T4 Contribution |

Proposed follow-up issues (IMPL P3):

* Test \`wyrd put --endpoints\` end to end against a silent D server

Notes: All gating gates pass, and the reviewer, code and security reviewers find no defect. The core drain criterion \(a\)–\(e\) is shown red→green with six hand mutations caught. The many deferred HUMAN rows about an unbounded hang are mitigated by the 60 s timeout, so they collapse into the single timeout-scope decision above; if the timeout is dropped, they come back. The two plan-review HUMAN rows \(fragment cancellation inside a chunk; client-call vs remote quiescence\) appear resolved by the brief's revision and the reviewer's C1/T2 passes, but still need ticking in §6. Context for that decision: the client timeout also now reaches the custodian's repair writes, and get/delete/health still lack a whole-call bound. This is round 5, bundle 10 of 6 under a cap override, with a \~100 KB patch. C5 mutants are still pending.
