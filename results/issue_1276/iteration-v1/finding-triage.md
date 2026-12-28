**Would:** rebuild — 1 IMPL P0-P2 finding\(s\); 1 HUMAN finding\(s\) held for the handover.  
**Today's rule (auto-iterate, as `pdca flow` applies it) decides:** rebuild.  
**Success criterion met (model's view):** yes.

| Type | Prio | Finding | Where | Source |
|---|---|---|---|---|
| IMPL | P2 | No test exercises a late renewal at the partial-last-chunk call site, so a mutant that restores the stale clock there survives every core and DST test. | crates/core/src/write.rs:898 | check-advisory-adversary |
| HUMAN | P2 | Confirm the brief's prior-art disposition \(no superseding or rejected work on the affected paths\) against merged and closed history. | brief.md:88 | check-review \(T5 Judgment\) |
| IMPL | P3 | The new DST comment says the buffered PUT holds "sixteen" leases at the brink renewal; it actually holds 24. | crates/dst/tests/network.rs:2260 | check-advisory-adversary |
| IMPL | P3 | The doc of brink\(\) says delays of up to 60 ms and 40 ms, but the code draws 0..=80 and 0..=160. | crates/dst/tests/network.rs:2017 | build-notes |

Proposed follow-up issues (IMPL P3):

* Fix buffered brink lease count in network.rs comment \(sixteen -&gt; 24\)
* Correct brink\(\) delay ranges in network.rs doc comment

Notes: The \[human\] §6 item asking the brief to require an applied late renewal \(at &gt;= deadline\) in the streaming simulation is already resolved. The current brief requires it, and the patch's fixed-seed sweep fails unless an applied late renewal occurs \(28 of 64 seeds\); the reviewer and the adversary confirm the leg goes red without the fix. It is therefore not listed and can be ticked. The reviewer's local full xtask ci rerun failed only because the snapshot omits the .github/advisory-db gitlink; the frozen gate passed, and the patch does not touch that gitlink. C5 mutation testing is still pending for the settled round. The partial-tail test gap is the kind of thing it should catch. The Validation row's conservative abort-policy note matches the brief's scope and is not an objection.
