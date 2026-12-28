**Would:** rebuild — 3 IMPL P0-P2 finding\(s\); gating gate red: T4 batched multi-pass rubric review \(3x codex, union, triaged\); 3 HUMAN finding\(s\) held for the handover.  
**Today's rule (auto-iterate, as `pdca flow` applies it) decides:** rebuild.  
**Success criterion met (model's view):** no.

| Type | Prio | Finding | Where | Source |
|---|---|---|---|---|
| IMPL | P0 | The filesystem store checks continuity only by the cursor chunk's directory name. If the root is replaced or recreated, for example by a write to the cursor's chunk or by swapping in an older copy, the walk ends as a short Ok instead of an error. | crates/chunkstore-fs/src/lib.rs:647 | T4 batched multi-pass rubric review \(gating, 3 blocking rows, same defect\); reviewer C5; advisory adversary, code-review and security-review |
| IMPL | P1 | The root-loss regression test misses the failing input: its rewrite leg writes chunk 3 while the cursor names chunk 1, and it has no older-copy root swap. | crates/chunkstore-fs/tests/conformance.rs:291 | advisory adversary; reviewer C5; advisory code-review and security-review |
| HUMAN | P1 | Whole-listing memory in the custodian is now unbounded \(about 160 GB extrapolated from a compromised peer within the budget\), and no tracker issue is filed or linked for the out-of-scope deferral. | docs/design/architecture/14-threat-model.md:178 | reviewer T4 Contribution; advisory adversary; build-notes external dependency; deferred earlier-round findings |
| IMPL | P2 | The architecture doc and code comments promise that a root removed, unmounted or replaced between pieces fails the listing, which the code does not yet guarantee. | docs/design/architecture/05-building-block-view.md:197 | advisory adversary; reviewer C5 |
| HUMAN | P2 | GC lists servers serially inside the custodian loop with a fixed, non-configurable five-minute budget per listing, not per pass, so repair and scrub can wait much longer than before. | crates/custodian/src/gc.rs:829 | deferred earlier-round findings \(custodian.rs:793/861/885, client.rs:207, connector.rs:17\); build-notes known limits |
| IMPL | P3 | A root already missing or unmounted when a listing starts still lists as empty rather than as an error, so GC can take 'holds nothing' for truth. | crates/chunkstore-fs/src/lib.rs:783 | build-notes known limits |
| HUMAN | P3 | Any non-shed transient failure on one piece still discards the whole listing and restarts from piece 1 at the next pass. | crates/chunkstore-grpc/src/client.rs:315 | deferred earlier-round findings |

Proposed follow-up issues (IMPL P3):

* chunkstore-fs: fail listing when store root is missing or unmounted at listing start

Notes: The 400,000-id red→green, CI, DST \(50 seeds\), diff coverage and the TiKV gates all pass, so the core message-size cause is fixed. The complete-or-error half of the criterion and invariant fails on root replacement, and T4 batch review is red on that one consolidated defect. C5-mutants is pending and T4-contribution is deferred to publish; neither is listed. Three earlier brief-review HUMAN items in §6 \(fleet impact overstated, liveness overclaim, missing DST coverage\) appear already addressed by the current brief text and are left out; the human may tick them. This is the fifth round \(4 auto-iters\), and the memory tracker item has recurred every round, so only human action will clear it.
