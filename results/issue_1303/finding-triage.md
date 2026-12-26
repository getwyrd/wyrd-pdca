**Would:** stop-for-human — 1 HUMAN finding\(s\).  
**Today's rule (auto-iterate, as `pdca flow` applies it) decides:** stop-for-human.  
**Success criterion met (model's view):** yes.

| Type | Prio | Finding | Where | Source |
|---|---|---|---|---|
| HUMAN | P2 | The deployed custodian never runs rebalance, so this fix does not yet reach an operator. | crates/server/src/custodian.rs:547-556 | open-items \(deferred from an earlier round\) |
| IMPL | P3 | No test checks that unreadable drain records are named before any other work in the pass, which the comment at rebalance.rs:187 promises. | crates/custodian/src/rebalance.rs:187 | check-advisory-adversary |

Proposed follow-up issues (IMPL P3):

* Test that rebalance names unreadable drain records before a later store fault aborts the pass

Notes: All gating gates pass: xtask ci, the batch review with 0 findings, and tikv clippy. Red→green covers 8 tests and diff coverage is 96.4%. The reviewer, code review and security review found no defects. The round-2 findings \(counter and action untested, wrong remedy text, prior art\) are fixed and independently confirmed. Two older §6 items look resolved and only need ticking: - The two-keys-one-server hold-vs-drain conflict: the brief now decides that the readable row wins \(Decision 1\), and case \(f\) tests it. - The C5 mutant-adequacy item: C5-mutants now passes with 6 caught, 5 unviable and 0 survivors, and the reviewer's own sweep agrees. Other points for sign-off: - The refused-value leg is shown only against the seam's typed error, through a test wrapper, because no shipped store refuses values yet \(#1282\). - \`reconciliation\_status\` still reports \`Pending\` or \`Satisfied\` for a server whose record is unreadable. The brief puts this out of scope. - The builder left scratch clones and caches under /var/tmp/pdca/.../pdca-builder-1303-\* that need manual cleanup.
