**Would:** rebuild — 1 IMPL P0-P2 finding\(s\); gating gate red: T4 batched multi-pass rubric review \(3x codex, union, triaged\); 3 HUMAN finding\(s\) held for the handover.  
**Today's rule (auto-iterate, as `pdca flow` applies it) decides:** rebuild.  
**Success criterion met (model's view):** yes.

| Type | Prio | Finding | Where | Source |
|---|---|---|---|---|
| IMPL | P0 | No test still exercises the buffered helpers' commit-instant lease check \(#490\), so the gating T4 review is red. | crates/core/src/write.rs:551 | T4-batch-review \(gating\); reviewer T4/T5; advisory adversary, code-review and security-review |
| HUMAN | P2 | Accept the eight-chunk buffered write window's latency cost: 75.47 ms vs 499.39 ms median on a 158-chunk, 20-ms-ack fixture. | crates/core/src/write.rs:419 | reviewer T3 Runtime \(also deferred §6 'chunk-by-chunk throughput trade-off'\) |
| HUMAN | P2 | Buffered PUTs re-check a late renewal and fail closed, but streaming passes \`// now\_millis\`, so its re-check never fires, and the 'not yet' note has no tracking issue. | crates/core/src/write.rs:789 | advisory adversary; build-notes sign-off item 1; deferred §6 scope decision |
| HUMAN | P2 | The brief's claim that the fix repairs \`wyrd put\` is wrong: both CLI callers pass a frozen clock, and only Gateway::put\_object runs with a moving clock. | crates/server/src/cli/store.rs:197 | deferred §6 \(HUMAN, earlier rounds\) |
| IMPL | P3 | The doc claim that chunks less than half a TTL apart keep leases live 'however long that runs' also assumes the renewal lands before the earliest expiry. | crates/core/src/write.rs:446 | advisory adversary \(informational\) |
| IMPL | P3 | commit\_create/live\_lease\_guards judge leases at the commit's pre-read instant, and the commit batch can land later. | crates/core/src/metadata/pending.rs:264 | build-notes sign-off item 2 |
| IMPL | P3 | Buffered fragment writes carry no deadline, so a GC pass that sees a partially landed chunk can retire its entry and leave later-landing fragments with no evidence. | crates/core/src/write.rs:278 | build-notes sign-off item 3 |

Proposed follow-up issues (IMPL P3):

* Reword lease\_and\_write liveness doc to note the renewal must land before the earliest expiry
* Commit-time lease guard can apply after lease expiry \(stale pre-read instant\)
* Late buffered fragment writes can outlive a GC pass that retired their pending entry \(#638 write deadlines\)

Notes: The success criterion holds: the six binding tests are red→green on both helpers, the three buffered\_lease\_lapse tests pass unmodified, and CI, DST and diff coverage are green. The only rebuild driver is the commit-instant coverage gap; every source describes the same concern, and the fix is to add tests to buffered\_lease\_renewal.rs only \(clock 0,0,TTL plus an expiry-minus-one boundary\). Note that buffered\_lease\_lapse.rs's header no longer describes what those tests exercise, but the brief forbids modifying that file. The two plan-level §6 items \(streaming liveness band, fragment vs chunk progress\) are already resolved in the revised brief and are not re-raised. The deferred concurrent fan-out concern appears mitigated by the eight-chunk window, at the latency cost listed above. The §6 item 'A new doc claim is false for the gateway' has no detail in these documents and needs the human to check it against iteration logs. C5 mutants is still pending for the settled round.
