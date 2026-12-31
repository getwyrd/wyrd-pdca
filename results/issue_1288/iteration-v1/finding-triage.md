**Would:** rebuild — 0 IMPL P0-P2 finding\(s\); 1 AI-decided DESIGN P2/P3 to build; 2 HUMAN finding\(s\) held for the handover.  
**Today's rule (auto-iterate, as `pdca flow` applies it) decides:** rebuild.  
**Success criterion met (model's view):** yes.

| Type | Prio | Finding | Where | Source |
|---|---|---|---|---|
| HUMAN | P2 | Closing #1288 with this deliberate partial fix means accepting that cleanup of leftover entries is left to #1301, and that a default custodian without \`--gc-expired-pending\` never removes them. | brief.md:73; crates/core/src/write.rs:458 | check-review \(Validation row\) / open-items |
| DESIGN | P3 | The patch's comments and architecture doc state two false facts about leftover \`pending:\` entries: that nothing removes them while the object lives, and that they never cost bytes. | crates/core/src/write.rs:458-462; crates/core/src/write.rs:682-683; crates/core/src/write.rs:757-758; crates/server/src/lib.rs:482-483; docs/design/architecture/06-runtime-view.md:40 | check-advisory-adversary |
| HUMAN | P3 | The prior-art searches of merged history and of closed or rejected work by affected file path could not be confirmed from the one-commit snapshot. | brief.md:63 | check-review \(T5 Judgment\) |

AI-decided (DESIGN P2/P3):

* The patch's comments and architecture doc state two false facts about leftover \`pending:\` entries: that nothing removes them while the object lives, and that they never cost bytes. → Correct the brief's scope paragraph and the patch text to say the entry normally stays while the object lives, that a custodian with \`--gc-expired-pending\` may remove it earlier when it reclaims a stray fragment of the chunk, and that 'costs no bytes' holds except for the known race tracked in #1314. This matches the adversary's reproduced case and the in-tree comment, and has no runtime effect.

Notes: All gating gates pass. Red→green is proven independently: 4 tests fail before the fix and 6 pass after. Every reviewer confirms criteria \(a\)–\(e\), including both forms of CommitUnknownResult. C5 mutants is pending and T4-contribution is deferred to publish. The §6 item 'warning criterion treats unknown outcome as confirmed leftovers' is a plan-review finding that the revised brief already resolved: \(c\) now reports the attempted count and says entries 'may' remain, and the tests cover both apply-then-error and refuse-without-applying. It is therefore not listed again and can be ticked. The cleanup-scope item from the same review remains a human acceptance at sign-off and is merged into the HUMAN P2 row. The reviewer's local full-CI rerun failed only on a snapshot that lacks the advisory-db gitlink; the frozen C4 run is green.
