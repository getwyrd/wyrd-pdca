**Would:** rebuild — 2 IMPL P0-P2 finding\(s\); gating gate red: T4 batched multi-pass rubric review \(3x codex, union, triaged\).  
**Today's rule (auto-iterate, as `pdca flow` applies it) decides:** rebuild.  
**Success criterion met (model's view):** yes.

| Type | Prio | Finding | Where | Source |
|---|---|---|---|---|
| IMPL | P0 | The sweep's doc comment promises reclaimed ids "in key order", but the sweep keeps the scan's order, and \`MetadataStore::scan\` leaves that order unspecified; an unordered store returns \`\[2, 10, 1\]\`. | crates/core/src/write.rs:927 | T4-batch-review \(gating, 2 blocking entries at write.rs:968 and :989\); reviewer T5; advisory-adversary; advisory-code-review |
| IMPL | P2 | The skip-and-report of a pending entry under a misspelled key is tested only for expired entries; a hand mutation that checks the key only for expired, unrevoked entries passes all 5 tests. | crates/custodian/tests/gc\_revoked\_lease\_sweep.rs:480-504 | advisory-adversary |
| IMPL | P3 | The store-error clause in the sweep's doc comment says earlier commits stay deleted, but not that the failing commit may itself have landed. | crates/core/src/write.rs:946-948 | advisory-adversary \(note, no action required\) |

Proposed follow-up issues (IMPL P3):

* Document in sweep\_expired\_leases that a commit returning Err may itself have applied

Notes: The success criterion holds: the 5 new tests go red on the base and green with the fix, the seeded DST legs pass and go red under partial fixes, and \`cargo xtask ci\` passes. The gate is red only because of the key-order doc promise, which the brief does not require, so dropping ', in key order' is the simplest fix \(sorting by key is the alternative\). The \[human\] §6 row about revocation landing between the sweep's read and its delete is the plan-review finding the brief already absorbed as criteria \(d\) and \(e\). Reviewers and the adversary confirm the patch covers that race, so the human can tick it as resolved. Build notes ask the human to weigh one behaviour change at sign-off: a store holding any misspelled pending key, live or expired, now makes the sweep return Err where the base returned Ok. This matches GC's rule and the brief does not decide it.
