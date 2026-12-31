**Would:** rebuild — 2 IMPL P0-P2 finding\(s\); gating gate red: T4 batched multi-pass rubric review \(3x codex, union, triaged\); 1 HUMAN finding\(s\) held for the handover.  
**Today's rule (auto-iterate, as `pdca flow` applies it) decides:** rebuild.  
**Success criterion met (model's view):** yes.

| Type | Prio | Finding | Where | Source |
|---|---|---|---|---|
| IMPL | P0 | The 60 s client timeout added for \`wyrd put --endpoints\` uses tonic's channel timeout, which stops once response headers arrive, so a D server that sends headers and then stalls can still hold the metadata-error drain forever. | crates/server/src/cli/store.rs:179 | T4 batched multi-pass rubric review \(gating, 3 duplicate reports\); check-review C5/T3; advisory code-review; advisory security-review; advisory adversary |
| HUMAN | P1 | The patch adds a fixed, non-configurable 60 s request timeout to every \`wyrd put --endpoints\` fragment write. The brief's scope excludes a deadline on these writes, while the deferred findings from earlier rounds ask the human to choose between accepting the unbounded drain and bounding it. | crates/server/src/cli/store.rs:155 | advisory adversary; deferred HUMAN findings from rounds 2–3 \(write.rs:573/581, store.rs:151\); check-review Validation row |
| IMPL | P2 | No test exercises the line that makes \`wyrd put --endpoints\` use the bounded dial: reverting it to \`connect\_fanout\` leaves every test green. | crates/server/src/cli/put\_get.rs:227 | advisory adversary; C4 diff coverage \(only MISS line\) |
| IMPL | P3 | The runtime-view text describes what \`wyrd put --endpoints\` answers 'after a lost lease', but that command's clock always reads 0, so only a failed lease can start the wait there. | docs/design/architecture/06-runtime-view.md:34 | advisory adversary |
| IMPL | P3 | Two comments are stale: the gateway's put\_object doc still says a lost lease only 'waits out the writes already in flight', and s3\_role.rs says it mirrors cluster\_put's connect\_fanout, which cluster\_put no longer uses. | crates/server/src/lib.rs:305 | advisory adversary |

Proposed follow-up issues (IMPL P3):

* Correct the 06-runtime-view wording about lost leases for wyrd put --endpoints
* Refresh stale comments in server lib.rs put\_object and s3\_role.rs after #1274

Notes: Everyone agrees the core drain in lease\_and\_write works: it reproduces red→green, the reviewer and adversary both verified it, and xtask ci is green. The open defects all concern the 60 s CLI timeout added in iteration 4, which the brief arguably puts out of scope. The human should settle the HUMAN scope question first; if the timeout is dropped, the P0 and P2 timeout findings and the 06-runtime-view timeout paragraph go away with it. Two §6 items, the mixed-failure cancellation and store-quiescence plan-review findings, were already resolved by the brief's plan-review revision and can be ticked; they are not listed here. Auto-iterations are at 3, so a further rebuild may hit max\_auto\_iters. C5-mutants is pending and T4-contribution is deferred to publish; neither is a finding.
