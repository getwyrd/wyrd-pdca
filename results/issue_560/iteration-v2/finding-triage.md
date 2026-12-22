**Would:** rebuild — 1 IMPL P0-P2 finding\(s\); 3 HUMAN finding\(s\) held for the handover.  
**Today's rule (auto-iterate, as `pdca flow` applies it) decides:** rebuild.  
**Success criterion met (model's view):** yes.

| Type | Prio | Finding | Where | Source |
|---|---|---|---|---|
| IMPL | P2 | The patch adds the public lease\_and\_write operation and changes the buffered PUT lifecycle, but the living architecture docs are not updated. | crates/core/src/write.rs:421 | check-review T4 Contribution \(FAIL\); check-advisory-code-review |
| HUMAN | P2 | Buffered paths now write chunks one after another instead of fanning out every fragment of every chunk at once, which costs latency on latency-bound backends; the brief did not ask for this. | crates/core/src/write.rs:429 | check-review T3 Runtime \(NEEDS-HUMAN\); check-advisory-adversary |
| HUMAN | P2 | The defect is only reachable in production on Gateway::put\_object, since both wyrd put CLI callers pass a constant clock \(0\), so the brief's claim that the fix repairs the wyrd put CLI overstates what changes. | crates/server/src/cli/store.rs:197 | check-advisory-adversary; deferred HUMAN finding from an earlier round |
| HUMAN | P2 | The new doc comments promise that a PUT whose chunks complete less than TTL/2 apart commits however long it runs, but on the gateway the metadata work in commit\_written before the commit instant can push past the lease. | crates/server/src/lib.rs:287 | check-advisory-adversary |
| IMPL | P3 | No test checks lease\_and\_write's Conflict return directly; a mutant returning Committed on a refused renewal passes all core tests because the #490 commit-time lease check catches it. | crates/core/src/write.rs:432 | check-advisory-adversary \(notes\) |
| IMPL | P3 | No test pins the TTL/2 renewal bound: the tests step at TTL/4 \(core\) and at most TTL/5 \(DST\), so a 3·TTL/4 renewal cadence would still pass. | crates/core/tests/buffered\_lease\_renewal.rs | check-advisory-adversary \(notes\) |

Proposed follow-up issues (IMPL P3):

* Add a direct test pinning lease\_and\_write's Conflict return on a refused renewal
* Add a regression pinning the TTL/2 renewal cadence for buffered and streaming PUTs

Notes: Both gating gates pass, and the reviewer and adversary both reproduced red→green, including the seeded DST races that answer iteration 1's T4 requests. I left out the §6 open items that are already settled. The two plan-review items \(streaming liveness band, fragment vs chunk progress\) were taken into the revised brief, which now defines both. The deferred concurrent fan-out concern is moot, because the patch writes chunks sequentially. That sequential choice is the throughput trade-off listed above. The only rebuild-routing item is the missing architecture doc update \(IMPL P2\). The builder argued no API operation changed, but the reviewer and the code-review advisory both require the update. Also note that the gateway test sets the private lease\_ttl\_millis from within its own crate's test module; the builder asks whether you count that as the out-of-scope injection. C5 mutants are still pending for the settled round.
