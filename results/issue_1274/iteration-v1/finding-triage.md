**Would:** rebuild — 5 IMPL P0-P2 finding\(s\); gating gate red: T4 batched multi-pass rubric review \(3x codex, union, triaged\); 2 HUMAN finding\(s\) held for the handover.  
**Today's rule (auto-iterate, as `pdca flow` applies it) decides:** rebuild.  
**Success criterion met (model's view):** no.

| Type | Prio | Finding | Where | Source |
|---|---|---|---|---|
| IMPL | P0 | The T4 batched rubric-review gate is red, with 6 unchecked blocking entries. | results/issue\_1274/review-batch.md | T4 batched multi-pass rubric review \(gating\) |
| IMPL | P1 | For chunks of more than 30 fragments, such as RS\(16,16\) or RS\(20,11\), fragment writes start after the metadata fault because the \`faulted\` flag is checked only once per chunk. | crates/core/src/write.rs:514 | C5 reviewer; advisory adversary; advisory code-review; T4 batch-review \(3 BUG entries\) |
| IMPL | P1 | No seeded Tier-0 DST scenario covers a metadata fault \(failed lease, renewal read or renewal commit\) during a buffered PUT; the new tests use fixed Tokio schedules only. | crates/core/tests/buffered\_metadata\_fault\_drains.rs:283 | T5 reviewer; advisory adversary; advisory code-review; T4 batch-review \(2 TEST-GAP entries\) |
| HUMAN | P1 | The new drain has no bound on the cluster write path: \`connect\_fanout\` uses a gRPC client with no request deadline, so a PUT that used to report a metadata error can now hang behind a silent D server. | crates/server/src/cli/store.rs:151 | advisory adversary |
| IMPL | P2 | The seeded abuse case for the metadata-error drain is missing: it needs concurrent GC, and assertions that the failed write publishes nothing and referenced fragments survive. | crates/dst/tests/network.rs:1836 | advisory security-review |
| IMPL | P2 | The docs and the function comment say a refused renewal also starts no further fragment write, but the Conflict branch never sets \`faulted\` and still begins leased, unpolled chunks. | docs/design/architecture/06-runtime-view.md:24 | advisory adversary |
| HUMAN | P3 | The brief's prior-art check \(merged history and closed or rejected work on the affected paths\) cannot be verified independently from the one-commit target. | brief.md:62 | T4 Contribution reviewer |

Notes: The core fix holds: every chunk-store call already made is awaited after all three metadata faults, the metadata error is preserved, \(e\) is unchanged, and xtask ci and red→green pass. The criterion is still not met because \(d\) and the docs' stop promise fail above 30 fragments, the docs misdescribe the refused-renewal ending, and the gating T4 review is red. The two \[human\] §6 rows on intra-chunk cancellation and store quiescence are plan-review findings the revised brief already resolves \(it names the intra-chunk exception and promises only client-call completion\); they look stale and can be ticked, so they are not listed. C5 mutants is pending and T4 contribution is deferred to publish; neither is a finding.
