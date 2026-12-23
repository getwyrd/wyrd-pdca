**Would:** rebuild — 1 IMPL P0-P2 finding\(s\); gating gate red: C4 Wyrd gate: cargo xtask ci \(fmt/clippy/build/test/deny/conformance\); 4 HUMAN finding\(s\) held for the handover.  
**Today's rule (auto-iterate, as `pdca flow` applies it) decides:** rebuild.  
**Success criterion met (model's view):** no.

| Type | Prio | Finding | Where | Source |
|---|---|---|---|---|
| HUMAN | P0 | The gating C4-ci gate is red because the existing DST test \`the\_brink\_leg\_reaches\_every\_outcome\_of\_the\_race\` requires a renewal to commit after GC deletes a fragment, which is exactly what the fix and leg \(e\) forbid; the brief bans editing existing tests to make them pass. | crates/dst/tests/network.rs:2122 | C4-ci gate; reviewer T5 Judgment; advisory adversary; advisory code-review; build-notes |
| IMPL | P2 | No test pins \`REVOKED\_EXPIRY\_MILLIS\` to 0, the value that makes a revoked lease dead to the CLI writer, whose clock is fixed at 0. Changing it to 1 leaves all 718 custodian tests green but brings back the data loss. | crates/custodian/src/gc.rs:402 | advisory adversary |
| HUMAN | P2 | C4 diff coverage is unverifiable: the llvm-cov run aborted on the same network.rs:2122 assertion, so coverage of the changed lines was never measured. | crates/dst/tests/network.rs:2122 | C4-diff-cov gate |
| HUMAN | P2 | Deferred from an earlier round: GC now writes to the \`pending:\` entry of a just-committed object's expired lease, so on TiKV the writer's release can conflict and a PUT whose object is published and whole can be answered with an error. | crates/custodian/src/gc.rs:538 | deferred finding \(earlier round\) |
| IMPL | P3 | Two new operator signals have no assertion: the \`lease-changed\` skip and the warning for a non-canonical \`pending:\` key. Disabling either leaves the suite green. | crates/custodian/src/gc.rs:928 | advisory adversary |
| IMPL | P3 | Two comments in crates/server still say a writer can commit over missing bytes under \`Reclaim\`, which is no longer true. | crates/server/src/custodian.rs:649 | build-notes |
| IMPL | P3 | \`write::sweep\_expired\_leases\` would delete a revoked \(expiry 0\) entry on any clock, which could strand fragments of a half-reclaimed chunk. | — | advisory adversary |
| HUMAN | P3 | Existing test prose that the fix makes false still describes GC deleting bytes while a renewal's preconditions hold, and editing it needs the same test-edit authorization. | crates/dst/tests/network.rs:1696 | advisory adversary |

Proposed follow-up issues (IMPL P3):

* Assert the GC lease-changed skip and the non-canonical pending-key warning
* Update stale Reclaim comments in crates/server custodian role
* Make sweep\_expired\_leases keep revoked pending entries until GC has reclaimed their fragments

Notes: This is the third round in a row that fails on the same DST assertion. Every reviewer agrees the GC fix itself is correct: 13/13 new tests are green, 10 are red on the base, the new DST properties pass, and the custodian suite is green. Another automatic rebuild cannot clear C4-ci without the human's test-edit exception. The build notes' appendix contains a stricter, already-tested replacement for the network.rs reachability check \(it asserts no renewal lands after a reclaim and that some renewal is refused after revocation\); approving it is the likely path to green. Because the IMPL P2 test gap would route to another rebuild, the human may prefer to decide the exception first so that rebuild can also apply the approved edit. The first CI attempt also showed a gateway access-log flake that passed on retry and was not attributed to this patch. The validation row suggests Tier-1/Tier-2 durability follow-up as an owner decision.
