**Would:** stop-for-human — 2 HUMAN finding\(s\).  
**Today's rule (auto-iterate, as `pdca flow` applies it) decides:** stop-for-human.  
**Success criterion met (model's view):** yes.

| Type | Prio | Finding | Where | Source |
|---|---|---|---|---|
| HUMAN | P1 | Staging now drops the doubt for a refused slot, but if the slot is later repaired the held batch can still land, which contradicts the brief's stated reason and the rule \`commit.rs\` applies. | crates/core/src/multipart/stage.rs:2374-2376 | driver §6 open item \(deferred from an earlier round\) |
| HUMAN | P2 | A fifth reader, the create's re-read of the bucket record after a lost or unknown admission commit, still answers a refused record with a store error where a damaged one gives \`Refused\(NoSuchBucket\)\`. | crates/core/src/multipart/create.rs:674 | check-advisory-adversary \(also driver §6 open item\) |
| IMPL | P3 | The doc of \`Unsettled::Ledger\` was not updated to cover a refused ledger, although its twin \`CreateError::Ledger\` was and the variant now carries that case. | crates/core/src/multipart/create.rs:158 | check-advisory-adversary |
| IMPL | P3 | The C4-verify gate reports that '15 test\(s\) ran red' when only 7 of the 15 failed before the fix; the other 8 are plain-redb controls and a guard that pass on the base by design. | check-gates.json \(row C4-verify\) | check-advisory-adversary |

Proposed follow-up issues (IMPL P3):

* Document refused ledger in Unsettled::Ledger doc comment
* run-verify: report the number of tests that actually failed pre-fix, not the total run

Notes: The §6 item 'bucket-delete plan relies on a guard rows\_under does not provide' is a plan-review finding the brief already accepted. The patch adds the prefix check in \`rows\_under\` and the negative outside-\`mpu:\` case, and both the reviewer and the adversary show it failing when that check is removed, so I treat it as resolved: tick it rather than act on it. The round-1 scan-order blocker is fixed: the sessions are sorted, and descending-scan regressions are pinned. Both reviewers found \`$PDCA\_TARGET\` stale at \`00e8c93\` while the patch targets \`bd13ee0\`, and verified against an export of \`bd13ee0\`. C5-mutants reads 'pass \(partial, 15 of 16 reported, 0 missed\)' in check-gates.md, but the reviewer cites it as pending in check-gates.json. The bucket-delete red is shown only in build-notes and the reviewers' independent reverts, because the verify gate cannot reach that private module.
