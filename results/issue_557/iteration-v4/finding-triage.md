**Would:** rebuild — 0 IMPL P0-P2 finding\(s\); gating gate red: C4 Wyrd gate: cargo xtask ci \(fmt/clippy/build/test/deny/conformance\); 3 HUMAN finding\(s\) held for the handover.  
**Today's rule (auto-iterate, as `pdca flow` applies it) decides:** rebuild.  
**Success criterion met (model's view):** no.

| Type | Prio | Finding | Where | Source |
|---|---|---|---|---|
| HUMAN | P0 | The C4-ci gate is red because an existing DST test, \`the\_brink\_leg\_reaches\_every\_outcome\_of\_the\_race\`, requires a renewal to commit after GC deletes a fragment, which is the #557 defect this fix removes; the brief forbids editing existing tests to make them pass. | crates/dst/tests/network.rs:2122 | C4 Wyrd gate \(C4-ci\); check-review T5; advisory adversary; advisory code-review; advisory security-review; build-notes |
| HUMAN | P2 | C4 diff coverage is unverifiable: llvm-cov stopped on the same legacy \`network.rs:2122\` panic, so coverage of the changed lines was never measured. | crates/dst/tests/network.rs:2122 | C4 diff coverage \(C4-diff-cov\) |
| HUMAN | P2 | On TiKV, GC now writes the \`pending:\` entry of a just-committed object, so the writer's release can conflict and a PUT whose object is published and whole can be answered with an error. | crates/custodian/src/gc.rs:538 | deferred finding from an earlier round; build-notes |
| IMPL | P3 | Operator-facing comments in crates/server still say an armed Reclaim lets a writer commit over missing bytes, which is no longer true after this patch. | crates/server/src/custodian.rs:648 | advisory adversary; build-notes |
| IMPL | P3 | A doc comment in an existing test, buffered\_lease\_renewal.rs, makes the same now-false claim about Reclaim. | crates/core/tests/buffered\_lease\_renewal.rs:498 | build-notes |
| IMPL | P3 | Threat model §14.5/§14.7 \(Premature GC\) does not describe the new revoke-to-expiry-0 step or link its regression tests. | docs/design/architecture/14-threat-model.md:103 | advisory security-review |
| IMPL | P3 | \`write::sweep\_expired\_leases\` would delete a revoked \(expiry 0\) entry on any clock, which could strand fragments of a half-reclaimed chunk. | crates/core/src/write.rs | build-notes; advisory adversary |
| IMPL | P3 | Tier-1 disk-fault and Tier-2 kill/reconstruct observation of the new reclamation ordering is recommended once the test-policy conflict is settled. | — | check-review |

Proposed follow-up issues (IMPL P3):

* Update stale Reclaim 'commit over missing bytes' comments in server custodian.rs and custodian\_role.rs
* Refresh stale Reclaim comment in buffered\_lease\_renewal.rs after #557
* Document GC lease revocation in threat model §14.5/§14.7
* Make sweep\_expired\_leases respect GC-revoked pending entries
* Run Tier-1 disk-fault and Tier-2 kill/reconstruct campaigns on #557 revoke-then-reclaim GC

Notes: The new gc\_expired\_lease\_race.rs suite goes red to green \(C4-verify\), and the new DST property passes, but \`cargo xtask ci\` is red, so the brief's criterion is not met. The only failure is the legacy network.rs:2122 assertion, which demands the defect. Iterations 1–3 rebuilt against this same red gate without effect, and another rebuild cannot clear it. If the routing code rebuilds automatically on the red gating gate, that round is wasted: the human should decide on the network.rs exception, for which the build-notes appendix proposes a stricter assertion that has been verified green. The earlier deferred T5 items in §6 all duplicate that one decision. The Validation row's scope caveats \(mixed-clock producers keep Defer; #1276 and late fragments remain excluded\) are the standing sign-off reminder. Revoking an expired lease even when its chunk is kept is a defensible choice the patch already makes, so it is not listed.
