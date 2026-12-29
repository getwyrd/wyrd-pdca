**Would:** stop-for-human — 2 HUMAN finding\(s\).  
**Today's rule (auto-iterate, as `pdca flow` applies it) decides:** rebuild.  
**Success criterion met (model's view):** yes.

| Type | Prio | Finding | Where | Source |
|---|---|---|---|---|
| HUMAN | P1 | Records stored before placement was recorded \(no \`placement\` field\) can be deleted but still cannot be overwritten \(unleased or leased\) or replaced by a Complete, at any length; no issue is filed for this. | crates/custodian/tests/over\_ceiling\_flat\_retirement.rs:1464-1467 \(cause: crates/core/src/metadata/ops.rs:329, :660; crates/core/src/staged\_publication.rs:1080\) | advisory-adversary; also the deferred C1 Spec finding and the deferred finding at ops.rs:329/:660 \(duplicates\) |
| IMPL | P3 | The docs of \`RetireGeneration\` and \`RetireGenerationBothSources\` still say a flat generation retires by its copied chunks and that the obligation mirrors the committed map, which this patch makes untrue for over-ceiling flat generations. | crates/core/src/multipart/retire.rs:320-324; crates/core/src/multipart/error.rs:340-343 | advisory-adversary |
| IMPL | P3 | A multipart part's \`\{chunks\}\` obligation can still exceed the ceiling and get stuck under a very wide scheme \(156 chunks of RS\(20,5\) with 20-digit server ids reach 100,007 bytes with the cursor\), because the server caps parts at 158 chunks whatever the scheme. | crates/server/src/multipart.rs:661 | build-notes \(Found, not fixed #2\) |
| HUMAN | P3 | The affected-path prior-art conclusion \(merged and closed/rejected work\) cannot be corroborated from the reviewer's snapshot; build-notes now record a full by-path PR search and give commands to repeat it. | brief.md:88 | check-review T4 Contribution \(NEEDS-HUMAN\) |

Proposed follow-up issues (IMPL P3):

* Update RetireGeneration / RetireGenerationBothSources docs for segment-group-owed flat generations
* Bound multipart part \{chunks\} obligations below RETIRE\_VALUE\_CEILING for wide erasure schemes

Notes: All gating gates pass: xtask ci is green, red→green shows 15 tests with 9 red on the base, diff coverage is 100%, the batch review is clean, and the TiKV build compiles. C5 mutants are pending and the T4 contribution check is deferred to publish. The required base hold is quoted \(advanced value 100,023 &gt; 100,000\). The patch uses no large batch and no committer exception, so the FoundationDB/TiKV timeout concern no longer applies under a valid marker. With no valid marker, a flat delete still sends every mark in one batch, as on the base. Three §6 rows \(the Complete size condition, 'nothing written' including Complete, and the hidden shared-budget exception\) are Plan-review findings that the revised brief already resolved, and this patch satisfies them; the human can tick them as resolved. criterion\_met is true for every object the reviewers exercised, but it depends on the human's legacy-record scope decision: if pre-placement records can exist in a deployment, the literal criterion is not met for them.
