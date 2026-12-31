**Would:** rebuild — 5 IMPL P0-P2 finding\(s\); gating gate red: T4 batched multi-pass rubric review \(3x codex, union, triaged\); 2 HUMAN finding\(s\) held for the handover.  
**Today's rule (auto-iterate, as `pdca flow` applies it) decides:** rebuild.  
**Success criterion met (model's view):** no.

| Type | Prio | Finding | Where | Source |
|---|---|---|---|---|
| IMPL | P0 | The gating T4 batched rubric review is red, with 6 blocking entries that are duplicates of the three findings above and none recorded-rejected. | — | T4 batch review gate \(gating\) |
| HUMAN | P1 | A delimiter page over groups of 8 or more keys now makes up to 2,001 sequential store calls, against about 9 on the base \(around 180x the calls for 20% fewer rows\). | crates/server/src/container\_listing.rs:40 | advisory adversary \(also flagged in build-notes\) |
| IMPL | P2 | A common-prefix continuation token \(prefix + U+10FFFF\) sorts before valid keys such as \`c/\\u\{10FFFF\}z\`, so resuming it without the delimiter lists an already consumed group member again. | crates/gateway-s3/src/listing.rs:113 | T4 batch review; check-review C5; advisory code-review; advisory adversary \(confirmed\) |
| IMPL | P2 | The response-length assertion is a substring match, so a short body passes against a longer declared Content-Length \(for example a 100-byte body against \`content-length: 1000\`\). | crates/server/tests/listing\_page\_reads\_are\_bounded.rs:294 | T4 batch review; check-review T5; advisory code-review; advisory adversary \(confirmed\) |
| IMPL | P2 | The test fixture \`World\` drops the server task's JoinHandle and never aborts the task, so its listener and gateway outlive the fixture. | crates/server/tests/listing\_page\_reads\_are\_bounded.rs:202 | T4 batch review; check-review T3; advisory code-review |
| IMPL | P2 | No test covers the rule that grows windows over small groups: replacing \`\(found \* per\_entry\)\` with \`per\_entry\` still passes every listing suite. | crates/server/src/container\_listing.rs:116 | advisory adversary |
| HUMAN | P2 | A listing that meets an entry whose name is not UTF-8 now answers 500 where the base answered 200 with a lossy name, an exception to 'every listing that succeeds today answers exactly what it answers today'. | crates/server/src/container\_listing.rs:80 | advisory adversary \(also flagged in build-notes\) |
| IMPL | P3 | On the oversized-record refusal path, \`fault\` keeps that read's other records while earlier names are read again, so the request can hold nearly two windows. | crates/server/src/container\_listing.rs:175 | advisory adversary \(minor note\) |

Proposed follow-up issues (IMPL P3):

* Release buffered records before re-reading on the oversized-record path so a listing never holds more than one window

Notes: The core is met and independently reproduced: reads are bounded, red→green is 10/11 to 11/11, s3\_list\_objects is unchanged and passes, the DST race passes, and xtask ci is green. criterion\_met is false for two reasons: the non-UTF-8 name case departs from 'answers exactly what it answers today' until the human accepts it, and the gating T4 review is red. Two \[human\] rows in §6, the unconditional read bound and the error-visibility change, are Plan-review findings the revised brief already resolved \(bound scoped to published objects, compatibility scoped to successful listings, damage visibility decided\), so they are left out here and can be ticked as resolved. The narrower corruption visibility and the non-snapshot page walk are decided in the brief but still need the human's knowing acceptance at sign-off. The new v2 token is untested against a gateway from before this change. The seeded race never uses a delimiter, which the brief did not ask for. C5 mutants is still pending.
