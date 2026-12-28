**Would:** rebuild — 3 IMPL P0-P2 finding\(s\); 3 HUMAN finding\(s\) held for the handover.  
**Today's rule (auto-iterate, as `pdca flow` applies it) decides:** rebuild.  
**Success criterion met (model's view):** yes.

| Type | Prio | Finding | Where | Source |
|---|---|---|---|---|
| IMPL | P1 | A store root that disappears between two listing pieces makes \`walk\` return an empty final page, so the client ends the listing as a short \`Ok\`. | crates/chunkstore-fs/src/lib.rs:633 | check-advisory-adversary |
| HUMAN | P1 | A compromised D server can now make the custodian accept tens of millions of ids \(about 1.3 GB in 4 s measured; \~160 GB extrapolated over the budget\) because the old 4 MiB ceiling on caller memory is gone. | crates/chunkstore-grpc/src/client.rs:228-245 | check-advisory-adversary \(also deferred §6 memory finding\) |
| IMPL | P2 | Two architecture-doc statements are wrong: the threat model says #1327 'left the size', and the building-block view says 'two limits remain' and omits the five-minute budget. | docs/design/architecture/14-threat-model.md:180-181 | check-advisory-adversary |
| IMPL | P2 | \`accept\_piece\` does not enforce the \`page\_limit\` the client sent: it asked for at most 65,536 ids and accepted 170,000 per answer. | crates/chunkstore-grpc/src/client.rs:365 | check-advisory-adversary |
| HUMAN | P2 | No tracker issue exists for the out-of-scope whole-listing memory deferral, and the threat model still says 'no issue tracks that yet'. | docs/design/architecture/14-threat-model.md:181 | check-review T4 Contribution \(also build-notes NEEDS-HUMAN, deferred §6 row\) |
| HUMAN | P2 | The five-minute whole-listing budget is fixed in the deployed custodian \(no CLI or config wiring\), and being per listing it can delay repair and clean shutdown by up to 300 s per D server. | crates/chunkstore-grpc/src/client.rs:207 | check-advisory-adversary \(also deferred §6 repair-delay findings, reviewer validation row\) |

Notes: Every gating gate passes; C5-mutants is pending for the settled round, so mutation resistance is still unassessed, and the deferred §6 C5 item reduces to that. The three §6 brief-level findings \(fleet-wide impact overstated, liveness promise vs filesystem work, missing seeded simulation\) appear resolved by the current brief text and the new DST property 10, so they are not listed. The deferred 'one failed piece discards the listing' findings were addressed in part: shed \(RESOURCE\_EXHAUSTED\) pieces are now retried within the budget, but other transient errors still end the call, and the human should confirm that is enough. The reviewer's local full-CI rerun failed only on a snapshot missing the advisory-db gitlink; the frozen CI run is green.
