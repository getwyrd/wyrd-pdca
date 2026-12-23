**Would:** rebuild — 1 IMPL P0-P2 finding\(s\); gating gate red: T4 batched multi-pass rubric review \(3x codex, union, triaged\); 4 HUMAN finding\(s\) held for the handover.  
**Today's rule (auto-iterate, as `pdca flow` applies it) decides:** stop-for-human.  
**Success criterion met (model's view):** yes.

| Type | Prio | Finding | Where | Source |
|---|---|---|---|---|
| HUMAN | P1 | The first session read in \`settle\` still uses \`Doubt::read\`, so a refused \(oversized\) session ends the lap as \`InDoubt\` before the later slot and session reads can prove a landed commit, where plain redb answers \`Committed\` or \`may\_still\_commit: false\`. | crates/core/src/multipart/commit.rs:1052 | T4 batched multi-pass rubric review \(gating\); reviewer C5/T3 F1; advisory adversary; advisory code-review |
| HUMAN | P1 | On the Abort retry-conflict path, \`lost\_any\`/\`lost\` read the session with a plain \`get\`, so a refused session after an earlier \`CommitUnknownResult \{ may\_still\_commit: true \}\` ends as \`InDoubt\` with the flag kept, where plain redb settles to \`Stopped \{ Record \}\`. | crates/core/src/multipart/abort.rs:536 | T4 batched multi-pass rubric review \(gating\); reviewer C5/T3 F2; advisory adversary; advisory code-review |
| IMPL | P2 | Three guards the patch adds can be made always true while every suite still passes: the \`refusal\_of\(..\).is\_some\(\)\` guards in the named reads and \`found.is\(prior\)\` in the re-upload settle. | crates/core/src/metadata/resolve.rs:785 | advisory adversary |
| HUMAN | P2 | The size backstop fired: the patch touches 23 production files against a threshold of 15, and recommends \`iterate-plan\` and a split. | — | size backstop |
| IMPL | P3 | C4 per-fix red-&gt;green is unverifiable because the red leg cannot compile without the net-new type. | — | C4 per-fix red-&gt;green \(C4-verify\) |
| IMPL | P3 | Two existing tests go red once redb itself refuses oversized values: the \`placement\_move.rs\` \`snapshot\` helper unwraps a whole-store scan, and \`redb\_v4\_compat\` stores 300,000-byte values. | crates/metadata-redb/tests/redb\_v4\_compat.rs:145 | build-notes NEEDS-HUMAN; advisory adversary note |
| HUMAN | P3 | The reviewer could not confirm a prior-art search across merged history and closed or rejected work, because the snapshot has one synthetic commit and no remote. | — | reviewer T4 Contribution |

Proposed follow-up issues (IMPL P3):

* C4-verify: support a type-retained red leg for slices that add a net-new type
* 1282: fix placement\_move snapshot helper and redb\_v4\_compat oversized dataset for refusing redb

Notes: The gating T4 batch-review gate is red only because of the commit.rs:1052 and abort.rs:536 items. They stay blocking until fixed or recorded-rejected, so the human's scope call on those two reads unblocks the round. The adversary's tried fixes \(\`read\_value\` with the refusal passed to \`seen\_session\`; mapping to \`StoredValue::Refused\` in the \`lost\_any\` Err arm\) are small, change no public type and pass existing tests; adding both to the list looks like the cheap correct choice. The brief's \(a\)-\(d\) pass on both stores, xtask ci is green, and the suite passes unchanged on a temporarily refusing redb. One client-visible change outside the listed lines: bulk DeleteObjects now proceeds per key when the bucket record is refused, and still deletes nothing. \`commit.rs:964\` \(\`Doubt::owns\`\) differs only in the named cause and was left out as in scope policy.
